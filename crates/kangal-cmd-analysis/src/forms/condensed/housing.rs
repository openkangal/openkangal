// SPDX-License-Identifier: AGPL-3.0-or-later
//! A condensed part under the bearings of a rotor
//! (docs/design/rotor-dynamics.md, "On its housing").

use super::given::Given;
use super::refuse;
use crate::analysis::{ItemId, CONDENSED_PART};
use crate::analysis_bodies::{taking, Taking};
use crate::build::Shape;
use crate::engines::rotor::{across, Turning};
use crate::engines::Job;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_condensed::Stored;
use kangal_rotor::Housing;

/// A bearing stands on a kept place no further away than this part of the
/// length of the rotor.
const NEAR: f64 = 0.05;

fn read(job: &Job, on: &[Taking]) -> Result<Option<Given>, AnalysisError> {
    let solids: Vec<&Shape> = on.iter().map(|t| t.solid).collect();
    Given::of(job, CONDENSED_PART, &solids)
}

/// The body that carries the rotor and does not turn with it.
pub(crate) fn beside(job: &Job) -> Result<Option<ItemId>, AnalysisError> {
    if !job.fed.iter().any(|f| f.input.what == CONDENSED_PART) {
        return Ok(None);
    }
    let on = taking(job.a, job.source);
    if on.is_empty() {
        return Err(refuse(
            "the condensed part under the bearings is the rotor itself: analyse the product with \
             both",
        ));
    }
    Ok(read(job, &on)?.map(|g| on[g.solid].entry.id))
}

/// How place `k` of `part` moves along `way`, `off` away from it: a number for
/// each of its unknowns.
fn moved(part: &Stored, k: usize, way: DVec3, off: DVec3) -> Vec<f64> {
    let mut out = vec![0.0; part.mass.size];
    let own = &mut out[6 * k..6 * k + 6];
    own[..3].copy_from_slice(&way.to_array());
    // way . (turn x off)
    own[3..].copy_from_slice(&off.cross(way).to_array());
    out
}

/// The slope of place `k` along the axis `x cross y`: of its way along `x`,
/// then of that along `y`.
fn sloped(part: &Stored, k: usize, [x, y]: [DVec3; 2]) -> [Vec<f64>; 2] {
    // way . (turn x axis) = turn . (axis x way)
    [y, -x].map(|about| {
        let mut out = vec![0.0; part.mass.size];
        out[6 * k + 3..6 * k + 6].copy_from_slice(&about.to_array());
        out
    })
}

/// The condensed part `job` takes as what the bearings of `turning` stand
/// on; `length` is that of the rotor.
pub(crate) fn under(
    job: &Job,
    turning: &Turning,
    length: f64,
) -> Result<Option<Housing>, AnalysisError> {
    let Some(given) = read(job, &taking(job.a, job.source))? else {
        return Ok(None);
    };
    if !given.held {
        return Err(refuse(format!(
            "nothing holds the part of {}: hold its feet there, else it falls with the rotor",
            given.study
        )));
    }
    let plan = &turning.plan;
    let axis = plan.direction.normalize();
    let frame = across(turning);
    let mut seats = Vec::with_capacity(plan.bearings.len());
    for b in &plan.bearings {
        let at = plan.point + axis * b.at;
        let away = |k: &usize| DVec3::from(given.stored.places[*k].1).distance(at);
        let all = 0..given.stored.places.len();
        let nearest = all.min_by(|a, b| away(a).total_cmp(&away(b)));
        let k = nearest
            .filter(|k| away(k) <= NEAR * length)
            .ok_or_else(|| {
                refuse(format!(
                "no kept place of {} is where the bearing {:.1} mm along the axis stands: keep \
                 the face it sits in",
                given.study, b.at
            ))
            })?;
        let off = at - DVec3::from(given.stored.places[k].1);
        let ways = frame.map(|way| moved(&given.stored, k, way, off));
        let slopes = sloped(&given.stored, k, frame);
        let [x, y] = ways;
        let [over_x, over_y] = slopes;
        seats.push([x, y, over_x, over_y]);
    }
    let Stored {
        stiffness,
        mass,
        damping,
        ..
    } = given.stored;
    Ok(Some(Housing {
        stiffness: stiffness.values,
        damping: damping.values,
        mass: mass.values,
        seats,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_condensed::Full;

    /// A place that turns about a point beside the bearing takes it along as
    /// one piece.
    #[test]
    fn a_turn_moves_a_bearing_beside_its_place() {
        let part = Stored {
            mass: Full::zero(12),
            ..Stored::default()
        };
        let [x, y] = [DVec3::Y, DVec3::Z];
        let axis = x.cross(y);
        let (go, turn) = (DVec3::new(0.3, -0.2, 0.5), DVec3::new(0.01, 0.02, -0.03));
        let mut u = vec![0.0; 12];
        u[6..9].copy_from_slice(&go.to_array());
        u[9..].copy_from_slice(&turn.to_array());
        let of = |row: &[f64]| -> f64 { row.iter().zip(&u).map(|(a, b)| a * b).sum() };
        let off = DVec3::new(4.0, 1.0, -2.0);
        for way in [x, y] {
            let want = way.dot(go + turn.cross(off));
            assert!((of(&moved(&part, 1, way, off)) - want).abs() < 1e-15);
        }
        let slopes = sloped(&part, 1, [x, y]);
        for (row, way) in slopes.iter().zip([x, y]) {
            assert!((of(row) - way.dot(turn.cross(axis))).abs() < 1e-15);
        }
    }
}
