// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tritangent Fillet: a face removed and
//! replaced by a round that touches it and two faces to keep. The radius is
//! not given: it follows from the faces (docs/design/fillet-variable.md §7).
//!
//! Supported: three planes that one cylinder touches, i.e. planes with one
//! common direction: the sides of a rib or a wall, parallel or drafted, and
//! its top, square to them or not. The round is a part of a cylinder. It is
//! made with a tool solid and a boolean: a prism over the top whose section
//! lies between the sides above the round.

use super::{FilletError, FilletFace, Filleted};
use crate::boolean::{subtract, BooleanResult, Operand};
use crate::brep::{FaceId, Solid};
use crate::check::check_solid;
use crate::geom::Plane;
use crate::prism::{prism, FaceTag};
use crate::profile::{Loop, LoopKind, Region, Seg};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};

/// The outward normal and a point of planar face `f`.
fn plane_of(solid: &Solid, f: FaceId) -> Option<(DVec3, DVec3)> {
    let face = solid.faces.get(f)?;
    let Surface::Plane(p) = &face.surface else {
        return None;
    };
    let n = p.normal();
    Some((if face.reversed { -n } else { n }, p.origin))
}

/// The vertices of face `f`, each once.
fn face_points(solid: &Solid, f: FaceId) -> Vec<DVec3> {
    let mut vs: Vec<usize> = solid.faces[f]
        .loops
        .iter()
        .flatten()
        .flat_map(|ce| [solid.edges[ce.edge].start, solid.edges[ce.edge].end])
        .collect();
    vs.sort_unstable();
    vs.dedup();
    vs.into_iter().map(|v| solid.vertices[v]).collect()
}

/// Whether faces `a` and `b` share an edge.
fn adjacent(solid: &Solid, a: FaceId, b: FaceId) -> bool {
    solid.faces[a]
        .loops
        .iter()
        .flatten()
        .any(|ce| solid.edge_faces(ce.edge).contains(&b))
}

/// The circle touching the two `sides` (outward normal and distance) and the
/// line `y = top` from inside: its centre and radius; `None` when no such
/// circle lies between them.
fn inscribed([(a, da), (b, db)]: [(DVec2, f64); 2], top: f64) -> Option<(DVec2, f64)> {
    // n · c + r is a line's distance; the top gives c.y = top - r.
    let (ax, ar, ad) = (a.x, 1.0 - a.y, da - a.y * top);
    let (bx, br, bd) = (b.x, 1.0 - b.y, db - b.y * top);
    let det = ax * br - bx * ar;
    if ax <= 0.0 || bx >= 0.0 || det <= 0.0 {
        return None;
    }
    let r = (ax * bd - bx * ad) / det;
    let cx = (ad * br - bd * ar) / det;
    (r > 10.0 * tol::LINEAR).then_some((DVec2::new(cx, top - r), r))
}

/// Where the lines touching a circle of radius `r` about the origin with the
/// normals `sides` are a radius above it, or half way to where they meet.
fn above(sides: [DVec2; 2], r: f64) -> Option<[DVec2; 2]> {
    let at = |n: DVec2, y: f64| DVec2::new((r - n.y * y) / n.x, y);
    let gap = |y: f64| at(sides[0], y).x - at(sides[1], y).x;
    let (low, high) = (gap(r), gap(2.0 * r));
    if low <= tol::LINEAR {
        return None;
    }
    // Where the gap would close, in radii above the round's top.
    let meet = if high < low {
        low / (low - high)
    } else {
        f64::INFINITY
    };
    let y = r * (1.0 + (0.5 * meet).min(1.0));
    Some(sides.map(|n| at(n, y)))
}

/// How far the round goes along `t`: over the face to remove, and past a free
/// end as far as the end face leans out under it.
fn reach(solid: &Solid, removed: FaceId, t: DVec3) -> [f64; 2] {
    let spread = |f: FaceId| {
        face_points(solid, f)
            .iter()
            .map(|p| p.dot(t))
            .fold([f64::INFINITY, f64::NEG_INFINITY], |[a, b], x| {
                [a.min(x), b.max(x)]
            })
    };
    let own = spread(removed);
    let mut out = own;
    for ce in solid.faces[removed].loops.iter().flatten() {
        let e = &solid.edges[ce.edge];
        let p = e.eval(0.5 * (e.t0 + e.t1));
        for f in solid
            .edge_faces(ce.edge)
            .into_iter()
            .filter(|&f| f != removed)
        {
            let face = &solid.faces[f];
            let lean = face.normal(face.surface.project(p)).dot(t);
            let [a, b] = spread(f);
            if lean < -1e-9 && (p.dot(t) - own[0]).abs() <= tol::LINEAR {
                out[0] = out[0].min(a);
            } else if lean > 1e-9 && (p.dot(t) - own[1]).abs() <= tol::LINEAR {
                out[1] = out[1].max(b);
            }
        }
    }
    out
}

/// Removes face `removed` of `solid` and rounds over it, tangent to `keep`
/// (the two faces to keep) and to the removed face's plane. The result's
/// round face is [`FilletFace::Fillet`] with `edge` the first edge between
/// `keep[0]` and the removed face (and the edges to `keep[1]` in `merged`).
pub fn fillet_tritangent(
    solid: &Solid,
    keep: [FaceId; 2],
    removed: FaceId,
) -> Result<Filleted, FilletError> {
    crate::diag::refused(
        module_path!(),
        "fillet_tritangent",
        tritangent_in(solid, keep, removed),
    )
}

fn tritangent_in(
    solid: &Solid,
    keep: [FaceId; 2],
    removed: FaceId,
) -> Result<Filleted, FilletError> {
    check_solid(solid).map_err(FilletError::InvalidInput)?;
    let faces = vec![keep[0], keep[1], removed];
    let refuse = |what: &'static str| FilletError::Unsupported {
        edge: usize::MAX,
        faces: faces.clone(),
        what,
    };
    if keep[0] == keep[1] || keep.contains(&removed) {
        return Err(refuse(
            "the faces to keep and the face to remove must be three faces",
        ));
    }
    let (Some((na, oa)), Some((nb, ob)), Some((nr, or))) = (
        plane_of(solid, keep[0]),
        plane_of(solid, keep[1]),
        plane_of(solid, removed),
    ) else {
        return Err(refuse("a tritangent fillet needs planar faces yet"));
    };
    let along = na.cross(nr).try_normalize();
    let Some(t) = along.filter(|t| nb.dot(*t).abs() <= 1e-9) else {
        return Err(refuse(
            "the three faces must run in one direction, along which the round goes: a face turned away from the others in it needs a round of changing radius",
        ));
    };
    for k in keep {
        if !adjacent(solid, k, removed) {
            return Err(refuse("the face to remove must touch both faces to keep"));
        }
    }
    // The section in the plane square to that direction, `y` out of the
    // removed face.
    let y = nr;
    let t = if na.dot(y.cross(t)) > 0.0 { t } else { -t };
    let x = y.cross(t);
    let flat = |v: DVec3| DVec2::new(v.dot(x), v.dot(y));
    let sides = [(flat(na), oa.dot(na)), (flat(nb), ob.dot(nb))];
    let Some((centre, r)) = inscribed(sides, or.dot(y)) else {
        return Err(refuse(
            "the faces to keep must face away from each other with material between them",
        ));
    };
    let pts = face_points(solid, removed);
    let off = |p: DVec3| {
        let from = |(n, d): (DVec2, f64)| (flat(p).dot(n) - d).abs();
        from(sides[0]).min(from(sides[1]))
    };
    if pts.iter().any(|&p| off(p) > tol::LINEAR) {
        return Err(refuse(
            "the face to remove must reach from one face to keep to the other",
        ));
    }
    let [t0, t1] = reach(solid, removed, t);
    if t1 - t0 <= 10.0 * tol::LINEAR {
        return Err(refuse("the face to remove is too short"));
    }
    // The faces to keep reach down to where the round touches them.
    for (k, (n, _)) in keep.into_iter().zip(sides) {
        let depth = face_points(solid, k)
            .iter()
            .map(|&q| (or - q).dot(nr))
            .fold(0.0f64, f64::max);
        if depth < r * (1.0 - n.y) - tol::LINEAR {
            return Err(FilletError::DoesNotFit { faces: vec![k] });
        }
    }
    let plane = Plane {
        origin: x * centre.x + y * centre.y,
        x,
        y,
    };
    let Some([a, b]) = above(sides.map(|s| s.0), r) else {
        return Err(refuse(
            "the faces to keep run together above the face to remove",
        ));
    };
    let mut lp = Loop {
        points: vec![sides[0].0 * r, a, b, sides[1].0 * r],
        kind: LoopKind::Chain,
        src: vec![0, 1, 2, 3],
        segs: vec![
            Seg::Line,
            Seg::Line,
            Seg::Line,
            Seg::Arc {
                center: DVec2::ZERO,
                radius: r,
                ccw: false,
            },
        ],
    };
    if lp.exact_area() < 0.0 {
        lp = lp.reversed();
    }
    let region = Region {
        outer: lp,
        holes: Vec::new(),
    };
    let (tool, tags) = prism(&plane, &[region], t0, t1);
    let not_built = || refuse("the round could not be cut into the body");
    let res = subtract(solid, &tool).map_err(FilletError::Boolean)?;
    let BooleanResult::Solid {
        solid: out,
        history,
    } = res
    else {
        return Err(not_built());
    };
    // The edges the round replaces, for the name of its face.
    let edges_to = |k: FaceId| -> Vec<usize> {
        solid.faces[removed]
            .loops
            .iter()
            .flatten()
            .map(|ce| ce.edge)
            .filter(|&e| solid.edge_faces(e).contains(&k))
            .collect()
    };
    let (ea, eb) = (edges_to(keep[0]), edges_to(keep[1]));
    let Some(&first) = ea.first() else {
        return Err(not_built());
    };
    let merged: Vec<usize> = ea[1..].iter().chain(&eb).copied().collect();
    let mut result = Vec::new();
    let mut rounds = 0;
    for h in &history.faces {
        match h.source.operand {
            Operand::A => {
                if h.source.face == removed {
                    return Err(FilletError::DoesNotFit {
                        faces: vec![removed],
                    });
                }
                let near = adjacent(solid, h.source.face, removed);
                result.push(FilletFace::Input {
                    face: h.source.face,
                    modified: near || h.split,
                });
            }
            Operand::B => match tags.get(h.source.face) {
                Some(FaceTag::Side { curve: 3 }) => {
                    rounds += 1;
                    result.push(FilletFace::Fillet {
                        edge: first,
                        merged: merged.clone(),
                    });
                }
                // Any other face of the tool in the result: it cut beyond
                // the round (something stands in the way).
                _ => {
                    return Err(FilletError::DoesNotFit {
                        faces: vec![keep[0], keep[1], removed],
                    })
                }
            },
        }
    }
    if rounds != 1 {
        return Err(FilletError::DoesNotFit {
            faces: vec![keep[0], keep[1], removed],
        });
    }
    check_solid(&out).map_err(FilletError::InvalidResult)?;
    let mut edges = ea;
    edges.extend(eb);
    Ok(Filleted {
        solid: out,
        faces: result,
        edges,
    })
}
