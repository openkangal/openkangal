// SPDX-License-Identifier: AGPL-3.0-or-later
//! A raised area inside an outline on a face: the inside moved off the face
//! by a height, with a soft edge that leaves the face and reaches the height
//! without a jump in slope or bend (docs/design/ducts-and-edits.md §4). The
//! change begins on a line that lies anywhere over the face's net, so the old
//! face is trimmed along the outline and two new sorts of face put in: an
//! edge band with parameters of its own, along the outline and square to it,
//! and the middle.

use super::carry::soft;
use super::local::surface_by;
use super::DeformError;
use crate::body::assign_shells;
use crate::brep::{CoEdge, Face, FaceId, Solid};
use crate::check::{check_body, Defect};
use crate::curve_on_surface::support::{Reach, Support};
use crate::gsd_ops::{offset_sheet, FaceOffset};
use crate::gsd_surface::{chain, grid_sheet, Chain, SurfError};
use crate::tol;
use crate::unroll::side::Side;
use crate::wireframe::Piece;
use glam::{DVec2, DVec3};
use std::fmt;

/// The outline lies on its face within this (mm).
const ON: f64 = 1e-3;
/// Places round the outline that are looked at.
const ROUND: usize = 96;

/// Why an area cannot be raised.
#[derive(Clone, Debug, PartialEq)]
pub enum RaiseError {
    /// The height or the width is not a number, or the width not above 0.
    BadValue,
    /// The outline is not one closed run of curves.
    Open,
    /// The outline has a corner at this place.
    Corner {
        at: DVec3,
    },
    /// It does not lie on one face, or runs over its border.
    Off {
        at: DVec3,
    },
    /// An opening of the face lies inside.
    Opening,
    /// There is room for a soft edge of about this width only (mm).
    Room {
        width: f64,
    },
    /// The middle cannot be moved by the height.
    Middle,
    Fit(DeformError),
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for RaiseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            RaiseError::BadValue => write!(f, "a value cannot be used"),
            RaiseError::Open => write!(f, "the outline is not one closed run"),
            RaiseError::Corner { at } => write!(f, "the outline has a corner at {at:.3}"),
            RaiseError::Off { at } => write!(f, "the outline leaves the face at {at:.3}"),
            RaiseError::Opening => write!(f, "an opening of the face lies inside"),
            RaiseError::Room { width } => write!(f, "room for an edge of {width:.3} mm only"),
            RaiseError::Middle => write!(f, "the middle cannot be moved so far"),
            RaiseError::Fit(e) => write!(f, "{e}"),
            RaiseError::InvalidResult(d) => write!(f, "{}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for RaiseError {}

/// The outline with the inside of the area on its left.
struct Outline {
    /// By its length, from 0 to 1.
    line: Side,
    support: Support,
}

impl Outline {
    /// The place `x` inside of `s` along the face, the face's normal there
    /// and the direction the outline runs in, carried there.
    fn inside(&self, s: f64, x: f64) -> Option<(DVec3, DVec3, DVec3)> {
        let (p, t) = self.line.at(s);
        let (spot, way) = self.support.beside(p, t, 1.0, ON)?;
        let (spot, way) = self.support.walk(spot, way, Reach::Along(x))?;
        Some((spot.point, spot.normal, way.cross(spot.normal)))
    }

    /// Is there room for a soft edge `width` wide? The lines square to the
    /// outline must not cross each other before its inner border.
    fn has_room(&self, width: f64) -> bool {
        let s = |k: usize| k as f64 / ROUND as f64;
        let inner: Option<Vec<_>> = (0..ROUND).map(|k| self.inside(s(k), width)).collect();
        let Some(inner) = inner else { return false };
        let outer: Vec<DVec3> = (0..ROUND).map(|k| self.line.at(s(k)).0).collect();
        (0..ROUND).all(|k| {
            let (p, _, along) = inner[k];
            let next = inner[(k + 1) % ROUND].0;
            let own = p.distance(outer[k]);
            (next - p).dot(along) > 0.0 && outer.iter().all(|q| q.distance(p) >= 0.98 * own)
        })
    }
}

/// `sheet` with the area inside `outline`, a closed run of curves on one of
/// its faces, moved off that face by `height` (against its normal below 0);
/// the edge comes up softly over `width`.
pub fn raised(
    sheet: &Solid,
    outline: &[Piece],
    height: f64,
    width: f64,
) -> Result<Solid, RaiseError> {
    if !(height.is_finite() && height.abs() > tol::LINEAR) || !(width.is_finite() && width > ON) {
        return Err(RaiseError::BadValue);
    }
    let run = chain(outline).map_err(|e| match e {
        SurfError::NotChained => RaiseError::Open,
        _ => RaiseError::BadValue,
    })?;
    if !run.closed {
        return Err(RaiseError::Open);
    }
    let n = run.curves.len();
    for k in 0..n {
        let (a, b) = (&run.curves[k], &run.curves[(k + 1) % n]);
        if a.end_tangent().angle_between(b.start_tangent()) > crate::bspline::TANGENT_BREAK {
            return Err(RaiseError::Corner { at: a.end() });
        }
    }
    let face = home(sheet, &run)?;
    let line = set_out(sheet, face, run)?;
    if !line.has_room(width) {
        let (mut lo, mut hi) = (0.0, width);
        for _ in 0..10 {
            let mid = 0.5 * (lo + hi);
            if line.has_room(mid) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        return Err(RaiseError::Room { width: lo });
    }
    let missed = std::cell::Cell::new(false);
    let place = |sx: DVec2| match line.inside(sx.x, sx.y * width) {
        Some((p, normal, _)) => p + normal * (height * soft(sx.y)),
        None => {
            missed.set(true);
            DVec3::NAN
        }
    };
    let steps = |n: usize| (0..=n).map(|k| k as f64 / n as f64).collect();
    let nodes = [steps(16), steps(8)];
    let band = surface_by(&place, nodes, [true, false]).map_err(|e| {
        if missed.get() {
            RaiseError::Off {
                at: line.line.at(0.0).0,
            }
        } else {
            RaiseError::Fit(e)
        }
    })?;
    let band = grid_sheet(&[vec![band]], true, false).map_err(|_| RaiseError::Middle)?;
    put_in(sheet, face, &band, height)
}

/// The one face the whole outline lies on.
fn home(sheet: &Solid, run: &Chain) -> Result<FaceId, RaiseError> {
    let places: Vec<DVec3> = (run.curves.iter())
        .flat_map(|c| {
            let [a, b] = c.domain();
            (0..16).map(move |k| c.eval(a + (b - a) * f64::from(k) / 16.0))
        })
        .collect();
    let mut far = places[0];
    for f in 0..sheet.faces.len() {
        let Ok(support) = Support::faces([(sheet, f)]) else {
            continue;
        };
        match places.iter().find(|p| !support.holds(**p, ON)) {
            None => return Ok(f),
            Some(p) => far = *p,
        }
    }
    Err(RaiseError::Off { at: far })
}

/// The outline turned so that what it encloses lies on its left, with no
/// opening of the face inside.
fn set_out(sheet: &Solid, face: FaceId, run: Chain) -> Result<Outline, RaiseError> {
    let support =
        Support::faces([(sheet, face)]).map_err(|_| RaiseError::Off { at: run.start() })?;
    let normal = (run.curves.iter())
        .filter_map(|c| support.nearest(c.start()))
        .map(|s| s.normal)
        .sum::<DVec3>();
    let around = run.area();
    // Seen from where its own plane faces, on the side of the face's normal.
    let up = if around.dot(normal) < 0.0 {
        -around
    } else {
        around
    }
    .try_normalize()
    .ok_or(RaiseError::Open)?;
    let run = if around.dot(normal) < 0.0 {
        run.reversed()
    } else {
        run
    };
    let line = Side::new(&run).map_err(|_| RaiseError::Open)?;
    let x = up.any_orthonormal_vector();
    let y = up.cross(x);
    let flat = |p: DVec3| DVec2::new(p.dot(x), p.dot(y));
    let ring: Vec<DVec2> = (0..ROUND)
        .map(|k| flat(line.at(k as f64 / ROUND as f64).0))
        .collect();
    let holds = |p: DVec2| {
        let mut odd = false;
        for (k, a) in ring.iter().enumerate() {
            let b = ring[(k + 1) % ring.len()];
            if (a.y > p.y) != (b.y > p.y) && p.x < a.x + (b.x - a.x) * (p.y - a.y) / (b.y - a.y) {
                odd = !odd;
            }
        }
        odd
    };
    for ends in sheet.faces[face].loops.iter().skip(1) {
        let starts = ends
            .iter()
            .map(|c| sheet.vertices[sheet.edges[c.edge].start]);
        if starts.map(flat).any(holds) {
            return Err(RaiseError::Opening);
        }
    }
    Ok(Outline { line, support })
}

/// The band and the middle set into the face.
fn put_in(sheet: &Solid, face: FaceId, band: &Solid, height: f64) -> Result<Solid, RaiseError> {
    let mut alone = crate::body::extract_faces(sheet, &[face])
        .map_err(|_| RaiseError::Middle)?
        .sheet;
    let moved = offset_sheet(&alone, &[FaceOffset::Constant(height)], None);
    alone = moved.map_err(|_| RaiseError::Middle)?.sheet;
    let middle = alone.faces.first().ok_or(RaiseError::Middle)?;
    let mut out = sheet.clone();
    let (v0, e0) = (out.vertices.len(), out.edges.len());
    out.vertices.extend(&band.vertices);
    for e in &band.edges {
        let mut e = e.clone();
        e.start += v0;
        e.end += v0;
        out.edges.push(e);
    }
    let mut uses = vec![Vec::new(); band.edges.len()];
    for f in &band.faces {
        let mut f = f.clone();
        for c in f.loops.iter_mut().flatten() {
            uses[c.edge].push(c.reversed);
            c.edge += e0;
        }
        out.faces.push(f);
    }
    // The free edges: the outline is run along by the band, its inner border
    // against.
    let ring = |against: bool| -> Vec<CoEdge> {
        let mut free: Vec<usize> = (0..uses.len()).filter(|&e| uses[e] == [against]).collect();
        let edges = &band.edges;
        let mut out = Vec::new();
        let mut at = None;
        while let Some(k) = free.iter().position(|&e| {
            at.is_none_or(|v| {
                v == if against {
                    edges[e].start
                } else {
                    edges[e].end
                }
            })
        }) {
            let e = free.remove(k);
            // What lies beside runs the other way than the band.
            out.push(if against {
                at = Some(edges[e].end);
                CoEdge::fwd(e + e0)
            } else {
                at = Some(edges[e].start);
                CoEdge::rev(e + e0)
            });
        }
        out
    };
    out.faces[face].loops.push(ring(false));
    out.faces.push(Face {
        surface: middle.surface.clone(),
        reversed: middle.reversed,
        loops: vec![ring(true)],
    });
    assign_shells(&mut out);
    check_body(&out).map_err(RaiseError::InvalidResult)?;
    Ok(out)
}

#[cfg(test)]
#[path = "raised_tests.rs"]
mod tests;
