// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a cloth touches the surface first when nobody has said it.

use super::build::Laid;
use glam::DVec3;
use kangal_layup::area::Area;
use kangal_layup::bend::MESHES;
use kangal_layup::skin::{Skin, Spot};
use kangal_layup::LayupError;

/// Places on the outline from which the inside is looked for.
const FROM: usize = 32;
/// How far in, as parts of the size of the ply.
const IN: [f64; 6] = [0.02, 0.05, 0.1, 0.2, 0.3, 0.45];

/// A place under the middle is taken when it lies this deep in the ply, as a
/// part of the deepest place found.
const DEEP: f64 = 0.95;

/// Threads across the first mesh of a cloth.
const THREADS: f64 = 40.0;
/// Threads across a cloth that follows a tight bend at most: more take minutes.
const MOST_THREADS: f64 = 400.0;

/// 1, 2 or 5 times a power of ten: the next one from `v` up, or down.
fn round(v: f64, up: bool) -> f64 {
    let ten = 10f64.powf(v.log10().floor());
    let steps = [1.0, 2.0, 5.0, 10.0].map(|s| s * ten);
    let close = 1e-9 * v;
    let found = match up {
        true => steps.into_iter().find(|s| *s >= v - close),
        false => steps.into_iter().rev().find(|s| *s <= v + close),
    };
    found.unwrap_or(v)
}

impl Laid {
    /// A round width for the meshes of a cloth on plies of this size, mm, and
    /// narrow enough for the tightest bend under them.
    pub fn mesh(&self) -> f64 {
        let loops = self.plies.iter().flat_map(|p| &p.area.loops);
        let first = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let (low, high) = loops
            .flat_map(|l| l.points())
            .fold(first, |(a, b), p| (a.min(p), b.max(p)));
        let size = (high - low).max_element();
        let wanted = round((size / THREADS).max(0.1), true);
        match self.widest() {
            Some(widest) if widest < wanted => {
                let least = (size / MOST_THREADS).max(0.1);
                round(widest.max(least), widest < least)
            }
            _ => wanted,
        }
    }

    /// The widest mesh that follows every bend under the plies.
    fn widest(&self) -> Option<f64> {
        let areas: Vec<&Area> = self.plies.iter().map(|p| &p.area).collect();
        let bend = self.skin.tightest(&areas)?;
        Some(bend.radius / MESHES)
    }

    /// Why a ply cannot be laid, in words that help: where the mesh spans a
    /// bend no dart and no other start does, a finer mesh does.
    pub fn told(&self, e: LayupError, areas: &[&Area], mesh: f64) -> LayupError {
        if !matches!(e, LayupError::NotCovered { .. } | LayupError::Locked { .. }) {
            return e;
        }
        match self.skin.tightest(areas) {
            // A bend that two meshes and more go round is not to blame.
            Some(bend) if mesh > bend.radius => LayupError::TooCoarse {
                at: bend.at,
                radius: bend.radius,
                mesh,
                finer: round(bend.radius / MESHES, false),
            },
            _ => e,
        }
    }

    /// The middle of the first ply. That of a bent ply or of one with a hole
    /// may lie beside it: then a place far from its edges.
    pub fn start(&self) -> DVec3 {
        let Some(area) = self.plies.first().map(|p| &p.area) else {
            return DVec3::ZERO;
        };
        start(&self.skin, area)
    }
}

fn is_on(area: &Area, spot: &Spot) -> bool {
    spot.inside && area.contains(spot.point, spot.normal)
}

pub(super) fn start(skin: &Skin, area: &Area) -> DVec3 {
    let outline: Vec<DVec3> = area.loops.iter().take(1).flat_map(|l| l.points()).collect();
    let first = (DVec3::INFINITY, DVec3::NEG_INFINITY);
    let (low, high) = (outline.iter()).fold(first, |(a, b), p| (a.min(*p), b.max(*p)));
    let size = (high - low).length();
    let middle = 0.5 * (low + high);
    let spot = skin.at(middle, None);
    let depth = |s: &Spot| {
        let near = area.nearest(s.point, s.normal);
        near.map_or(0.0, |n| n.distance)
    };
    // On the surface under the middle, not around a bend from it.
    let under = is_on(area, &spot);
    if under && spot.point.distance(middle) < 0.25 * size {
        return spot.point;
    }
    let each = outline.len().div_ceil(FROM).max(1);
    let mut best: Option<(f64, DVec3)> = None;
    for n in (0..outline.len()).step_by(each) {
        let from = skin.at(outline[n], None);
        let next = outline[(n + 1) % outline.len()];
        // The inside lies to the left of the way round.
        let inwards = from.normal.cross(next - from.point);
        for part in IN {
            let (spot, _) = skin.walk(from, inwards, part * size);
            if !is_on(area, &spot) {
                continue;
            }
            let off = depth(&spot);
            if best.is_none_or(|(most, _)| off > most) {
                best = Some((off, spot.point));
            }
        }
    }
    // Around most of a ball or a tube many places are as deep as each other,
    // and the one under the middle has the ply evenly about it.
    match best {
        Some((most, p)) if !under || depth(&spot) < DEEP * most => p,
        _ => spot.point,
    }
}
