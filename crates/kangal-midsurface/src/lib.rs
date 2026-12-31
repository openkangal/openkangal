// SPDX-License-Identifier: AGPL-3.0-or-later
//! From a thin solid to a shell: the surface in the middle of its walls as a
//! triangle mesh with the thickness of each wall, walls joined where they meet.
//!
//! 1. The faces of the solid are meshed, neighbours with common points.
//! 2. From each triangle a ray goes into the material: the wall is as thick as
//!    the way to the face across (`walls.rs`). A face much wider than that is
//!    the side of a wall; a face that is not wide is an edge of one.
//! 3. Of the two sides of each wall one leads, the same side along connected
//!    walls (`leaders.rs`). Its triangles move in by half the thickness; points
//!    on a corner go to where the middles of both walls meet.
//! 4. Leading faces with four sides get a grid of cells with four corners
//!    (`grids.rs`). Elsewhere the triangles are joined in pairs to cells with four corners where that
//!    gives good ones (`pairs.rs`), and the points inside the faces move for
//!    better ones (`even.rs`). What is left stays a triangle.
//! 5. Walls that end on another one are tied to it (`ties.rs`).
//!
//! What the user says of a wall goes before what is found: which side leads, how
//! thick it is, where its middle lies (`chosen.rs`).
//!
//! Faces that are the shell themselves, such as those a laminate is laid on, are
//! meshed as they are (`on_faces.rs`).
//!
//! Before anything is computed on it the shell can be judged cell by cell
//! (`judged.rs`).
//!
//! The result is judged by its volume: a part that is not thin is refused with
//! the faces that are to blame. Design: docs/design/shells-and-beams.md.

mod chosen;
mod even;
mod grids;
mod judged;
mod leaders;
mod on_faces;
mod pairs;
mod quality;
mod ties;
mod walls;

use chosen::Choices;
use glam::DVec3;
use kangal_geom::brep::{BodyKind, FaceId, Solid};
use kangal_geom::solid_distance::SolidDistance;
use kangal_shell::{Layers, Link, Model, Place, Ply, Shell, ShellError};
use kangal_volmesh::{surface_mesh, surface_mesh_of, MeshError, MeshOptions, SurfaceMesh};
use std::fmt;

pub use chosen::{Chosen, Lies, Thickness};
pub use judged::{CellJudged, Grade, Judged, Look};
pub use kangal_shell::grid::Cells;
pub use on_faces::on_faces;
pub use quality::{cell_shape, CellShape, MeshShape};
pub use ties::nearest;

/// What counts as thin, and what the shell is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Thin {
    /// A wall is at least so many times as wide as it is thick.
    pub width: f64,
    /// The part of the volume that shell and solid may differ by.
    pub volume: f64,
    /// Four corners wherever they are good, or triangles only. Triangles are
    /// flat and hinder the bending of very thin walls curved both ways.
    pub cells: Cells,
}

impl Default for Thin {
    fn default() -> Thin {
        Thin {
            width: 2.5,
            volume: 0.1,
            cells: Cells::Quads,
        }
    }
}

/// A shell element of the mesh: one triangle, or two over their common side.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cell {
    corners: [u32; 4],
    /// Its triangles; twice the same for a single one.
    halves: [u32; 2],
}

impl Cell {
    /// Three or four, anticlockwise seen from the leading side.
    pub fn corners(&self) -> &[u32] {
        let count = if self.is_quad() { 4 } else { 3 };
        &self.corners[..count]
    }

    pub fn is_quad(&self) -> bool {
        self.halves[0] != self.halves[1]
    }

    /// Its one or two triangles of the mesh.
    pub fn triangles(&self) -> impl Iterator<Item = usize> {
        let count = if self.is_quad() { 2 } else { 1 };
        self.halves.into_iter().take(count).map(|n| n as usize)
    }
}

/// The middle of the walls of a solid.
#[derive(Clone, Debug)]
pub struct Midsurface {
    pub points: Vec<DVec3>,
    /// Anticlockwise seen from the leading side: that is the top of the shell.
    pub triangles: Vec<[u32; 3]>,
    /// The shell elements the triangles make; both halves of one come from the
    /// same face.
    pub cells: Vec<Cell>,
    /// Of each triangle.
    pub thickness: Vec<f64>,
    /// The same as it is drawn: the points lie half of it deep.
    pub drawn: Vec<f64>,
    /// From the points to the middle of the wall, along the normal of each triangle.
    pub offsets: Vec<f64>,
    /// The face each triangle comes from: its top.
    pub tops: Vec<FaceId>,
    /// The face across: its bottom; `None` where another wall stands on it.
    pub bottoms: Vec<Option<FaceId>>,
    /// Points that follow a triangle of another wall, with their shares.
    pub ties: Vec<(u32, [(u32, f64); 3])>,
    /// Faces that are no side and no edge of a wall, such as the rounds between
    /// walls. They carry no shell.
    pub left: Vec<FaceId>,
    /// Volume of the shell over that of the solid, with the thickness as drawn.
    pub volume: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum MidsurfaceError {
    /// The body has no inside.
    NotSolid,
    Mesh(MeshError),
    /// No face has another one across at a small distance.
    NoWalls,
    /// A wall that was chosen cannot be; why.
    BadChoice(&'static str),
    /// This chosen face has no other side: its thickness has to be typed.
    NothingAcross(FaceId),
    /// The part is not thin everywhere: these faces belong to thick regions,
    /// and the shell would have this part of the volume of the solid.
    NotThin {
        faces: Vec<FaceId>,
        volume: f64,
    },
}

impl fmt::Display for MidsurfaceError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MidsurfaceError::NotSolid => write!(f, "the body is not a solid"),
            MidsurfaceError::Mesh(e) => write!(f, "the faces were not meshed: {e}"),
            MidsurfaceError::NoWalls => {
                write!(f, "the part has no thin walls: use solid elements")
            }
            MidsurfaceError::BadChoice(why) => write!(f, "a chosen wall cannot be: {why}"),
            MidsurfaceError::NothingAcross(_) => write!(
                f,
                "a chosen wall has no face across from the one picked: type its thickness"
            ),
            MidsurfaceError::NotThin { faces, volume } => write!(
                f,
                "the part is not thin everywhere: a shell would have {:.0} % of its volume \
                 ({} faces are not sides of a thin wall). Say with Chosen Wall which faces are walls \
                 and how thick, or compute the body as a solid",
                100.0 * volume,
                faces.len()
            ),
        }
    }
}

impl std::error::Error for MidsurfaceError {}

/// The middle of the walls of `solid`, meshed with the sizes of `mesh`.
pub fn midsurface(
    solid: &Solid,
    mesh: &MeshOptions,
    thin: &Thin,
) -> Result<Midsurface, MidsurfaceError> {
    midsurface_with(solid, mesh, thin, &[])
}

/// The same with walls the user has chosen; all others are found.
pub fn midsurface_with(
    solid: &Solid,
    mesh: &MeshOptions,
    thin: &Thin,
    chosen: &[Chosen],
) -> Result<Midsurface, MidsurfaceError> {
    if solid.kind() != Some(BodyKind::Solid) {
        return Err(MidsurfaceError::NotSolid);
    }
    let mut skin = surface_mesh(solid, mesh).map_err(MidsurfaceError::Mesh)?;
    let choices = Choices::new(chosen, solid.faces.len())?;
    let first: Vec<FaceId> = chosen.iter().flat_map(|c| c.faces.clone()).collect();
    let inside = walls::Inside::new(solid);
    let walls = walls::Walls::new(&inside, &skin, thin, &choices);
    let leads = leaders::leaders(&skin, &walls, &first);
    if !leads.contains(&true) {
        return Err(MidsurfaceError::NoWalls);
    }

    let with = match thin.cells {
        Cells::Quads => quads(solid, &mut skin, mesh, &leads)?,
        Cells::Triangles => vec![None; skin.faces.len()],
    };
    let with = among_leading(&skin, &leads, &with);
    // The triangles that are left look through the walls from their own places.
    let behind = walls::Walls::new(&inside, &skin, thin, &choices);

    let mut out = leaders::moved_in(solid, &skin, (&behind, &choices), &leads)?;
    out.cells = cells(&out.triangles, &with);
    let own: f64 = out
        .triangles
        .iter()
        .zip(shown(&out, &choices))
        .map(|(t, h)| walls::area(t.map(|p| out.points[p as usize])) * h)
        .sum();
    out.volume = own / inside.volume;
    out.left = (0..solid.faces.len())
        .filter(|f| !walls.is_side(*f) && !walls.is_edge(*f))
        .collect();
    if (out.volume - 1.0).abs() > thin.volume {
        return Err(MidsurfaceError::NotThin {
            faces: out.left,
            volume: out.volume,
        });
    }
    if let Ok(distance) = SolidDistance::new(solid) {
        out.ties = ties::ties(&out, &distance);
    }
    Ok(out)
}

/// The thickness that counts for the volume: what was typed is not what is drawn.
fn shown<'a>(out: &'a Midsurface, choices: &'a Choices<'a>) -> impl Iterator<Item = f64> + 'a {
    let own = out.thickness.iter().zip(&out.drawn).zip(&out.tops);
    own.map(|((own, drawn), face)| if choices.is_read(*face) { *own } else { *drawn })
}

/// Lays grids on the leading faces of `skin` that have four sides and joins the
/// other triangles in pairs; the partner of each triangle.
fn quads(
    solid: &Solid,
    skin: &mut SurfaceMesh,
    mesh: &MeshOptions,
    leads: &[bool],
) -> Result<Vec<Option<usize>>, MidsurfaceError> {
    let mut with = vec![None; skin.faces.len()];
    let four: Vec<_> = (0..solid.faces.len())
        .filter(|f| leads[*f])
        .filter_map(|f| grids::four_sided(solid, f))
        .collect();
    if !four.is_empty() {
        let counts = skin.edges.iter().map(|e| e.len().max(2) - 1).collect();
        let given = mesh.divisions.iter().map(|d| d.edge).collect();
        let (four, more) = grids::fitted(solid, four, counts, &given);
        let mut mesh = mesh.clone();
        mesh.divisions.extend(more);
        // The other sides of the walls have done their work.
        *skin = surface_mesh_of(solid, &mesh, &|f| leads[f]).map_err(MidsurfaceError::Mesh)?;
        with = grids::lay(solid, skin, &four);
    }
    Ok(with_partners(solid, skin, leads, with))
}

/// The partners of the triangles of the skin as those of the leading ones, which
/// are numbered on their own.
fn among_leading(skin: &SurfaceMesh, leads: &[bool], with: &[Option<usize>]) -> Vec<Option<usize>> {
    let mut number = vec![None; with.len()];
    let own: Vec<usize> = (0..with.len()).filter(|n| leads[skin.faces[*n]]).collect();
    for (n, t) in own.iter().enumerate() {
        number[*t] = Some(n);
    }
    own.iter().map(|t| number[with[*t]?]).collect()
}

/// Joins the leading triangles that no grid holds, and evens them out.
fn with_partners(
    solid: &Solid,
    skin: &mut SurfaceMesh,
    leads: &[bool],
    with: Vec<Option<usize>>,
) -> Vec<Option<usize>> {
    let own: Vec<usize> = (0..with.len()).filter(|n| leads[skin.faces[*n]]).collect();
    let known = among_leading(skin, leads, &with);
    let done: Vec<bool> = known.iter().map(Option::is_some).collect();
    let corners: Vec<[u32; 3]> = own.iter().map(|n| skin.triangles[*n]).collect();
    let faces: Vec<FaceId> = own.iter().map(|n| skin.faces[*n]).collect();
    let found = pairs::pairs(&skin.points, &corners, &faces, known);
    let found = even::even(solid, skin, &own, &done, found);
    let mut out = vec![None; with.len()];
    for (n, w) in found.into_iter().enumerate() {
        out[own[n]] = w.map(|w| own[w]);
    }
    out
}

/// The elements of triangles joined like this.
fn cells(triangles: &[[u32; 3]], with: &[Option<usize>]) -> Vec<Cell> {
    let one = |n: usize| {
        let [a, b, c] = triangles[n];
        Cell {
            corners: [a, b, c, c],
            halves: [n as u32; 2],
        }
    };
    (0..triangles.len())
        .filter_map(|n| match with[n] {
            Some(other) if other < n => None,
            Some(other) => {
                let corners = pairs::joined(triangles[n], triangles[other])?;
                Some(Cell {
                    corners,
                    halves: [n as u32, other as u32],
                })
            }
            None => Some(one(n)),
        })
        .collect()
}

fn mean(all: impl Iterator<Item = f64>) -> f64 {
    let (sum, count) = all.fold((0.0, 0.0), |(s, n), v| (s + v, n + 1.0));
    sum / count
}

impl Midsurface {
    /// The thickness of an element: the mean of its triangles.
    pub fn thickness_of(&self, cell: &Cell) -> f64 {
        mean(cell.triangles().map(|t| self.thickness[t]))
    }

    /// The thickness of an element as it is drawn.
    pub fn drawn_of(&self, cell: &Cell) -> f64 {
        mean(cell.triangles().map(|t| self.drawn[t]))
    }

    /// From the points of an element to the middle of its wall.
    pub fn offset_of(&self, cell: &Cell) -> f64 {
        mean(cell.triangles().map(|t| self.offsets[t]))
    }

    /// The shell as a model of one material, an element for each cell. `along`: the direction of the
    /// material at a place.
    pub fn model(&self, ply: Ply, along: impl Fn(DVec3) -> DVec3) -> Result<Model, ShellError> {
        let mut out = Model {
            points: self.points.clone(),
            ..Model::default()
        };
        // Walls within a thousandth of each other share their layers.
        let key = |h: f64, off: f64| {
            let off = (off / h * 1000.0).round() as i64;
            ((h.ln() * 1000.0).round() as i64, off)
        };
        let mut known = std::collections::BTreeMap::new();
        for cell in &self.cells {
            let (h, offset) = (self.thickness_of(cell), self.offset_of(cell));
            let layers = *known.entry(key(h, offset)).or_insert_with(|| {
                out.layers.push(Layers {
                    offset,
                    ..Layers::even(h, ply)
                });
                out.layers.len() - 1
            });
            let own = cell.corners();
            let sum: DVec3 = own.iter().map(|p| self.points[*p as usize]).sum();
            let along = along(sum / own.len() as f64);
            out.shells.push(Shell::new(own, layers, along)?);
        }
        out.links = self
            .ties
            .iter()
            .map(|(point, of)| Link::Follow {
                place: Place::Point(*point),
                of: of.to_vec(),
            })
            .collect();
        Ok(out)
    }

    /// The shell elements on a face of the solid, and whether the face is their
    /// top: a pressure on the face pushes against the normal there, and along
    /// it on the bottom.
    pub fn on_face(&self, face: FaceId) -> Vec<(usize, bool)> {
        let sides = self.cells.iter().enumerate();
        sides
            .filter_map(|(n, cell)| {
                let mut halves = cell.triangles();
                if self.tops[cell.halves[0] as usize] == face {
                    return Some((n, true));
                }
                let below = halves.any(|t| self.bottoms[t] == Some(face));
                below.then_some((n, false))
            })
            .collect()
    }
}
