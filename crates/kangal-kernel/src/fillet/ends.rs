// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a filleted straight edge ends at a vertex that is not a plain corner
//! of three planes (docs/design/fillet-corners.md §2, §3).
//!
//! Two cases are recognised:
//!
//! - **Earlier fillets** (`End::Virtual`): the faces at the vertex besides
//!   the edge's own two planes are fillet cylinders of the same radius and
//!   convexity made by an earlier fillet (a floor filleted before the
//!   vertical edges of a pocket). Each is tangent to one of the edge's faces
//!   and to a third plane `E`; the vertex the earlier fillet cut away is the
//!   point where the edge's two planes meet `E`. The tool runs to `E` as if
//!   the earlier fillet were made together with this one, and the vertex
//!   blend is built at that virtual corner.
//! - **A concave edge running into a cylindrical boss** (`End::Inside`): the
//!   edge leaves the boss's cylinder at a concave corner (a rib root). The
//!   added material may reach into the boss, which is material already, so
//!   the tool runs on into it and ends on a plane ⟂ the edge where its whole
//!   section lies inside the cylinder; the union trims the fillet face by
//!   the boss.
//! - **A convex edge running into a cylindrical boss** (`End::Trimmed`): the
//!   top edge of a rib or of a web's flange that ends on the boss. The tool
//!   runs on into the boss the same way, and the boss's cylinder is cut
//!   out of it before it is subtracted, so the boss keeps its material and
//!   the fillet face runs out on the boss (trimmed by its cylinder).

use super::{out_dir, Element, Path};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::curve::{Circle, Curve};
use crate::geom::Plane;
use crate::surface::{Cylinder, Surface};
use crate::tol;
use glam::{DVec2, DVec3};

/// An earlier fillet face at a virtual corner and the direction of its axis
/// away from that corner.
#[derive(Clone, Copy, Debug)]
pub(super) struct Earlier {
    pub face: FaceId,
    pub dir: DVec3,
}

/// How an element ends at a vertex that is not a corner of three planes.
#[derive(Clone, Debug)]
pub(super) enum End {
    /// The tool ends on `plane`, the plane of face `face`, which no longer
    /// reaches the vertex: earlier fillets `earlier` cut the corner `point`
    /// away.
    Virtual {
        face: FaceId,
        plane: Plane,
        point: DVec3,
        earlier: Vec<Earlier>,
    },
    /// The tool runs into the material of face `face` (a cylindrical boss)
    /// and ends on the plane ⟂ the edge through `origin`.
    Inside { face: FaceId, origin: DVec3 },
    /// The tool of a convex edge runs into the boss of face `face`, or that
    /// of a concave edge into a hole; it ends on the plane ⟂ the edge through
    /// `origin`, and the cylinder is cut out of it.
    Trimmed { face: FaceId, origin: DVec3 },
    /// An edge cut by a hole (face `face`) that only notches its corner,
    /// shallower than the fillet: the section never fits inside the hole. The
    /// edge's line comes out of the hole at `far`, where the edge goes on as
    /// another piece; filleted together, the two pieces' tools run across the
    /// notch.
    Across { face: FaceId, far: DVec3 },
}

/// Whether two outward planes are the same oriented plane.
fn same_plane(a: &Plane, b: &Plane) -> bool {
    a.normal().dot(b.normal()) > 1.0 - 1e-9
        && (b.origin - a.origin).dot(a.normal()).abs() <= tol::LINEAR
}

/// The planar faces tangent to the cylinder face `f` along its straight
/// edges (the faces an earlier fillet blended), each once.
pub(super) fn tangent_planes(solid: &Solid, f: FaceId, cy: &Cylinder) -> Vec<(FaceId, Plane)> {
    let face = &solid.faces[f];
    let mut out: Vec<(FaceId, Plane)> = Vec::new();
    for ce in face.loops.iter().flatten() {
        let edge = &solid.edges[ce.edge];
        let Curve::Line(line) = &edge.curve else {
            continue;
        };
        if line.dir.cross(cy.frame.z).length() > 1e-9 {
            continue;
        }
        let Some(&g) = solid.edge_faces(ce.edge).iter().find(|&&g| g != f) else {
            continue;
        };
        let Some(plane) = solid.faces[g].plane() else {
            continue;
        };
        let m = edge.curve.eval((edge.t0 + edge.t1) / 2.0);
        let n = face.normal(face.surface.project(m));
        if n.dot(plane.normal()) < 1.0 - 1e-9 {
            continue;
        }
        if !out.iter().any(|o| o.0 == g) {
            out.push((g, plane));
        }
    }
    out
}

/// The point where three planes meet.
fn meet(a: &Plane, b: &Plane, c: &Plane) -> Option<DVec3> {
    super::three_planes(
        [a.origin, b.origin, c.origin],
        [a.normal(), b.normal(), c.normal()],
    )
}

/// How element `el` (a line between two planes, `r` the radius) ends at its
/// vertex `v`, where the faces are not three planes. An error says why the
/// end is not supported.
pub(super) fn end(solid: &Solid, el: &Element, v: VertexId, r: f64) -> Result<End, &'static str> {
    let Path::Line { t, .. } = el.path else {
        return Err("a filleted arc ends at a vertex of more than three faces");
    };
    // The edge's own faces: two planes, or a plane and a cylinder along
    // the edge (a D-flat shaft's flat meeting its round).
    let own_planes = el.faces.map(|f| solid.faces[f].plane());
    let others: Vec<FaceId> = solid
        .vertex_faces(v)
        .into_iter()
        .filter(|f| !el.faces.contains(f))
        .collect();
    let p = solid.vertices[v];
    let out = out_dir(solid, el.edge, v);

    // An edge running into a cylindrical boss (not a fillet face).
    if let [f] = others[..] {
        if let Surface::Cylinder(cy) = &solid.faces[f].surface {
            // A boss, or a hole the edge runs into (a fin's top edge cut by a hole;
            // the root of a wall cut by a bolt's spot face), not an earlier fillet.
            if tangent_planes(solid, f, cy).len() < 2 {
                return inside(solid, el, f, cy, p, out, r);
            }
        }
    }

    // Earlier fillets cut a corner of three planes away: the edge's own
    // faces must both be planes for the corner to be rebuilt.
    let [Some(own0), Some(own1)] = own_planes else {
        return Err(
            "a filleted edge between a plane and a cylinder ends at a vertex of more than three faces or on a curved face",
        );
    };
    let own = [own0, own1];
    // Earlier fillets of the same radius: find the plane they blended into.
    let mut end: Option<(FaceId, Plane)> = None;
    let mut earlier: Vec<(FaceId, DVec3, DVec3)> = Vec::new();
    for &f in &others {
        let face = &solid.faces[f];
        let candidates: Vec<(FaceId, Plane)> = match &face.surface {
            Surface::Plane(_) => match face.plane() {
                Some(q) => vec![(f, q)],
                None => return Err("the filleted edge has no face to end on"),
            },
            Surface::Cylinder(cy) => {
                if face.reversed == el.convex {
                    return Err("the filleted edge meets an earlier fillet of the other convexity");
                }
                // A smaller one is turned round (`over_smaller`) where it can
                // be.
                if cy.radius < r - tol::LINEAR {
                    return Err("the edge ends on an earlier fillet of a smaller radius that cannot be laid round this one: delete that fillet, make this one first, then fillet its edges again");
                }
                if cy.radius > r + tol::LINEAR {
                    return Err("the edge ends on an earlier fillet of a larger radius, along which the smaller ball would shrink to a point, and no smooth corner closes there: use a radius at least as large here, or give the edges their radii in one fillet");
                }
                let planes = tangent_planes(solid, f, cy);
                let (mine, rest): (Vec<_>, Vec<_>) = planes
                    .into_iter()
                    .partition(|(_, q)| own.iter().any(|o| same_plane(o, q)));
                if mine.is_empty() || rest.len() != 1 {
                    return Err(
                        "the filleted edge ends on a curved face that is not an earlier fillet beside it",
                    );
                }
                // A point of the earlier fillet face along its axis.
                let m = {
                    let e = edge_on(solid, f, cy).ok_or(
                        "the filleted edge ends on a curved face that is not an earlier fillet beside it",
                    )?;
                    let edge = &solid.edges[e];
                    edge.curve.eval((edge.t0 + edge.t1) / 2.0)
                };
                earlier.push((f, cy.frame.z, m));
                rest
            }
            _ => return Err(
                "the filleted edge ends on a curved face that is not an earlier fillet beside it",
            ),
        };
        for (g, q) in candidates {
            match &end {
                None => end = Some((g, q)),
                Some((_, e)) if same_plane(e, &q) => {}
                Some(_) => {
                    return Err(
                        "the faces at the end of the filleted edge do not meet in one plane",
                    )
                }
            }
        }
    }
    let Some((face, plane)) = end else {
        return Err("the filleted edge has no face to end on");
    };
    if earlier.is_empty() {
        return Err("a filleted edge ends at a vertex of more than three faces");
    }
    if plane.normal().dot(t).abs() < 1e-3 {
        return Err("the end face is nearly parallel to the edge");
    }
    let point = meet(&own[0], &own[1], &plane)
        .ok_or("the faces at the end of the filleted edge do not meet in a point")?;
    // The cut-away corner lies on the edge's line, beyond the vertex.
    let back = point - p;
    if back.cross(out).length() > 10.0 * tol::LINEAR || back.dot(out) > tol::LINEAR {
        return Err("the earlier fillets at the end of the filleted edge do not meet its line");
    }
    let earlier = earlier
        .into_iter()
        .map(|(f, axis, m)| Earlier {
            face: f,
            dir: if (m - point).dot(axis) >= 0.0 {
                axis
            } else {
                -axis
            },
        })
        .collect();
    Ok(End::Virtual {
        face,
        plane,
        point,
        earlier,
    })
}

/// A straight edge of cylinder face `f` along the axis (`None`: the face
/// has none, a full round bounded by circles).
fn edge_on(solid: &Solid, f: FaceId, cy: &Cylinder) -> Option<EdgeId> {
    solid.faces[f]
        .loops
        .iter()
        .flatten()
        .map(|ce| ce.edge)
        .find(|&e| match &solid.edges[e].curve {
            Curve::Line(l) => l.dir.cross(cy.frame.z).length() <= 1e-9,
            _ => false,
        })
}

/// The end of element `el` at vertex `p` (its outgoing tangent `out`) on
/// the cylinder face `f`: the tool runs on into the cylinder until its whole
/// section is inside (a convex edge's tool is then trimmed by the cylinder).
fn inside(
    solid: &Solid,
    el: &Element,
    f: FaceId,
    cy: &Cylinder,
    p: DVec3,
    out: DVec3,
    r: f64,
) -> Result<End, &'static str> {
    let refuse = "the filleted edge ends on a curved face in a way not supported yet (only an edge running into a cylindrical boss or a hole)";
    let face = &solid.faces[f];
    // A hole: the material is outside the cylinder. A convex edge's tool
    // removes air there, nothing more; a concave edge's tool adds material
    // up to the hole, whose cylinder is cut out of it.
    let hole = face.reversed;
    let n = face.normal(face.surface.project(p));
    // Beyond the vertex the edge runs into the cylinder: the boss's
    // material, or the hole's air. Its outward normal points away from the
    // edge at a boss, into the hole (towards the edge's run-on) at a hole.
    let away = if hole { -n.dot(out) } else { n.dot(out) };
    if away <= 1e-3 {
        return Err(refuse);
    }
    let Path::Line { t, .. } = el.path else {
        return Err(refuse);
    };
    let sec = super::section(solid, el, p, t, r, super::DEPTHS[0]);
    // At a boss the whole section runs into the cylinder; at a hole only
    // its part in the material (the triangle of the edge point and the
    // feet, which holds the ball's arc) must: the rest lies in the air
    // beyond the faces whichever way it runs.
    let corners: &[DVec3] = if hole {
        &[sec.ta, sec.tb, p]
    } else {
        &[sec.ta, sec.tb, sec.rest[0], sec.rest[1], sec.rest[2]]
    };
    // Each corner q − out·s must be within the cylinder by a margin.
    let margin = (0.1 * cy.radius).min(0.5 * r);
    let limit = cy.radius - margin;
    let z = cy.frame.z;
    let flat = |w: DVec3| w - z * w.dot(z);
    let d = flat(-out);
    let (mut lo, mut hi) = (0.0f64, f64::INFINITY);
    let no_fit = || -> Result<End, &'static str> {
        if !hole {
            return Err("the fillet does not fit inside the cylindrical face it runs into");
        }
        // Where the edge's line leaves the hole again: |w + d·s| = R.
        let w = flat(p - cy.frame.origin);
        let (a, b, c) = (d.dot(d), 2.0 * w.dot(d), w.dot(w) - cy.radius * cy.radius);
        let disc = b * b - 4.0 * a * c;
        if disc <= 0.0 {
            return Err(refuse);
        }
        let s = (-b + disc.sqrt()) / (2.0 * a);
        Ok(End::Across {
            face: f,
            far: p - out * s,
        })
    };
    for &q in corners {
        let w = flat(q - cy.frame.origin);
        // |w + d·s|² ≤ limit²
        let (a, b, c) = (d.dot(d), 2.0 * w.dot(d), w.dot(w) - limit * limit);
        if a <= 1e-12 {
            return Err(refuse);
        }
        let disc = b * b - 4.0 * a * c;
        if disc <= 0.0 {
            return no_fit();
        }
        let root = disc.sqrt();
        lo = lo.max((-b - root) / (2.0 * a));
        hi = hi.min((-b + root) / (2.0 * a));
    }
    if lo > hi {
        return no_fit();
    }
    let s = lo.max(10.0 * tol::LINEAR);
    let origin = p - out * s;
    Ok(if el.convex != hole {
        End::Trimmed { face: f, origin }
    } else {
        End::Inside { face: f, origin }
    })
}

/// How far (radians) the revolved tool of an arc must run on past its end
/// at angle `t` of `circle`, turning by `dir` (+1: with the parameter, −1:
/// against it), until its whole section (`outline`: radial and axial
/// coordinates in the meridian plane) lies beyond face `e`: outside the
/// material (`outside`) or inside it. A margin of a few steps is added.
/// `None` within half a turn.
pub(crate) fn arc_run_on(
    solid: &Solid,
    e: FaceId,
    circle: &Circle,
    t: f64,
    dir: f64,
    outline: &[DVec2],
    outside: bool,
) -> Option<f64> {
    let f = &solid.faces[e];
    let axis = circle.normal();
    let beyond = |q: DVec3| {
        let (uv, foot) = f.surface.closest(q);
        let d = (q - foot).dot(f.normal(uv));
        if outside {
            d > tol::LINEAR
        } else {
            d < -tol::LINEAR
        }
    };
    let step = std::f64::consts::PI / 1440.0;
    for k in 1..=1440 {
        let a = t + dir * step * k as f64;
        let radial = circle.x * a.cos() + circle.y * a.sin();
        if outline
            .iter()
            .all(|q| beyond(circle.center + radial * q.x + axis * q.y))
        {
            return Some(step * (k + 4) as f64);
        }
    }
    None
}
