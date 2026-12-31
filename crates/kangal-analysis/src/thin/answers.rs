// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the restraints of walls, bars and the solids beside them carry
//! (docs/design/analysis-document.md, "Results"): each what is along and about
//! the directions it holds, by the rule of `reactions.rs`.

use super::in_words;
use crate::reactions::{split, Gripped};
use crate::{AnalysisError, Reaction};
use glam::DVec3;
use kangal_shell::{Model, Place, Rest};
use std::collections::BTreeMap;
use std::ops::Range;

/// The directions a restraint holds at a place.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Grip {
    /// Those it does not move along.
    pub along: Vec<DVec3>,
    /// Those it does not turn about.
    pub about: Vec<DVec3>,
}

/// What a restraint has in the model for one of its bodies.
#[derive(Clone, Debug, Default)]
pub(super) struct Held {
    pub grips: BTreeMap<Place, Grip>,
    /// In [`Model::springs`].
    pub springs: Range<usize>,
}

/// How much was held in a model before something was added.
#[derive(Clone, Copy)]
pub(super) struct Before {
    holds: usize,
    rails: usize,
}

impl Before {
    pub fn of(model: &Model) -> Before {
        Before {
            holds: model.holds.len(),
            rails: model.rails.len(),
        }
    }
}

impl Held {
    /// Takes up what `model` holds at `place` that it did not `before`.
    pub fn grip(&mut self, model: &Model, before: Before, place: Place) {
        let own = self.grips.entry(place).or_default();
        for h in &model.holds[before.holds..] {
            if h.place == place {
                own.hold(h.unknown);
            }
        }
        for r in &model.rails[before.rails..] {
            if r.place == place {
                let to = if r.turn {
                    &mut own.about
                } else {
                    &mut own.along
                };
                to.push(r.direction);
            }
        }
    }

    /// The same behind others in one model: its points and springs come after
    /// so many.
    pub fn behind(self, points: u32, springs: usize) -> Held {
        let later = |place| match place {
            Place::Point(p) => Place::Point(p + points),
            place => place,
        };
        Held {
            grips: (self.grips.into_iter())
                .map(|(place, grip)| (later(place), grip))
                .collect(),
            springs: self.springs.start + springs..self.springs.end + springs,
        }
    }
}

impl Grip {
    /// Holds one of the unknowns of a point: three ways, then three turns.
    pub fn hold(&mut self, unknown: usize) {
        let to = if unknown < 3 {
            &mut self.along
        } else {
            &mut self.about
        };
        to.push(DVec3::AXES[unknown % 3]);
    }
}

/// What each restraint carries, about the middle of its places; it may hold
/// several bodies.
pub(super) fn reactions(
    model: &Model,
    rest: &Rest,
    held: &[Vec<Held>],
) -> Result<Vec<Reaction>, AnalysisError> {
    let mut numbers: BTreeMap<Place, usize> = BTreeMap::new();
    let mut acting: [Vec<DVec3>; 2] = Default::default();
    let mut on: [Vec<Gripped>; 2] = Default::default();
    for (place, grip) in held.iter().flatten().flat_map(|h| &h.grips) {
        let next = numbers.len();
        let n = *numbers.entry(*place).or_insert(next);
        if n == next {
            let own = rest.support_at(*place).map_err(in_words)?;
            acting.iter_mut().zip(own).for_each(|(to, v)| to.push(v));
        }
        on[0].push((n, Some(&grip.along[..])));
        on[1].push((n, Some(&grip.about[..])));
    }
    let [forces, moments] = [0, 1].map(|k| split(&on[k], &acting[k]));
    let mut each = forces.into_iter().zip(moments);
    let mut out = Vec::with_capacity(held.len());
    for own in held {
        // Place, force and moment.
        let mut all: Vec<[DVec3; 3]> = Vec::new();
        for held in own {
            for (place, (force, moment)) in held.grips.keys().zip(each.by_ref()) {
                all.push([model.at(*place).map_err(in_words)?, force, moment]);
            }
        }
        for s in own.iter().flat_map(|h| h.springs.clone()) {
            let at = model.springs[s].at(model).map_err(in_words)?;
            all.push([at, rest.springs[s], DVec3::ZERO]);
        }
        let at = all.iter().map(|a| a[0]).sum::<DVec3>() / all.len().max(1) as f64;
        out.push(Reaction {
            at,
            force: all.iter().map(|a| a[1]).sum(),
            moment: all.iter().map(|[x, f, m]| *m + (*x - at).cross(*f)).sum(),
        });
    }
    Ok(out)
}
