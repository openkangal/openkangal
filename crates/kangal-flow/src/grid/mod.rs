// SPDX-License-Identifier: AGPL-3.0-or-later
//! Makes the cells of a region: lines, halving at the walls, cutting, and
//! joining what is too small.

mod asked;
mod assemble;
mod bend;
mod closing;
mod cutting;
mod distances;
mod halving;
mod joining;
mod layers;
mod leak;
mod lines;
mod links;
mod moving;
mod parting;
mod polyhedron;
mod rims;
mod sheets;
mod tips;
mod trace;

pub use layers::{Layered, LayeredFace, Why};
pub(crate) use moving::{ByMesh, Followed};

use crate::region::{Fineness, Opening, Room, Thin, Walls};
use crate::{FlowError, Mesh, Place};
use glam::DVec3;
use std::collections::BTreeMap;

/// The cells of the region, and what is worth knowing of them.
#[derive(Clone, Debug, PartialEq)]
pub struct Region {
    pub mesh: Mesh,
    /// Rooms in the material that no opening reaches; they are left out.
    pub pockets: usize,
    /// Places where a wall is thinner than the cells and was lost: fluid passes where it
    /// stands. A sheet that keeps two sides apart is none, however thin. At most a hundred.
    pub thin: Vec<Thin>,
    /// Places where no wall and no opening ends the cells and a wall was put in: beside
    /// the rim of an opening, within a cell or two of it. At most a hundred.
    pub shut: Vec<DVec3>,
    /// Openings whose cells have another area than they are drawn with, by more than
    /// [`AREA`]: number, area as drawn and of the cells, m².
    pub off: Vec<(u32, f64, f64)>,
    /// What became of the flat cells along the walls, if any were asked for.
    pub layers: Option<Layered>,
    /// By cell of the fluid the longest side of the cube it was cut from, m; 0 for flat cells
    /// along walls.
    pub cubes: Vec<f64>,
}

/// So far, as a part of it, the cells may miss the area of an opening unsaid.
const AREA: f64 = 0.03;

/// Fills the region with cells. Refuses one that is not closed.
pub fn build(
    walls: &dyn Walls,
    room: &Room,
    fine: &Fineness,
    stopped: &dyn Fn() -> bool,
) -> Result<Region, FlowError> {
    Ok(build_followed(walls, room, fine, stopped)?.0)
}

/// The same, with what is needed to tell how the cells change when a wall moves: without flat
/// cells along it.
pub(crate) fn build_followed(
    walls: &dyn Walls,
    room: &Room,
    fine: &Fineness,
    stopped: &dyn Fn() -> bool,
) -> Result<(Region, Followed), FlowError> {
    use FlowError::{Empty, Leak, OpenCells, ThinRim};
    match made(walls, room, fine, stopped) {
        // The cubes alone may do where they do not with flat cells below.
        Err(Empty | Leak { .. } | OpenCells { .. } | ThinRim { .. }) if fine.layers.is_some() => {
            let cubes = Fineness {
                layers: None,
                ..fine.clone()
            };
            let mut out = made(walls, room, &cubes, stopped)?;
            out.0.layers = Some(Layered {
                given_up: true,
                ..Layered::default()
            });
            Ok(out)
        }
        out => out,
    }
}

fn made(
    walls: &dyn Walls,
    room: &Room,
    fine: &Fineness,
    stopped: &dyn Fn() -> bool,
) -> Result<(Region, Followed), FlowError> {
    let openings: &[_] = match room {
        Room::Inside(openings) | Room::Box { openings, .. } => openings,
        Room::Around(a) => &a.openings,
    };
    let mut walls = rims::Rims::new(walls, openings);
    let lines = lines::Lines::new(&walls, room, fine)?;
    if let Some(layers) = &fine.layers {
        if fine.solid || lines.bend.is_some() {
            return Err(FlowError::BadInput(
                "flat cells along the walls with the solid or in a part of a ring",
            ));
        }
        let cubes = halving::Halved::new(lines.clone(), &walls, fine, stopped)?;
        let reach = layers::Reach::new(layers, &walls, &cubes, openings, stopped)?;
        walls.raise(reach);
    }
    let walls = &walls;
    let mut halved = halving::Halved::new(lines, walls, fine, stopped)?;
    if halved.cells.len() > fine.allowed {
        return Err(FlowError::TooManyCells {
            allowed: fine.allowed,
        });
    }
    let work = links::Work {
        walls,
        openings,
        solid: fine.solid,
        inside: match room {
            Room::Inside(_) => true,
            Room::Around(a) => a.inside,
            Room::Box { .. } => false,
        },
        closed: {
            let mut closed = [false; 6];
            if let Some(s) = fine.slab {
                closed[2 * s.axis] = true;
                closed[2 * s.axis + 1] = true;
            }
            closed[0] |= matches!(room, Room::Around(_));
            closed
        },
    };
    let sheets = sheets::Sheets::new(&mut halved, &work, fine.allowed, stopped)?;
    let mut linked = links::Linked::new(&halved, &work, sheets, stopped)?;
    let kept = leak::kept(&linked, &work)?;
    linked.even_borders(openings, &kept.part);
    linked.even_tips(openings, &kept.part, walls);
    let shut: Vec<DVec3> = (linked.shut.iter())
        .map(|e| linked.ends[*e as usize])
        .filter(|e| kept.part[e.part as usize])
        .map(|e| e.patch.centre())
        .take(100)
        .collect();
    let columns = (walls.raised())
        .map(|_| layers::Columns::new(&mut linked, &kept.part, walls, &halved.lines));
    let (mut mesh, became) = assemble::assemble(&linked, &kept.part, &halved.lines, &work);
    if mesh.fluid == 0 {
        return Err(FlowError::Empty);
    }
    let layered = match &columns {
        Some(c) => {
            let grown = c.grow(&mut mesh, &linked, &became.cell, walls, fine.allowed);
            let allowed = fine.allowed;
            Some(grown.ok_or(FlowError::TooManyCells { allowed })?)
        }
        None => None,
    };
    let mut cubes = vec![0.0; mesh.fluid];
    let end = linked.parts.len() as u32;
    for (i, k) in halved.cells.iter().enumerate() {
        let next = linked.first.get(i + 1).copied().unwrap_or(end);
        for part in linked.first[i]..next {
            let cell = became.cell[part as usize] as usize;
            // Of several that became one the largest.
            if let Some(own) = cubes.get_mut(cell) {
                *own = halved.cube(*k).max(*own);
            }
        }
    }
    let (cell, gap) = mesh.widest_gap();
    if !mesh.is_sound() || gap.is_nan() || gap > 1e-7 {
        let at = mesh.centre.get(cell).copied().unwrap_or(DVec3::NAN);
        return Err(FlowError::OpenCells { at });
    }
    let off = off(&mesh, openings);
    let region = Region {
        mesh,
        pockets: kept.pockets,
        thin: std::mem::take(&mut linked.thin),
        shut,
        off,
        layers: layered,
        cubes,
    };
    let followed = Followed {
        halved,
        linked,
        became,
    };
    Ok((region, followed))
}

/// The openings the cells do not meet well.
fn off(mesh: &Mesh, openings: &[Opening]) -> Vec<(u32, f64, f64)> {
    let mut own: BTreeMap<u32, DVec3> = BTreeMap::new();
    for b in &mesh.bounds {
        if let Place::Opening(id) = b.place {
            *own.entry(id).or_default() += b.area;
        }
    }
    (openings.iter())
        .map(|o| {
            let cells = own.get(&o.id).map_or(0.0, |a| a.dot(o.outward));
            (o.id, tips::drawn(o), cells)
        })
        .filter(|(_, drawn, cells)| (cells - drawn).abs() > AREA * drawn)
        .collect()
}

#[cfg(test)]
#[path = "../grid_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../grid_openings_tests.rs"]
mod openings_tests;

#[cfg(test)]
#[path = "../grid_sheets_tests.rs"]
mod sheets_tests;

#[cfg(test)]
#[path = "../grid_solid_tests.rs"]
mod solid_tests;

#[cfg(test)]
#[path = "../grid_seam_tests.rs"]
mod seam_tests;

#[cfg(test)]
#[path = "../grid_asked_tests.rs"]
mod asked_tests;
