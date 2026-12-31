// SPDX-License-Identifier: AGPL-3.0-or-later
//! Modelled threads: a trapezoid swept along a helix about the axis of a
//! cylinder, added to a shank or taken from a bore
//! (docs/design/booleans.md, docs/design/rib_slot.md).

use crate::boolean::*;
use crate::brep::Solid;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::check::check_solid;
use crate::geom::{Frame, Plane};
use crate::measure::solid_properties;
use crate::primitive::make_cylinder;
use crate::profile::{find_loops, regions, Curve2};
use crate::rib::{sweep, CenterCurve, Control, PathSeg, SweepSpec};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::sync::Arc;

/// A thread's tool about the world z axis: the axial profile (radius, z)
/// swept along a helix from `r0`, the profile's first radius.
struct Tool<'a> {
    profile: &'a [[f64; 2]],
    /// The start of the helix.
    r0: f64,
    z0: f64,
    pitch: f64,
    height: f64,
    left: bool,
    /// The angle of the start about the axis.
    turn: f64,
}

impl Tool<'_> {
    fn solid(&self) -> Solid {
        let at = |t: f64| {
            let s = if self.left { -1.0 } else { 1.0 };
            let a = self.turn + s * TAU * t / self.pitch;
            DVec3::new(self.r0 * a.cos(), self.r0 * a.sin(), self.z0 + t)
        };
        let slope = |t: f64| {
            let h = 1e-5;
            (at(t + h) - at(t - h)) / (2.0 * h)
        };
        // As the Helix command interpolates it (48 points per turn).
        let n = ((self.height / self.pitch * 48.0).ceil() as usize).max(8);
        let pts: Vec<DVec3> = (0..=n)
            .map(|k| at(self.height * k as f64 / n as f64))
            .collect();
        let helix = BsplineCurve::interpolate(
            &pts,
            &Interpolation {
                start_tangent: Some(slope(0.0)),
                end_tangent: Some(slope(self.height)),
                ..Default::default()
            },
        )
        .unwrap();
        let p: Vec<DVec2> = self.profile.iter().map(|&q| DVec2::from(q)).collect();
        let lines: Vec<Curve2> = (0..p.len())
            .map(|i| Curve2::Line {
                a: p[i],
                b: p[(i + 1) % p.len()],
            })
            .collect();
        let plane = Plane {
            origin: DVec3::ZERO,
            x: DVec3::new(self.turn.cos(), self.turn.sin(), 0.0),
            y: DVec3::Z,
        };
        sweep(
            &plane,
            &regions(&find_loops(&lines, 1e-9)),
            &CenterCurve {
                segs: vec![PathSeg::Curve(Arc::new(helix))],
                closed: false,
            },
            &SweepSpec::new(Control::Pulling(DVec3::Z)),
        )
        .unwrap()
        .solid
    }

    /// The volume of the tool between the radii `lo` and `hi` and the
    /// heights `z0` and `z1`, by the turns about the axis of thin strips
    /// of the (convex) profile.
    fn volume(&self, [lo, hi]: [f64; 2], [z0, z1]: [f64; 2]) -> f64 {
        let (n, m) = (4000, 600);
        let dr = (hi - lo) / n as f64;
        let p = self.profile;
        let strip = |r: f64| {
            let (mut a, mut b) = (f64::INFINITY, f64::NEG_INFINITY);
            for i in 0..p.len() {
                let (q, w) = (p[i], p[(i + 1) % p.len()]);
                if (q[0] - r) * (w[0] - r) < 0.0 {
                    let z = q[1] + (w[1] - q[1]) * (r - q[0]) / (w[0] - q[0]);
                    a = a.min(z);
                    b = b.max(z);
                }
            }
            // The mean height between z0 and z1 over the rise.
            let clipped = |t: f64| ((b + t).min(z1) - (a + t).max(z0)).max(0.0);
            (0..m)
                .map(|k| clipped(self.height * (k as f64 + 0.5) / m as f64))
                .sum::<f64>()
                / m as f64
        };
        (0..n)
            .map(|k| {
                let r = lo + dr * (k as f64 + 0.5);
                strip(r) * r * dr
            })
            .sum::<f64>()
            * TAU
            * self.height
            / self.pitch
    }
}

const ANY: [f64; 2] = [f64::NEG_INFINITY, f64::INFINITY];

fn cylinder(r: f64, z0: f64, z1: f64) -> Solid {
    let f = Frame {
        origin: DVec3::new(0.0, 0.0, z0),
        ..Frame::WORLD
    };
    make_cylinder(&f, r, z1 - z0).unwrap()
}

fn vol(s: &Solid) -> f64 {
    solid_properties(s).unwrap().volume
}

/// The boolean; its result passes the kernel's checker.
fn run(name: &str, op: Operation, a: &Solid, b: &Solid) -> Solid {
    match boolean(op, a, b).unwrap_or_else(|e| panic!("{name}: {e}")) {
        BooleanResult::Solid { solid, .. } => {
            assert_eq!(check_solid(&solid), Ok(()), "{name}");
            solid
        }
        BooleanResult::Empty => panic!("{name}: empty"),
    }
}

/// The trapezoid of the ridge: its foot 0.5 mm inside the shank.
const RIDGE: [[f64; 2]; 4] = [[13.5, 8.7], [15.2, 9.7], [15.2, 10.3], [13.5, 11.3]];

fn close(name: &str, got: f64, want: f64) {
    assert!((got - want).abs() < 2e-6 * want, "{name}: {got} {want}");
}

/// A ridge on a shank of radius 14 and height 30, starting at the angle
/// `turn`.
fn ridge(pitch: f64, height: f64, left: bool, turn: f64) -> Solid {
    let name = format!("p {pitch} h {height} left {left} turn {turn}");
    let shank = cylinder(14.0, 0.0, 30.0);
    let t = Tool {
        profile: &RIDGE,
        r0: 13.5,
        z0: 10.0,
        pitch,
        height,
        left,
        turn,
    };
    let tool = t.solid();
    close(&name, vol(&tool), t.volume([13.5, 15.2], ANY));
    let s = run(&name, Operation::Unite, &shank, &tool);
    close(&name, vol(&s), vol(&shank) + t.volume([14.0, 15.2], ANY));
    // Both ends of the shank, its wall, the ridge's flanks, crest and ends:
    // the foot is gone.
    assert_eq!(s.faces.len(), 8, "{name}");
    s
}

#[test]
fn a_ridge_along_a_helix_joins_its_shank() {
    ridge(3.0, 4.5, false, 0.0);
}

/// As drawn, off the shank's seam, left hand, another pitch, five turns.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn ridges_of_several_turns_and_both_hands() {
    let s = ridge(3.0, 9.0, false, 0.0);
    assert_eq!(crate::check::check_solid_deep(&s), Ok(()));
    ridge(3.0, 9.0, false, 1.0);
    ridge(3.0, 9.0, true, 0.0);
    ridge(4.0, 10.0, true, 2.5);
    ridge(3.0, 15.0, false, 0.3);
}

/// A deeper foot and a sharp ridge (its crest an edge).
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_sharp_and_a_deep_ridge_join_their_shank() {
    let shank = cylinder(14.0, 0.0, 30.0);
    let deep = [[12.5, 8.4], [15.2, 9.7], [15.2, 10.3], [12.5, 11.6]];
    let sharp = [[13.5, 9.0], [15.0, 10.0], [13.5, 11.0]];
    for (name, profile, top) in [("deep", &deep[..], 15.2), ("sharp", &sharp[..], 15.0)] {
        let t = Tool {
            profile,
            r0: profile[0][0],
            z0: 10.0,
            pitch: 4.0,
            height: 8.0,
            left: false,
            turn: 0.0,
        };
        let s = run(name, Operation::Unite, &shank, &t.solid());
        close(name, vol(&s), vol(&shank) + t.volume([14.0, top], ANY));
    }
}

/// A groove cut into a shank from outside, running out through both ends.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_groove_runs_out_through_the_ends_of_a_shank() {
    let shank = cylinder(14.0, 0.0, 12.0);
    let groove = [[14.5, -4.4], [12.4, -3.2], [12.4, -2.8], [14.5, -1.6]];
    for left in [false, true] {
        let t = Tool {
            profile: &groove,
            r0: 14.5,
            z0: -3.0,
            pitch: 3.0,
            height: 18.0,
            left,
            turn: 0.4,
        };
        let s = run("groove", Operation::Subtract, &shank, &t.solid());
        let cut = t.volume([12.4, 14.0], [0.0, 12.0]);
        close("groove", vol(&s), vol(&shank) - cut);
    }
}

/// An internal thread: a groove taken from the bore of a nut `h` high, from
/// `z0` over `height`.
fn nut(h: f64, z0: f64, height: f64, left: bool) {
    let name = format!("nut z {z0} h {height} left {left}");
    let block = cylinder(20.0, 0.0, h);
    let nut = run(
        "bore",
        Operation::Subtract,
        &block,
        &cylinder(14.0, -1.0, h + 1.0),
    );
    let groove = [[13.5, 1.4], [15.6, 0.2], [15.6, -0.2], [13.5, -1.4]].map(|[r, z]| [r, z + z0]);
    let t = Tool {
        profile: &groove,
        r0: 13.5,
        z0,
        pitch: 3.0,
        height,
        left,
        turn: 0.0,
    };
    let s = run(&name, Operation::Subtract, &nut, &t.solid());
    let cut = t.volume([14.0, 15.6], [0.0, h]);
    close(&name, vol(&s), vol(&nut) - cut);
}

/// Through both ends of the nut.
#[test]
fn a_groove_is_taken_from_a_bore() {
    nut(3.0, -3.0, 9.0, false);
}

/// Stopping inside, and six turns through both ends in both hands.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn grooves_of_several_turns_are_taken_from_a_bore() {
    nut(12.0, 3.0, 6.0, false);
    nut(12.0, -3.0, 18.0, false);
    nut(12.0, -3.0, 18.0, true);
}

/// A ridge that runs on past the end face of its shank.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn a_ridge_runs_past_the_end_of_its_shank() {
    let shank = cylinder(14.0, 0.0, 16.0);
    let t = Tool {
        profile: &RIDGE,
        r0: 13.5,
        z0: 10.0,
        pitch: 3.0,
        height: 9.0,
        left: false,
        turn: 0.0,
    };
    let s = run("past the end", Operation::Unite, &shank, &t.solid());
    let inside = t.volume([13.5, 14.0], [0.0, 16.0]);
    let all = t.volume([13.5, 15.2], ANY);
    close("past the end", vol(&s), vol(&shank) + all - inside);
}
