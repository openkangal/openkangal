// SPDX-License-Identifier: AGPL-3.0-or-later
//! The constraints of a sketch that cannot hold together, each clash by
//! itself, with the value that would fit in the place of each size
//! (docs/design/sketch-clashes.md).

use super::system::system_of;
use super::{measure, solve, OWN};
use crate::sketch::{ConstraintId, Sketch};
use kangal_solve::{Options, Status};

/// A constraint of a clash.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Member {
    pub id: ConstraintId,
    /// The value it asks for and the one that would fit with all the others
    /// (mm or radians); `None` for a constraint without a value, and where
    /// the sketch does not solve without it.
    pub fits: Option<(f64, f64)>,
}

/// A smallest set of constraints that cannot hold together: without any one
/// of them the others can. The oldest first.
#[derive(Clone, Debug, PartialEq)]
pub struct Clash {
    pub members: Vec<Member>,
}

impl Clash {
    /// How far the sizes are from fitting: what the youngest size of the
    /// clash is off by.
    pub fn gap(&self) -> Option<f64> {
        let (asked, fits) = self.members.iter().rev().find_map(|m| m.fits)?;
        Some((asked - fits).abs())
    }
}

/// Switches constraint `id` off.
fn without(sketch: &mut Sketch, id: ConstraintId) {
    if let Some(c) = sketch.constraints.iter_mut().find(|c| c.id == id) {
        c.deactivated = true;
    }
}

/// The clashes of `sketch`, which is not changed, the one drawn first at the
/// front. Empty where it solves, and where no solution was found though none
/// was seen to be impossible.
pub fn clashes(sketch: &Sketch) -> Vec<Clash> {
    let mut sketch = sketch.clone();
    for c in &mut sketch.constraints {
        c.kind.normalize();
    }
    let (model, _) = system_of(&sketch, &[]);
    let mut sets: Vec<Vec<ConstraintId>> = model
        .sys
        .clashes(&Options::default())
        .into_iter()
        .map(|set| {
            let own = set.into_iter().filter(|t| *t != OWN);
            own.map(ConstraintId).collect::<Vec<_>>()
        })
        .filter(|set| !set.is_empty())
        .collect();
    // The search meets the youngest clash first; a person reads the list in the order drawn.
    sets.sort();
    let mut out = Vec::new();
    for (k, set) in sets.iter().enumerate() {
        // The other clashes are out of the way without their youngest.
        let mut base = sketch.clone();
        for (_, other) in sets.iter().enumerate().filter(|(j, _)| *j != k) {
            if let Some(id) = other.last() {
                without(&mut base, *id);
            }
        }
        let member = |id: &ConstraintId| Member {
            id: *id,
            fits: fitting(&base, *id),
        };
        out.push(Clash {
            members: set.iter().map(member).collect(),
        });
    }
    out
}

/// What size `id` asks for, and what it measures once the sketch is solved
/// without it.
fn fitting(sketch: &Sketch, id: ConstraintId) -> Option<(f64, f64)> {
    let kind = sketch.constraint(id)?.kind.clone();
    let asked = kind.value()?;
    let mut trial = sketch.clone();
    without(&mut trial, id);
    if solve(&mut trial, &[]).status == Status::Inconsistent {
        return None;
    }
    // Measured the same way round as it was asked.
    let fits = measure(&trial, &kind)?;
    Some((asked, if asked < 0.0 { fits } else { fits.abs() }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constrain::on_current_branch;
    use crate::sketch::{ConstraintKind, ElementId, Ref, SketchEntity, Support};

    fn line(s: &mut Sketch, a: [f64; 2], b: [f64; 2]) -> ElementId {
        s.add(SketchEntity::Line {
            a: a.into(),
            b: b.into(),
        })
    }

    fn add(s: &mut Sketch, kind: ConstraintKind) -> ConstraintId {
        let kind = on_current_branch(s, kind);
        s.constrain(kind)
    }

    fn length(s: &mut Sketch, id: ElementId, value: f64) -> ConstraintId {
        let line = Ref::curve(id);
        add(s, ConstraintKind::Length { line, value })
    }

    fn empty() -> Sketch {
        Sketch::new(Support::Plane(crate::refs::FeatureId(1)))
    }

    /// 15 + 25 = 40 on one level line; 15 made 16 is 1 too long. The ways
    /// out by hand: 16 -> 15, 25 -> 24, 40 -> 41.
    #[test]
    fn a_chain_says_what_fits() {
        let mut s = empty();
        let one = line(&mut s, [0.0, 0.0], [15.0, 0.0]);
        let two = line(&mut s, [15.0, 0.0], [40.0, 0.0]);
        for l in [one, two] {
            let line = Ref::curve(l);
            add(&mut s, ConstraintKind::Horizontal { line });
        }
        let (a, b) = (Ref::end(one), Ref::start(two));
        add(&mut s, ConstraintKind::Coincident { a, b });
        let first = length(&mut s, one, 16.0);
        let second = length(&mut s, two, 25.0);
        let whole = ConstraintKind::Distance {
            a: Ref::start(one),
            b: Ref::end(two),
            value: 40.0,
            side: 1,
        };
        let whole = add(&mut s, whole);
        let found = clashes(&s);
        assert_eq!(found.len(), 1);
        let fits = |id| {
            let m = found[0].members.iter().find(|m| m.id == id);
            m.and_then(|m| m.fits).unwrap().1
        };
        assert!((fits(first) - 15.0).abs() < 1e-9);
        assert!((fits(second) - 24.0).abs() < 1e-9);
        assert!((fits(whole) - 41.0).abs() < 1e-9);
        assert!((found[0].gap().unwrap() - 1.0).abs() < 1e-9);
    }

    /// Two joined lines, each with two lengths: one piece, two clashes. No
    /// single constraint taken out makes it solve, yet all four are named.
    #[test]
    fn two_clashes_of_one_piece_are_told_apart() {
        let mut s = empty();
        let one = line(&mut s, [0.0, 0.0], [10.0, 0.0]);
        let two = line(&mut s, [10.0, 0.0], [10.0, 20.0]);
        let (a, b) = (Ref::end(one), Ref::start(two));
        add(&mut s, ConstraintKind::Coincident { a, b });
        let ids = [
            length(&mut s, one, 10.0),
            length(&mut s, one, 12.0),
            length(&mut s, two, 20.0),
            length(&mut s, two, 25.0),
        ];
        let before = s.elements.clone();
        // The clash drawn first stands first.
        let sets: Vec<Vec<ConstraintId>> = clashes(&s)
            .iter()
            .map(|c| c.members.iter().map(|m| m.id).collect())
            .collect();
        assert_eq!(sets, vec![vec![ids[0], ids[1]], vec![ids[2], ids[3]]]);
        let solved = solve(&mut s, &[]);
        assert_eq!(solved.status, Status::Inconsistent);
        assert_eq!(solved.conflicting, ids);
        assert_eq!(s.elements, before);
    }

    #[test]
    fn a_sketch_that_solves_has_none() {
        let mut s = empty();
        let one = line(&mut s, [0.0, 0.0], [1.0, 0.0]);
        length(&mut s, one, 5.0);
        assert!(clashes(&s).is_empty());
    }
}
