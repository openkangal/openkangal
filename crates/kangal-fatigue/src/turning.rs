// SPDX-License-Identifier: AGPL-3.0-or-later
//! How far the direction of the largest pull turns while the loads come and
//! go (docs/design/fatigue.md, "Directions that turn"). A stress of one
//! number, as von Mises with a sign, does not see it.

use crate::case::FatigueCase;
use crate::error::FatigueError;
use crate::history::History;
use crate::measure::principals;
use glam::{DMat3, DVec3};
use kangal_post::Principal;

/// States smaller than this part of the largest one say nothing of a
/// direction that matters.
const SMALL: f64 = 0.1;
/// Principal stresses this near each other, against the largest, have no
/// directions of their own.
const EQUAL: f64 = 1e-3;

/// Degrees at each node, 0 to 90: between the direction of the largest pull
/// where the state is largest and in any other state of a tenth of it or
/// more. A state that is turned over, as that of a reversed load, is taken
/// the other way round first. 0 everywhere with one field and nothing
/// constant.
pub fn turning(case: &FatigueCase) -> Result<Vec<f64>, FatigueError> {
    let count = case.fields.first().map_or(0, |f| f.len());
    let mut all = case.fields.iter().chain(&case.constant);
    if all.any(|f| f.len() != count) {
        return Err(FatigueError::BadInput("stresses at the same nodes"));
    }
    let groups = case.loading.groups(case.fields.len())?;
    let history = History::new(&case.fields, case.constant, groups, false);
    if history.single().is_some() {
        return Ok(vec![0.0; count]);
    }
    Ok(kangal_geom::parallel::map(count, |node| {
        let steps = history.at(node, case.scale);
        of_states(steps.groups.iter().flatten())
    }))
}

fn of_states<'a>(states: impl Iterator<Item = &'a [f64; 6]> + Clone) -> f64 {
    let far = |a: &'a [f64; 6], b: &'a [f64; 6]| match size(b) > size(a) {
        true => b,
        false => a,
    };
    let Some(peak) = states.clone().reduce(far) else {
        return 0.0;
    };
    let largest = size(peak);
    if largest <= 0.0 {
        return 0.0;
    }
    // The way round in which the stress farthest from zero is a pull.
    let own = principals(peak);
    let peak = match own.values[0] >= -own.values[2] * (1.0 - 1e-6) {
        true => *peak,
        false => peak.map(|s| -s),
    };
    let from = of_largest(&principals(&peak));
    let turned = |s: &[f64; 6]| {
        let s = match product(s, &peak) < 0.0 {
            true => s.map(|v| -v),
            false => *s,
        };
        between(from, of_largest(&principals(&s)))
    };
    let count = states.filter(|s| size(s) >= SMALL * largest);
    count.map(turned).fold(0.0, kangal_field::larger)
}

fn size(s: &[f64; 6]) -> f64 {
    product(s, s).sqrt()
}

fn product(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    let sum = |r: std::ops::Range<usize>| r.map(|i| a[i] * b[i]).sum::<f64>();
    sum(0..3) + 2.0 * sum(3..6)
}

/// The projection on the directions in which the pull is the largest: one,
/// or the plane or the whole space where several are alike.
fn of_largest(p: &Principal) -> DMat3 {
    let [first, _, third] = p.values;
    let near = EQUAL * first.abs().max(third.abs());
    let alike = p.values.iter().zip(p.directions);
    alike
        .filter(|(v, _)| **v >= first - near)
        .map(|(_, d)| onto(d))
        .fold(DMat3::ZERO, |sum, one| sum + one)
}

fn onto(d: DVec3) -> DMat3 {
    DMat3::from_cols(d * d.x, d * d.y, d * d.z)
}

/// Degrees between the nearest directions of two such spaces.
fn between(a: DMat3, b: DMat3) -> f64 {
    let m = (a * b * a).to_cols_array_2d();
    let tensor = [m[0][0], m[1][1], m[2][2], m[1][2], m[0][2], m[0][1]];
    let cosine = principals(&tensor).values[0].clamp(0.0, 1.0).sqrt();
    cosine.acos().to_degrees()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn turn(states: &[[f64; 6]]) -> f64 {
        of_states(states.iter())
    }

    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-3, "{got} for {want}");
    }

    const PULL: [f64; 6] = [100.0, 0.0, 0.0, 0.0, 0.0, 0.0];
    const ACROSS: [f64; 6] = [0.0, 90.0, 0.0, 0.0, 0.0, 0.0];
    const SHEAR: [f64; 6] = [0.0, 0.0, 0.0, 0.0, 0.0, 50.0];

    #[test]
    fn a_state_that_only_grows_or_turns_over_keeps_its_directions() {
        near(turn(&[PULL, [0.0; 6], PULL.map(|s| -s)]), 0.0);
        near(turn(&[SHEAR, SHEAR.map(|s| -0.7 * s)]), 0.0);
        near(turn(&[[0.0; 6]; 2]), 0.0);
    }

    /// Shear beside a pull: tan 2a = 2 t / s, so 22.5 degrees for equal
    /// 2 t and s; shear alone pulls at 45 degrees, a pull across at 90.
    #[test]
    fn the_angle_is_that_of_the_circle_of_mohr() {
        let both = [100.0, 0.0, 0.0, 0.0, 0.0, 50.0];
        near(turn(&[both, PULL]), 22.5);
        near(turn(&[PULL, SHEAR]), 45.0);
        near(turn(&[PULL, ACROSS]), 90.0);
        // Too small to count.
        near(turn(&[PULL, ACROSS.map(|s| 0.05 * s)]), 0.0);
    }

    /// An even pull all round a plane has the direction of a pull in it.
    #[test]
    fn alike_pulls_have_no_direction_of_their_own() {
        let even = [100.0, 100.0, 0.0, 0.0, 0.0, 0.0];
        near(turn(&[even, ACROSS]), 0.0);
        near(turn(&[even, [0.0, 0.0, 80.0, 0.0, 0.0, 0.0]]), 90.0);
    }
}
