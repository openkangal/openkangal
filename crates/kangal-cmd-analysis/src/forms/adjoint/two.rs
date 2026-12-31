// SPDX-License-Identifier: AGPL-3.0-or-later
//! One result alone, or two together (docs/design/adjoint.md, "Two results"):
//! the second is added with a weight, or held while the first gets better.
//! From here on both are one change with the skin.

use super::asked::{name, Asked, Beside};
use super::outcome::short;
use super::{refuse, sensitivity, OnSkin};
use crate::engines::adjoint::Sought;
use crate::engines::{BodyOf, Job};
use kangal_analysis::AnalysisError;
use kangal_field::Sensitivity;
use std::collections::{BTreeMap, BTreeSet};

/// With less than this part of the first left, holding the second leaves
/// nothing but the error of both.
const NOTHING: f64 = 1e-3;

/// What is followed: a result, and so many times a second one.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Goal {
    first: Sought,
    second: Option<(Sought, f64)>,
}

impl Goal {
    /// Does it follow from the shape, with nothing to solve?
    pub(super) fn is_of_shape(&self) -> bool {
        self.first == Sought::Mass && self.second.is_none()
    }

    pub(super) fn value(
        &self,
        job: &Job,
        bodies: &[BodyOf],
        skin: &OnSkin,
    ) -> Result<f64, AnalysisError> {
        let of = |sought| sensitivity(job, bodies, skin, sought).map(|s| s.value);
        let first = of(self.first)?;
        match self.second {
            Some((second, times)) => Ok(first + times * of(second)?),
            None => Ok(first),
        }
    }
}

/// The change that is shown, and what to call it.
pub(super) struct Together {
    pub(super) change: Sensitivity,
    pub(super) goal: Goal,
    /// In the middle of a sentence.
    pub(super) what: String,
    /// What the second result does, a sentence or two.
    pub(super) said: Option<String>,
}

pub(super) fn together(
    of: &Job,
    bodies: &[BodyOf],
    skin: &OnSkin,
    asked: &Asked,
) -> Result<Together, AnalysisError> {
    let first = sound(sensitivity(of, bodies, skin, asked.sought)?)?;
    let what = name(asked.sought);
    let goal = |second| Goal {
        first: asked.sought,
        second,
    };
    let Some((sought, beside)) = asked.second else {
        return Ok(Together {
            change: first,
            goal: goal(None),
            what: what.to_owned(),
            said: None,
        });
    };
    let other = name(sought);
    if sought == asked.sought {
        return Err(refuse(format!(
            "the {other} is chosen twice: choose another second result"
        )));
    }
    let second = sound(sensitivity(of, bodies, skin, sought)?)?;
    let (first, second) = on_the_same(first, second, asked.sought, sought)?;
    match beside {
        Beside::Added(weight) => Ok(Together {
            goal: goal(Some((sought, weight))),
            what: format!("{what} with {} times the {other}", short(weight)),
            said: Some(format!(
                "The {what} is {} {}, the {other} {} {}. All numbers are for the first and {} \
                 times the second together, in the unit of the first.",
                short(first.value),
                first.unit,
                short(second.value),
                second.unit,
                short(weight)
            )),
            change: first.with(&second, weight),
        }),
        Beside::Held => {
            let holding = first.holding(&second).ok_or_else(|| {
                refuse(format!(
                    "one of the two does not change with this surface: there is nothing to hold \
                     the {other} for"
                ))
            })?;
            if holding.left < NOTHING {
                return Err(refuse(format!(
                    "the {what} and the {other} change together everywhere: with one held \
                     nothing is left to change the other"
                )));
            }
            let value = first.value;
            let said = format!(
                "Held: the {other}, {} {}. All numbers are the change of the {what} once the \
                 surface has brought the {other} back to that. {:.0} % of the strength of the \
                 best way is left.",
                short(second.value),
                second.unit,
                100.0 * holding.left
            );
            Ok(Together {
                change: Sensitivity {
                    value,
                    ..first.with(&second, -holding.times)
                },
                goal: goal(Some((sought, -holding.times))),
                what: what.to_owned(),
                said: Some(said),
            })
        }
    }
}

fn sound(change: Sensitivity) -> Result<Sensitivity, AnalysisError> {
    if change.pieces.is_empty() || !change.is_sound() {
        return Err(AnalysisError::Solve(
            "the change with the shape is not a number everywhere".into(),
        ));
    }
    Ok(change)
}

/// Both on the same pieces. An engine makes the same ones each time; the mass
/// is known on any.
fn on_the_same(
    mut first: Sensitivity,
    mut second: Sensitivity,
    a: Sought,
    b: Sought,
) -> Result<(Sensitivity, Sensitivity), AnalysisError> {
    if a == Sought::Mass {
        first = mass_beside(first, &mut second)?;
    } else if b == Sought::Mass {
        second = mass_beside(second, &mut first)?;
    }
    if !first.stands_on(&second) {
        return Err(refuse(
            "the two results are not known on the same pieces of the surface: cells that follow \
             the flow are made for one result alone, so switch that off in the study of the flow",
        ));
    }
    Ok((first, second))
}

/// `mass`, which stands on the skin of the picture, on the pieces of `other`.
/// Faces `other` says nothing of do not change it, but they have weight: they
/// are added to it. What is held stays.
fn mass_beside(mass: Sensitivity, other: &mut Sensitivity) -> Result<Sensitivity, AnalysisError> {
    let density: BTreeMap<u32, f64> = (mass.pieces.iter().zip(&mass.raw))
        .map(|(p, raw)| (p.body, *raw))
        .collect();
    let faces: BTreeSet<(u32, u32)> = other.pieces.iter().map(|p| (p.body, p.face)).collect();
    if mass.pieces.iter().any(|p| p.face == u32::MAX) {
        return Err(refuse(
            "the surface of the study does not tell its faces: the mass cannot stand beside \
             another result",
        ));
    }
    let more = mass.pieces.iter().filter(|p| {
        let face = (p.body, p.face);
        !faces.contains(&face) && !other.held.contains(&face)
    });
    other.pieces.extend(more);
    other.raw.resize(other.pieces.len(), 0.0);
    let own = |p: &kangal_field::WallPiece| match other.held.contains(&(p.body, p.face)) {
        true => 0.0,
        false => density.get(&p.body).copied().unwrap_or(0.0),
    };
    Ok(Sensitivity {
        raw: other.pieces.iter().map(own).collect(),
        pieces: other.pieces.clone(),
        ..mass
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::WallPiece;

    fn piece(body: u32, face: u32, x: f64) -> WallPiece {
        WallPiece {
            body,
            face,
            centre: [x, 0.0, 0.0],
            area: [0.0, 0.0, 1.0],
        }
    }

    /// The mass of two bodies beside a result that is known on one face, with
    /// another held.
    #[test]
    fn the_mass_goes_onto_the_pieces_of_the_other() {
        let mass = Sensitivity {
            pieces: vec![
                piece(0, 0, 0.0),
                piece(0, 1, 1.0),
                piece(0, 2, 2.0),
                piece(1, 0, 3.0),
            ],
            raw: vec![2.0, 2.0, 2.0, 5.0],
            value: 7.0,
            unit: "g",
            ..Sensitivity::default()
        };
        let other = Sensitivity {
            pieces: vec![piece(0, 0, 0.1), piece(0, 0, 0.2), piece(0, 1, 1.1)],
            raw: vec![1.0, 3.0, 0.0],
            held: vec![(0, 1)],
            ..Sensitivity::default()
        };
        let (a, b) = (Sought::Stress, Sought::Mass);
        let (other, mass) = on_the_same(other, mass, a, b).unwrap();
        assert_eq!(other.raw, [1.0, 3.0, 0.0, 0.0, 0.0]);
        assert_eq!(mass.raw, [2.0, 2.0, 0.0, 2.0, 5.0]);
        assert_eq!((mass.value, mass.unit), (7.0, "g"));
        assert!(mass.stands_on(&other));
    }
}
