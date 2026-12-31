// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sew Surface: a sheet made part of a solid's boundary, material added
//! between the sheet and the solid or removed (docs/design/sew-surface.md;
//! Part Design's Sew Surface).
//!
//! The sheet's free boundary either lies on the solid's faces (a dome on
//! a top face, a dent in a side) or runs outside the solid all round (the
//! sheet cuts it through).
//!
//! - **Through**: the solid is split by the sheet ([`split`]), the side
//!   `keep` kept.
//! - **On the faces**: the boundary is imprinted on the solid by a closed
//!   tool body. The sheet is closed into a solid ([`close`]), and that
//!   tool is united with the solid when the sheet lies outside it, or
//!   subtracted when the sheet lies inside. A boundary on one planar face
//!   closes with a cap in that face's plane (the boolean meets it
//!   coplanar). On other faces the sheet is first grown a little past its
//!   boundary ([`extrapolate_sheet`], tangent), so that it crosses the
//!   solid's faces exactly along the boundary, and the grown sheet is
//!   closed beyond them, on the solid's side; the cap and the extension
//!   are checked to lie there (else a longer extension is tried).
//!
//! What fails that way, and a sheet that lies partly outside and partly
//! inside, is sewn by its border alone ([`skin`]): that is cut into the
//! solid's skin and the sheet put in place of what it cuts out.
//!
//! The result passes [`check_solid`] and its volume changes the way the
//! sheet asks (more for an added side, less for a removed one).
//!
//! [`split`]: crate::boolean::split::split
//! [`close`]: crate::surface_solid::close
//! [`extrapolate_sheet`]: crate::gsd_ops::extrapolate_sheet

mod skin;
#[cfg(test)]
mod tests;

use crate::boolean::chart::FaceChart;
use crate::boolean::split::{split, Keep, SplitError};
use crate::boolean::{self, BooleanError, BooleanResult, FaceOrigin, FaceRef, History, Operand};
use crate::brep::{BodyKind, FaceId, Solid};
use crate::check::{check_sheet, check_solid, Defect};
use crate::gsd_ops::{
    self, Bending, Continuity, CutAlongError, ExtOrigin, ExtrapolateError, ExtrapolateSpec,
    Extremities, Limit,
};
use crate::sew::JoinError;
use crate::surface_solid::{close, CloseError};
use crate::tess::tessellate;
use crate::tol;
use glam::{DVec2, DVec3};
use std::fmt;

/// How far (mm) the sheet's boundary may lie from the solid's faces and
/// still count as lying on them.
pub const ON_FACE: f64 = 1e-3;

/// Samples per boundary edge.
const EDGE_SAMPLES: usize = 16;

/// What a sew made.
#[derive(Clone, Debug)]
pub struct Sewn {
    pub solid: Solid,
    /// Where every face of `solid` comes from: operand A the solid's
    /// faces, operand B the sheet's (never a cap or an extension, which do
    /// not survive). No edge origins.
    pub history: History,
    /// Material was added (else removed).
    pub added: bool,
}

/// Why a sew failed.
#[derive(Clone, Debug, PartialEq)]
pub enum SewError {
    /// The body is not a solid or the surface not a sheet.
    Kind,
    InvalidInput(Vec<Defect>),
    /// The sheet has no free boundary (a closed skin).
    Closed,
    /// Part of the boundary lies on the solid, part outside it.
    Partial,
    /// Part of the boundary lies inside the solid, off its faces.
    Inside,
    /// The sheet lies on the solid's faces: nothing to add or remove.
    OnFaces,
    /// The tool body could not be closed on the solid's side.
    Cap,
    Close(CloseError),
    Extend(ExtrapolateError),
    /// The solid's skin cannot be cut along the border.
    Border(CutAlongError),
    /// The border does not part the solid's skin in two.
    NotParted,
    Join(JoinError),
    Split(SplitError),
    Boolean(BooleanError),
    /// Nothing is left, or the volume did not change the way asked.
    Empty,
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for SewError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SewError::Kind => write!(f, "the body is not a solid or the surface not a sheet"),
            SewError::InvalidInput(d) => write!(f, "invalid input: {}", crate::check::said(d)),
            SewError::Closed => write!(f, "the surface has no free boundary"),
            SewError::Partial => write!(
                f,
                "the surface's boundary lies partly on the body and partly outside it"
            ),
            SewError::Inside => write!(f, "the surface's boundary lies inside the body"),
            SewError::OnFaces => write!(f, "the surface lies on the body's faces"),
            SewError::Cap => write!(f, "the surface could not be closed on the body's side"),
            SewError::Close(e) => write!(f, "{e}"),
            SewError::Extend(e) => write!(f, "{e}"),
            SewError::Border(e) => write!(f, "along the surface's border: {e}"),
            SewError::NotParted => write!(
                f,
                "the surface's border does not part the body's skin in two"
            ),
            SewError::Join(e) => write!(f, "{e}"),
            SewError::Split(e) => write!(f, "{e}"),
            SewError::Boolean(e) => write!(f, "{e}"),
            SewError::Empty => write!(f, "the sew leaves no material"),
            SewError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for SewError {}

/// Where a boundary point lies relative to the solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    /// On a face; with the face.
    On(FaceId),
    Out,
    In,
}

/// The faces of `solid` charted once.
struct Charts {
    charts: Vec<Option<FaceChart>>,
}

impl Charts {
    fn new(solid: &Solid) -> Charts {
        Charts {
            charts: solid
                .faces
                .iter()
                .map(|f| FaceChart::new(&solid.vertices, &solid.edges, f).ok())
                .collect(),
        }
    }

    /// The face `p` lies on (within `tol`), if any.
    fn face_at(&self, p: DVec3, tol: f64) -> Option<FaceId> {
        self.charts.iter().enumerate().find_map(|(i, c)| {
            let c = c.as_ref()?;
            let q = c.surface.eval(c.surface.project(p));
            (q.distance(p) <= tol && c.contains(q) != crate::boolean::chart::Where::Out)
                .then_some(i)
        })
    }
}

fn place(solid: &Solid, charts: &Charts, p: DVec3) -> Place {
    if let Some(f) = charts.face_at(p, ON_FACE) {
        return Place::On(f);
    }
    match boolean::point_in_solid(solid, p) {
        Some(true) => Place::In,
        _ => Place::Out,
    }
}

/// Points along the sheet's free edges.
fn boundary_points(sheet: &Solid) -> Vec<DVec3> {
    let mut out = Vec::new();
    for e in sheet.free_edges() {
        let e = &sheet.edges[e];
        for k in 0..EDGE_SAMPLES {
            let t = e.t0 + (e.t1 - e.t0) * (k as f64 + 0.5) / EDGE_SAMPLES as f64;
            out.push(e.curve.eval(t));
        }
    }
    out
}

/// Points inside the faces (a grid in each face's chart), `skip` faces
/// left out.
fn inner_points(solid: &Solid, faces: impl Iterator<Item = FaceId>, n: usize) -> Vec<DVec3> {
    let mut out = Vec::new();
    for f in faces {
        let Ok(chart) = FaceChart::new(&solid.vertices, &solid.edges, &solid.faces[f]) else {
            continue;
        };
        for i in 1..n {
            for j in 1..n {
                let uv = DVec2::new(
                    chart.lo.x + (chart.hi.x - chart.lo.x) * i as f64 / n as f64,
                    chart.lo.y + (chart.hi.y - chart.lo.y) * j as f64 / n as f64,
                );
                if chart.inside_uv(uv) {
                    out.push(chart.surface.eval(uv));
                }
            }
        }
    }
    out
}

/// A boolean or split history with the tool's faces as the sheet's,
/// `tool_face` giving the sheet face of a tool face (`None`: a cap or an
/// extension, which must not survive).
fn origins(
    history: &History,
    tool_face: &dyn Fn(FaceId) -> Option<FaceId>,
) -> Result<History, SewError> {
    let remap = |r: &FaceRef| -> Result<FaceRef, SewError> {
        match r.operand {
            Operand::A => Ok(*r),
            Operand::B => tool_face(r.face)
                .map(|face| FaceRef {
                    operand: Operand::B,
                    face,
                })
                .ok_or(SewError::Cap),
        }
    };
    let faces = history
        .faces
        .iter()
        .map(|o| {
            Ok(FaceOrigin {
                source: remap(&o.source)?,
                merged: o.merged.iter().filter_map(|r| remap(r).ok()).collect(),
                split: o.split,
                flipped: o.flipped,
            })
        })
        .collect::<Result<Vec<_>, SewError>>()?;
    Ok(History {
        faces,
        edges: Vec::new(),
    })
}

fn volume(s: &Solid) -> f64 {
    tessellate(s).volume()
}

/// `solid` with the sheet sewn on: material added between the sheet and
/// the solid, or removed, so that the sheet becomes part of the solid's
/// boundary. A sheet cutting the solid through splits it, the side `keep`
/// kept (the side the sheet's normal points to with [`Keep::Front`]).
/// Passes [`check_solid`].
pub fn sew_surface(solid: &Solid, sheet: &Solid, keep: Keep) -> Result<Sewn, SewError> {
    if solid.kind() != Some(BodyKind::Solid) || sheet.kind() != Some(BodyKind::Sheet) {
        return Err(SewError::Kind);
    }
    check_solid(solid).map_err(SewError::InvalidInput)?;
    check_sheet(sheet).map_err(SewError::InvalidInput)?;
    let free = sheet.free_edges();
    if free.is_empty() {
        return Err(SewError::Closed);
    }
    let charts = Charts::new(solid);
    let places: Vec<Place> = boundary_points(sheet)
        .into_iter()
        .map(|p| place(solid, &charts, p))
        .collect();
    let on = places.iter().filter(|p| matches!(p, Place::On(_))).count();
    let out = places.iter().filter(|p| **p == Place::Out).count();
    if places.contains(&Place::In) {
        return Err(SewError::Inside);
    }
    if out == places.len() {
        // Through: a split.
        let made = split(solid, sheet, keep).map_err(SewError::Split)?;
        check_solid(&made.body).map_err(SewError::InvalidResult)?;
        let history = origins(&made.history, &|f| Some(f))?;
        let added = volume(&made.body) > volume(solid);
        return Ok(Sewn {
            solid: made.body,
            history,
            added,
        });
    }
    if on != places.len() {
        return Err(SewError::Partial);
    }
    // Outside the solid: add; inside: remove.
    let inner = inner_points(sheet, 0..sheet.faces.len(), 6);
    let off = (inner.iter())
        .filter(|p| charts.face_at(**p, ON_FACE).is_none())
        .filter_map(|p| boolean::point_in_solid(solid, *p));
    let found: Vec<bool> = off.map(|inside| !inside).collect();
    let add = *found.first().ok_or(SewError::OnFaces)?;
    if found.contains(&!add) {
        // It adds in one place and removes in another: no tool body does both.
        return skin::by_border(solid, sheet, keep, false);
    }
    // One planar face holds the boundary: a coplanar cap.
    let faces: Vec<FaceId> = places
        .iter()
        .filter_map(|p| match p {
            Place::On(f) => Some(*f),
            _ => None,
        })
        .collect();
    let planar = faces.iter().all(|&f| {
        solid.faces[f].plane().is_some_and(|pl| {
            let n = pl.normal().normalize();
            boundary_points(sheet)
                .iter()
                .all(|p| (*p - pl.origin).dot(n).abs() <= 10.0 * tol::LINEAR)
        })
    });
    let mut last = SewError::Cap;
    if planar {
        match with_tool(solid, sheet, add, None) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
    }
    // Grown past the boundary into (or out of) the solid, longer each try.
    let size = {
        let pts = boundary_points(sheet);
        let (lo, hi) = pts.iter().fold(
            (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
            |(lo, hi), &p| (lo.min(p), hi.max(p)),
        );
        (hi - lo).length()
    };
    let first = (0.02 * size).clamp(0.05, 2.0);
    let mut grow = first;
    for _ in 0..3 {
        match with_tool(solid, sheet, add, Some(grow)) {
            Ok(s) => return Ok(s),
            Err(e) => last = e,
        }
        grow *= 2.5;
    }
    // The boundary runs round the solid (the sheet parts it): grown a
    // little past its boundary, the sheet splits the solid.
    if let Ok(s) = through_grown(solid, sheet, keep, first) {
        return Ok(s);
    }
    skin::by_border(solid, sheet, keep, add).map_err(|e| match e {
        SewError::Border(_) | SewError::NotParted => e,
        _ => last,
    })
}

/// The solid split by the sheet grown by `grow` past its boundary.
fn through_grown(solid: &Solid, sheet: &Solid, keep: Keep, grow: f64) -> Result<Sewn, SewError> {
    let made = gsd_ops::extrapolate_sheet(
        sheet,
        &sheet.free_edges(),
        &ExtrapolateSpec {
            limit: Limit::Length(grow),
            continuity: Continuity::Tangent,
            bending: Bending::Even,
            extremities: Extremities::Tangent,
            assemble: true,
        },
    )
    .map_err(SewError::Extend)?;
    let cut = split(solid, &made.body, keep).map_err(SewError::Split)?;
    check_solid(&cut.body).map_err(SewError::InvalidResult)?;
    let of: Vec<Option<FaceId>> = made
        .origins
        .iter()
        .map(|o| match o {
            ExtOrigin::Input(f) => Some(*f),
            ExtOrigin::Extension(_) => None,
        })
        .collect();
    let history = origins(&cut.history, &|f| of.get(f).copied().flatten())?;
    let added = volume(&cut.body) > volume(solid);
    Ok(Sewn {
        solid: cut.body,
        history,
        added,
    })
}

/// The sew through a closed tool: the sheet (grown by `grow` past its
/// boundary) closed, united with the solid (`add`) or subtracted.
fn with_tool(solid: &Solid, sheet: &Solid, add: bool, grow: Option<f64>) -> Result<Sewn, SewError> {
    // The tool's sheet and, for each of its faces, the sheet face.
    let (grown, of): (Solid, Vec<Option<FaceId>>) = match grow {
        None => (sheet.clone(), (0..sheet.faces.len()).map(Some).collect()),
        Some(l) => {
            let made = gsd_ops::extrapolate_sheet(
                sheet,
                &sheet.free_edges(),
                &ExtrapolateSpec {
                    limit: Limit::Length(l),
                    continuity: Continuity::Tangent,
                    bending: Bending::Even,
                    extremities: Extremities::Tangent,
                    assemble: true,
                },
            )
            .map_err(SewError::Extend)?;
            let of = made
                .origins
                .iter()
                .map(|o| match o {
                    ExtOrigin::Input(f) => Some(*f),
                    ExtOrigin::Extension(_) => None,
                })
                .collect();
            (made.body, of)
        }
    };
    let closed = close(&grown).map_err(SewError::Close)?;
    let tool = closed.solid;
    // What closes the tool (the caps, the extension) lies on the solid's
    // side: in it to add, out of it to remove.
    if grow.is_some() {
        let extra = (0..tool.faces.len()).filter(|&f| of.get(f).copied().flatten().is_none());
        for p in inner_points(&tool, extra, 5) {
            let inside = boolean::point_in_solid(solid, p);
            if inside != Some(add) {
                return Err(SewError::Cap);
            }
        }
    }
    let result = if add {
        boolean::unite(solid, &tool)
    } else {
        boolean::subtract(solid, &tool)
    }
    .map_err(SewError::Boolean)?;
    let BooleanResult::Solid {
        solid: made,
        history,
    } = result
    else {
        return Err(SewError::Empty);
    };
    check_solid(&made).map_err(SewError::InvalidResult)?;
    let history = origins(&history, &|f| of.get(f).copied().flatten())?;
    let (before, after) = (volume(solid), volume(&made));
    let grew = after > before + 1e-9 * before.abs().max(1.0);
    let shrank = after < before - 1e-9 * before.abs().max(1.0);
    if (add && !grew) || (!add && !shrank) {
        return Err(SewError::Empty);
    }
    Ok(Sewn {
        solid: made,
        history,
        added: add,
    })
}
