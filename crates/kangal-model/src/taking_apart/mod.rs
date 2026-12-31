// SPDX-License-Identifier: AGPL-3.0-or-later
//! Taking a product apart in steps (docs/design/taking-apart.md): which parts
//! go, which way and how far, one step after the other. It is kept with the
//! product and moves nothing in it; where the parts are shown at a time is
//! worked out from where they stand.

pub mod blocks;
pub mod order;
pub mod standing;
pub mod way;

use crate::product::{Component, ComponentId, Product, Source};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use serde::de::Error;
use serde::{Deserialize, Deserializer, Serialize};
use std::collections::BTreeMap;

/// One way of taking a product apart.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Explosion {
    /// From the counter of the components (`Product::next_id`).
    pub id: u64,
    pub name: String,
    /// In the order they are taken off; put together, the last one is first.
    #[serde(default)]
    pub steps: Vec<Step>,
    /// The part each part goes along with once it is off itself: a screw with
    /// the cover it held.
    #[serde(
        default,
        skip_serializing_if = "BTreeMap::is_empty",
        deserialize_with = "read_with"
    )]
    pub with: BTreeMap<ComponentId, ComponentId>,
}

/// The keys as the text they are in the file: the product stands flattened in
/// its document, where a number is not read from the text of a key.
fn read_with<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<BTreeMap<ComponentId, ComponentId>, D::Error> {
    let all = BTreeMap::<String, ComponentId>::deserialize(from)?;
    let one =
        |(key, with): (String, ComponentId)| Ok((key.parse().map_err(D::Error::custom)?, with));
    all.into_iter().map(one).collect()
}

/// Parts that leave together.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub parts: Vec<ComponentId>,
    /// The way they go, in the axes of the product; one unit long.
    pub along: [f64; 3],
    /// How far, mm.
    pub by: f64,
    /// How long it takes when it is played.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub seconds: f64,
    /// They turn meanwhile (way/).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn: Option<Turn>,
}

/// A turn made evenly with the way of its step.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Turn {
    /// What it is about, in the axes of the product; one unit long.
    pub axis: [f64; 3],
    /// A point of the axis where the step begins; it goes along with the step.
    /// It stands in the product and not in the part, so that parts that were
    /// moved differently before still turn as one.
    pub about: [f64; 3],
    /// Radians.
    pub angle: f64,
}

fn one() -> f64 {
    1.0
}

fn is_one(v: &f64) -> bool {
    *v == 1.0
}

/// The parts a product is taken apart into: its components that are
/// documents. A sub-product that is a document of its own stays whole.
pub fn units(list: &[Component]) -> Vec<&Component> {
    let mut out = Vec::new();
    for c in list.iter().filter(|c| !c.off) {
        match &c.source {
            Source::Component { components, .. } => out.extend(units(components)),
            Source::Document(_) => out.push(c),
        }
    }
    out
}

/// `g³ (10 - 15 g + 6 g²)`: begins and ends at rest.
pub fn eased(g: f64) -> f64 {
    let g = g.clamp(0.0, 1.0);
    g.powi(3) * (10.0 - 15.0 * g + 6.0 * g * g)
}

impl Step {
    pub fn way(&self) -> DVec3 {
        DVec3::from_array(self.along).normalize_or_zero() * self.by
    }

    /// What it does to its parts when it is `g` done, 0 to 1.
    pub fn done(&self, g: f64) -> Transform {
        let way = Transform::translation(self.way() * g);
        let turned = self.turn.as_ref().and_then(|t| {
            let [about, axis] = [t.about, t.axis].map(DVec3::from_array);
            Transform::rotation(about, axis, t.angle * g)
        });
        turned.map_or(way, |t| t.then(&way))
    }
}

impl Explosion {
    /// How long the whole takes, seconds.
    pub fn seconds(&self) -> f64 {
        self.steps.iter().map(|s| s.seconds).sum()
    }

    /// How far each step is after `seconds`, 0 to 1.
    pub fn progress(&self, seconds: f64) -> Vec<f64> {
        let mut begins = 0.0;
        let of = |s: &Step| {
            let g = (seconds - begins) / s.seconds.max(1e-9);
            begins += s.seconds;
            g.clamp(0.0, 1.0)
        };
        self.steps.iter().map(of).collect()
    }

    /// Does `part` go along with `step`: is it one of its parts, or with one
    /// of them?
    pub fn goes(&self, part: ComponentId, step: &Step) -> bool {
        let mut at = part;
        // As many turns as there are links: a ring ends too.
        for _ in 0..=self.with.len() {
            if step.parts.contains(&at) {
                return true;
            }
            match self.with.get(&at) {
                Some(next) => at = *next,
                None => return false,
            }
        }
        false
    }

    /// What brings `part` from its place to where it is when the steps are as
    /// far as `progress` says.
    pub fn movement(&self, part: ComponentId, progress: &[f64]) -> Transform {
        let steps = self.steps.iter().zip(progress);
        let own = steps.filter(|(s, _)| self.goes(part, s));
        own.fold(Transform::identity(), |at, (s, g)| at.then(&s.done(*g)))
    }

    /// The parts of `p` where they are after `seconds`, in the axes of the
    /// product; only those that have moved.
    pub fn places(&self, p: &Product, seconds: f64) -> Vec<(ComponentId, Transform)> {
        let progress: Vec<f64> = self.progress(seconds).into_iter().map(eased).collect();
        let place = |c: &Component| {
            let by = self.movement(c.id, &progress);
            let at = p.world(c.id)?;
            (by != Transform::identity()).then(|| (c.id, at.then(&by)))
        };
        units(&p.components).into_iter().filter_map(place).collect()
    }

    /// The way of each part once all steps are done, one piece for a straight step,
    /// from `from` (the middle of the part).
    pub fn trail(&self, part: ComponentId, from: DVec3) -> Vec<[DVec3; 2]> {
        let mut at = from;
        let own = self.steps.iter().filter(|s| self.goes(part, s));
        own.flat_map(|s| {
            // Turned about a point beside it, it goes along an arc.
            let pieces = if s.turn.is_some() { 12 } else { 1 };
            let from = at;
            (1..=pieces)
                .map(|k| {
                    let to = s.done(f64::from(k) / f64::from(pieces)).point(from);
                    [std::mem::replace(&mut at, to), to]
                })
                .collect::<Vec<_>>()
        })
        .collect()
    }

    /// The parts of `p` no step moves.
    pub fn still(&self, p: &Product) -> Vec<ComponentId> {
        let moved = |c: ComponentId| self.steps.iter().any(|s| self.goes(c, s));
        let all = units(&p.components).into_iter().map(|c| c.id);
        all.filter(|c| !moved(*c)).collect()
    }
}

impl Product {
    /// Keeps `e` in the place of the one with its number, or as a new one with
    /// a number of its own. Gives the number.
    pub fn keep_explosion(&mut self, mut e: Explosion) -> u64 {
        if let Some(old) = self.explosions.iter_mut().find(|o| o.id == e.id) {
            let id = e.id;
            *old = e;
            return id;
        }
        e.id = self.next_id.max(1);
        self.next_id = e.id + 1;
        let id = e.id;
        self.explosions.push(e);
        id
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
