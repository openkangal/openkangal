// SPDX-License-Identifier: AGPL-3.0-or-later
//! What flies in an impact and what should hold it, and what a turning body
//! let go: its speed at each place, and what the body lacks without it
//! (docs/design/impact-cases.md, "Let go from a turning body").

use crate::analysis::{Blow, Hit, ItemId, LeftUnbalance, Thrown};
use glam::DVec3;
use kangal_analysis::structure::impact::{Moving, Spin};
use kangal_analysis::structure::Structure;
use kangal_analysis::{AnalysisError, Meshed};

/// kg/m³ times mm³ in kg.
const KILOGRAM: f64 = 1e-9;
/// What goes together with less than this part of the speed of its places goes
/// nowhere.
const NOWHERE: f64 = 1e-6;

/// The parts the bodies play.
#[derive(Debug)]
pub(super) struct Who {
    /// One per body.
    pub flying: Vec<bool>,
    /// One per body: it turned until the start, if anything did.
    pub turning: Vec<bool>,
    /// The numbers of the shields.
    pub shields: Vec<usize>,
}

impl Who {
    /// A piece, the last body, breaks off what is `turning`: it alone is what
    /// flies.
    pub(super) fn lets_go(&mut self, turning: Vec<bool>) {
        self.flying = vec![false; turning.len()];
        if let Some(piece) = self.flying.last_mut() {
            *piece = true;
        }
        self.turning = turning;
    }
}

fn refused<T>(why: &str) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why.to_owned()))
}

/// Who of `count` bodies flies: the named one; else all but the shields. A
/// drop has no `hit`: everything falls. A single solid has no `bodies`.
pub(super) fn who(hit: Option<Hit>, bodies: &[ItemId], count: usize) -> Result<Who, AnalysisError> {
    let mut out = Who {
        flying: vec![true; count],
        turning: vec![true; count],
        shields: Vec::new(),
    };
    let Some(hit) = hit else { return Ok(out) };
    let at = |id| bodies.iter().position(|b| *b == id);
    for id in hit.shields.ids() {
        let Some(shield) = at(id) else {
            return refused("a shield takes no part any more: choose another one");
        };
        if hit.flies == Some(id) {
            return refused("a shield cannot be what flies: choose another body for one of them");
        }
        out.shields.push(shield);
        out.flying[shield] = false;
    }
    if let Some(id) = hit.flies {
        let Some(flies) = at(id) else {
            return refused("the body that flies takes no part any more: choose another one");
        };
        out.flying = (0..count).map(|b| b == flies).collect();
    }
    out.turning.clone_from(&out.flying);
    // Of a single solid no name says which it is.
    let named = hit.flies.is_some() || !hit.shields.is_empty();
    if named && !out.flying.contains(&true) {
        return refused("every body is a shield: nothing is left that flies");
    }
    if named && count < 2 {
        return refused("there is no other body to hit: let it fly against a wall");
    }
    Ok(out)
}

/// The numbers of the bodies that do not bend, of `count`. A single solid has no
/// `bodies`.
pub(super) fn rigid(
    blow: &Blow,
    bodies: &[ItemId],
    count: usize,
) -> Result<Vec<usize>, AnalysisError> {
    let at = |id| bodies.iter().position(|b| *b == id);
    // One that takes no part any more is not there to bend.
    let mut out: Vec<usize> = blow.rigid.ids().filter_map(at).collect();
    out.sort_unstable();
    if out.len() == count {
        return refused("every body is rigid: nothing is left that has a stress");
    }
    Ok(out)
}

/// The mass (in whatever unit the density gives) and the middle of a body.
fn mass(structure: &Structure, on: &[&Meshed], b: usize) -> Option<(f64, DVec3)> {
    let own = structure.bodies[b].density? * on[b].volume();
    Some((own, on[b].centre()?))
}

/// The mass of the bodies that fly and its middle; `None` without any.
fn together(structure: &Structure, on: &[&Meshed], flying: &[bool]) -> Option<(f64, DVec3)> {
    let (mut all, mut moment) = (0.0, DVec3::ZERO);
    for b in (0..on.len()).filter(|b| flying[*b]) {
        let (own, centre) = mass(structure, on, b)?;
        all += own;
        moment += own * centre;
    }
    (all > 0.0).then(|| (all, moment / all))
}

/// The middle of the mass of the bodies that fly; `None` without any.
pub(super) fn centre(structure: &Structure, on: &[&Meshed], flying: &[bool]) -> Option<DVec3> {
    together(structure, on, flying).map(|t| t.1)
}

/// The turning until it was let go, as the engine has it: it gives every
/// place the speed it had, and the turning goes on.
pub(super) fn spin(thrown: &Thrown) -> Spin {
    Spin {
        point: thrown.through,
        speed: thrown.speed(),
    }
}

/// The speed of the middle of every body, mm/s; zero for those at rest.
pub(super) fn speeds(
    structure: &Structure,
    on: &[&Meshed],
    moving: &[Moving],
) -> Result<Vec<DVec3>, AnalysisError> {
    let each = moving.iter().enumerate().map(|(b, m)| {
        let Some(spin) = m.spin else {
            return Ok(m.velocity);
        };
        let Some((_, centre)) = mass(structure, on, b) else {
            return Err(super::NONE);
        };
        let [point, turning] = [spin.point, spin.speed].map(DVec3::from_array);
        Ok(m.velocity + turning.cross(centre - point))
    });
    each.collect()
}

/// The way everything goes together, for a wall across it.
pub(super) fn way(
    structure: &Structure,
    on: &[&Meshed],
    moving: &[Moving],
) -> Result<DVec3, AnalysisError> {
    let speeds = speeds(structure, on, moving)?;
    // Against the speed of the places furthest out: a middle on the axis has
    // the speed of rounding only.
    let (mut impulse, mut most) = (DVec3::ZERO, 0.0);
    for (b, (m, v)) in moving.iter().zip(&speeds).enumerate() {
        let (own, centre) = mass(structure, on, b).ok_or(super::NONE)?;
        let turning = m.spin.map_or(DVec3::ZERO, |s| DVec3::from_array(s.speed));
        let far = on[b].places().into_iter().map(|x| x.distance(centre));
        let far = far.fold(0.0, kangal_field::larger);
        impulse += own * *v;
        most += own * (v.length() + turning.length() * far);
    }
    if impulse.length() <= NOWHERE * most {
        return refused(
            "what is let go turns about its own middle and goes nowhere: name a shield, \
             or analyse the pieces it comes apart in",
        );
    }
    Ok(impulse.normalize())
}

/// What the turning body lacks without the pieces.
pub(super) fn left(
    thrown: &Thrown,
    structure: &Structure,
    on: &[&Meshed],
    flying: &[bool],
) -> Option<LeftUnbalance> {
    let (mass, centre) = together(structure, on, flying)?;
    let along = DVec3::from_array(thrown.direction());
    let arm = centre - DVec3::from_array(thrown.through);
    Some(LeftUnbalance {
        mass: mass * KILOGRAM,
        at: centre.to_array(),
        offset: (arm - arm.dot(along) * along).length(),
        turns: thrown.turns,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Shields;

    fn hit(flies: Option<ItemId>, shields: &[ItemId]) -> Option<Hit> {
        Some(Hit {
            flies,
            shields: Shields::try_from(shields.to_vec()).unwrap(),
            ..Hit::USUAL
        })
    }

    #[test]
    fn all_but_the_shield_fly_unless_one_is_named() {
        let bodies = [4, 5, 6];
        let of = |hit| {
            let who = who(hit, &bodies, 3).unwrap();
            (who.flying, who.shields)
        };
        assert_eq!(of(None), (vec![true; 3], vec![]));
        assert_eq!(of(hit(None, &[5])), (vec![true, false, true], vec![1]));
        assert_eq!(
            of(hit(None, &[6, 5])),
            (vec![true, false, false], vec![2, 1])
        );
        assert_eq!(of(hit(Some(4), &[5])), (vec![true, false, false], vec![1]));
    }

    #[test]
    fn of_a_body_that_breaks_only_the_piece_flies() {
        let mut own = who(hit(Some(4), &[5]), &[4, 5, 4], 3).unwrap();
        own.lets_go(vec![true, false, true]);
        assert_eq!(own.flying, [false, false, true]);
        assert_eq!(own.turning, [true, false, true]);
        assert_eq!(own.shields, [1]);
    }

    #[test]
    fn what_cannot_be_is_said() {
        let why = |hit, bodies: &[ItemId], count| match who(hit, bodies, count) {
            Err(AnalysisError::Condition(why)) => why,
            other => panic!("{other:?}"),
        };
        assert!(why(hit(Some(4), &[4]), &[4, 5], 2).contains("shield cannot"));
        assert!(why(hit(None, &[9]), &[4, 5], 2).contains("shield takes no part"));
        assert!(why(hit(Some(9), &[]), &[4, 5], 2).contains("flies takes no part"));
        assert!(why(hit(None, &[4, 5]), &[4, 5], 2).contains("nothing is left"));
        assert!(why(hit(Some(4), &[]), &[4], 1).contains("no other body"));
    }

    /// 6000 turns a minute about Z through (10, 0, 0): a place 100 further
    /// along X goes 62.8 m/s along Y.
    #[test]
    fn a_place_leaves_with_the_speed_it_had() {
        let own = spin(&Thrown {
            through: [10.0, 0.0, 0.0],
            turns: 6000.0,
            ..Thrown::USUAL
        });
        let [point, turning] = [own.point, own.speed].map(DVec3::from_array);
        let v = turning.cross(DVec3::new(110.0, 0.0, 3.0) - point);
        let want = DVec3::new(0.0, 200.0 * std::f64::consts::PI * 100.0, 0.0);
        assert!((v - want).length() < 1e-6 * want.length(), "{v}");
    }
}
