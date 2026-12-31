// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces a sector was cut out along: which belong together, and that both
//! sides are to be meshed alike (docs/design/bladed-wheel-case.md, "Decisions").

use super::Around;
use crate::analysis_symbols::weighted_middle;
use crate::build::Shape;
use glam::{DQuat, DVec3};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Turned};
use std::f64::consts::TAU;

/// A face the sector was cut out along, and its middle.
pub(super) struct Cut {
    pub(super) face: usize,
    middle: DVec3,
}

impl Cut {
    pub(super) fn of(solid: &Shape, face: usize) -> Cut {
        let (sum, area) = weighted_middle(solid, &[face]);
        Cut {
            face,
            middle: sum / area,
        }
    }
}

/// The cut faces of a sector, those a turn by one sector brings onto others,
/// and those others.
pub(super) fn sides(cuts: &[Cut], around: Around) -> Result<[Vec<BodyFace>; 2], AnalysisError> {
    let out = |c: &Cut| c.middle.reject_from_normalized(around.axis).length();
    let near = 0.01 * cuts.iter().map(out).fold(0.0, kangal_field::larger);
    let step = TAU / around.sectors as f64;
    let meets = |c: &Cut, by: f64| {
        let turned = DQuat::from_axis_angle(around.axis, by) * c.middle;
        cuts.iter().any(|o| o.middle.distance(turned) <= near)
    };
    let of = |by: f64| -> Vec<BodyFace> {
        let own = cuts.iter().filter(|c| meets(c, by));
        own.map(|c| BodyFace {
            body: 0,
            face: c.face,
        })
        .collect()
    };
    let both = [of(step), of(-step)];
    if both[0].is_empty() || both[0].len() + both[1].len() != cuts.len() {
        return Err(AnalysisError::Condition(format!(
            "the sector cuts do not come in pairs {:.3}\u{b0} apart about the axis: look at the \
             number of sectors, the axis and the faces picked",
            step.to_degrees()
        )));
    }
    Ok(both)
}

/// The two sides as a mesh is to hold them alike; `None` when the cuts come in
/// no pairs, which is told when the study is computed.
pub(super) fn pairs(cuts: &[Cut], around: Around) -> Option<Turned> {
    let [low, high] = sides(cuts, around).ok()?;
    let angle = TAU / around.sectors as f64;
    let turn = DQuat::from_axis_angle(around.axis, angle);
    let middle = |f: &BodyFace| cuts.iter().find(|c| c.face == f.face).map(|c| c.middle);
    let partner = |f: &BodyFace| {
        let there = turn * middle(f)?;
        let far = |o: &&BodyFace| middle(o).map_or(f64::INFINITY, |m| m.distance(there));
        let nearest = high.iter().min_by(|a, b| far(a).total_cmp(&far(b)))?;
        Some([f.face, nearest.face])
    };
    Some(Turned {
        point: DVec3::ZERO,
        direction: around.axis,
        angle,
        shift: DVec3::ZERO,
        faces: low.iter().map(partner).collect::<Option<_>>()?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const SIX: Around = Around {
        axis: DVec3::Z,
        sectors: 6,
    };

    fn cut(face: usize, degrees: f64) -> Cut {
        let turn = DQuat::from_rotation_z(degrees.to_radians());
        Cut {
            face,
            middle: turn * DVec3::new(50.0, 0.0, 4.0),
        }
    }

    #[test]
    fn the_cuts_are_told_apart_by_the_way_the_wheel_turns() {
        // The face 60 degrees further on is the high one, whatever its number.
        let [low, high] = sides(&[cut(3, 60.0), cut(8, 0.0)], SIX).unwrap();
        assert_eq!((low[0].face, high[0].face), (8, 3));
        for wrong in [vec![cut(3, 50.0), cut(8, 0.0)], vec![cut(3, 0.0)], vec![]] {
            assert!(sides(&wrong, SIX).is_err());
        }
    }

    #[test]
    fn each_low_face_is_meshed_like_the_one_it_lands_on() {
        let higher = |c: Cut| Cut {
            middle: c.middle + 20.0 * DVec3::Z,
            ..c
        };
        let all = [
            cut(3, 60.0),
            cut(8, 0.0),
            higher(cut(1, 0.0)),
            higher(cut(5, 60.0)),
        ];
        let mut found = pairs(&all, SIX).unwrap().faces;
        found.sort_unstable();
        assert_eq!(found, [[1, 5], [8, 3]]);
        assert!(pairs(&all[..1], SIX).is_none());
    }
}
