// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls of a moulded part: how even they are, where material heaps up, and
//! the ribs that stand on them.

use crate::finding::{Change, Finding, Place, Rule, Weight};
use crate::part::{Fold, Part};
use crate::shop::{MouldLimits, Unit};
use crate::walls::{at_share, balls, Opposite};
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::surface::Surface;
use std::collections::BTreeMap;

/// Walls differ from the usual one over at least this part of a face.
const SOME: f64 = 0.2;

/// The usual wall: half of the area has a thinner one.
pub fn usual(part: &Part, through: &Opposite) -> Option<f64> {
    let values: Vec<Option<f64>> = through.iter().map(|o| o.map(|o| o.0)).collect();
    at_share(part, &values, 0.5)
}

/// Faces whose wall is far from the usual one.
pub fn uneven(
    part: &Part,
    through: &Opposite,
    limits: &MouldLimits,
    usual: f64,
    ribs: &[Rib],
) -> Vec<Finding> {
    let mut found = Vec::new();
    let mut pairs: BTreeMap<[FaceId; 2], (f64, f64, DVec3)> = BTreeMap::new();
    for (s, there) in part.spots.iter().zip(through) {
        let Some((far, other)) = *there else { continue };
        // Ribs are thinner for a reason, and end faces look through a wall
        // lengthwise.
        if ribs.iter().any(|r| r.faces.contains(&s.face)) {
            continue;
        }
        let near = far < 3.0 * usual;
        if !near || (far - usual).abs() <= limits.spread * usual {
            continue;
        }
        let key = [s.face.min(other), s.face.max(other)];
        let own = pairs.entry(key).or_insert((0.0, far, s.p));
        own.0 += s.area;
        if (far - usual).abs() > (own.1 - usual).abs() {
            (own.1, own.2) = (far, s.p);
        }
    }
    for (faces, (area, far, at)) in pairs {
        if area < SOME * part.area(faces[0]).min(part.area(faces[1])) {
            continue;
        }
        let sign = if far > usual { 1.0 } else { -1.0 };
        let limit = usual * (1.0 + sign * limits.spread);
        let place = Place::faces(super::distinct(&faces), at);
        let f = Finding::new(
            Rule::UnevenWall,
            Weight::Costly,
            place,
            [far, limit],
            Unit::Length,
        );
        found.push(f.with(Change::Thicken {
            faces: vec![faces[0]],
            by: usual - far,
        }));
    }
    found
}

/// Heaps of material: a ball fits there that is much larger than the wall.
/// They cool last, sink in and hold bubbles.
pub fn thick_spots(part: &Part, limits: &MouldLimits, usual: f64) -> Vec<Finding> {
    let limit = limits.spot * usual;
    let mut heaps: Vec<(f64, DVec3, Vec<FaceId>)> = Vec::new();
    let mut all: Vec<(f64, usize)> = balls(part).into_iter().zip(0..).collect();
    all.retain(|b| b.0 > limit);
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    for (d, i) in all {
        let s = &part.spots[i];
        let middle = s.p - s.n * (0.5 * d);
        // Balls that overlap are one heap.
        let same = |h: &&mut (f64, DVec3, Vec<FaceId>)| h.1.distance(middle) < 0.5 * (h.0 + d);
        match heaps.iter_mut().find(same) {
            Some(h) if h.2.contains(&s.face) => {}
            Some(h) => h.2.push(s.face),
            None => heaps.push((d, middle, vec![s.face])),
        }
    }
    let heaps = heaps.into_iter();
    heaps
        .map(|(d, at, faces)| {
            let place = Place::faces(faces, at);
            let values = [d, limit];
            Finding::new(Rule::ThickSpot, Weight::Costly, place, values, Unit::Length)
        })
        .collect()
}

/// A plate standing on a wall.
#[derive(Clone, Debug)]
pub struct Rib {
    /// Its two sides.
    pub faces: [FaceId; 2],
    /// The wall it stands on.
    pub base: FaceId,
    pub thickness: f64,
    pub height: f64,
    /// The wall under it.
    pub wall: f64,
    pub at: DVec3,
}

/// The faces a flat face goes over into at an inner corner, straight or over
/// a round.
fn stands_on(part: &Part, face: FaceId) -> Vec<FaceId> {
    let mut found: Vec<FaceId> = part.beside(face, Fold::Concave).collect();
    for round in part.beside(face, Fold::Smooth) {
        let hollow = matches!(
            part.solid.faces[round].surface,
            Surface::Cylinder(_) | Surface::Torus(_)
        ) && part.solid.faces[round].reversed;
        if hollow {
            found.extend(part.beside(round, Fold::Smooth).filter(|f| *f != face));
        }
    }
    found
}

/// The ribs of a part: two flat sides no farther apart than twice the usual
/// wall, on the same flat face.
pub fn ribs(part: &Part, through: &Opposite, usual: f64) -> Vec<Rib> {
    let flat = |f: FaceId| matches!(part.solid.faces[f].surface, Surface::Plane(_));
    let mut pairs: BTreeMap<[FaceId; 2], (f64, DVec3)> = BTreeMap::new();
    for (s, there) in part.spots.iter().zip(through) {
        let Some((far, other)) = *there else { continue };
        if far > 2.0 * usual || other == s.face || !flat(s.face) || !flat(other) {
            continue;
        }
        // With draft the foot is thicker than the top: the foot counts.
        let own = pairs
            .entry([s.face.min(other), s.face.max(other)])
            .or_insert((far, s.p));
        if far > own.0 {
            *own = (far, s.p);
        }
    }
    let mut found = Vec::new();
    for (faces, (thickness, at)) in pairs {
        let [a, b] = faces.map(|f| stands_on(part, f));
        let side = part.normal(faces[0], at);
        // A rib between two walls ends at them; it stands where it is lowest.
        let mut feet: Vec<(FaceId, f64)> = Vec::new();
        for f in a.iter().copied().filter(|f| b.contains(f) && flat(*f)) {
            let up = part.normal(f, part.middle(f));
            if up.dot(side).abs() < 0.2 {
                let floor = part.reach(f, up)[1];
                feet.push((f, part.reach(faces[0], up)[1] - floor));
            }
        }
        let lowest = feet.into_iter().min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((base, height)) = lowest else {
            continue;
        };
        let under: Vec<Option<f64>> = (part.spots.iter().zip(through))
            .map(|(s, o)| o.filter(|_| s.face == base).map(|o| o.0))
            .collect();
        let Some(wall) = at_share(part, &under, 0.5) else {
            continue;
        };
        // Low steps are no ribs, and what is as long as a wall is one.
        if height > thickness {
            found.push(Rib {
                faces,
                base,
                thickness,
                height,
                wall,
                at,
            });
        }
    }
    found
}

pub fn check_ribs(ribs: &[Rib], limits: &MouldLimits) -> Vec<Finding> {
    let mut found = Vec::new();
    for r in ribs {
        let place = || Place::faces(r.faces.to_vec(), r.at);
        let ratio = r.thickness / r.wall;
        if ratio > limits.rib * (1.0 + 1e-6) {
            let thick = Finding::new(
                Rule::ThickRib,
                Weight::Costly,
                place(),
                [ratio, limits.rib],
                Unit::Ratio,
            );
            found.push(thick.with(Change::Thicken {
                faces: vec![r.faces[0]],
                by: limits.rib * r.wall - r.thickness,
            }));
        }
        let ratio = r.height / r.wall;
        if ratio > limits.rib_height * (1.0 + 1e-6) {
            let place = place();
            let values = [ratio, limits.rib_height];
            let rule = Rule::HighRib;
            found.push(Finding::new(
                rule,
                Weight::Costly,
                place,
                values,
                Unit::Ratio,
            ));
        }
    }
    found
}
