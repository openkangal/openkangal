// SPDX-License-Identifier: AGPL-3.0-or-later
//! An arm that is spun up: 1000 long, 20 by 4, it bends over the 4 in the
//! plane it turns in, faster in the end than its own swing at rest. Condensed
//! to its hub and its tip, then followed by the engine of mechanisms.
//!
//! The numbers are those of a trial of our own with beams in a frame that goes
//! with the centre of mass; ten bars that bend far give -92.79, -88.20 and
//! -33.86 mm.

use crate::assert_near;
use glam::{DMat3, DVec3};
use kangal_condensed::{
    bending, condense, BendRequest, Bending, CondenseError, Full, Motions, Nodes, Part, Request,
    Way,
};
use kangal_linsolve::{never, Coo};
use kangal_motion::{
    run, Along, BendNode, Body, Drive, How, Joint, JointKind, Law, Model, Outcome, Settings,
};
use std::f64::consts::PI;
use std::sync::Arc;

const YOUNG: f64 = 210_000.0;
const LENGTH: f64 = 1000.0;
const WIDE: f64 = 20.0;
const THICK: f64 = 4.0;
const HEAVY: f64 = 7.85e-9 * WIDE * THICK;
const PIECES: usize = 40;

/// The beam along the first axis of `axes`, thin along the second.
struct Arm {
    axes: DMat3,
    places: Vec<[f64; 3]>,
    masses: Vec<f64>,
}

/// What the ends of a piece do across in one of its planes: way and turn of
/// both, the turn towards the way.
type Four = [f64; 4];

fn bent(l: f64) -> [Four; 4] {
    [
        [12.0, 6.0 * l, -12.0, 6.0 * l],
        [6.0 * l, 4.0 * l * l, -6.0 * l, 2.0 * l * l],
        [-12.0, -6.0 * l, 12.0, -6.0 * l],
        [6.0 * l, 2.0 * l * l, -6.0 * l, 4.0 * l * l],
    ]
}

/// The same for a pull of 1.
fn pulled(l: f64) -> [Four; 4] {
    let rows = [
        [36.0, 3.0 * l, -36.0, 3.0 * l],
        [3.0 * l, 4.0 * l * l, -3.0 * l, -l * l],
        [-36.0, -3.0 * l, 36.0, -3.0 * l],
        [3.0 * l, -l * l, -3.0 * l, 4.0 * l * l],
    ];
    rows.map(|r| r.map(|v| v / (30.0 * l)))
}

impl Arm {
    fn new(axes: DMat3) -> Arm {
        let l = LENGTH / PIECES as f64;
        let along = |n: usize| (axes.x_axis * (l * n as f64)).to_array();
        let mass = |n: usize| match n {
            0 | PIECES => 0.5 * HEAVY * l,
            _ => HEAVY * l,
        };
        Arm {
            axes,
            places: (0..=PIECES).map(along).collect(),
            masses: (0..=PIECES).map(mass).collect(),
        }
    }

    fn size(&self) -> usize {
        6 * self.places.len()
    }

    /// The rows that give the four numbers of piece `e` across `plane`: 0 is
    /// the thin way, 1 the wide one.
    fn four(&self, e: usize, plane: usize) -> [Vec<(usize, f64)>; 4] {
        let across = [self.axes.y_axis, self.axes.z_axis][plane];
        let about = self.axes.x_axis.cross(across);
        let row = |n: usize, first: usize, d: DVec3| -> Vec<(usize, f64)> {
            (0..3).map(|k| (6 * n + first + k, d[k])).collect()
        };
        [
            row(e, 0, across),
            row(e, 3, about),
            row(e + 1, 0, across),
            row(e + 1, 3, about),
        ]
    }

    fn part(&self) -> Part {
        let l = LENGTH / PIECES as f64;
        let size = self.size();
        let (mut k, mut m) = (Coo::new(size, size), Coo::new(size, size));
        let area = WIDE * THICK;
        let seconds = [WIDE * THICK.powi(3) / 12.0, THICK * WIDE.powi(3) / 12.0];
        let mut add = |a: &[(usize, f64)], b: &[(usize, f64)], v: f64| {
            for (r, x) in a {
                for (c, y) in b {
                    k.push(*r, *c, v * x * y);
                }
            }
        };
        for e in 0..PIECES {
            for (plane, second) in seconds.iter().enumerate() {
                let four = self.four(e, plane);
                for (i, row) in bent(l).iter().enumerate() {
                    for (j, v) in row.iter().enumerate() {
                        add(&four[i], &four[j], YOUNG * second / l.powi(3) * v);
                    }
                }
            }
            // Pull and twist.
            for (first, stiff) in [(0, YOUNG * area / l), (3, YOUNG * seconds[0] / l)] {
                let d = self.axes.x_axis;
                let row = |n: usize, by: f64| -> Vec<(usize, f64)> {
                    (0..3).map(|k| (6 * n + first + k, by * d[k])).collect()
                };
                let both = [row(e, -1.0), row(e + 1, 1.0)].concat();
                add(&both, &both, stiff);
            }
        }
        for (n, mass) in self.masses.iter().enumerate() {
            for i in 0..6 {
                let own = if i < 3 { *mass } else { mass * l * l * 1e-4 };
                m.push(6 * n + i, 6 * n + i, own);
            }
        }
        let mut kept = Coo::new(12, size);
        for i in 0..6 {
            kept.push(i, i, 1.0);
            kept.push(6 + i, size - 6 + i, 1.0);
        }
        Part {
            stiffness: k.to_csr(),
            mass: m.to_csr(),
            kept: kept.to_csr(),
        }
    }

    /// Going along each axis, and turning about each through the hub.
    fn rigid(&self) -> Vec<Vec<f64>> {
        let of = |k: usize| -> Vec<f64> {
            let axis = DVec3::AXES[k % 3];
            let node = |x: &[f64; 3]| match k {
                0..=2 => [axis, DVec3::ZERO],
                _ => [axis.cross(DVec3::from(*x)), axis],
            };
            let all = self.places.iter().flat_map(node);
            all.flat_map(|v| v.to_array()).collect()
        };
        (0..6).map(of).collect()
    }
}

impl Nodes for Arm {
    fn places(&self) -> &[[f64; 3]] {
        &self.places
    }

    fn ways(&self, q: &[f64]) -> Vec<f64> {
        q.chunks_exact(6).flat_map(|c| [c[0], c[1], c[2]]).collect()
    }

    fn gather(&self, forces: &[f64]) -> Vec<f64> {
        let nodes = forces.chunks_exact(3);
        nodes
            .flat_map(|f| [f[0], f[1], f[2], 0.0, 0.0, 0.0])
            .collect()
    }

    fn weigh(&self, ways: &[f64]) -> Vec<f64> {
        let nodes = ways.chunks_exact(3).zip(&self.masses);
        nodes
            .flat_map(|(w, m)| [w[0] * m, w[1] * m, w[2] * m])
            .collect()
    }

    fn pulled(&self, rest: &[f64], shapes: &[Vec<f64>]) -> Result<Full, CondenseError> {
        let l = LENGTH / PIECES as f64;
        let way = |n: usize| DVec3::from_slice(&rest[3 * n..3 * n + 3]);
        let mut out = Full::zero(shapes.len());
        for e in 0..PIECES {
            let longer = (way(e + 1) - way(e)).dot(self.axes.x_axis);
            let pull = YOUNG * WIDE * THICK * longer / l;
            for plane in 0..2 {
                let four = self.four(e, plane);
                let told = |q: &Vec<f64>| -> Four {
                    four.each_ref()
                        .map(|row| row.iter().map(|(i, v)| v * q[*i]).sum())
                };
                let all: Vec<Four> = shapes.iter().map(told).collect();
                for (a, x) in all.iter().enumerate() {
                    for (b, y) in all.iter().enumerate() {
                        for (row, x) in pulled(l).iter().zip(x) {
                            let sum: f64 = row.iter().zip(y).map(|(g, y)| g * y).sum();
                            out.add(a, b, pull * x * sum);
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}

fn bends(arm: &Arm, stiffens: bool) -> Bending {
    let part = arm.part();
    let rigid = arm.rigid();
    let request = Request {
        way: Way::Held,
        motions: Motions::Count(6),
        rigid: &rigid,
        loads: &[],
        memory: usize::MAX,
        stopped: &never,
    };
    let condensed = condense(&part, &request).unwrap();
    let at = [arm.places[0], arm.places[PIECES]];
    let how = BendRequest {
        most: 40,
        quickest: 1000.0,
        stiffens,
    };
    let to = (&rigid[..], &at[..]);
    bending(&part, arm, &condensed, to, &how, (usize::MAX, &never)).unwrap()
}

/// As the engine of mechanisms takes it.
fn told(b: &Bending) -> kangal_motion::Bending {
    let table = |m: &[f64; 9]| {
        let row = |r: usize| DVec3::from_slice(&m[3 * r..3 * r + 3]);
        DMat3::from_cols(row(0), row(1), row(2)).transpose()
    };
    let nodes = b.places.iter().map(|p| BendNode {
        at: DVec3::from(p.at),
        ways: p.ways.iter().map(|v| DVec3::from(*v)).collect(),
        turns: p.turns.iter().map(|v| DVec3::from(*v)).collect(),
        nearer: p.nearer.iter().map(|g| g.values.clone()).collect(),
    });
    kangal_motion::Bending {
        squares: b.squares.clone(),
        damping: vec![0.0; b.squares.len()],
        first: b.first.iter().map(table).collect(),
        second: b.second.iter().map(table).collect(),
        pulls: b.pulls.iter().map(|p| p.values.clone()).collect(),
        nodes: nodes.collect(),
    }
}

/// Its turn at `t`, its speed and what that gains.
fn spun(t: f64) -> [f64; 3] {
    if t >= 2.0 {
        return [40.0 * (t - 1.0), 40.0, 0.0];
    }
    let (sin, cos) = (PI * t).sin_cos();
    [
        40.0 * (0.25 * t * t + (cos - 1.0) / (2.0 * PI * PI)),
        40.0 * (0.5 * t - sin / (2.0 * PI)),
        20.0 * (1.0 - cos),
    ]
}

fn turned(b: &Bending, arm: &Arm, time: f64, kept: usize) -> Outcome {
    let bends = Arc::new(told(b));
    let centre = DVec3::from(b.centre);
    let rows = b.inertia.map(DVec3::from);
    let mut inertia = DMat3::from_cols(rows[0], rows[1], rows[2]);
    // Masses on a line have none about it; the bar does.
    let x = arm.axes.x_axis;
    let about = b.mass * (WIDE * WIDE + THICK * THICK) / 12.0;
    inertia += about * DMat3::from_cols(x * x.x, x * x.y, x * x.z);
    let mut own = Body::new("Arm", b.mass, centre, inertia);
    let ends = [0, 1].map(|k| Body::riding(format!("End {k}"), [1, k], centre, &bends));
    own.bends = Some(bends);
    let hub = ends[0].centre;
    let mut bodies = vec![Body::ground("Frame"), own];
    bodies.extend(ends);
    let model = Model {
        bodies,
        joints: vec![Joint::new(
            "Hub",
            JointKind::Revolute,
            [0, 2],
            hub,
            arm.axes.z_axis,
        )],
        drives: vec![Drive {
            name: "Drive".into(),
            joint: 0,
            along: Along::Turn,
            how: How::Follows(Law::new(spun)),
        }],
        ..Model::default()
    };
    let settings = Settings {
        time,
        kept,
        ..Settings::default()
    };
    run(&model, &settings, &mut |_| true).unwrap()
}

/// How far the tip is before the straight arm at each moment.
fn ahead(out: &Outcome, arm: &Arm) -> Vec<f64> {
    let of = |m: &kangal_motion::Moment| {
        let (sin, cos) = spun(m.time)[0].sin_cos();
        let across = arm.axes.y_axis * cos - arm.axes.x_axis * sin;
        across.dot(m.places[3].at)
    };
    out.moments.iter().map(of).collect()
}

#[test]
fn an_arm_that_is_spun_up_lags_as_known_whichever_way_it_lies() {
    let lying = DMat3::from_euler(glam::EulerRot::XYZ, 0.7, -0.4, 1.1);
    for axes in [DMat3::IDENTITY, lying] {
        let arm = Arm::new(axes);
        let own = bends(&arm, true);
        assert_near(own.mass, HEAVY * LENGTH, 1e-15);
        let middle = axes.x_axis * 0.5 * LENGTH;
        assert_near((DVec3::from(own.centre) - middle).length(), 0.0, 1e-9);
        assert!(own.slowed > 0);
        let out = turned(&own, &arm, 2.5, 250);
        assert_eq!(out.ended, None);
        assert!(out.quality.imbalance < 1e-5, "{:?}", out.quality);
        let ahead = ahead(&out, &arm);
        let least = ahead.iter().copied().fold(0.0, f64::min);
        assert_near(least, -91.9, 0.15);
        assert_near(ahead[100], -87.17, 0.15);
        assert_near(ahead[150], -33.1, 0.15);
        assert!(ahead[201..].iter().all(|v| v.abs() < 1.6));
    }
}

/// Without the pull of the turning it is too soft and lags too far.
#[test]
fn without_the_pull_the_arm_is_too_soft() {
    let arm = Arm::new(DMat3::IDENTITY);
    let own = bends(&arm, false);
    assert!(own.pulls.is_empty() && own.places[0].nearer.is_empty());
    let out = turned(&own, &arm, 1.5, 150);
    let least = ahead(&out, &arm).into_iter().fold(0.0, f64::min);
    assert!(least < -105.0, "{least}");
}
