// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loss of pressure where a pipe parts into two at a tee with sharp edges.
//!
//! Half of the flow takes the branch. It cannot follow the edge, leaves the wall of
//! the branch and mixes with the eddy beside it; that loses more than anything else in
//! a manifold, and cells too coarse for the thin layer at the edge of the eddy lose too
//! little. The reference is a fit to measurements (`hand::tee_loss`). As there, the
//! friction of straight pipes is taken off, and the pressure is read where the flow
//! fills the pipe again.

use crate::flow::{boxed, fluid, outlet, profile, reynolds, run, steady, HIGH_X, HIGH_Z, LOW_X};
use crate::{Accept, Check, Input, Method, Physics, Problem, Run, Source, Status, VerifyError};
use glam::DVec3;
use kangal_flow::{
    hand, Bore, Case, Condition, Entering, Fineness, Flow, Mesh, Nearest, Rod, Turbulence, Walls,
};
use std::f64::consts::PI;

const REYNOLDS: f64 = 1e5;
/// Part of the flow that takes the branch.
const SHARE: f64 = 0.5;
const RADIUS: f64 = 0.5;
/// Length of the three arms from the middle, in bores.
const BEFORE: f64 = 4.0;
const STRAIGHT_ON: f64 = 9.0;
const BRANCH: f64 = 16.0;
/// How far from the middle the pressure is read.
const READ: [f64; 3] = [1.5, 7.5, 14.0];

pub fn problem() -> Problem {
    let [branch, straight] = hand::tee_loss(SHARE).unwrap_or([f64::NAN; 2]);
    Problem {
        id: "sharp-tee",
        title: "Loss of a tee with sharp edges",
        physics: Physics::Flow,
        about: "Three pipes of 1 m bore that meet at a right angle. 1 m/s enters, and half of it takes the branch.",
        source: Source::Benchmark("Christian, Ohio State University, table B.1"),
        inputs: vec![
            Input::new("bore", 1000.0, "mm"),
            Input::new("part into the branch", SHARE, ""),
            reynolds(REYNOLDS),
        ],
        checks: vec![
            Check::theory("loss number of the branch", "", branch, 0.10),
            // Nearly zero: judged by the pressure of the motion, not by itself.
            Check {
                accept: Accept::Absolute(0.06),
                ..Check::theory("loss number straight on", "", straight, 0.0)
            },
        ],
        status: Status::Solved(Method {
            sizes: &[125.0, 83.333_333, 62.5],
            judged_from: 1,
            solve,
        }),
    }
}

/// Two bores that meet: the fluid is wherever one of them is.
struct Tee {
    through: Bore,
    branch: Bore,
}

impl Tee {
    fn new() -> Tee {
        let bore = |along, face| {
            Bore(Rod {
                through: DVec3::ZERO,
                along,
                radius: RADIUS,
                face,
            })
        };
        Tee {
            through: bore(DVec3::X, 1),
            branch: bore(DVec3::Z, 2),
        }
    }
}

impl Walls for Tee {
    fn nearest(&self, p: DVec3) -> Nearest {
        let through = self.through.nearest(p);
        // The branch begins in the middle of the other bore.
        if p.z <= 0.0 {
            return through;
        }
        let branch = self.branch.nearest(p);
        if branch.distance > through.distance {
            branch
        } else {
            through
        }
    }

    fn bounds(&self) -> (DVec3, DVec3) {
        let ((a, b), (c, d)) = (self.through.bounds(), self.branch.bounds());
        (a.min(c), b.max(d))
    }
}

/// `size`: away from the walls; cells at them are half as large. Half of the tee is
/// computed: it is the same on both sides of the plane of its axes.
fn solve(size: f64) -> Result<Run, VerifyError> {
    let h = size / 1000.0;
    let fine = Fineness {
        at_walls: 1,
        finer: vec![(DVec3::splat(-1.0), DVec3::new(2.0, 1.0, 3.0), 1)],
        ..Fineness::even(h)
    };
    let room = (
        DVec3::new(-BEFORE, 0.0, -0.75),
        DVec3::new(STRAIGHT_ON, 0.75, BRANCH),
    );
    let mesh = boxed(&Tee::new(), room, [false; 3], &fine)?;
    let half = 0.5 * PI * RADIUS * RADIUS;
    let mut case = Case::new(fluid(1.0 / REYNOLDS, 1.0))
        .with(LOW_X, profile(|p| DVec3::X * entering(p)))
        .with(
            HIGH_X,
            Condition::VolumeFlow(-(1.0 - SHARE) * half, Entering::default()),
        )
        .with(HIGH_Z, outlet());
    case.turbulence = Turbulence::Sst;
    let flow = steady(&mesh, &case)?;
    Ok(run(&mesh, losses(&mesh, &flow)?.to_vec()))
}

/// The seventh root of a full pipe, 1 m/s in the mean.
fn entering(p: DVec3) -> f64 {
    let from_wall = (1.0 - p.y.hypot(p.z) / RADIUS).max(0.0);
    60.0 / 49.0 * from_wall.powf(1.0 / 7.0)
}

/// Loss numbers into the branch and straight on, without the friction of the pipes.
fn losses(mesh: &Mesh, flow: &Flow) -> Result<[f64; 2], VerifyError> {
    let [before, straight, branch] = READ;
    let arms = [
        (DVec3::NEG_X, before),
        (DVec3::X, straight),
        (DVec3::Z, branch),
    ];
    let mut head = [0.0; 3];
    for (h, (along, at)) in head.iter_mut().zip(arms) {
        let (pressure, speed) =
            section(mesh, flow, along, at).ok_or(VerifyError::NothingToMeasure("a section"))?;
        let friction = hand::pipe_friction(REYNOLDS * speed, 0.0).unwrap_or(f64::NAN);
        // In a pipe the pressure falls along the flow: back to the middle.
        let sign = if along.x < 0.0 { -1.0 } else { 1.0 };
        *h = pressure + 0.5 * speed * speed * (1.0 + sign * friction * at);
    }
    Ok([head[0] - head[2], head[0] - head[1]].map(|loss| 2.0 * loss))
}

/// Mean pressure and mean speed over half a bore of an arm, around the distance `at`.
fn section(mesh: &Mesh, flow: &Flow, along: DVec3, at: f64) -> Option<(f64, f64)> {
    let (mut volume, mut pressure, mut speed) = (0.0, 0.0, 0.0);
    for i in 0..mesh.fluid {
        if (mesh.centre[i].dot(along) - at).abs() < 0.5 * RADIUS {
            volume += mesh.volume[i];
            pressure += mesh.volume[i] * flow.pressure[i];
            speed += mesh.volume[i] * flow.velocity[i].dot(along).abs();
        }
    }
    (volume > 0.0).then(|| (pressure / volume, speed / volume))
}
