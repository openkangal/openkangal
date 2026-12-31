// SPDX-License-Identifier: AGPL-3.0-or-later
//! How still water bends a craft: what weighs and what the water carries do not lie at the
//! same places along it.

use crate::craft::{Craft, Rest};
use crate::skin::Skin;
use glam::DVec3;

/// What weighs, by where it is. Together it is the mass of the craft without its tanks.
#[derive(Clone, Debug, Default)]
pub struct Loaded<'a> {
    /// Bodies with their density.
    pub bodies: Vec<(&'a Skin, f64)>,
    /// Masses at a place.
    pub points: Vec<(f64, DVec3)>,
}

/// A cut across the craft.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Station {
    /// Along the craft, level with the water.
    pub at: f64,
    /// Weight less push of the water on the side before it, as a mass.
    pub shear: f64,
    /// Mass times length; above 0 the ends hang and the middle is pushed up.
    pub moment: f64,
}

/// Shear and moment at `count` + 1 places over the length. At the last both are 0 when the
/// craft is at rest and `loaded` is all its weight. `None`: it stands on its end.
pub fn bending(
    craft: &Craft,
    rest: &Rest,
    loaded: &Loaded,
    along: DVec3,
    count: usize,
) -> Option<Vec<Station>> {
    let flat = along - rest.up * along.dot(rest.up);
    if flat.length() < 0.1 * along.length() || count == 0 {
        return None;
    }
    let along = flat.normalize();
    let [mut low, mut high] = craft.hull.reach(along);
    for (skin, _) in &loaded.bodies {
        let [l, h] = skin.reach(along);
        (low, high) = (low.min(l), high.max(h));
    }
    for (_, p) in &loaded.points {
        let at = p.dot(along);
        (low, high) = (low.min(at), high.max(at));
    }
    let tanks: Vec<f64> = (craft.tanks.iter())
        .map(|t| t.skin.level(rest.up, t.volume))
        .collect::<Option<_>>()?;
    let station = |i: usize| {
        let at = low + (high - low) * i as f64 / count as f64;
        // Mass and first moment on the side before the cut.
        let mut sum = [0.0; 2];
        let mut add = |[volume, first]: [f64; 2], density: f64| {
            sum[0] += volume * density;
            sum[1] += first * density;
        };
        for (skin, density) in &loaded.bodies {
            let b = skin.below(along, at);
            add([b.volume, b.volume * b.middle.dot(along)], *density);
        }
        for (mass, p) in &loaded.points {
            let place = p.dot(along);
            if place <= at {
                add([1.0, place], *mass);
            }
        }
        for (t, level) in craft.tanks.iter().zip(&tanks) {
            add(t.skin.below_both(rest.up, *level, along, at), t.density);
        }
        let water = craft.hull.below_both(rest.up, rest.level, along, at);
        add(water, -craft.density);
        Station {
            at,
            shear: sum[0],
            moment: sum[0] * at - sum[1],
        }
    };
    Some((0..=count).map(station).collect())
}
