// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin walls that give way under the cut, together with the tool that is as
//! long as they are high (docs/design/manufacturability.md, "Under the cut").

use super::corners::{distinct, Mills};
use super::setups::Plan;
use crate::finding::{Finding, Place, Rule, Weight};
use crate::part::{Fold, Part};
use crate::shop::{Limit, Shop, Stuff, Unit};
use crate::walls::{nearer, Between, Opposite};
use glam::DVec3;
use kangal_base::workshop::cutting::{
    force, tool_gives, wall_gives, CORE, STRIP, STRIP_AT_END, USUAL_EXPONENT,
};
use kangal_kernel::brep::FaceId;
use kangal_kernel::surface::Surface;

/// A wall runs along a tool when its normal is this square to it (sine).
const SQUARE: f64 = 0.02;
/// A wall is one from so many times its thickness in height on.
const SLENDER: f64 = 3.0;
/// A face is square to a direction (cosine), and lies at a place (mm).
const STRAIGHT: f64 = 0.999_9;
const SAME: f64 = 1e-3;

/// Young's modulus and Poisson's ratio of a kind of metal while the material
/// is not known; plastics have no cutting number here.
fn metal(shop: &Shop, stuff: Stuff) -> Option<(f64, [f64; 2])> {
    match stuff {
        Stuff::LightMetal => Some((shop.get(Limit::CutNumberLight), [70_000.0, 0.33])),
        Stuff::Steel => Some((shop.get(Limit::CutNumberSteel), [210_000.0, 0.3])),
        Stuff::Plastic => None,
    }
}

/// What a wall between two flat faces is, seen along the tool.
struct Upright {
    height: f64,
    /// How wide a strip of it carries.
    strip: f64,
}

fn upright(part: &Part, b: &Between, d: DVec3) -> Option<Upright> {
    let flat = |f: &FaceId| matches!(part.solid.faces[*f].surface, Surface::Plane(_));
    if !b.faces.iter().all(flat) || b.n.dot(d).abs() > SQUARE {
        return None;
    }
    let shared = |along: DVec3| {
        let [p, q] = b.faces.map(|f| part.reach(f, along));
        [p[0].max(q[0]), p[1].min(q[1])]
    };
    let [foot, top] = shared(d);
    let along = d.cross(b.n).normalize_or_zero();
    let [left, right] = shared(along);
    let (height, long) = (top - foot, right - left);
    if height < SLENDER * b.least || long <= 0.0 {
        return None;
    }
    // Does a flat face that meets the wall at `fold` look along `way`, just where
    // the wall ends that way?
    let ends = |fold: Fold, way: DVec3, at: f64, looks: f64| {
        let beside = part
            .beside(b.faces[0], fold)
            .chain(part.beside(b.faces[1], fold));
        let mut across = beside.filter(flat).filter_map(|f| part.on(f).first());
        across.any(|s| s.n.dot(way) * looks > STRAIGHT && (s.p.dot(way) - at).abs() < SAME)
    };
    // It stands on something and ends in the open: a floor between two walls does
    // not.
    if !ends(Fold::Convex, d, top, 1.0) || ends(Fold::Convex, d, foot, -1.0) {
        return None;
    }
    // An outer corner's face looks out of the wall, an inner one's back at it.
    let free = ends(Fold::Convex, along, right, 1.0) || ends(Fold::Convex, along, left, -1.0);
    let held = ends(Fold::Concave, along, right, -1.0) && ends(Fold::Concave, along, left, 1.0);
    let strip = match (free, held) {
        (_, true) if long < STRIP * height => return None,
        (true, _) => STRIP_AT_END,
        _ => STRIP,
    };
    Some(Upright {
        height,
        strip: (strip * height).min(long),
    })
}

/// `elastic`: Young's modulus and Poisson's ratio, where the material is known.
pub fn check(
    part: &Part,
    plan: &Plan,
    through: &Opposite,
    shop: &Shop,
    mills: &Mills,
    (stuff, elastic): (Stuff, Option<[f64; 2]>),
) -> Vec<Finding> {
    let Some((number, usual)) = metal(shop, stuff) else {
        return Vec::new();
    };
    let elastic = elastic.unwrap_or(usual);
    let get = |l: Limit| shop.get(l);
    let cut = force(
        number,
        USUAL_EXPONENT,
        get(Limit::CutWidth),
        get(Limit::CutChip),
    );
    let across = cut * get(Limit::CutWorn) * get(Limit::CutShare) / 100.0;
    let most = get(Limit::CutGives);
    let mut found = Vec::new();
    for b in nearer(part, through, part.size() / SLENDER) {
        let walls = plan.ways().filter_map(|d| upright(part, &b, d));
        let gives = walls.map(|w| {
            let wall = wall_gives(across, w.height, b.least, elastic, w.strip);
            let [wide, out] = mills.along(w.height);
            wall + tool_gives(across, out, CORE * wide, get(Limit::MillYoung))
        });
        // The way it is cut best.
        let least = gives.fold(f64::INFINITY, f64::min);
        if least.is_finite() && least > most * (1.0 + 1e-6) {
            let place = Place::faces(distinct(&b.faces), b.at);
            found.push(Finding::new(
                Rule::PushedWall,
                Weight::Costly,
                place,
                [least, most],
                Unit::Length,
            ));
        }
    }
    found
}
