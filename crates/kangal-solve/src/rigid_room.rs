// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints with room (docs/design/tolerance-chain.md, "Play"): a pin that is smaller than
//! its hole does not say where the part is, it bounds it. How far the measured can get
//! when every part is pushed to the bad side, over small shifts and leans.
//!
//! At both ends of the depth the pin touches the hole over, its axis may be off by half
//! the play in every direction across. Eight planes through the axis stand for "every",
//! the first of them in the way of the gap.

use crate::bounded::most;
use crate::linalg::Qrcp;
use crate::rigid::{add, cross, dot, norm, scale, sub, unit};
use crate::rigid::{Pose, Rigid, RigidOptions, Through, V3};
use crate::rigid_chain::{flat, freest, Gauge, NoChain};
use crate::rigid_jacobian::Row;

/// A round joint with room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Room {
    /// The tag of the relations that hold the two axes on each other.
    pub tag: u32,
    /// The hole's axis: the middle of the depth, in its body.
    pub hole: Through,
    /// The body of the pin.
    pub pin: usize,
    /// How long the two touch along the axis.
    pub depth: f64,
}

const PLANES: usize = 8;

/// How a point of `body` at `place` moves along `way`.
fn moving(poses: &[Pose], body: usize, place: V3, way: V3) -> (usize, V3, V3) {
    (body, way, cross(sub(place, poses[body].t), way))
}

/// The most the measured can grow, and as much shrink, when `rooms` have the plays
/// `play` (hole less pin, diameters) and all else holds.
pub fn reach(
    rigid: &Rigid,
    gauge: &Gauge,
    rooms: &[Room],
    play: &[f64],
    options: &RigidOptions,
) -> Result<f64, NoChain> {
    let length = options.length.max(1e-9);
    let mut held = rigid.clone();
    held.relations
        .retain(|(_, tag)| rooms.iter().all(|r| r.tag != *tag));
    let poses = held.poses();
    let (_, _, jt) = held.linearise(&held.bases(&poses), length);
    let (_, n) = held.columns();
    let ways = match jt.is_empty() {
        true => Qrcp::new(n, &[]).complement(),
        false => Qrcp::with_tolerance(n, &jt, 1e-9).complement(),
    };
    let gradient = gauge.gradient(&poses).ok_or(NoChain::Flat)?;
    let goal = flat(&held, &gradient, length);
    let along = |row: &[f64]| -> Vec<f64> {
        let one = |w: &Vec<f64>| w.iter().zip(row).map(|(a, b)| a * b).sum();
        ways.iter().map(one).collect()
    };
    let target = along(&goal);
    let size = target.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    if size < 1e-9 {
        return Ok(0.0);
    }
    let (mut rows, mut bounds) = (Vec::new(), Vec::new());
    for (room, play) in rooms.iter().zip(play) {
        let half = (play / 2.0).max(0.0);
        let hole = room.hole;
        let axis = unit(poses[hole.0].direction(hole.2));
        let middle = poses[hole.0].point(hole.1);
        for e in [-0.5, 0.5] {
            let place = add(middle, scale(axis, e * room.depth));
            for way in planes(axis, gauge.way(&poses)) {
                let row: Row = vec![
                    moving(&poses, room.pin, place, way),
                    moving(&poses, hole.0, place, scale(way, -1.0)),
                ];
                let row = along(&flat(&held, &row, length));
                rows.push(row.iter().map(|v| -v).collect());
                rows.push(row);
                bounds.extend([half; 2]);
            }
        }
    }
    most(&target, &rows, &bounds).ok_or_else(|| {
        // What the joints leave free of what the gap needs.
        let mut open = vec![0.0; n];
        for (w, t) in ways.iter().zip(&target) {
            open.iter_mut().zip(w).for_each(|(o, w)| *o += t * w);
        }
        NoChain::Free(freest(&held, &open))
    })
}

/// Directions across `axis`, the first as near to `way` as can be.
fn planes(axis: V3, way: V3) -> [V3; PLANES] {
    let off = sub(way, scale(axis, dot(way, axis)));
    let seed = match norm(off) > 1e-6 {
        true => off,
        false => {
            let least = (0..3).min_by(|a, b| axis[*a].abs().total_cmp(&axis[*b].abs()));
            let e: V3 = std::array::from_fn(|k| f64::from(u8::from(Some(k) == least)));
            sub(e, scale(axis, dot(e, axis)))
        }
    };
    let first = unit(seed);
    let second = cross(axis, first);
    std::array::from_fn(|k| {
        let turn = std::f64::consts::PI * k as f64 / PLANES as f64;
        add(scale(first, turn.cos()), scale(second, turn.sin()))
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rigid::Relation;

    /// A pin standing in a plate along z, 60 above it: how far its tip gets.
    fn tip(play: f64, flat_on_plate: bool) -> Result<f64, NoChain> {
        let mut r = Rigid::new();
        let plate = r.body(Pose::IDENTITY, true);
        let pin = r.body(Pose::IDENTITY, false);
        let (o, z) = ([0.0; 3], [0.0, 0.0, 1.0]);
        r.relate(
            Relation::Parallel {
                a: (pin, z),
                b: (plate, z),
                sign: None,
            },
            0,
        );
        r.relate(
            Relation::PointLine {
                a: (pin, o),
                b: (plate, o, z),
            },
            0,
        );
        // Its foot on the plate: along z, and with its shoulder square to it.
        r.relate(
            Relation::PointPlane {
                a: (pin, o),
                b: (plate, o, z),
                d: 0.0,
            },
            1,
        );
        if flat_on_plate {
            r.relate(
                Relation::Parallel {
                    a: (pin, z),
                    b: (plate, z),
                    sign: Some(1.0),
                },
                1,
            );
        }
        let gauge = Gauge::Along {
            from: (plate, o, [1.0, 0.0, 0.0]),
            to: (pin, [0.0, 0.0, 60.0]),
        };
        let room = Room {
            tag: 0,
            hole: (plate, [0.0, 0.0, -7.5], z),
            pin,
            depth: 15.0,
        };
        reach(&r, &gauge, &[room], &[play], &RigidOptions::default())
    }

    #[test]
    fn a_pin_leans_as_far_as_its_hole_lets_it() {
        // Half the play and the height times the play over the depth.
        assert!((tip(0.04, false).unwrap() - 0.18).abs() < 1e-9);
        assert!((tip(0.073, false).unwrap() - 0.3285).abs() < 1e-9);
        // With a shoulder flat on the plate it can only shift.
        assert!((tip(0.04, true).unwrap() - 0.02).abs() < 1e-9);
        assert_eq!(tip(0.0, false), Ok(0.0));
    }

    #[test]
    fn what_no_joint_holds_is_named() {
        let mut r = Rigid::new();
        let plate = r.body(Pose::IDENTITY, true);
        let pin = r.body(Pose::IDENTITY, false);
        let gauge = Gauge::Along {
            from: (plate, [0.0; 3], [0.0, 0.0, 1.0]),
            to: (pin, [0.0; 3]),
        };
        let room = Room {
            tag: 0,
            hole: (plate, [0.0; 3], [0.0, 0.0, 1.0]),
            pin,
            depth: 10.0,
        };
        let found = reach(&r, &gauge, &[room], &[0.1], &RigidOptions::default());
        assert_eq!(found, Err(NoChain::Free(pin)));
    }
}
