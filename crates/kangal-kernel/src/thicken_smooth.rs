// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tangent continuous sheet made into a solid between its two offsets
//! (docs/design/cutting-tools.md, "Thick Surface"): the sheet moved in front
//! and behind with its topology kept ([`offset_sheet`]), and a wall along every
//! free edge, ruled between the edge's two offsets. Neighbours share the
//! offsets of their common edge, so nothing is united: the slabs of two halves
//! of a tube touch along their whole length, which no boolean can decide.
//!
//! [`thicken_mitred`] does the same with a sheet that has sharp edges and
//! faces of any form: moved, its faces run on to where they meet.

use crate::brep::{CoEdge, Edge, EdgeId, FaceId, Lump, Solid};
use crate::bspline::{coons, BsplineCurve};
use crate::check::{check_solid, check_solid_deep};
use crate::curve::{Curve, Line};
use crate::geom::Plane;
use crate::gsd_ops::{offset_sheet, FaceOffset, Rail, SheetOffsetError};
use crate::shell::offset::defect_faces;
use crate::shell::{offset_corners, OffsetError};
use crate::surface::Surface;
use crate::surface_solid::{SlabFace, ThickenError, Thickened};
use crate::tol;
use crate::wall_corners;
use glam::DVec3;
use std::sync::Arc;

/// Samples of an edge that say whether its wall is flat.
const FLAT_SAMPLES: usize = 16;

/// `sheet` thickened by `front` along its normals and `back` against them.
/// Sheets with sharp edges, and those a face of which has no offset, are
/// [`ThickenError::Unsupported`].
pub(crate) fn thicken_smooth(
    sheet: &Solid,
    front: f64,
    back: f64,
) -> Result<Thickened, ThickenError> {
    between(sheet, moved(sheet, front)?, moved(sheet, -back)?)
}

/// `sheet` between its two offsets, each face by its own `offsets` (front,
/// back) and the sides of every corner run on to where they meet. Refused
/// where a corner is so sharp that its tip would stand too far out, and where
/// the wall runs into itself.
pub(crate) fn thicken_mitred(
    sheet: &Solid,
    offsets: &[[f64; 2]],
) -> Result<Thickened, ThickenError> {
    for back in [false, true] {
        if let Some(face) = wall_corners::too_sharp(sheet, offsets, back) {
            return Err(ThickenError::Corner {
                face,
                what: "the faces meet at so sharp an angle that a mitre would stand far out",
            });
        }
    }
    let side = |sign: f64, k: usize| {
        let by: Vec<f64> = offsets.iter().map(|o| sign * o[k]).collect();
        offset_corners(sheet, &by).map_err(|e| match e {
            OffsetError::Curvature { face, .. } => ThickenError::TooThick { face },
            OffsetError::UnsupportedSurface { face, .. } => ThickenError::Unsupported { face },
            OffsetError::DoesNotFit { faces } => ThickenError::DoesNotFit { faces },
            OffsetError::TangentFaces { faces, .. } => ThickenError::Corner {
                face: faces[0],
                what: "two thicknesses meet where the faces go over smoothly",
            },
            OffsetError::Vertex { faces, .. } => ThickenError::Corner {
                face: faces.first().copied().unwrap_or(0),
                what: "the moved faces do not meet in a point there",
            },
            OffsetError::Edge { faces, what, .. } => ThickenError::Corner {
                face: faces[0],
                what,
            },
            OffsetError::ShortEdge { faces, .. } => ThickenError::Corner {
                face: faces[0],
                what: "an edge of the surface is too short to be moved",
            },
        })
    };
    let made = between(sheet, side(1.0, 0)?, side(-1.0, 1)?)?;
    check_solid_deep(&made.solid).map_err(|d| ThickenError::DoesNotFit {
        faces: named(&made, &defect_faces(&made.solid, &d)),
    })?;
    Ok(made)
}

/// The faces of the sheet that made the faces `of` the wall.
fn named(made: &Thickened, of: &[FaceId]) -> Vec<FaceId> {
    let mut out: Vec<FaceId> = (of.iter())
        .map(|&f| match made.faces[f] {
            SlabFace::Front { face } | SlabFace::Back { face } | SlabFace::Side { face, .. } => {
                face
            }
        })
        .collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The solid between `top` and `bottom`, both with the topology of `sheet`.
fn between(sheet: &Solid, top: Solid, bottom: Solid) -> Result<Thickened, ThickenError> {
    let (nv, ne, nf) = (sheet.vertices.len(), sheet.edges.len(), sheet.faces.len());
    // The two offsets in one body: what was number `k` in the sheet is `k`
    // in front and `k` past the sheet's count behind.
    let mut s = Solid {
        vertices: top.vertices,
        edges: top.edges,
        faces: top.faces,
        ..Solid::default()
    };
    s.vertices.extend(bottom.vertices);
    s.edges.extend(bottom.edges.into_iter().map(|e| Edge {
        start: e.start + nv,
        end: e.end + nv,
        ..e
    }));
    for mut face in bottom.faces {
        for ce in face.loops.iter_mut().flatten() {
            ce.edge += ne;
        }
        face.invert();
        s.faces.push(face);
    }
    let mut tags: Vec<SlabFace> = (0..nf).map(|face| SlabFace::Front { face }).collect();
    tags.extend((0..nf).map(|face| SlabFace::Back { face }));

    let mut uses = vec![0usize; ne];
    for ce in sheet.faces.iter().flat_map(|f| f.loops.iter().flatten()) {
        uses[ce.edge] += 1;
    }
    // The line from each boundary vertex in front to the one behind.
    let mut posts: Vec<Option<EdgeId>> = vec![None; nv];
    let mut piece = pieces(sheet);
    for (f, face) in sheet.faces.iter().enumerate() {
        for (k, ce) in face.loops.iter().flatten().enumerate() {
            if uses[ce.edge] != 1 {
                continue;
            }
            let unsupported = ThickenError::Unsupported { face: f };
            wall(sheet, &mut s, &mut posts, f, *ce).ok_or(unsupported)?;
            tags.push(SlabFace::Side { face: f, k });
            piece.push(piece[f]);
        }
    }
    lumps(sheet, &mut s, &piece);
    check_solid(&s).map_err(|_| ThickenError::Unsupported { face: 0 })?;
    Ok(Thickened {
        solid: s,
        faces: tags,
    })
}

/// The sheet moved by `d` along its normals, every face, edge and vertex
/// with its number.
fn moved(sheet: &Solid, d: f64) -> Result<Solid, ThickenError> {
    if d.abs() <= tol::LINEAR {
        return Ok(sheet.clone());
    }
    let offsets = vec![FaceOffset::Constant(d); sheet.faces.len()];
    match offset_sheet(sheet, &offsets, None) {
        Ok(made) => Ok(made.sheet),
        Err(SheetOffsetError::Curvature { face, .. }) => Err(ThickenError::TooThick { face }),
        Err(SheetOffsetError::Unsupported { face, .. }) => Err(ThickenError::Unsupported { face }),
        Err(_) => Err(ThickenError::Unsupported { face: 0 }),
    }
}

/// The wall along the free edge that `ce` of face `f` runs along: its loop
/// runs against the face's in front, with it behind. `None` when it cannot
/// be made.
fn wall(
    sheet: &Solid,
    s: &mut Solid,
    posts: &mut [Option<EdgeId>],
    f: FaceId,
    ce: CoEdge,
) -> Option<FaceId> {
    let (nv, ne) = (sheet.vertices.len(), sheet.edges.len());
    let edge = &sheet.edges[ce.edge];
    let (above, below) = (s.edges[ce.edge].clone(), s.edges[ce.edge + ne].clone());
    // Out of the sheet, across the edge.
    let middle = 0.5 * (edge.t0 + edge.t1);
    let (p, along) = (edge.eval(middle), edge.curve.d1(middle));
    let along = if ce.reversed { -along } else { along };
    let face = &sheet.faces[f];
    let out = along.cross(face.normal(face.surface.project(p)));

    let run = |edge, reversed| CoEdge { edge, reversed };
    let flat = flat_between(&above, &below, out);
    let loops = if edge.start == edge.end && flat.is_some() {
        // A closed edge: a ring, its larger rim outside.
        let rims = [
            vec![run(ce.edge, !ce.reversed)],
            vec![run(ce.edge + ne, ce.reversed)],
        ];
        let [a, b] = rims;
        if length(&above) >= length(&below) {
            vec![a, b]
        } else {
            vec![b, a]
        }
    } else {
        // A closed edge has one post, the seam of the wall around it.
        let mut post = |v: usize| -> EdgeId {
            *posts[v].get_or_insert_with(|| {
                let (a, b) = (s.vertices[v], s.vertices[v + nv]);
                let line = Curve::Line(Line::through(a, b));
                s.add_edge(line, [0.0, a.distance(b)], v, v + nv, edge.is_closed())
            })
        };
        let (start, end) = (post(edge.start), post(edge.end));
        vec![if ce.reversed {
            vec![
                run(ce.edge, false),
                run(end, false),
                run(ce.edge + ne, true),
                run(start, true),
            ]
        } else {
            vec![
                run(ce.edge, true),
                run(start, false),
                run(ce.edge + ne, false),
                run(end, true),
            ]
        }]
    };
    let surface = match flat {
        Some(plane) => Surface::Plane(plane),
        None => ruled(&above, &below, &face.surface)?,
    };
    let at = surface.project(0.5 * (above.eval(middle_of(&above)) + below.eval(middle_of(&below))));
    let reversed = surface.normal(at).dot(out) < 0.0;
    Some(s.add_face(surface, reversed, loops))
}

pub(crate) fn middle_of(e: &Edge) -> f64 {
    0.5 * (e.t0 + e.t1)
}

/// Points along the edge.
fn points(e: &Edge) -> impl Iterator<Item = DVec3> + '_ {
    (0..=FLAT_SAMPLES).map(|k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / FLAT_SAMPLES as f64))
}

pub(crate) fn length(e: &Edge) -> f64 {
    let p: Vec<DVec3> = points(e).collect();
    p.windows(2).map(|w| w[0].distance(w[1])).sum()
}

/// The plane both edges lie in, its normal on the side of `out`.
pub(crate) fn flat_between(a: &Edge, b: &Edge, out: DVec3) -> Option<Plane> {
    // The area vector of the strip between them (the sum of the crossed
    // diagonals of its cells).
    let (above, below): (Vec<DVec3>, Vec<DVec3>) = (points(a).collect(), points(b).collect());
    let area: DVec3 = (above.windows(2).zip(below.windows(2)))
        .map(|(u, w)| (w[1] - u[0]).cross(w[0] - u[1]))
        .sum();
    let normal = area.normalize_or_zero() * area.dot(out).signum();
    let origin = above[FLAT_SAMPLES / 2];
    let x = (below[FLAT_SAMPLES / 2] - origin).reject_from(normal);
    let x = x.normalize_or_zero();
    let near = |p: &DVec3| (p - origin).dot(normal).abs() <= 0.5 * tol::LINEAR;
    if x == DVec3::ZERO || !above.iter().chain(&below).all(near) {
        return None;
    }
    Some(Plane {
        origin,
        x,
        y: normal.cross(x),
    })
}

/// The surface ruled between the two offsets of a free edge of a face on
/// `surface`: between the points that lie on one normal of it.
pub(crate) fn ruled(a: &Edge, b: &Edge, surface: &Surface) -> Option<Surface> {
    let [above, below] = [a, b].map(|e| Rail::new(e, &[surface])?.spline());
    let (above, below) = (above?, below?);
    let post = |p, q| BsplineCurve::line_segment(p, q, 0.0, 1.0).ok();
    let (start, end) = (
        post(above.start(), below.start())?,
        post(above.end(), below.end())?,
    );
    let mut made = coons(&above, &below, &start, &end).ok()?;
    if a.is_closed() {
        made = made.closed_in_u().ok()?;
    }
    Some(Surface::Bspline(Arc::new(made)))
}

/// The connected piece of every face of the sheet, numbered from 0: once for
/// the faces in front, once for those behind.
fn pieces(sheet: &Solid) -> Vec<usize> {
    let mut of = vec![0; sheet.faces.len()];
    for (k, shell) in sheet.shells.iter().enumerate() {
        for &f in &shell.faces {
            of[f] = k;
        }
    }
    of.extend_from_within(..);
    of
}

/// The shells of the solid and its lumps, one for every piece of the sheet
/// (`piece[f]`: that of face `f`). A closed piece makes two shells, the
/// larger one outside.
fn lumps(sheet: &Solid, s: &mut Solid, piece: &[usize]) {
    crate::body::assign_shells(s);
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); sheet.shells.len()];
    for (k, shell) in s.shells.iter().enumerate() {
        if let Some(&f) = shell.faces.first() {
            of[piece[f]].push(k);
        }
    }
    let size = |k: usize| {
        let ends = (s.shells[k].faces.iter())
            .flat_map(|&f| s.faces[f].loops.iter().flatten())
            .flat_map(|ce| points(&s.edges[ce.edge]));
        let (lo, hi) = ends.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        (hi - lo).length_squared()
    };
    for shells in &mut of {
        if shells.len() > 1 {
            shells.sort_by(|&a, &b| size(b).total_cmp(&size(a)));
        }
    }
    s.lumps = (of.into_iter().filter(|shells| !shells.is_empty()))
        .map(|shells| Lump { shells })
        .collect();
}
