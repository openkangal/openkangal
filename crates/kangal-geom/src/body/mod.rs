// SPDX-License-Identifier: AGPL-3.0-or-later
//! Open bodies: sheets, wires and points (docs/design/open-bodies.md).
//!
//! The body kind is derived from what a [`Solid`] holds ([`Solid::kind`]).
//! This module builds open bodies and orients sheets:
//!
//! - sheets: [`planar_sheet`] (trimmed planar faces from profile regions),
//!   [`surface_patch`] (a `u`/`v` rectangle of a plane, cylinder, cone,
//!   sphere, torus or B-spline surface, with a seam when it wraps around), [`extract_faces`] (faces of
//!   another body, with their shared edges) and [`Solid::into_sheet`] (the
//!   closed skin of a solid);
//! - surfaces swept from open or closed profile paths: [`extrude_sheet`]
//!   (along a direction) and [`crate::revolve::revolve_sheet`] (about an
//!   axis);
//! - wires: [`wire`] (curves joined where their ends meet);
//! - points: [`point_body`];
//! - shells and orientation: [`assign_shells`] (shells are the connected
//!   pieces of the faces) and [`orient_sheet`] (every connected piece
//!   oriented like its first face); [`Solid::invert_faces`] turns a sheet
//!   over.
//!
//! Every body returned passes its checker ([`check_sheet`], [`check_wire`],
//! [`check_point`]) or the function returns an error.

mod extrude;
pub use extrude::extrude_sheet;

use crate::brep::{CoEdge, EdgeId, FaceId, Shell, Solid, VertexId};
use crate::check::{check_point, check_sheet, check_wire, Defect};
use crate::curve::{Circle, Curve, Line};
use crate::geom::Plane;
use crate::prism::{prism, FaceTag};
use crate::profile::Region;
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use std::fmt;
use std::sync::Arc;

/// Why an open body could not be built or oriented.
#[derive(Clone, Debug, PartialEq)]
pub enum BodyError {
    /// No faces, curves, points or regions were given.
    Empty,
    BadValue(&'static str),
    UnknownFace(FaceId),
    Unsupported {
        what: &'static str,
    },
    /// More than two faces meet at the edge: no consistent orientation.
    NonManifoldEdge {
        edge: EdgeId,
    },
    /// The connected faces around `face` cannot all be oriented alike (a
    /// Möbius band).
    NonOrientable {
        face: FaceId,
    },
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for BodyError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BodyError::Empty => write!(f, "nothing to build the body from"),
            BodyError::BadValue(what) => write!(f, "bad value: {what}"),
            BodyError::UnknownFace(face) => write!(f, "unknown face {face}"),
            BodyError::Unsupported { what } => write!(f, "not supported: {what}"),
            BodyError::NonManifoldEdge { edge } => {
                write!(f, "more than two faces meet at edge {edge}")
            }
            BodyError::NonOrientable { face } => {
                write!(
                    f,
                    "the faces connected to face {face} cannot be oriented alike"
                )
            }
            BodyError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for BodyError {}

fn find(parent: &mut [usize], mut x: usize) -> usize {
    while parent[x] != x {
        parent[x] = parent[parent[x]];
        x = parent[x];
    }
    x
}

/// The faces of every edge, one entry per use (a seam lists its face twice),
/// with the sense of the use.
fn edge_uses(body: &Solid) -> Vec<Vec<(FaceId, bool)>> {
    let mut uses = vec![Vec::new(); body.edges.len()];
    for (f, face) in body.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            uses[ce.edge].push((f, ce.reversed));
        }
    }
    uses
}

/// Makes the body a sheet whose shells are the connected pieces of its faces
/// (faces joined by shared edges), each listed in face order, the shells in
/// the order of their first face. Lumps are removed.
pub fn assign_shells(body: &mut Solid) {
    let mut parent: Vec<usize> = (0..body.faces.len()).collect();
    for u in edge_uses(body) {
        for w in u.windows(2) {
            let (a, b) = (find(&mut parent, w[0].0), find(&mut parent, w[1].0));
            parent[a.max(b)] = a.min(b);
        }
    }
    let mut shell_of_root = vec![usize::MAX; body.faces.len()];
    let mut shells: Vec<Shell> = Vec::new();
    for f in 0..body.faces.len() {
        let r = find(&mut parent, f);
        if shell_of_root[r] == usize::MAX {
            shell_of_root[r] = shells.len();
            shells.push(Shell::default());
        }
        shells[shell_of_root[r]].faces.push(f);
    }
    body.shells = shells;
    body.lumps.clear();
}

/// Orients every connected piece of the sheet's faces like its first face
/// (lowest index): faces are turned over ([`crate::brep::Face::invert`])
/// until every edge shared by two faces is used once in each direction.
/// Returns the faces turned over, in increasing order. Refuses an edge with
/// more than two uses and a piece that cannot be oriented (a Möbius band);
/// the body is unchanged then.
pub fn orient_sheet(body: &mut Solid) -> Result<Vec<FaceId>, BodyError> {
    let uses = edge_uses(body);
    if let Some(edge) = uses.iter().position(|u| u.len() > 2) {
        return Err(BodyError::NonManifoldEdge { edge });
    }
    // flip[f]: whether face f is turned over; None until reached.
    let mut flip: Vec<Option<bool>> = vec![None; body.faces.len()];
    for seed in 0..body.faces.len() {
        if flip[seed].is_some() {
            continue;
        }
        flip[seed] = Some(false);
        let mut stack = vec![seed];
        while let Some(f) = stack.pop() {
            let ff = flip[f].unwrap_or(false);
            for ce in body.faces[f].loops.iter().flatten() {
                let u = &uses[ce.edge];
                if u.len() != 2 || u[0].0 == u[1].0 {
                    continue; // a free edge or a seam
                }
                let (g, g_rev) = if u[0].0 == f { u[1] } else { u[0] };
                // After the flips the two uses must run in opposite senses.
                let want = !(ce.reversed ^ ff) ^ g_rev;
                match flip[g] {
                    None => {
                        flip[g] = Some(want);
                        stack.push(g);
                    }
                    Some(x) if x != want => return Err(BodyError::NonOrientable { face: seed }),
                    Some(_) => {}
                }
            }
        }
    }
    let flipped: Vec<FaceId> = (0..body.faces.len())
        .filter(|&f| flip[f] == Some(true))
        .collect();
    for &f in &flipped {
        body.faces[f].invert();
    }
    Ok(flipped)
}

/// A sheet made of some faces of a body, and where its elements come from.
#[derive(Clone, Debug, PartialEq)]
pub struct Extracted {
    /// Passes [`check_sheet`].
    pub sheet: Solid,
    /// For every face of the sheet, the face of the input it copies.
    pub faces: Vec<FaceId>,
    /// For every edge of the sheet, the edge of the input.
    pub edges: Vec<EdgeId>,
    /// For every vertex of the sheet, the vertex of the input.
    pub vertices: Vec<VertexId>,
}

/// The sheet made of `faces` of `body` (a solid or a sheet), in the given
/// order, with the edges and vertices they use; edges shared by two of the
/// faces stay shared, edges whose other face is left out become free edges.
/// Orientation is kept. Refuses unknown or repeated faces and a result that
/// is not a valid sheet (faces meeting only at a vertex, say).
pub fn extract_faces(body: &Solid, faces: &[FaceId]) -> Result<Extracted, BodyError> {
    if faces.is_empty() {
        return Err(BodyError::Empty);
    }
    let mut taken = vec![false; body.faces.len()];
    for &f in faces {
        if f >= body.faces.len() {
            return Err(BodyError::UnknownFace(f));
        }
        if std::mem::replace(&mut taken[f], true) {
            return Err(BodyError::BadValue("a face is listed twice"));
        }
    }
    let mut out = Extracted {
        sheet: Solid::default(),
        faces: faces.to_vec(),
        edges: Vec::new(),
        vertices: Vec::new(),
    };
    let mut vmap = vec![usize::MAX; body.vertices.len()];
    let mut emap = vec![usize::MAX; body.edges.len()];
    for &f in faces {
        let face = &body.faces[f];
        let mut loops = Vec::with_capacity(face.loops.len());
        for l in &face.loops {
            let mut new_loop = Vec::with_capacity(l.len());
            for ce in l {
                let e = ce.edge;
                if emap[e] == usize::MAX {
                    let src = &body.edges[e];
                    let mut ends = [src.start, src.end];
                    for v in &mut ends {
                        if vmap[*v] == usize::MAX {
                            vmap[*v] = out.sheet.add_vertex(body.vertices[*v]);
                            out.vertices.push(*v);
                        }
                        *v = vmap[*v];
                    }
                    let mut edge = src.clone();
                    [edge.start, edge.end] = ends;
                    out.sheet.edges.push(edge);
                    emap[e] = out.sheet.edges.len() - 1;
                    out.edges.push(e);
                }
                new_loop.push(CoEdge {
                    edge: emap[e],
                    reversed: ce.reversed,
                });
            }
            loops.push(new_loop);
        }
        out.sheet
            .add_face(face.surface.clone(), face.reversed, loops);
    }
    assign_shells(&mut out.sheet);
    check_sheet(&out.sheet).map_err(BodyError::InvalidResult)?;
    Ok(out)
}

/// The planar sheet filling `regions` (made by [`crate::profile::regions`]
/// in the frame of `plane`): one face per region, its holes as inner loops,
/// the outward normal the plane normal. Each face is its own shell.
pub fn planar_sheet(plane: &Plane, regions: &[Region]) -> Result<Solid, BodyError> {
    if regions.is_empty() {
        return Err(BodyError::Empty);
    }
    Surface::Plane(*plane)
        .validate()
        .map_err(BodyError::BadValue)?;
    // The end caps of a prism that ends on the plane.
    let (solid, tags) = prism(plane, regions, -1.0, 0.0);
    let caps: Vec<FaceId> = tags
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, FaceTag::EndCap { .. }))
        .map(|(f, _)| f)
        .collect();
    Ok(extract_faces(&solid, &caps)?.sheet)
}

/// A curve of a surface at a fixed parameter, and the factor from the
/// surface parameter it runs along to its own (`t = scale · s`; 1 except on
/// a cone, whose generators are unit lines).
struct Iso {
    curve: Curve,
    scale: f64,
}

impl Iso {
    fn plain(curve: Curve) -> Iso {
        Iso { curve, scale: 1.0 }
    }

    /// The curve's own range over the surface range `r`.
    fn range(&self, r: [f64; 2]) -> [f64; 2] {
        [r[0] * self.scale, r[1] * self.scale]
    }
}

/// The circle `center + radius·(cos t·x + sin t·y)`.
fn circle(center: DVec3, x: DVec3, y: DVec3, radius: f64) -> Curve {
    Curve::Circle(Circle {
        center,
        x,
        y,
        radius,
    })
}

/// The curves of a surface at fixed `u` (running along `v`) and at fixed
/// `v` (along `u`).
fn iso_curves(surface: &Surface, u: f64, v: f64) -> Result<(Iso, Iso), BodyError> {
    let radial = |f: &crate::geom::Frame, u: f64| {
        let (s, c) = u.sin_cos();
        f.x * c + f.y * s
    };
    Ok(match surface {
        Surface::Plane(p) => (
            Iso::plain(Curve::Line(Line {
                origin: p.origin + p.x * u,
                dir: p.y,
            })),
            Iso::plain(Curve::Line(Line {
                origin: p.origin + p.y * v,
                dir: p.x,
            })),
        ),
        Surface::Cylinder(c) => {
            let f = &c.frame;
            (
                Iso::plain(Curve::Line(Line {
                    origin: f.origin + radial(f, u) * c.radius,
                    dir: f.z,
                })),
                Iso::plain(circle(f.origin + f.z * v, f.x, f.y, c.radius)),
            )
        }
        Surface::Cone(c) => {
            let f = &c.frame;
            let e = radial(f, u);
            // P = O + (r + v·tan α)·e + v·Z: the generator runs along
            // e·tan α + Z, of length 1 / cos α per unit of v.
            let (s, co) = c.half_angle.sin_cos();
            let along = e * s + f.z * co;
            let r = c.radius_at(v);
            if r <= tol::LINEAR {
                return Err(BodyError::Unsupported {
                    what: "a patch of a cone reaching its apex",
                });
            }
            (
                Iso {
                    curve: Curve::Line(Line {
                        origin: f.origin + e * c.radius,
                        dir: along,
                    }),
                    scale: 1.0 / co,
                },
                Iso::plain(circle(f.origin + f.z * v, f.x, f.y, r)),
            )
        }
        Surface::Sphere(sp) => {
            let f = &sp.frame;
            let (sv, cv) = v.sin_cos();
            if sp.radius * cv <= tol::LINEAR {
                return Err(BodyError::Unsupported {
                    what: "a patch of a sphere reaching a pole",
                });
            }
            (
                // The meridian: O + R(cos t·e(u) + sin t·Z), t = v.
                Iso::plain(circle(f.origin, radial(f, u), f.z, sp.radius)),
                Iso::plain(circle(
                    f.origin + f.z * (sp.radius * sv),
                    f.x,
                    f.y,
                    sp.radius * cv,
                )),
            )
        }
        Surface::Torus(t) => {
            let f = &t.frame;
            let e = radial(f, u);
            let (sv, cv) = v.sin_cos();
            (
                Iso::plain(circle(f.origin + e * t.major, e, f.z, t.minor)),
                Iso::plain(circle(
                    f.origin + f.z * (t.minor * sv),
                    f.x,
                    f.y,
                    t.major + t.minor * cv,
                )),
            )
        }
        Surface::Bspline(b) => {
            let bad = |_| BodyError::BadValue("parameter outside the B-spline surface");
            (
                Iso::plain(Curve::Bspline(Arc::new(b.iso(0, u).map_err(bad)?))),
                Iso::plain(Curve::Bspline(Arc::new(b.iso(1, v).map_err(bad)?))),
            )
        }
        // The side of a padded spline: rulings along Z, the profile moved
        // up (its own parameter, so a patch's edges are exact).
        Surface::Extrusion(x) => (
            Iso::plain(Curve::Line(Line {
                origin: x.eval(u),
                dir: x.frame.z,
            })),
            Iso::plain(Curve::Spline(x.at_height(v))),
        ),
        // A swept fillet face: the iso curves of its exact NURBS form,
        // which has the same parameters.
        Surface::Sweep(sw) => {
            let b = sw.to_bspline().ok_or(BodyError::Unsupported {
                what: "a patch of a swept surface without a NURBS form",
            })?;
            let bad = |_| BodyError::BadValue("parameter outside the swept surface");
            (
                Iso::plain(Curve::Bspline(Arc::new(b.iso(0, u).map_err(bad)?))),
                Iso::plain(Curve::Bspline(Arc::new(b.iso(1, v).map_err(bad)?))),
            )
        }
    })
}

/// The sheet of one face: the rectangle `u × v` of the parameter plane of
/// `surface` (any kind: also a padded spline's extrusion and a swept
/// fillet face),
/// bounded by its iso-parameter curves, outward normal the surface normal.
/// A range that is a whole period of a periodic direction wraps around with
/// a seam (a cylinder from 0 to 2π is an open tube bounded by two circles);
/// a patch closed in both directions, or reaching a pole of a sphere or the
/// apex of a cone, is refused.
pub fn surface_patch(surface: &Surface, u: [f64; 2], v: [f64; 2]) -> Result<Solid, BodyError> {
    surface.validate().map_err(BodyError::BadValue)?;
    if u.iter().chain(&v).any(|x| !x.is_finite())
        || u[1] - u[0] <= tol::PARAM
        || v[1] - v[0] <= tol::PARAM
    {
        return Err(BodyError::BadValue("empty or non-finite parameter range"));
    }
    let dom = surface.domain();
    let closed = |r: [f64; 2], period: Option<f64>, d: [f64; 2]| match period {
        Some(p) if r[1] - r[0] > p + tol::PARAM => {
            Err(BodyError::BadValue("range longer than a period"))
        }
        Some(p) => Ok((r[1] - r[0] - p).abs() <= tol::PARAM),
        None if r[0] < d[0] - tol::PARAM || r[1] > d[1] + tol::PARAM => {
            Err(BodyError::BadValue("range outside the surface"))
        }
        None => Ok(false),
    };
    let (cu, cv) = (
        closed(u, dom.u_period, dom.u)?,
        closed(v, dom.v_period, dom.v)?,
    );
    if cu && cv {
        return Err(BodyError::Unsupported {
            what: "a patch closed in both directions",
        });
    }
    let at = |a: f64, b: f64| surface.eval(DVec2::new(a, b));
    let (left, bottom) = iso_curves(surface, u[0], v[0])?;
    let (right, top) = iso_curves(surface, u[1], v[1])?;
    let mut s = Solid::default();
    let (f, r) = (CoEdge::fwd, CoEdge::rev);
    let lp = if cu {
        let a = s.add_vertex(at(u[0], v[0]));
        let b = s.add_vertex(at(u[0], v[1]));
        let eb = s.add_edge(bottom.curve.clone(), bottom.range(u), a, a, false);
        let et = s.add_edge(top.curve.clone(), top.range(u), b, b, false);
        let seam = s.add_edge(left.curve.clone(), left.range(v), a, b, true);
        vec![f(eb), f(seam), r(et), r(seam)]
    } else if cv {
        let a = s.add_vertex(at(u[0], v[0]));
        let b = s.add_vertex(at(u[1], v[0]));
        let el = s.add_edge(left.curve.clone(), left.range(v), a, a, false);
        let er = s.add_edge(right.curve.clone(), right.range(v), b, b, false);
        let seam = s.add_edge(bottom.curve.clone(), bottom.range(u), a, b, true);
        vec![f(seam), f(er), r(seam), r(el)]
    } else {
        let p00 = s.add_vertex(at(u[0], v[0]));
        let p10 = s.add_vertex(at(u[1], v[0]));
        let p11 = s.add_vertex(at(u[1], v[1]));
        let p01 = s.add_vertex(at(u[0], v[1]));
        let eb = s.add_edge(bottom.curve.clone(), bottom.range(u), p00, p10, false);
        let er = s.add_edge(right.curve.clone(), right.range(v), p10, p11, false);
        let et = s.add_edge(top.curve.clone(), top.range(u), p01, p11, false);
        let el = s.add_edge(left.curve.clone(), left.range(v), p00, p01, false);
        vec![f(eb), f(er), r(et), r(el)]
    };
    s.add_face(surface.clone(), false, vec![lp]);
    assign_shells(&mut s);
    check_sheet(&s).map_err(BodyError::InvalidResult)?;
    Ok(s)
}

/// The vertex at `p`, an existing one within [`tol::LINEAR`] or a new one.
fn vertex_at(s: &mut Solid, p: DVec3) -> VertexId {
    match s.vertices.iter().position(|q| q.distance(p) <= tol::LINEAR) {
        Some(v) => v,
        None => s.add_vertex(p),
    }
}

/// The wire body of the curves, each over its parameter range `[t0, t1]`
/// (a whole period of a periodic curve makes a closed edge). Curves whose
/// ends meet (within [`tol::LINEAR`]) share a vertex there, so a chain of
/// curves is a connected wire; the curves need not be connected.
pub fn wire(curves: &[(Curve, [f64; 2])]) -> Result<Solid, BodyError> {
    if curves.is_empty() {
        return Err(BodyError::Empty);
    }
    let mut s = Solid::default();
    for (curve, [t0, t1]) in curves {
        curve.validate().map_err(BodyError::BadValue)?;
        if !t0.is_finite() || !t1.is_finite() || t1 - t0 <= tol::PARAM {
            return Err(BodyError::BadValue("empty or non-finite curve range"));
        }
        let whole = curve
            .period()
            .is_some_and(|p| (t1 - t0 - p).abs() <= tol::PARAM);
        let a = vertex_at(&mut s, curve.eval(*t0));
        let b = if whole {
            a
        } else {
            vertex_at(&mut s, curve.eval(*t1))
        };
        s.add_edge(curve.clone(), [*t0, *t1], a, b, false);
    }
    check_wire(&s).map_err(BodyError::InvalidResult)?;
    Ok(s)
}

/// The point body of `points` (each its own vertex, kept even when two
/// coincide).
pub fn point_body(points: &[DVec3]) -> Result<Solid, BodyError> {
    if points.is_empty() {
        return Err(BodyError::Empty);
    }
    let s = Solid {
        vertices: points.to_vec(),
        ..Solid::default()
    };
    check_point(&s).map_err(BodyError::InvalidResult)?;
    Ok(s)
}

#[cfg(test)]
mod tests;
