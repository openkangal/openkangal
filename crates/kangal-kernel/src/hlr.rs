// SPDX-License-Identifier: AGPL-3.0-or-later
//! Exact hidden-line removal and section cuts for drawing views
//! (docs/design/drafting.md).
//!
//! A view looks at solids along a direction: every edge of the B-rep and
//! every silhouette of a curved face is projected onto the view plane and
//! split where its visibility changes. The result is in view-plane
//! millimetres (model units, not yet scaled to the sheet), as
//! [`draw2d::Prim`]s, so the drawing document only scales and places it.
//!
//! How (docs/design/drafting.md §4): the pieces are every B-rep edge as
//! its exact curve and the silhouettes of the curved faces (generator
//! lines of cylinders and cones, the outline circle of a sphere, refined
//! contours of tori and free-form faces), clipped to their faces. They are
//! split where they cross in the view plane, and every interval is tested
//! by rays toward the eye: candidate faces from a BVH over the triangles,
//! hit exactly (closed form, or the kernel's line / torus intersection, or
//! the signed distance refined from the triangle's hit) and kept when the
//! hit lies inside the face. Lines, and circles seen face-on, stay lines,
//! circles and arcs; a curve that projects onto a straight line (a circle
//! seen edge-on) is a line; everything else is a polyline at 0.005 mm
//! chord.

mod broken_out;
mod cut;
mod marks;
mod merge;
mod model;
mod notch;
mod outline;
#[cfg(test)]
mod outline_tests;
mod paths;
mod section;
mod split;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod turned_tests;
mod turns;

use crate::brep::Solid;
use crate::draw2d::Prim;
use crate::transform::Transform;
use glam::{DVec2, DVec3};

pub use broken_out::{broken_out, BrokenOut, OpenedView};
pub use marks::{AxisMark, MarkKind, ThreadCylinder, ThreadLine};
pub use notch::{notched, Notch, Notched};
pub use outline::{outlines, Outline, Path as OutlinePath};
pub use section::{section, section_with, Rib, Section, SectionLeg, SectionOptions};

/// Where a view looks from: the view plane through `origin`, with `x` to
/// the right and `y` up on the paper; the eye looks along `-(x × y)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ViewFrame {
    pub origin: DVec3,
    pub x: DVec3,
    pub y: DVec3,
}

impl ViewFrame {
    /// The direction the eye looks along.
    pub fn look(&self) -> DVec3 {
        -self.x.cross(self.y)
    }

    /// A model point in view-plane coordinates.
    pub fn to_plane(&self, p: DVec3) -> DVec2 {
        let d = p - self.origin;
        DVec2::new(d.dot(self.x), d.dot(self.y))
    }
}

/// What a projected piece comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EdgeKind {
    /// An edge between faces that meet at an angle.
    Sharp,
    /// An edge between faces that meet tangent (drawn only on request).
    Smooth,
    /// The outline of a curved face seen edge-on.
    Silhouette,
}

/// One projected piece of constant visibility.
#[derive(Clone, Debug, PartialEq)]
pub struct ProjectedEdge {
    pub prim: Prim,
    pub visible: bool,
    pub kind: EdgeKind,
    /// The solid (index into the input) and B-rep edge it comes from, for
    /// dimensions that must follow the model. A silhouette of a curved
    /// face names the face instead, through [`silhouette_source`]: the
    /// face and which of its outlines in this view.
    pub source: Option<(usize, usize)>,
}

/// The bit that marks the second number of a [`ProjectedEdge::source`] as
/// a face's silhouette, not a B-rep edge.
pub const SILHOUETTE: usize = 1 << 29;
/// How many outlines of one face are told apart (a cylinder or cone has
/// two, a sphere one; contours of free-form faces count in order).
pub const SILHOUETTE_LINES: usize = 16;

/// The second number of the source of outline `k` of face `face`.
pub fn silhouette_source(face: usize, k: usize) -> usize {
    SILHOUETTE | (face * SILHOUETTE_LINES + k.min(SILHOUETTE_LINES - 1))
}

/// The face and outline a source's second number names, when it is a
/// silhouette's ([`silhouette_source`]).
pub fn silhouette_of(source: usize) -> Option<(usize, usize)> {
    (source & SILHOUETTE != 0).then(|| {
        let n = source & !SILHOUETTE;
        (n / SILHOUETTE_LINES, n % SILHOUETTE_LINES)
    })
}

/// How far the number of a cut is shifted in the second number of a source.
const CUT_SHIFT: usize = 24;

/// Source `source` as seen in cut `k` of a view that shows several cuts of
/// one solid beside each other: the edges of each are numbered on their own,
/// so the number of the cut tells them apart. The first (0) is unmarked.
pub fn cut_source(k: usize, source: usize) -> usize {
    source | (k.min(31) << CUT_SHIFT)
}

/// The number of the cut `source` was marked with ([`cut_source`]).
pub fn cut_of(source: usize) -> usize {
    (source >> CUT_SHIFT) & 31
}

/// What to compute.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct HlrOptions {
    /// Also return hidden pieces (`visible == false`).
    pub hidden: bool,
    /// Also return smooth (tangent) edges.
    pub smooth: bool,
}

/// Why a view could not be made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HlrError {
    /// The frame's axes are not unit length and square to each other.
    BadFrame,
    /// A face could not be projected (named by solid and face index).
    Face(usize, usize),
    /// The view plane could not cut the solid (named by index).
    Cut(usize),
    /// No hole or round body with its axis in the view lies under the
    /// outline of a broken-out section (named by index).
    NoAxis(usize),
}

/// Whether the frame's axes are unit length and square to each other.
fn check(frame: &ViewFrame) -> Result<(), HlrError> {
    let ok = (frame.x.length() - 1.0).abs() < 1e-9
        && (frame.y.length() - 1.0).abs() < 1e-9
        && frame.x.dot(frame.y).abs() < 1e-9
        && frame.origin.is_finite();
    if ok {
        Ok(())
    } else {
        Err(HlrError::BadFrame)
    }
}

/// [`project`] of solids named by `ids` in `source`.
fn project_ids(
    solids: &[&Solid],
    ids: &[usize],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Vec<ProjectedEdge>, HlrError> {
    if solids.is_empty() {
        return Ok(Vec::new());
    }
    let m = model::Model::new(solids, ids, frame)?;
    let pieces = paths::pieces(&m, opts.smooth);
    Ok(split::run(&m, &pieces, frame, opts.hidden))
}

/// Project `solids` along the frame and remove hidden lines.
///
/// An edge whose faces meet tangent is [`EdgeKind::Smooth`] (left out
/// unless `opts.smooth`), except where both faces are seen edge-on along
/// it: then it is the part's outline and comes as
/// [`EdgeKind::Silhouette`] with its `source`. Edges seen end-on (points)
/// are left out.
pub fn project(
    solids: &[&Solid],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Vec<ProjectedEdge>, HlrError> {
    check(frame)?;
    let ids: Vec<usize> = (0..solids.len()).collect();
    project_ids(solids, &ids, frame, opts)
}

/// The faces the view plane cuts out of each of `solids`, as view-plane
/// loops (outer loop counter-clockwise first, then the holes clockwise),
/// without projecting what lies beyond: a product's Sectioning. A solid
/// the plane misses has none.
pub fn cut_faces(
    solids: &[&Solid],
    frame: &ViewFrame,
) -> Result<Vec<Vec<Vec<Vec<DVec2>>>>, HlrError> {
    check(frame)?;
    let frame = &cut::snapped(solids, frame);
    solids
        .iter()
        .enumerate()
        .map(|(i, s)| cut::cut(s, i, frame).map(|(_, faces)| faces))
        .collect()
}

/// [`project`] of a product: every instance is its solid placed by its
/// transform, and `source` names the instance (its index here) and the
/// edge of its solid.
pub fn project_instances(
    instances: &[(&Solid, Transform)],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Vec<ProjectedEdge>, HlrError> {
    check(frame)?;
    let placed: Vec<Solid> = instances.iter().map(|(s, t)| s.transformed(t)).collect();
    let refs: Vec<&Solid> = placed.iter().collect();
    project(&refs, frame, opts)
}

/// [`section`] of a product (see [`project_instances`]).
pub fn section_instances(
    instances: &[(&Solid, Transform)],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Section, HlrError> {
    check(frame)?;
    let placed: Vec<Solid> = instances.iter().map(|(s, t)| s.transformed(t)).collect();
    let refs: Vec<&Solid> = placed.iter().collect();
    section(&refs, frame, opts)
}

/// Axis lines and centre marks of the view (Generate Axis and
/// Generate Center Line): the axis of every cylinder or cone seen side-on
/// that goes at least half round, over the face's extent and `overshoot`
/// past each end, coaxial faces sharing one line; a cross along the view's
/// axes on the centre of every circle seen face-on (whole, or the rim of
/// such a cylinder or cone), `overshoot` past the largest of concentric
/// circles. `overshoot` is in view-plane millimetres (the drawing divides
/// its paper overshoot by the view scale).
pub fn axes(
    solids: &[&Solid],
    frame: &ViewFrame,
    overshoot: f64,
) -> Result<Vec<AxisMark>, HlrError> {
    check(frame)?;
    if solids.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<usize> = (0..solids.len()).collect();
    let m = model::Model::new(solids, &ids, frame)?;
    Ok(marks::axes(&m, frame, overshoot.max(0.0)))
}

/// The cosmetic threads of the view as thin lines (ISO 6410,
/// Generate Threads), with their visibility against `solids`; hidden ones
/// only with `opts.hidden`. See [`ThreadCylinder`] for the input.
pub fn threads(
    solids: &[&Solid],
    threads: &[ThreadCylinder],
    frame: &ViewFrame,
    opts: &HlrOptions,
) -> Result<Vec<ThreadLine>, HlrError> {
    check(frame)?;
    if threads.is_empty() {
        return Ok(Vec::new());
    }
    let ids: Vec<usize> = (0..solids.len()).collect();
    let m = model::Model::new(solids, &ids, frame)?;
    marks::threads(&m, threads, frame, opts)
}
