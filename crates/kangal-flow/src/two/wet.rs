// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the fluids do to the walls, and how much liquid there is and where.

use super::facets::Facet;
use super::result::{Push, Sample};
use super::rims::Rim;
use super::state::{Room, State};
use crate::Place;
use glam::DVec3;
use std::collections::BTreeMap;

/// With more liquid than this the speed of a cell counts as that of the liquid.
const MOSTLY: f64 = 0.5;

/// By piece of the boundary, Pa over that around.
pub(super) fn pressures(room: &Room, s: &State) -> Vec<f64> {
    let cells = &room.cells;
    let level = calm(room, s);
    (cells.bounds.iter().enumerate())
        .map(|(k, b)| {
            if let Rim::Open { pressure, .. } = room.rims[k] {
                return pressure + s.stands[k];
            }
            let c = b.cell as usize;
            let high = s.pull.dot(cells.centre[c] + b.offset - room.zero);
            let own = s.pressure[c] - level;
            match &s.planes[c] {
                None => own + s.density[c] * high,
                Some(p) => {
                    let surface = room.level(Some(p), c, DVec3::ZERO, s.pull);
                    let liquid = f64::from(u8::from(p.before(b.offset) < 0.0));
                    own + s.density[c] * surface + room.density(liquid) * (high - surface)
                }
            }
        })
        .collect()
}

/// What to take from the pressure: in a closed room only its differences are known, and it
/// counts from that at the highest place.
fn calm(room: &Room, s: &State) -> f64 {
    let known = room.rims.iter().any(|r| matches!(r, Rim::Open { .. }));
    // Gas that is shut in knows its pressure.
    if known || !s.shut.is_empty() {
        return 0.0;
    }
    let high = |c: usize| s.pull.dot(room.cells.centre[c] - room.zero);
    let top = (0..room.cells.count()).min_by(|a, b| {
        // Gas first, then the highest.
        let of = |c: usize| (s.share[c] > MOSTLY, high(c));
        let (a, b) = (of(*a), of(*b));
        a.0.cmp(&b.0).then(a.1.total_cmp(&b.1))
    });
    top.map_or(0.0, |c| s.pressure[c] + s.density[c] * high(c))
}

/// The pull along each piece of the boundary, Pa.
pub(super) fn shears(room: &Room, s: &State) -> Vec<DVec3> {
    let (l, g) = (room.case.liquid.viscosity, room.case.gas.viscosity);
    let pieces = room.cells.bounds.iter().zip(&room.cells.bound);
    (pieces.zip(&room.rims))
        .map(|((b, shape), rim)| {
            if *rim != Rim::Sticks {
                return DVec3::ZERO;
            }
            let c = b.cell as usize;
            let along = s.velocity[c] - shape.unit * s.velocity[c].dot(shape.unit);
            along * ((g + (l - g) * s.share[c].clamp(0.0, 1.0)) / shape.apart)
        })
        .collect()
}

/// The pressure in the middle of each cell, Pa over that around.
pub(super) fn inside(room: &Room, s: &State) -> Vec<f64> {
    let level = calm(room, s);
    (0..room.cells.count())
        .map(|c| {
            let surface = room.level(s.planes[c].as_ref(), c, DVec3::ZERO, s.pull);
            s.pressure[c] - level + s.density[c] * surface
        })
        .collect()
}

pub(super) fn sample(
    room: &Room,
    s: &State,
    (pressures, shears): (&[f64], &[DVec3]),
    surface: &[Facet],
) -> Sample {
    let cells = &room.cells;
    let (mut liquid, mut middle, mut fastest) = (0.0, DVec3::ZERO, 0.0f64);
    for c in 0..cells.count() {
        let v = s.share[c] * cells.volume[c];
        liquid += v;
        middle += cells.centre[c] * v;
        if s.share[c] > MOSTLY {
            fastest = kangal_field::larger(fastest, s.velocity[c].length());
        }
    }
    let up = (-room.case.pulls.weight)
        .try_normalize()
        .unwrap_or(DVec3::Z);
    let heights = surface.iter().flat_map(|f| &f.corners).map(|p| p.dot(up));
    let mut pushes: BTreeMap<Place, Push> = BTreeMap::new();
    for (k, b) in cells.bounds.iter().enumerate() {
        let c = b.cell as usize;
        let force = b.area * pressures[k] + shears[k] * cells.bound[k].size;
        let own = pushes.entry(b.place).or_insert(Push {
            place: b.place,
            force: DVec3::ZERO,
            moment: DVec3::ZERO,
            liquid: 0.0,
            gas: 0.0,
        });
        own.force += force;
        own.moment += (cells.centre[c] + b.offset).cross(force);
        let part = match s.out[k] > 0.0 {
            true => s.share[c].clamp(0.0, 1.0),
            false => s.enters[k],
        };
        own.liquid += s.out[k] * part;
        own.gas += s.out[k] * (1.0 - part);
    }
    Sample {
        time: s.time,
        liquid,
        middle: if liquid > 0.0 {
            middle / liquid
        } else {
            DVec3::ZERO
        },
        highest: heights.reduce(f64::max),
        fastest,
        pockets: s.shut.clone(),
        pushes: pushes.into_values().collect(),
    }
}
