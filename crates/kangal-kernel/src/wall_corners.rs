// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outer corners of a wall made out of slabs (docs/design/cutting-tools.md,
//! "Corners of a wall"). Two slabs that stand on faces at an angle overlap on
//! the inner side and leave a notch on the outer one. The pieces made here fill
//! it: a mitre up to where the moved faces meet, or a round about the old edge.
//!
//! What a slab leaves open around a vertex are the directions between the
//! normals of its faces: along an edge the wedge between two of them, at a
//! vertex the cone of all. Each is filled by a piece of its own, and they fit
//! together without overlapping.

use crate::boolean::{intersect, BooleanResult, Operand};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::curve::Curve;
use crate::dressup::out_dir;
use crate::fillet::poly::{convex_polyhedron, HalfSpace};
use crate::geom::{Frame, Plane};
use crate::leave_out::is_hollow;
use crate::primitive::make_sphere;
use crate::prism::{prism, FaceTag};
use crate::profile::{find_loops, regions, Curve2};
use crate::revolve::revolve;
use crate::surface::Surface;
use crate::surface_solid::{SlabFace, ThickenError};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::PI;

/// How the outer corners of a wall are closed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WallCorners {
    /// Not at all: every face has its slab and there is a notch between them.
    #[default]
    Open,
    /// The moved faces run on until they meet.
    Mitred,
    /// A round of the wall's thickness about the edge.
    Round,
}

/// A piece of the wall and what made each of its faces.
pub(crate) type Made = (Solid, Vec<SlabFace>);

/// Faces that turn by less than this go over smoothly (radians).
const SMOOTH: f64 = 0.5 * PI / 180.0;
/// Past this turn a mitre runs out too far: the tip stands two thicknesses out.
const LONGEST: f64 = 2.0 * PI / 3.0;
/// A tip farther out than so many thicknesses is not made.
const TIP: f64 = 3.0;
/// The faces of the pieces are numbered from here, after the sides of a slab.
const FIRST: usize = 100;

/// An edge with a notch on one side of the sheet.
struct Notch {
    edge: EdgeId,
    faces: [FaceId; 2],
    /// Out of the sheet to the side of the notch, at the middle of the edge.
    normals: [DVec3; 2],
    /// How far the wall reaches along each.
    thick: [f64; 2],
}

/// The pieces that fill the outer corners of the wall on `sheet` that reaches
/// `offsets` (front, back) from each face.
pub(crate) fn pieces(
    sheet: &Solid,
    offsets: &[[f64; 2]],
    corners: WallCorners,
) -> Result<Vec<Made>, ThickenError> {
    // Those at the vertices first: they join the ones along the edges, and
    // these the slabs, so that no two bodies only touch along an edge.
    let (mut points, mut runs) = (Vec::new(), Vec::new());
    if corners == WallCorners::Open {
        return Ok(points);
    }
    for back in [false, true] {
        let notches = notches(sheet, offsets, back)?;
        for n in &notches {
            runs.extend(along(sheet, n, corners, back)?);
        }
        for v in 0..sheet.vertices.len() {
            points.extend(at_vertex(sheet, v, &notches, offsets, corners, back)?);
        }
    }
    points.extend(runs);
    Ok(points)
}

fn normal(sheet: &Solid, f: FaceId, p: DVec3, back: bool) -> DVec3 {
    let face = &sheet.faces[f];
    let n = face.normal(face.surface.project(p));
    if back {
        -n
    } else {
        n
    }
}

/// The edges with a notch in front of the sheet, or behind it.
fn notches(sheet: &Solid, offsets: &[[f64; 2]], back: bool) -> Result<Vec<Notch>, ThickenError> {
    let mut out = Vec::new();
    for (e, edge) in sheet.edges.iter().enumerate() {
        let [f, g] = sheet.edge_faces(e)[..] else {
            continue;
        };
        if edge.seam || f == g || is_hollow(sheet, e) != back {
            continue;
        }
        let p = edge.eval(0.5 * (edge.t0 + edge.t1));
        let normals = [f, g].map(|f| normal(sheet, f, p, back));
        if normals[0].angle_between(normals[1]) <= SMOOTH {
            continue;
        }
        let thick = [f, g].map(|f| offsets[f][usize::from(back)]);
        if thick.iter().any(|&d| d < -tol::LINEAR) {
            return Err(ThickenError::Corner {
                face: f,
                what: "a wall that begins away from the surface has no closed corners",
            });
        }
        if thick.iter().any(|&d| d > tol::LINEAR) {
            out.push(Notch {
                edge: e,
                faces: [f, g],
                normals,
                thick,
            });
        }
    }
    Ok(out)
}

/// Where the two moved faces meet, from the edge between them.
fn tip([n1, n2]: [DVec3; 2], [d1, d2]: [f64; 2]) -> DVec3 {
    let c = n1.dot(n2);
    ((d1 - d2 * c) * n1 + (d2 - d1 * c) * n2) / (1.0 - c * c)
}

/// Whether the corner between `n` is mitred (`Some(true)`), rounded, or left as
/// a step: two thicknesses have no common round, and too long a tip no use.
fn shape(normals: [DVec3; 2], thick: [f64; 2], corners: WallCorners) -> Option<bool> {
    let even = (thick[0] - thick[1]).abs() <= tol::LINEAR;
    let most = thick[0].max(thick[1]);
    let turn = normals[0].angle_between(normals[1]);
    let short = turn <= LONGEST + 1e-9 && tip(normals, thick).length() <= TIP * most;
    match corners {
        WallCorners::Open => None,
        WallCorners::Round if even => Some(false),
        WallCorners::Mitred if even && !short => Some(false),
        _ => short.then_some(true),
    }
}

/// A face at an edge of `sheet` whose mitre would stand too far out, on the
/// side `back` of the wall.
pub(crate) fn too_sharp(sheet: &Solid, offsets: &[[f64; 2]], back: bool) -> Option<FaceId> {
    (sheet.edges.iter().enumerate()).find_map(|(e, edge)| {
        let [f, g] = sheet.edge_faces(e)[..] else {
            return None;
        };
        if edge.seam || f == g {
            return None;
        }
        let thick = [f, g].map(|f| offsets[f][usize::from(back)]);
        let most = thick[0].abs().max(thick[1].abs());
        let far = (0..=4).any(|k| {
            let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 4.0);
            let normals = [f, g].map(|f| normal(sheet, f, p, back));
            let turn = normals[0].angle_between(normals[1]);
            turn > SMOOTH && (turn > LONGEST + 1e-9 || tip(normals, thick).length() > TIP * most)
        });
        (far && most > tol::LINEAR).then_some(f)
    })
}

/// The piece along the edge of `n`.
fn along(
    sheet: &Solid,
    n: &Notch,
    corners: WallCorners,
    back: bool,
) -> Result<Option<Made>, ThickenError> {
    let Some(mitred) = shape(n.normals, n.thick, corners) else {
        return Ok(None);
    };
    let edge = &sheet.edges[n.edge];
    let refused = |what| ThickenError::Corner {
        face: n.faces[0],
        what,
    };
    // The section stands square to the edge, at its start.
    let (at, plane) = match &edge.curve {
        Curve::Line(_) => {
            let p = edge.eval(edge.t0);
            let along = edge.curve.d1(edge.t0).normalize();
            let x = n.normals[0];
            let plane = Plane {
                origin: p,
                x,
                y: along.cross(x),
            };
            (p, plane)
        }
        Curve::Circle(c) => {
            let p = edge.eval(edge.t0);
            let plane = Plane {
                origin: c.center,
                x: (p - c.center).normalize(),
                y: c.normal(),
            };
            (p, plane)
        }
        _ => {
            return Err(refused(
                "the corner runs along a curve that is no line and no circle",
            ))
        }
    };
    let normals = n.faces.map(|f| normal(sheet, f, at, back));
    if !carried_along(sheet, n, &plane, normals, back) {
        return Err(refused(
            "the angle between the faces changes along their edge",
        ));
    }
    let flat = |v: DVec3| DVec2::new(v.dot(plane.x), v.dot(plane.y));
    let p = flat(at - plane.origin);
    let [a, b] = [0, 1].map(|i| p + flat(normals[i] * n.thick[i]));
    let outline = if mitred {
        vec![p, a, p + flat(tip(normals, n.thick)), b]
    } else {
        vec![p, a, b]
    };
    // What each side is: the skin of the wall on the first face, on the second,
    // or a side.
    let skin = |f: FaceId| match back {
        false => SlabFace::Front { face: f },
        true => SlabFace::Back { face: f },
    };
    let side = |k: usize| SlabFace::Side {
        face: n.faces[0],
        k: FIRST + 4 * n.edge + k,
    };
    let kinds = if mitred {
        [side(0), skin(n.faces[0]), skin(n.faces[1]), side(1)]
    } else {
        [side(0), side(2), side(1), side(1)]
    };
    let mut curves = Vec::new();
    let mut made = Vec::new();
    for (k, &from) in outline.iter().enumerate() {
        let to = outline[(k + 1) % outline.len()];
        if from.distance(to) <= tol::LINEAR {
            continue;
        }
        curves.push(if !mitred && k == 1 {
            let ccw = (a - p).perp_dot(b - p) > 0.0;
            let (start, end) = if ccw { (a, b) } else { (b, a) };
            Curve2::Arc {
                center: p,
                start,
                end,
            }
        } else {
            Curve2::Line { a: from, b: to }
        });
        made.push(kinds[k]);
    }
    let areas = regions(&find_loops(&curves, 10.0 * tol::LINEAR));
    if areas.len() != 1 {
        return Err(refused("the corner has no section"));
    }
    let (solid, tags) = match &edge.curve {
        Curve::Circle(_) => {
            if outline.iter().any(|q| q.x <= 10.0 * tol::LINEAR) {
                return Err(ThickenError::TooThick { face: n.faces[0] });
            }
            let turned = revolve(&plane, &areas, DVec2::ZERO, DVec2::Y, edge.t1 - edge.t0);
            turned.map_err(|_| refused("the corner could not be turned about its axis"))?
        }
        _ => prism(&plane, &areas, 0.0, at.distance(edge.eval(edge.t1))),
    };
    let faces = (tags.iter())
        .map(|t| match t {
            FaceTag::Side { curve } => made[*curve],
            FaceTag::StartCap { .. } | FaceTag::EndCap { .. } => side(3),
        })
        .collect();
    Ok(Some((solid, faces)))
}

/// Whether the normals `at_start` stay the same along the edge, carried straight
/// along a line and turned about the axis of a circle.
fn carried_along(
    sheet: &Solid,
    n: &Notch,
    plane: &Plane,
    at_start: [DVec3; 2],
    back: bool,
) -> bool {
    let edge = &sheet.edges[n.edge];
    (1..=4).all(|k| {
        let p = edge.eval(edge.t0 + (edge.t1 - edge.t0) * f64::from(k) / 4.0);
        (0..2).all(|i| {
            let here = normal(sheet, n.faces[i], p, back);
            let start = at_start[i];
            let same = match edge.curve {
                Curve::Circle(_) => {
                    let out = (p - plane.origin).normalize();
                    out * start.dot(plane.x) + plane.y * start.dot(plane.y)
                }
                _ => start,
            };
            here.distance(same) <= 1e-7
        })
    })
}

/// The piece at vertex `v`, where three or more notches meet.
fn at_vertex(
    sheet: &Solid,
    v: VertexId,
    notches: &[Notch],
    offsets: &[[f64; 2]],
    corners: WallCorners,
    back: bool,
) -> Result<Option<Made>, ThickenError> {
    let ends = |e: EdgeId| [sheet.edges[e].start, sheet.edges[e].end].contains(&v);
    let here: Vec<&Notch> = notches.iter().filter(|n| ends(n.edge)).collect();
    if here.len() < 2 {
        return Ok(None);
    }
    let faces = sheet.vertex_faces(v);
    let refused = |what| ThickenError::Corner {
        face: faces[0],
        what,
    };
    let p = sheet.vertices[v];
    let turn = |e: EdgeId| match sheet.edge_faces(e)[..] {
        [f, g] if f != g => normal(sheet, f, p, back).angle_between(normal(sheet, g, p, back)),
        _ => 0.0,
    };
    let at_v = |e: &EdgeId| ends(*e) && !sheet.edges[*e].seam;
    let all: Vec<EdgeId> = (0..sheet.edges.len()).filter(at_v).collect();
    let border = all.iter().any(|&e| sheet.edge_faces(e).len() == 1);
    // Hollow edges among them: the slabs reach over one another there.
    let mixed = (all.iter()).any(|&e| turn(e) > SMOOTH && !here.iter().any(|n| n.edge == e));
    if mixed {
        return Ok(None);
    }
    if here.len() == 2 {
        // One smooth rim that goes on, or a corner cut open by the border.
        let [a, b] = [here[0], here[1]].map(|n| out_dir(sheet, n.edge, v));
        return if (a + b).length() <= SMOOTH {
            Ok(None)
        } else {
            Err(refused("two edges of the surface meet at an angle there"))
        };
    }
    if border
        || !faces
            .iter()
            .all(|&f| matches!(sheet.faces[f].surface, Surface::Plane(_)))
    {
        return Err(refused(
            "more than two corners meet where the faces are not all flat",
        ));
    }
    let thick = |f: FaceId| offsets[f][usize::from(back)];
    let most = faces.iter().map(|&f| thick(f)).fold(0.0, f64::max);
    let least = faces.iter().map(|&f| thick(f)).fold(most, f64::min);
    // Away from every edge: the cone of the normals.
    let mut cell: Vec<HalfSpace> = (here.iter())
        .map(|n| HalfSpace::through(p, out_dir(sheet, n.edge, v)))
        .collect();
    let cone = cell.len();
    let skins = |reach: &dyn Fn(FaceId) -> f64| -> Vec<HalfSpace> {
        let moved = |&f: &FaceId| {
            let n = normal(sheet, f, p, back);
            HalfSpace::through(p + n * reach(f), n)
        };
        faces.iter().map(moved).collect()
    };
    cell.extend(skins(&thick));
    let inside: DVec3 = faces.iter().map(|&f| normal(sheet, f, p, back)).sum();
    let middle = p + inside.normalize_or_zero() * (0.5 * most);
    let side = |k: usize| SlabFace::Side {
        face: faces[0],
        k: FIRST + 4 * sheet.edges.len() + 8 * v + k.min(7),
    };
    let even = most - least <= tol::LINEAR;
    let every = (here.iter()).all(|n| shape(n.normals, n.thick, corners) == Some(true));
    if every {
        let made = convex_polyhedron(&cell, middle, 4.0 * TIP * most);
        let short = |s: &Solid| (s.vertices.iter()).all(|q| q.distance(p) <= TIP * most);
        if let Some((solid, planes)) = made.filter(|(s, _)| short(s)) {
            let faces = (planes.iter())
                .map(|&k| match (k.checked_sub(cone), back) {
                    (None, _) => side(k),
                    (Some(f), false) => SlabFace::Front { face: faces[f] },
                    (Some(f), true) => SlabFace::Back { face: faces[f] },
                })
                .collect();
            return Ok(Some((solid, faces)));
        }
    }
    if !even {
        return Err(refused(
            "walls of different thickness do not meet in a point there",
        ));
    }
    // A ball about the vertex, as far as the cone reaches.
    let failed = || refused("the round at the vertex could not be made");
    let mut wide: Vec<HalfSpace> = cell[..cone].to_vec();
    wide.extend(skins(&|_| 2.0 * most));
    let (cell, _) = convex_polyhedron(&wide, middle, 100.0 * most).ok_or_else(failed)?;
    let frame = Frame {
        origin: p,
        ..Frame::WORLD
    };
    let ball = make_sphere(&frame, most).map_err(|_| failed())?;
    let made = intersect(&cell, &ball).map_err(ThickenError::Boolean)?;
    let BooleanResult::Solid { solid, history } = made else {
        return Err(failed());
    };
    let faces = (history.faces.iter())
        .map(|h| match h.source.operand {
            Operand::A => side(h.source.face),
            Operand::B => side(7),
        })
        .collect();
    Ok(Some((solid, faces)))
}
