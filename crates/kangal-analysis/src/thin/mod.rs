// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin parts as shells: sheet metal, covers, housings. The part is given as
//! the solid it is, with restraints and loads on its faces as in every other
//! case; the walls and their thickness are found on it
//! (docs/design/shells-and-beams.md, "Doors").
//!
//! `faces.rs` finds what of the shell belongs to a face, `holds.rs` and
//! `loads.rs` put restraints and loads there (`beds.rs` and `bearing.rs` those that
//! need more), `several.rs` welds bodies together, `studies.rs` solves, `far.rs` what bends far,
//! `blow.rs` what is struck. Results are
//! those of a solid: everything that draws or measures one works on them.
//! `frame.rs` is the door for frames of beams, `bars/` that for bars drawn as
//! solids, `mixed/` that for walls, bars and solids in one model.

mod answers;
pub mod bars;
mod bearing;
mod beds;
mod blow;
mod faces;
mod far;
pub mod frame;
mod holds;
mod loads;
pub mod mixed;
mod on_beams;
mod several;
mod studies;

pub use blow::{compute_thin_blow, BlowAsked, BlowMoment, BlowState, Striker, ThinBlow};
pub use far::{compute_thin_far, ColdBend, FarAsked, FarKept, FarStep, FarWall, FarWay, ThinFar};
pub use kangal_midsurface::{
    Cell, CellJudged, CellShape, Cells, Chosen, Grade, Judged, Lies, Look, MeshShape, Thickness,
    Thin,
};
pub use kangal_shell::{Layers, Remark, Spring, Verdict};
pub use several::{ThinPart, Weld};
pub use studies::{
    compute_thin_buckling_on, compute_thin_modes_on, compute_thin_on, compute_thin_parts,
    compute_thin_parts_buckling, compute_thin_parts_modes, ThinBuckling, ThinModes, ThinResult,
};

use crate::compute::{check_mesh, joins_none, options, start};
use crate::{AnalysisError, Load, Material, MeshSpec, Restraint, Stage, Watch};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_midsurface::{midsurface_with, Midsurface, MidsurfaceError};
use kangal_shell::ShellError;
use std::collections::BTreeSet;

/// What the walls are made of.
#[derive(Clone, Debug, PartialEq)]
pub enum Wall {
    /// One material; the thickness is that of the part.
    Even { material: Material },
    /// Layers, which bring their own thickness, in the middle of the walls.
    Layered {
        layers: Layers,
        /// The direction their angles count from, laid into each wall.
        along: DVec3,
        /// The strain per kelvin along and across each layer, for loads of heat;
        /// empty where it is not known.
        heat: Vec<[f64; 2]>,
    },
    /// Layers that change from place to place, as they are laid on a form. They
    /// bring their own thickness, and [`Layers::offset`] says how far their middle
    /// is from the points of the mesh.
    Laid {
        layers: Vec<Layers>,
        /// For each of [`ThinMesh::cells`] which of the layers it has and the
        /// direction their angles count from there.
        of: Vec<(u32, DVec3)>,
        /// The strain per kelvin along and across each layer of each of
        /// `layers`; empty where it is not known.
        heat: Vec<Vec<[f64; 2]>>,
    },
}

impl Wall {
    /// Whether the material is in the layers and not in the part.
    fn is_layered(&self) -> bool {
        !matches!(self, Wall::Even { .. })
    }
}

#[derive(Clone, Debug)]
pub struct ThinCase<'a> {
    pub solid: &'a Solid,
    pub wall: Wall,
    pub restraints: Vec<Restraint>,
    pub loads: Vec<Load>,
}

/// The walls of a part as a mesh of shells.
#[derive(Clone, Debug)]
pub struct ThinMesh {
    pub(crate) middle: Midsurface,
}

impl ThinMesh {
    /// A mesh from elsewhere, such as [`kangal_midsurface::on_faces`].
    pub fn of(middle: Midsurface) -> ThinMesh {
        ThinMesh { middle }
    }

    /// The points in the middle of the walls.
    pub fn places(&self) -> &[DVec3] {
        &self.middle.points
    }

    /// The walls as triangles, to draw them.
    pub fn triangles(&self) -> &[[u32; 3]] {
        &self.middle.triangles
    }

    /// The shell elements: single triangles, and pairs of them that make one
    /// with four corners.
    pub fn cells(&self) -> &[Cell] {
        &self.middle.cells
    }

    /// How well the elements are shaped.
    pub fn shape(&self) -> MeshShape {
        self.middle.shape()
    }

    /// Is it good enough to compute on?
    pub fn judged(&self) -> Judged {
        self.middle.judged()
    }

    /// Of each triangle, mm: to colour the walls by.
    pub fn thickness(&self) -> &[f64] {
        &self.middle.thickness
    }

    /// Faces that carry no shell, such as narrow rounds between walls.
    pub fn left(&self) -> &[FaceId] {
        &self.middle.left
    }

    /// The volume of the shell over that of the part: 1 when it is all there.
    pub fn volume(&self) -> f64 {
        self.middle.volume
    }

    /// The area of faces of the part on its shell, mm²: how a load over several
    /// bodies is shared.
    pub fn area_of(&self, solid: &Solid, faces: &[FaceId]) -> Result<f64, AnalysisError> {
        let cells = self.middle.cells.len();
        let thicknesses = self.thicknesses();
        let own = faces::Faces::new(solid, &self.middle, vec![0.0; cells], thicknesses)?;
        faces.iter().map(|f| Ok(own.on(*f)?.area(&own))).sum()
    }

    /// Those of `faces` that are neither a side nor an end of its walls.
    pub fn not_taken(
        &self,
        solid: &Solid,
        faces: &[FaceId],
    ) -> Result<BTreeSet<FaceId>, AnalysisError> {
        let cells = self.middle.cells.len();
        let own = faces::Faces::new(solid, &self.middle, vec![0.0; cells], self.thicknesses())?;
        let off = faces.iter().filter(|f| own.on(**f).is_err());
        Ok(off.copied().collect())
    }

    /// Of each of [`ThinMesh::cells`], mm.
    pub fn thicknesses(&self) -> Vec<f64> {
        let own = self.middle.cells.iter();
        own.map(|c| self.middle.thickness_of(c)).collect()
    }

    /// The corners of each of [`ThinMesh::cells`] in the middle of its wall, where
    /// that lies beside the points of the mesh, too.
    pub fn outlines(&self) -> Vec<Vec<DVec3>> {
        let one = |c: &Cell| {
            let x: Vec<DVec3> = (c.corners().iter())
                .map(|p| self.middle.points[*p as usize])
                .collect();
            let up = (x[2] - x[0])
                .cross(x[x.len() - 1] - x[1])
                .normalize_or_zero();
            let by = up * self.middle.offset_of(c);
            x.into_iter().map(|p| p + by).collect()
        };
        self.middle.cells.iter().map(one).collect()
    }

    /// How many points hang on another wall instead of sharing its points.
    pub fn tied(&self) -> usize {
        self.middle.ties.len()
    }

    /// What the user should know, in words.
    pub fn notes(&self) -> Vec<String> {
        let mut out = Vec::new();
        if !self.left().is_empty() {
            out.push(format!(
                "{} narrow faces between walls carry no shell",
                self.left().len()
            ));
        }
        let shape = self.shape();
        if shape.poor > 0 {
            let [low, high] = shape.worst.angles;
            out.push(format!(
                "{} of the {} shell elements are poorly shaped, with angles from {low:.0} to \
                 {high:.0} degrees",
                shape.poor,
                self.cells().len(),
            ));
        }
        let own = self.middle.thickness.iter().zip(&self.middle.drawn);
        let other = own.filter(|(own, drawn)| (*own - *drawn).abs() > 1e-3 * *drawn);
        let (count, low, high) = other
            .fold((0, f64::INFINITY, 0.0f64), |(n, low, high), (t, _)| {
                (n + 1, low.min(*t), high.max(*t))
            });
        if count > 0 {
            out.push(format!(
                "{:.0} % of the walls count with a chosen thickness of {low:.3} to {high:.3} mm; \
                 loads and holds still stand on the faces as drawn",
                100.0 * count as f64 / self.middle.thickness.len() as f64
            ));
        }
        let off = self.volume() - 1.0;
        if off.abs() > 0.02 {
            out.push(format!(
                "the shell has {:.0} % {} volume than the part",
                100.0 * off.abs(),
                if off > 0.0 { "more" } else { "less" }
            ));
        }
        out
    }
}

/// Finds and meshes the walls of `solid`. A part that is not thin everywhere is
/// refused with the reason.
pub fn mesh_thin(
    solid: &Solid,
    spec: &MeshSpec,
    thin: &Thin,
    watch: &mut Watch,
) -> Result<ThinMesh, AnalysisError> {
    mesh_walls(solid, spec, thin, &[], watch)
}

/// The same with walls the user has chosen.
pub fn mesh_walls(
    solid: &Solid,
    spec: &MeshSpec,
    thin: &Thin,
    chosen: &[Chosen],
    watch: &mut Watch,
) -> Result<ThinMesh, AnalysisError> {
    check_mesh(solid, spec)?;
    joins_none(spec, "walls")?;
    start(watch, Stage::Mesh)?;
    let found = midsurface_with(solid, &options(spec, watch.stopped), thin, chosen);
    found.map(ThinMesh::of).map_err(unmeshed)
}

/// Why there is no mesh, in the words of the user.
pub(crate) fn unmeshed(e: MidsurfaceError) -> AnalysisError {
    match e {
        MidsurfaceError::Mesh(kangal_volmesh::MeshError::Stopped) => AnalysisError::Stopped,
        MidsurfaceError::Mesh(e) => AnalysisError::Mesh(e),
        e => AnalysisError::Condition(e.to_string()),
    }
}

/// An error of the engine in the words of the user.
fn in_words(e: ShellError) -> AnalysisError {
    match e {
        ShellError::Solve(kangal_linsolve::SolveError::Stopped) => AnalysisError::Stopped,
        ShellError::Solve(_) => AnalysisError::Solve(e.to_string()),
        e => AnalysisError::Condition(e.to_string()),
    }
}
