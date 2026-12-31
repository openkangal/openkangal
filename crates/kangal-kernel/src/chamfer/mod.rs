// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfer of edges, the kernel operation of the Chamfer feature
//! (docs/design/chamfer.md).
//!
//! The material to remove (convex edges) or to add (concave edges) is built
//! as exact **tool solids**, one per edge, plus one per corner where three
//! chamfered edges meet; the tools of each kind are united and the result is
//! `solid − convex tools ∪ concave tools`, computed by the kernel booleans.
//!
//! | Edge | Faces | Tool | Chamfer face |
//! |------|-------|------|--------------|
//! | line | plane / plane or cylinder along it | convex polyhedron (prism of the section triangle, capped by the end faces' planes, or run on past a curved end face) | plane |
//! | circle or arc | coaxial plane ⟂ axis / cylinder / cone / sphere / torus | revolution of the section triangle | cone (or plane / cylinder) |
//! | corner of three chamfered lines | three planes | tetrahedron | plane (triangle) |
//! | two convex lines at a reflex corner (+ the concave third edge) | three planes | the line tools capped on each other's chamfer plane (+ a corner polyhedron) | planes |
//!
//! The tools reach a little beyond the faces of the edge, never along them,
//! so the booleans meet no near-coincident faces except the end caps, which
//! lie exactly on the end faces. The result is then checked against the
//! request: every face not next to a chamfered edge is unchanged, every
//! face next to one is still one face, every chamfer face is one face and no
//! auxiliary tool face is left. A chamfer that does not fit is an error,
//! never a solid with consumed faces.

mod corner;
mod held;
pub(crate) mod poly;
mod reach;
mod spec;
mod stopped;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_options;
#[cfg(test)]
mod tests_reach;
mod verify;

use crate::boolean::{subtract, unite, BooleanResult, Operand};
use crate::brep::{EdgeId, FaceId, Solid, VertexId};
use crate::check::check_solid;
use crate::curve::{Circle, Curve};
use crate::dressup::{
    self, compose, local, out_dir, propagate, tangent, three_planes, unique, unite_all, uses,
};
use crate::fillet::{general, routes};
use crate::geom::Plane;
use crate::prism::FaceTag;
use crate::profile::{area, Loop, Region};
use crate::revolve::revolve;
use crate::surface::Surface;
use crate::tol;
use corner::corner_tool;
use glam::{DVec2, DVec3};
pub use held::Hold;
use poly::{convex_polyhedron, HalfSpace};
use reach::chamfer_analytic;
pub use spec::{ChamferError, ChamferFace, ChamferMode, ChamferSpec, Chamfered, Propagation};
use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};
use stopped::{kind_along, stopped};
use verify::verify;

/// The geometry of a chamfered edge.
#[derive(Clone, Copy, Debug)]
enum Path {
    Line {
        p0: DVec3,
        p1: DVec3,
        t: DVec3,
    },
    Arc {
        circle: Circle,
        t0: f64,
        t1: f64,
        closed: bool,
    },
}

/// How a tool ends at a vertex: the half-space `n · (x − origin) ≤ 0`
/// keeps the edge.
#[derive(Clone, Copy, Debug)]
struct Cap {
    origin: DVec3,
    n: DVec3,
    /// The input face the cap lies on (not for a junction inside a chain).
    face: Option<FaceId>,
    /// The end face is curved and the edge leaves the material through it:
    /// the tool runs on past the face into the air and its cap is moved
    /// along `n` (the edge's outgoing direction) until it clears the face
    /// (`origin` is the vertex until then).
    beyond: bool,
    /// At a vertex of mixed convexity: the cap is the chamfer plane of this
    /// other (convex) element, on its outer side (`origin`, `n` unused).
    on: Option<usize>,
    /// Minimal propagation: the tool stops at this vertex inside the
    /// material, on the plane perpendicular to the edge, because the edge
    /// continuing it tangentially is not chamfered; the face is the
    /// continuation's other face, whose boundary the cap touches.
    stop: Option<(VertexId, FaceId)>,
    /// The edge runs into a cylindrical boss (the top edge of a rib): the
    /// tool runs on into the boss until its whole section lies inside the
    /// cylinder, and the boss's cylinder is cut out of it, so that the
    /// chamfer face runs out on the boss (`origin` is the vertex until
    /// then).
    into: bool,
}

/// A vertex where two convex chamfered edges meet whose third edge is
/// concave (the face they share has a reflex corner there).
#[derive(Clone, Debug)]
struct Mixed {
    vertex: VertexId,
    /// The two convex elements.
    convex: [usize; 2],
    /// The concave element at the vertex, if that edge is chamfered too.
    concave: Option<usize>,
    /// The face the two convex edges share.
    face: FaceId,
}

/// What [`vertices`] finds.
struct Vertices {
    /// Pairs of element indices joined inside a tangent chain.
    junctions: Vec<(usize, usize)>,
    /// Vertices with three chamfered edges of one kind (vertex, convex).
    corners: Vec<(VertexId, bool)>,
    mixed: Vec<Mixed>,
}

#[derive(Clone, Debug)]
struct Element {
    edge: EdgeId,
    path: Path,
    /// `[face using the edge forward, face using it reversed]`.
    faces: [FaceId; 2],
    convex: bool,
    /// Index into `faces` of the face carrying length 1.
    first: Option<usize>,
    /// The lengths on `faces[0]`, `faces[1]`.
    lengths: [f64; 2],
    /// At the start and the end vertex (none for a closed edge).
    caps: [Option<Cap>; 2],
}

impl Element {
    fn closed(&self) -> bool {
        matches!(self.path, Path::Arc { closed: true, .. })
    }

    fn mid(&self) -> (DVec3, DVec3) {
        match self.path {
            Path::Line { p0, p1, t } => ((p0 + p1) / 2.0, t),
            Path::Arc { circle, t0, t1, .. } => {
                let c = Curve::Circle(circle);
                let m = (t0 + t1) / 2.0;
                (c.eval(m), c.d1(m).normalize())
            }
        }
    }
}

/// What made a face of a tool (or of the united tools).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolTag {
    Chamfer(EdgeId),
    Corner(VertexId),
    /// The cap where the chamfer of an edge stops at a vertex (minimal
    /// propagation).
    End(EdgeId, VertexId),
    /// A side or cap of a tool: never part of the result on its own.
    Aux,
}

/// Where a face of an intermediate result comes from, first the source.
type Src = dressup::Src<ToolTag>;

type Origin = dressup::Origin<ToolTag>;

/// Chamfers `edges` of `solid` as `spec` says (see the module docs).
/// With [`Propagation::Tangency`] tangent-continuous neighbours of the edges
/// are chamfered too; with [`Propagation::Minimal`] only `edges`.
pub fn chamfer(
    solid: &Solid,
    edges: &[EdgeId],
    spec: &ChamferSpec,
) -> Result<Chamfered, ChamferError> {
    crate::diag::refused(module_path!(), "chamfer", chamfer_in(solid, edges, spec))
}

/// [`chamfer`] without the log line of a refusal.
fn chamfer_in(
    solid: &Solid,
    edges: &[EdgeId],
    spec: &ChamferSpec,
) -> Result<Chamfered, ChamferError> {
    spec.validate()?;
    if edges.is_empty() {
        return Err(ChamferError::NoEdges);
    }
    check_solid(solid).map_err(ChamferError::InvalidInput)?;
    if let Some(&e) = edges.iter().find(|&&e| e >= solid.edges.len()) {
        return Err(ChamferError::UnknownEdge(e));
    }
    if !spec.limits.is_empty() {
        return stopped(solid, edges, spec);
    }
    let mut list = match spec.propagation {
        Propagation::Tangency => propagate(solid, edges),
        Propagation::Minimal => unique(edges),
    };
    // Closed chains of general edges are swept directly, after the
    // booleans of the other edges (docs/design/fillet-general.md).
    let mut chains: Vec<general::Chain> = Vec::new();
    for &e in &list {
        // So is a line or circle beside a face no tool can follow (the
        // vertical edge of a spline wall).
        let swept = general::is_general(solid, e)
            || (element(solid, e).is_err() && routes::through(solid, e).is_ok());
        if !swept || chains.iter().any(|c| c.edges.contains(&e)) {
            continue;
        }
        let unsupported = |what| ChamferError::Unsupported {
            edge: e,
            faces: solid.edge_faces(e),
            what,
        };
        // A blade root loop: Edge Fillet runs around it, a chamfer cannot
        // yet.
        if crate::fillet::root::root_loop(solid, e, None)
            .is_ok_and(|l| routes::adds_material(solid, &l))
        {
            return Err(unsupported(
                "a chamfer cannot run around a loop whose faces change at corners yet (Edge Fillet can)",
            ));
        }
        let chain = routes::through(solid, e).map_err(unsupported)?;
        if let Some(r) = spec.reference {
            if !chain.on_side(0, r) && !chain.on_side(1, r) {
                return Err(ChamferError::ReferenceNotAdjacent { face: r, edge: e });
            }
        }
        if spec.propagation == Propagation::Minimal && chain.edges.iter().any(|c| !list.contains(c))
        {
            return stopped(solid, edges, spec);
        }
        if routes::is_met(solid, &chain, &list) {
            return Err(unsupported(routes::MET));
        }
        chains.push(chain);
    }
    for c in &chains {
        for &e in &c.edges {
            if !list.contains(&e) {
                list.push(e);
            }
        }
    }
    let analytic: Vec<EdgeId> = list
        .iter()
        .copied()
        .filter(|&e| !general::is_general(solid, e) && !chains.iter().any(|c| c.edges.contains(&e)))
        .collect();
    let (mut current, mut faces) = if analytic.is_empty() {
        let faces = (0..solid.faces.len())
            .map(|face| ChamferFace::Input {
                face,
                modified: false,
            })
            .collect();
        (solid.clone(), faces)
    } else {
        match (chamfer_analytic(solid, &analytic, spec), spec.hold) {
            (Err(ChamferError::DoesNotFit { faces }), Some(hold)) => {
                let alone = analytic.len() == 1;
                let held = alone.then(|| held::held(solid, analytic[0], spec, hold));
                held.flatten().ok_or(ChamferError::DoesNotFit { faces })?
            }
            (made, _) => made?,
        }
    };
    for chain in &chains {
        let kind = kind_along(solid, chain, spec);
        let here = general::locate(solid, chain, &current).ok_or(ChamferError::DoesNotFit {
            faces: chain.faces(),
        })?;
        let input_face = |f: FaceId| match faces.get(f) {
            Some(ChamferFace::Input { face, .. }) => *face,
            _ => f,
        };
        let (s, face) = routes::sweep(&current, &here, kind).map_err(|e| match e {
            general::GeneralError::Unsupported(what) => ChamferError::Unsupported {
                edge: chain.edges[0],
                faces: chain.faces(),
                what,
            },
            general::GeneralError::DoesNotFit(f) => ChamferError::DoesNotFit {
                faces: f.into_iter().map(input_face).collect(),
            },
            general::GeneralError::Invalid(d) => ChamferError::InvalidResult(d),
        })?;
        for f in here.faces() {
            if let Some(ChamferFace::Input { modified, .. }) = faces.get_mut(f) {
                *modified = true;
            }
        }
        debug_assert_eq!(face, faces.len());
        faces.push(ChamferFace::Chamfer {
            edge: chain.edges[0],
            merged: chain.edges[1..].to_vec(),
        });
        current = s;
    }
    Ok(Chamfered {
        solid: current,
        faces,
        edges: list,
    })
}

/// [`chamfer_analytic`] with tools that reach `reach` times as far past the
/// chamfer as the longest ones.
fn chamfer_at_reach(
    solid: &Solid,
    list: &[EdgeId],
    spec: &ChamferSpec,
    reach: f64,
) -> Result<(Solid, Vec<ChamferFace>), ChamferError> {
    let mut elems = list
        .iter()
        .map(|&e| element(solid, e))
        .collect::<Result<Vec<_>, _>>()?;
    let Vertices {
        junctions,
        corners,
        mixed,
    } = vertices(solid, &mut elems)?;
    sides(&mut elems, &junctions, spec)?;
    lengths(solid, &mut elems, spec)?;

    // The tools.
    let mut tools: [Vec<(Solid, Vec<ToolTag>)>; 2] = [Vec::new(), Vec::new()];
    for (i, el) in elems.iter().enumerate() {
        tools[el.convex as usize].push(tool(solid, &elems, i, reach)?);
    }
    for &(v, convex) in &corners {
        tools[convex as usize].push(corner_tool(solid, &elems, v, convex, reach)?);
    }
    for m in mixed.iter().filter(|m| m.concave.is_some()) {
        tools[1].push(mixed_tool(solid, &elems, m, reach)?);
    }

    // solid ∪ concave tools, then − convex tools (at a vertex of mixed
    // convexity the convex chamfers cut through the concave one).
    let mut current = solid.clone();
    let mut origins: Vec<Origin> = (0..solid.faces.len())
        .map(|f| Origin {
            srcs: vec![Src::Input(f)],
            modified: false,
        })
        .collect();
    for convex in [false, true] {
        let group = std::mem::take(&mut tools[convex as usize]);
        let Some((tool, tags)) = unite_all(group).map_err(ChamferError::Boolean)? else {
            continue;
        };
        let r = if convex {
            subtract(&current, &tool)
        } else {
            unite(&current, &tool)
        }
        .map_err(ChamferError::Boolean)?;
        let BooleanResult::Solid { solid: s, history } = r else {
            return Err(ChamferError::DoesNotFit {
                faces: all_faces(&elems),
            });
        };
        origins = compose(&history, &origins, &tags);
        current = s;
    }
    check_solid(&current).map_err(ChamferError::InvalidResult)?;
    let faces = verify(solid, &elems, &corners, &origins, &current)?;
    Ok((current, faces))
}

/// A surface of revolution about the circle's axis: a plane ⟂ the axis, a
/// coaxial cylinder, cone or torus, or a sphere centred on the axis.
fn coaxial(s: &Surface, c: &Circle) -> bool {
    let axis = c.normal();
    let on_axis = |o: DVec3, z: DVec3| {
        z.cross(axis).length() <= 1e-9 && (c.center - o).cross(z).length() <= tol::LINEAR
    };
    match s {
        Surface::Plane(p) => {
            p.normal().cross(axis).length() <= 1e-9
                && (c.center - p.origin).dot(p.normal()).abs() <= tol::LINEAR
        }
        Surface::Cylinder(cy) => on_axis(cy.frame.origin, cy.frame.z),
        Surface::Cone(co) => on_axis(co.frame.origin, co.frame.z),
        Surface::Torus(to) => on_axis(to.frame.origin, to.frame.z),
        Surface::Sphere(sp) => (sp.frame.origin - c.center).cross(axis).length() <= tol::LINEAR,
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_) => false,
    }
}

fn element(solid: &Solid, e: EdgeId) -> Result<Element, ChamferError> {
    let edge = &solid.edges[e];
    let u = uses(solid, e);
    let faces: Vec<FaceId> = u.iter().map(|x| x.0).collect();
    let unsupported = |what| ChamferError::Unsupported {
        edge: e,
        faces: faces.clone(),
        what,
    };
    if edge.seam {
        return Err(unsupported("a seam is not a real edge"));
    }
    if u.len() != 2 || u[0].0 == u[1].0 || u[0].1 == u[1].1 {
        return Err(unsupported("the edge is not between two faces"));
    }
    let (fwd, rev) = if u[0].1 {
        (u[1].0, u[0].0)
    } else {
        (u[0].0, u[1].0)
    };
    let is_plane = |f: FaceId| matches!(solid.faces[f].surface, Surface::Plane(_));
    let path = match &edge.curve {
        Curve::Line(l) => {
            // A plane and a plane, or a plane and a cylinder along its axis.
            let along = |f: FaceId| match solid.faces[f].surface {
                Surface::Cylinder(cy) => cy.frame.z.cross(l.dir).length() <= 1e-9,
                _ => false,
            };
            let ok =
                (is_plane(fwd) && (is_plane(rev) || along(rev))) || (along(fwd) && is_plane(rev));
            if !ok {
                return Err(unsupported(
                    "straight edges are supported between planes and between a plane and a cylinder along its axis only",
                ));
            }
            let (p0, p1) = (solid.vertices[edge.start], solid.vertices[edge.end]);
            Path::Line {
                p0,
                p1,
                t: (p1 - p0).normalize(),
            }
        }
        Curve::Circle(c) => {
            let ok = |f: FaceId| coaxial(&solid.faces[f].surface, c);
            if !ok(fwd) || !ok(rev) {
                return Err(unsupported(
                    "circular edges are supported between planes, cylinders, cones, spheres and tori coaxial with the circle only",
                ));
            }
            let round = |f: FaceId| {
                matches!(
                    solid.faces[f].surface,
                    Surface::Sphere(_) | Surface::Torus(_)
                )
            };
            if round(fwd) && round(rev) {
                return Err(unsupported(
                    "circular edges between two spheres or tori are not supported",
                ));
            }
            Path::Arc {
                circle: *c,
                t0: edge.t0,
                t1: edge.t1,
                closed: edge.is_closed(),
            }
        }
        _ => return Err(unsupported("the edge's curve is not a line or a circle")),
    };
    let mut el = Element {
        edge: e,
        path,
        faces: [fwd, rev],
        convex: true,
        first: None,
        lengths: [0.0; 2],
        caps: [None, None],
    };
    let (p, t) = el.mid();
    let (_, ua) = local(solid, fwd, false, p, t);
    let (nb, _) = local(solid, rev, true, p, t);
    let k = ua.dot(nb);
    if k.abs() <= 1e-6 {
        return Err(unsupported("the faces are tangent along the edge"));
    }
    el.convex = k < 0.0;
    Ok(el)
}

/// The cap through `origin` on the plane with normal `n` (either sign) that
/// keeps the element's middle.
fn cap(el: &Element, origin: DVec3, n: DVec3, face: Option<FaceId>) -> Cap {
    let (m, _) = el.mid();
    let n = n.normalize();
    let n = if n.dot(m - origin) > 0.0 { -n } else { n };
    Cap {
        origin,
        n,
        face,
        beyond: false,
        on: None,
        stop: None,
        into: false,
    }
}

/// Sets the caps of the elements; returns the junctions, corners and
/// vertices of mixed convexity.
fn vertices(solid: &Solid, elems: &mut [Element]) -> Result<Vertices, ChamferError> {
    let mut mixed = Vec::new();
    let mut at: BTreeMap<VertexId, Vec<(usize, usize)>> = BTreeMap::new();
    for (i, el) in elems.iter().enumerate() {
        if !el.closed() {
            let edge = &solid.edges[el.edge];
            at.entry(edge.start).or_default().push((i, 0));
            at.entry(edge.end).or_default().push((i, 1));
        }
    }
    let mut junctions = Vec::new();
    let mut corners = Vec::new();
    for (&v, list) in &at {
        let faces = solid.vertex_faces(v);
        let refuse = |what| ChamferError::UnsupportedVertex {
            vertex: v,
            faces: faces.clone(),
            what,
        };
        let p = solid.vertices[v];
        let (ea, eb) = (list[0].0, list.get(1).map(|x| x.0));
        if list.len() == 2 && tangent(solid, elems[ea].edge, elems[eb.unwrap()].edge, v) {
            let eb = eb.unwrap();
            // The junction plane: the meridian of an arc, else ⟂ the lines.
            let n = match (elems[ea].path, elems[eb].path) {
                (Path::Arc { .. }, _) => out_dir(solid, elems[ea].edge, v),
                (_, Path::Arc { .. }) => out_dir(solid, elems[eb].edge, v),
                _ => (out_dir(solid, elems[ea].edge, v) - out_dir(solid, elems[eb].edge, v))
                    .normalize(),
            };
            for &(i, end) in list {
                elems[i].caps[end] = Some(cap(&elems[i], p, n, None));
            }
            junctions.push((ea, eb));
            continue;
        }
        // Minimal propagation: an edge continued tangentially by an edge
        // that is not chamfered stops on the plane perpendicular to it.
        let open = |i: usize| {
            let e = elems[i].edge;
            (0..solid.edges.len()).any(|f| {
                let other = &solid.edges[f];
                !elems.iter().any(|el| el.edge == f)
                    && !other.seam
                    && !other.is_closed()
                    && (other.start == v || other.end == v)
                    && tangent(solid, e, f, v)
            })
        };
        if list.iter().any(|&(i, _)| open(i)) {
            if list.len() > 1 {
                return Err(refuse(
                    "a chamfer stopping at a tangent edge meets another chamfered edge here",
                ));
            }
            if faces.len() != 3 {
                return Err(refuse(
                    "a chamfer stops at a tangent edge at a vertex of more than three faces",
                ));
            }
            let (i, end) = list[0];
            let other = *faces
                .iter()
                .find(|f| !elems[i].faces.contains(f))
                .ok_or_else(|| refuse("the vertex has no end face"))?;
            let mut c = cap(&elems[i], p, out_dir(solid, elems[i].edge, v), None);
            c.stop = Some((v, other));
            elems[i].caps[end] = Some(c);
            continue;
        }
        if list.len() > 3 {
            return Err(refuse("more than three chamfered edges meet here"));
        }
        if faces.len() != 3 {
            return Err(refuse(
                "a chamfered edge ends at a vertex of more than three faces",
            ));
        }
        let mix = mixed_vertex(solid, elems, v, list).map_err(refuse)?;
        if let Some(m) = &mix {
            // Each convex tool ends on the other's chamfer plane.
            for k in 0..2 {
                let (i, j) = (m.convex[k], m.convex[1 - k]);
                let end = list.iter().find(|x| x.0 == i).unwrap().1;
                elems[i].caps[end] = Some(Cap {
                    origin: p,
                    n: DVec3::ZERO,
                    face: None,
                    beyond: false,
                    on: Some(j),
                    stop: None,
                    into: false,
                });
            }
        }
        for &(i, end) in list {
            if mix.as_ref().is_some_and(|m| m.convex.contains(&i)) {
                continue;
            }
            let el = &elems[i];
            let e = *faces
                .iter()
                .find(|f| !el.faces.contains(f))
                .ok_or_else(|| refuse("the vertex has no end face"))?;
            let Some(plane) = solid.faces[e].plane() else {
                if list.len() > 1 {
                    return Err(refuse("chamfered edges meet at a vertex on a curved face"));
                }
                let c = curved_end(solid, el, v, e).map_err(refuse)?;
                elems[i].caps[end] = Some(c);
                continue;
            };
            let n = plane.normal();
            match el.path {
                Path::Line { t, .. } => {
                    if n.dot(t).abs() < 1e-3 {
                        return Err(refuse("the end face is nearly parallel to the edge"));
                    }
                }
                Path::Arc { circle, .. } => {
                    let axis = circle.normal();
                    if n.dot(axis).abs() > 1e-9
                        || n.dot(circle.center - plane.origin).abs() > tol::LINEAR
                    {
                        // Not a meridian plane (a bore arc ending on a
                        // keyway wall): the tool runs on past it.
                        if list.len() > 1 {
                            return Err(refuse(
                                "chamfered edges meet on a face that does not contain the arc's axis",
                            ));
                        }
                        elems[i].caps[end] = Some(curved_end(solid, el, v, e).map_err(refuse)?);
                        continue;
                    }
                }
            }
            elems[i].caps[end] = Some(cap(&elems[i], plane.origin, n, Some(e)));
        }
        match mix {
            Some(m) => mixed.push(m),
            None if list.len() == 3 => corners.push((v, elems[ea].convex)),
            None => {}
        }
    }
    Ok(Vertices {
        junctions,
        corners,
        mixed,
    })
}

/// Whether the chamfered edges `list` (element, end) at the three-face
/// vertex `v` make a vertex of mixed convexity: two convex edges whose third
/// edge is concave, chamfered or not. Other mixes are refused (the text).
fn mixed_vertex(
    solid: &Solid,
    elems: &[Element],
    v: VertexId,
    list: &[(usize, usize)],
) -> Result<Option<Mixed>, &'static str> {
    let convex: Vec<usize> = list
        .iter()
        .filter(|x| elems[x.0].convex)
        .map(|x| x.0)
        .collect();
    let concave: Vec<usize> = list
        .iter()
        .filter(|x| !elems[x.0].convex)
        .map(|x| x.0)
        .collect();
    if list.len() < 2 || convex.is_empty() || (convex.len() == 1 && concave.is_empty()) {
        return Ok(None);
    }
    if convex.len() == 1 {
        return Err("a convex chamfered edge meets concave ones here (only two convex edges and one concave edge are supported)");
    }
    let (e1, e2) = (&elems[convex[0]], &elems[convex[1]]);
    let Some(f) = e1.faces.iter().copied().find(|x| e2.faces.contains(x)) else {
        return Err("the convex chamfered edges here share no face");
    };
    let a = if e1.faces[0] == f {
        e1.faces[1]
    } else {
        e1.faces[0]
    };
    let b = if e2.faces[0] == f {
        e2.faces[1]
    } else {
        e2.faces[0]
    };
    // The third edge at the vertex, between `a` and `b`.
    let third = (0..solid.edges.len()).find(|&e| {
        let edge = &solid.edges[e];
        let fs = solid.edge_faces(e);
        (edge.start == v || edge.end == v) && fs.len() == 2 && fs.contains(&a) && fs.contains(&b)
    });
    let concave_third = match (concave.first(), third) {
        (Some(&i), Some(e)) if elems[i].edge == e => true,
        (Some(_), _) => {
            return Err("the chamfered edges here are not the three edges of the vertex")
        }
        (None, Some(e)) => element(solid, e).is_ok_and(|el| !el.convex),
        (None, None) => false,
    };
    if !concave_third {
        return Ok(None);
    }
    let planar = [f, a, b].iter().all(|&x| solid.faces[x].plane().is_some());
    let lines = list
        .iter()
        .all(|x| matches!(elems[x.0].path, Path::Line { .. }));
    if !planar || !lines {
        return Err("a vertex of mixed convexity is supported between three planes only");
    }
    Ok(Some(Mixed {
        vertex: v,
        convex: [convex[0], convex[1]],
        concave: concave.first().copied(),
        face: f,
    }))
}

/// The cap of an element ending at vertex `v` on the curved face `e` (else
/// why there is none): a convex edge leaves the material through it and its
/// tool runs on into the air, or the edge runs into a cylinder and its tool
/// ends inside.
fn curved_end(solid: &Solid, el: &Element, v: VertexId, e: FaceId) -> Result<Cap, &'static str> {
    if let Path::Arc { .. } = el.path {
        // An arc runs on past the face: through it into the air (convex)
        // or into the material behind it (concave).
        let p = solid.vertices[v];
        let t = -out_dir(solid, el.edge, v);
        let f = &solid.faces[e];
        let k = f.normal(f.surface.project(p)).dot(t);
        if (el.convex && k < 0.05) || (!el.convex && k > -0.05) {
            return Err(
                "the chamfered arc ends on a face it does not run through (it would have to turn along it)",
            );
        }
        return Ok(Cap {
            origin: p,
            n: t,
            face: Some(e),
            beyond: true,
            on: None,
            stop: None,
            into: false,
        });
    }
    let p = solid.vertices[v];
    // Beyond the vertex, away from the edge.
    let t = -out_dir(solid, el.edge, v);
    let f = &solid.faces[e];
    let n = f.normal(f.surface.project(p));
    if !el.convex {
        // Into a cylindrical boss (a rib's foot ending on a hub) or a hole
        // (a wall's root cut by a bolt's spot face).
        let runs_in = if f.reversed { n.dot(t) } else { -n.dot(t) };
        if !matches!(f.surface, Surface::Cylinder(_)) || runs_in < 0.1 {
            return Err(
                "a concave chamfered edge ends on a curved face that is not a cylinder it runs into",
            );
        }
        return Ok(Cap {
            origin: p,
            n: t,
            face: Some(e),
            beyond: false,
            on: None,
            stop: None,
            into: true,
        });
    }
    if n.dot(t) < 0.1 {
        // Into a cylindrical boss (a rib's top edge ending on a hub).
        let boss = matches!(f.surface, Surface::Cylinder(_)) && !f.reversed;
        if boss && n.dot(t) <= -0.1 {
            return Ok(Cap {
                origin: p,
                n: t,
                face: Some(e),
                beyond: false,
                on: None,
                stop: None,
                into: true,
            });
        }
        return Err("a chamfered edge ends against a curved face it does not leave through");
    }
    Ok(Cap {
        origin: p,
        n: t,
        face: Some(e),
        beyond: true,
        on: None,
        stop: None,
        into: false,
    })
}

/// How far the tool's section `tri` (at the end vertex) must be moved along
/// `t` until every point of it is outside the surface of face `e`; `None`
/// beyond `reach`.
fn clearance(solid: &Solid, e: FaceId, tri: [DVec3; 3], t: DVec3, reach: f64) -> Option<f64> {
    let f = &solid.faces[e];
    let outside = |x: DVec3| {
        let (uv, q) = f.surface.closest(x);
        (x - q).dot(f.normal(uv)) > tol::LINEAR
    };
    const N: usize = 16;
    let step = reach / 256.0;
    let mut d = 0.0f64;
    for i in 0..=N {
        for j in 0..=N - i {
            let (a, b) = (i as f64 / N as f64, j as f64 / N as f64);
            let q = tri[0] + (tri[1] - tri[0]) * a + (tri[2] - tri[0]) * b;
            let mut s = 0.0;
            while !outside(q + t * s) {
                s += step;
                if s > reach {
                    return None;
                }
            }
            d = d.max(s);
        }
    }
    Some(d + step)
}

/// How far the tool's section `tri` (at the end vertex) must be moved along
/// `t` into the cylindrical boss of face `e` until every corner lies inside
/// the cylinder by a margin (`m` the smaller chamfer length); `None` when no
/// such place exists.
fn run_in(solid: &Solid, e: FaceId, tri: [DVec3; 3], t: DVec3, m: f64) -> Option<f64> {
    let Surface::Cylinder(cy) = &solid.faces[e].surface else {
        return None;
    };
    let limit = cy.radius - (0.1 * cy.radius).min(0.5 * m);
    let z = cy.frame.z;
    let flat = |w: DVec3| w - z * w.dot(z);
    let d = flat(t);
    let a = d.dot(d);
    if a <= 1e-12 {
        return None;
    }
    let (mut lo, mut hi) = (0.0f64, f64::INFINITY);
    for q in tri {
        // |w + d·s|² ≤ limit²
        let w = flat(q - cy.frame.origin);
        let (b, c) = (2.0 * w.dot(d), w.dot(w) - limit * limit);
        let disc = b * b - 4.0 * a * c;
        if disc <= 0.0 {
            return None;
        }
        let root = disc.sqrt();
        lo = lo.max((-b - root) / (2.0 * a));
        hi = hi.min((-b + root) / (2.0 * a));
    }
    (lo <= hi).then_some(lo.max(10.0 * tol::LINEAR))
}

/// `tool` with the cylinder of the boss face `f` cut out of it (the boss's
/// own surface, so that the booleans meet it exactly); the faces the cut
/// adds are auxiliary.
fn cut_boss(
    solid: &Solid,
    el: &Element,
    f: FaceId,
    (s, tags): (Solid, Vec<ToolTag>),
    max: f64,
) -> Result<(Solid, Vec<ToolTag>), ChamferError> {
    let Surface::Cylinder(cy) = &solid.faces[f].surface else {
        return Ok((s, tags));
    };
    let z = cy.frame.z;
    let along = |p: DVec3| (p - cy.frame.origin).dot(z);
    let (lo, hi) = s
        .vertices
        .iter()
        .fold((f64::MAX, f64::MIN), |(lo, hi), &p| {
            (lo.min(along(p)), hi.max(along(p)))
        });
    let margin = 2.0 * max + 1.0;
    let frame = crate::geom::Frame {
        origin: cy.frame.origin + z * (lo - margin),
        ..cy.frame
    };
    let mut boss = crate::primitive::make_cylinder(&frame, cy.radius, hi - lo + 2.0 * margin)
        .map_err(|_| not_built(el, "the chamfer tool could not be trimmed by the boss"))?;
    for face in &mut boss.faces {
        if matches!(face.surface, Surface::Cylinder(_)) {
            face.surface = solid.faces[f].surface.clone();
        }
    }
    let BooleanResult::Solid { solid: t, history } =
        subtract(&s, &boss).map_err(ChamferError::Boolean)?
    else {
        return Err(ChamferError::DoesNotFit {
            faces: el.faces.to_vec(),
        });
    };
    let tags = history
        .faces
        .iter()
        .map(|h| match h.source.operand {
            Operand::A => tags[h.source.face],
            Operand::B => ToolTag::Aux,
        })
        .collect();
    Ok((t, tags))
}

/// Chooses the face carrying length 1 for every chain.
fn sides(
    elems: &mut [Element],
    junctions: &[(usize, usize)],
    spec: &ChamferSpec,
) -> Result<(), ChamferError> {
    for start in 0..elems.len() {
        if elems[start].first.is_some() {
            continue;
        }
        // The chain of `start`.
        let mut chain = vec![start];
        let mut k = 0;
        while k < chain.len() {
            for &(a, b) in junctions {
                for (x, y) in [(a, b), (b, a)] {
                    if x == chain[k] && !chain.contains(&y) {
                        chain.push(y);
                    }
                }
            }
            k += 1;
        }
        let (seed, first) = match spec.reference {
            Some(r) => match chain
                .iter()
                .find_map(|&i| elems[i].faces.iter().position(|&f| f == r).map(|p| (i, p)))
            {
                Some(found) => found,
                None if spec.symmetric_lengths() => (start, 0),
                None => {
                    return Err(ChamferError::ReferenceNotAdjacent {
                        face: r,
                        edge: elems[start].edge,
                    })
                }
            },
            None => (start, 0),
        };
        let first = if spec.swaps(chain.iter().map(|&i| elems[i].edge)) {
            1 - first
        } else {
            first
        };
        elems[seed].first = Some(first);
        let mut done = vec![seed];
        while done.len() < chain.len() {
            let before = done.len();
            for &(a, b) in junctions {
                for (x, y) in [(a, b), (b, a)] {
                    if done.contains(&x) && !done.contains(&y) {
                        let fx = elems[x].faces[elems[x].first.unwrap()];
                        let ox = elems[x].faces[1 - elems[x].first.unwrap()];
                        let f = if let Some(p) = elems[y].faces.iter().position(|&f| f == fx) {
                            p
                        } else if let Some(p) = elems[y].faces.iter().position(|&f| f == ox) {
                            1 - p
                        } else {
                            0
                        };
                        elems[y].first = Some(f);
                        done.push(y);
                    }
                }
            }
            if done.len() == before {
                break;
            }
        }
    }
    Ok(())
}

/// The angle between the faces' inward directions at the middle of the edge
/// (the material angle of a convex edge, the air angle of a concave one).
fn wedge_angle(solid: &Solid, el: &Element) -> f64 {
    let (p, t) = el.mid();
    let (_, ua) = local(solid, el.faces[0], false, p, t);
    let (_, ub) = local(solid, el.faces[1], true, p, t);
    ua.dot(ub).clamp(-1.0, 1.0).acos()
}

/// The section of face `k` in the section plane at the edge point `p`, when
/// it is a circle (centre, radius): a cylinder along a straight edge, a
/// sphere or a torus about a circular one.
fn meridian(solid: &Solid, el: &Element, k: usize, p: DVec3) -> Option<(DVec3, f64)> {
    match (el.path, solid.faces[el.faces[k]].surface.clone()) {
        (Path::Line { .. }, Surface::Cylinder(cy)) => {
            let o = cy.frame.origin;
            Some((o + cy.frame.z * (p - o).dot(cy.frame.z), cy.radius))
        }
        (Path::Arc { .. }, Surface::Sphere(sp)) => Some((sp.frame.origin, sp.radius)),
        (Path::Arc { .. }, Surface::Torus(to)) => {
            let d = p - to.frame.origin;
            let radial = (d - to.frame.z * d.dot(to.frame.z)).normalize();
            Some((to.frame.origin + radial * to.major, to.minor))
        }
        _ => None,
    }
}

/// The end of the chamfer on face `k`, `l` from the edge point `p`: along
/// the face's straight direction across the edge, or, where the face's
/// section is a circle, the point of that circle at chord distance `l`.
fn chamfer_point(
    solid: &Solid,
    el: &Element,
    k: usize,
    p: DVec3,
    t: DVec3,
    l: f64,
) -> Option<DVec3> {
    let (_, u) = local(solid, el.faces[k], k == 1, p, t);
    match meridian(solid, el, k, p) {
        None => Some(p + u * l),
        Some((c, radius)) => {
            let s = l / (2.0 * radius);
            if s >= 1.0 - 1e-9 {
                return None;
            }
            let phi = 2.0 * s.asin();
            Some(c + ((p - c).normalize() * phi.cos() + u * phi.sin()) * radius)
        }
    }
}

fn lengths(solid: &Solid, elems: &mut [Element], spec: &ChamferSpec) -> Result<(), ChamferError> {
    for el in elems.iter_mut() {
        let first = el.first.unwrap_or(0);
        let refuse = |what| ChamferError::Unsupported {
            edge: el.edge,
            faces: el.faces.to_vec(),
            what,
        };
        let (l1, l2) = match spec.mode.on_faces(wedge_angle(solid, el)) {
            ChamferMode::TwoLengths { length1, length2 } => (length1, length2),
            ChamferMode::LengthAngle { length, angle }
            | ChamferMode::ChordAngle {
                chord: length,
                angle,
            }
            | ChamferMode::HeightAngle {
                height: length,
                angle,
            } => {
                let (p, t) = el.mid();
                if let Some(k) = (0..2).find(|&k| meridian(solid, el, k, p).is_some()) {
                    if k == first {
                        return Err(refuse(
                            "with an angle, length 1 must lie on the face with a straight section here",
                        ));
                    }
                    let (center, radius) = meridian(solid, el, k, p).unwrap();
                    // The chamfer line from length 1 on the other face, at the
                    // angle to it, up to the circle.
                    let (_, ua) = local(solid, el.faces[first], first == 1, p, t);
                    let (_, ub) = local(solid, el.faces[k], k == 1, p, t);
                    let qa = p + ua * length;
                    let w = (ub - ua * ub.dot(ua)).normalize();
                    let d = -ua * angle.cos() + w * angle.sin();
                    let f = qa - center;
                    let (b, c) = (f.dot(d), f.length_squared() - radius * radius);
                    let disc = b * b - c;
                    let s = [-b - disc.max(0.0).sqrt(), -b + disc.max(0.0).sqrt()]
                        .into_iter()
                        .find(|&s| s > tol::LINEAR);
                    match s {
                        Some(s) if disc >= 0.0 => (length, (qa + d * s - p).length()),
                        _ => {
                            return Err(refuse(
                                "the chamfer line at this angle misses the curved face",
                            ))
                        }
                    }
                } else {
                    let psi = wedge_angle(solid, el);
                    if psi + angle >= PI - 1e-6 {
                        return Err(refuse(
                            "the angle is too large for the angle between the faces",
                        ));
                    }
                    (length, length * angle.sin() / (psi + angle).sin())
                }
            }
        };
        el.lengths[first] = l1;
        el.lengths[1 - first] = l2;
    }
    Ok(())
}

/// The point where the lines `a + s·da` and `b + r·db` (in one plane) meet.
fn meet(a: DVec3, da: DVec3, b: DVec3, db: DVec3) -> Option<DVec3> {
    let x = da.cross(db);
    if x.length() <= 1e-9 * da.length() * db.length() {
        return None;
    }
    Some(a + da * ((b - a).cross(db).dot(x) / x.length_squared()))
}

/// The section triangle of the tool at `p` (edge tangent `t`): two points on
/// the chamfer line beyond its ends on the faces, and an apex outside the
/// material (convex) or inside it (concave). Also the chamfer's ends on the
/// two faces. `reach` scales how far the tool goes past the chamfer.
///
/// On a cylinder along the edge that bulges towards the tool's outside, the
/// tool's side there is the line through the extended chamfer end parallel to
/// the cylinder's tangent at the chamfer end (it clears the cylinder); on one
/// that bulges the other way, the extension and the apex are kept inside the
/// cylinder's circle.
fn section(
    solid: &Solid,
    el: &Element,
    p: DVec3,
    t: DVec3,
    reach: f64,
) -> Result<([DVec3; 3], [DVec3; 2]), ChamferError> {
    let (na, _) = local(solid, el.faces[0], false, p, t);
    let (nb, _) = local(solid, el.faces[1], true, p, t);
    let [la, lb] = el.lengths;
    let too_large = || ChamferError::DoesNotFit {
        faces: el.faces.to_vec(),
    };
    let qa = chamfer_point(solid, el, 0, p, t, la).ok_or_else(too_large)?;
    let qb = chamfer_point(solid, el, 1, p, t, lb).ok_or_else(too_large)?;
    let c = (qb - qa).normalize();
    let m = reach * la.min(lb);
    let s = if el.convex { 1.0 } else { -1.0 };
    let bisector = (na + nb).normalize_or_zero();
    let points = |e: f64, h: f64| [qa - c * e, qb + c * e, p + bisector * (s * h)];
    let mut pts = points(0.2 * m, 0.5 * m);
    for k in 0..2 {
        let Some((center, radius)) = meridian(solid, el, k, p) else {
            continue;
        };
        let material_inside = [na, nb][k].dot(p - center) > 0.0;
        if el.convex == material_inside {
            let q = [qa, qb][k];
            let dir = t.cross(q - center);
            let other = pts[1 - k];
            let x = meet(pts[k], dir, other, pts[2] - other)
                .filter(|x| (*x - p).length() <= 20.0 * la.max(lb))
                .ok_or_else(|| not_built(el, "the chamfer tool could not be built"))?;
            pts[2] = x;
        } else {
            let inside = |x: DVec3| (x - center).length() < radius - tol::LINEAR;
            let mut f = 1.0;
            while !(inside(pts[k]) && inside(pts[2])) {
                f /= 2.0;
                if f < 1e-3 {
                    return Err(not_built(el, "the chamfer tool could not be built"));
                }
                pts = points(0.2 * m * f, 0.5 * m * f);
            }
        }
    }
    Ok((pts, [qa, qb]))
}

/// The half-space bounded by the plane through `a`, `b` and direction `t`
/// that contains `inside`.
fn side_plane(a: DVec3, b: DVec3, t: DVec3, inside: DVec3) -> HalfSpace {
    let n = (b - a).cross(t).normalize();
    let n = if n.dot(inside - a) > 0.0 { -n } else { n };
    HalfSpace::through(a, n)
}

fn not_built(el: &Element, what: &'static str) -> ChamferError {
    ChamferError::Unsupported {
        edge: el.edge,
        faces: el.faces.to_vec(),
        what,
    }
}

/// The tool of one element with the tag of every face.
fn tool(
    solid: &Solid,
    elems: &[Element],
    i: usize,
    reach: f64,
) -> Result<(Solid, Vec<ToolTag>), ChamferError> {
    let el = &elems[i];
    let max = el.lengths[0].max(el.lengths[1]);
    match el.path {
        Path::Line { p0, p1, t } => {
            let ([a, b, apex], _) = section(solid, el, p0, t, reach)?;
            let mut planes = vec![
                side_plane(a, b, t, apex),
                side_plane(b, apex, t, a),
                side_plane(apex, a, t, b),
            ];
            let mut plane_tags = vec![ToolTag::Chamfer(el.edge), ToolTag::Aux, ToolTag::Aux];
            for c in el.caps.iter().flatten() {
                if let Some(j) = c.on {
                    // Beyond the other convex chamfer at a vertex of mixed
                    // convexity: on its plane, part of its chamfer face.
                    let h = chamfer_plane(solid, &elems[j], reach)?;
                    if h.dist((p0 + p1) / 2.0) >= -tol::LINEAR {
                        return Err(not_built(
                            el,
                            "the chamfers at a vertex of mixed convexity do not meet",
                        ));
                    }
                    planes.push(h);
                    plane_tags.push(ToolTag::Chamfer(elems[j].edge));
                    continue;
                }
                plane_tags.push(match c.stop {
                    Some((v, _)) => ToolTag::End(el.edge, v),
                    None => ToolTag::Aux,
                });
                let mut origin = c.origin;
                if c.into {
                    let shift = origin - p0;
                    let tri = [a + shift, b + shift, apex + shift];
                    let m = el.lengths[0].min(el.lengths[1]);
                    let d = run_in(solid, c.face.unwrap(), tri, c.n, m).ok_or_else(|| {
                        not_built(
                            el,
                            "the chamfer does not fit inside the cylindrical face it runs into",
                        )
                    })?;
                    origin += c.n * d;
                }
                if c.beyond {
                    // Past the curved end face, by a margin into the air.
                    let shift = origin - p0;
                    let tri = [a + shift, b + shift, apex + shift];
                    let m = el.lengths[0].min(el.lengths[1]);
                    let d = clearance(solid, c.face.unwrap(), tri, c.n, 4.0 * max + m).ok_or_else(
                        || not_built(el, "the chamfer cannot be ended on the curved face"),
                    )?;
                    origin += c.n * (d + 0.2 * m);
                }
                planes.push(HalfSpace::through(origin, c.n));
            }
            let size = (p1 - p0).length() + 10.0 * max;
            let (s, idx) = convex_polyhedron(&planes, (p0 + p1) / 2.0, size)
                .ok_or_else(|| not_built(el, "the chamfer tool could not be built"))?;
            let mut tool = (s, idx.iter().map(|&k| plane_tags[k]).collect());
            // A boss keeps its material, a hole stays open: its cylinder is
            // cut out of the tool. Material added inside a boss is no harm.
            for c in el.caps.iter().flatten().filter(|c| {
                c.into && (el.convex || c.face.is_some_and(|f| solid.faces[f].reversed))
            }) {
                tool = cut_boss(solid, el, c.face.unwrap(), tool, max)?;
            }
            Ok(tool)
        }
        Path::Arc {
            circle,
            t0,
            t1,
            closed,
        } => {
            let curve = Curve::Circle(circle);
            let o = curve.eval(t0);
            let ([a, b, apex], _) = section(solid, el, o, curve.d1(t0).normalize(), reach)?;
            let x = (o - circle.center).normalize();
            let y = circle.normal();
            let plane = Plane {
                origin: circle.center,
                x,
                y,
            };
            let pts: Vec<DVec2> = [a, b, apex]
                .iter()
                .map(|&q| DVec2::new((q - circle.center).dot(x), (q - circle.center).dot(y)))
                .collect();
            if pts.iter().any(|q| q.x <= 10.0 * tol::LINEAR) {
                return Err(ChamferError::DoesNotFit {
                    faces: el.faces.to_vec(),
                });
            }
            let mut lp = Loop::polygon(pts, vec![0, 1, 2]);
            if area(&lp.points) < 0.0 {
                lp = lp.reversed();
            }
            let region = Region {
                outer: lp,
                holes: Vec::new(),
            };
            // Run on past end faces that are not meridian planes.
            let outline = region.outer.outline();
            let mut run = [0.0; 2];
            for (k, c) in el.caps.iter().enumerate() {
                if let Some(c) = c.filter(|c| c.beyond) {
                    let (t, dir) = if k == 0 { (t0, -1.0) } else { (t1, 1.0) };
                    run[k] = crate::fillet::arc_run_on(
                        solid,
                        c.face.expect("a run-on cap lies on a face"),
                        &circle,
                        t,
                        dir,
                        &outline,
                        el.convex,
                    )
                    .ok_or_else(|| {
                        not_built(el, "the chamfer cannot be ended on the face it runs into")
                    })?;
                }
            }
            let plane = if run[0] > 0.0 {
                Plane {
                    x: (curve.eval(t0 - run[0]) - circle.center).normalize(),
                    ..plane
                }
            } else {
                plane
            };
            let span = t1 - t0 + run[0] + run[1];
            let angle = if closed || span >= TAU - 1e-9 {
                TAU
            } else {
                span
            };
            let (s, ftags) = revolve(&plane, &[region], DVec2::ZERO, DVec2::Y, angle)
                .map_err(|_| not_built(el, "the chamfer tool could not be built"))?;
            let tags = ftags
                .iter()
                .map(|t| {
                    let stop = |k: usize| match el.caps[k].and_then(|c| c.stop) {
                        Some((v, _)) => ToolTag::End(el.edge, v),
                        None => ToolTag::Aux,
                    };
                    match t {
                        FaceTag::Side { curve: 0 } => ToolTag::Chamfer(el.edge),
                        // The revolution starts in the meridian of the arc's
                        // start.
                        FaceTag::StartCap { .. } => stop(0),
                        FaceTag::EndCap { .. } => stop(1),
                        _ => ToolTag::Aux,
                    }
                })
                .collect();
            Ok((s, tags))
        }
    }
}

/// The half-space bounded by the chamfer plane of a straight element on the
/// side of its tool's apex (the air for a convex edge, the material for a
/// concave one).
fn chamfer_plane(solid: &Solid, el: &Element, reach: f64) -> Result<HalfSpace, ChamferError> {
    let Path::Line { p0, t, .. } = el.path else {
        return Err(not_built(el, "the chamfer of an arc has no plane"));
    };
    let ([a, b, apex], _) = section(solid, el, p0, t, reach)?;
    Ok(side_plane(a, b, t, apex))
}

/// The tool at a vertex of mixed convexity whose concave edge is chamfered
/// too: the material beyond both convex chamfer planes, up to a little past
/// the shared face and the concave chamfer (which the convex chamfers cut).
fn mixed_tool(
    solid: &Solid,
    elems: &[Element],
    m: &Mixed,
    reach: f64,
) -> Result<(Solid, Vec<ToolTag>), ChamferError> {
    let refuse = |what| ChamferError::UnsupportedVertex {
        vertex: m.vertex,
        faces: solid.vertex_faces(m.vertex),
        what,
    };
    let ids = [m.convex[0], m.convex[1], m.concave.unwrap()];
    let mut min = f64::INFINITY;
    let mut max = 0.0f64;
    for &i in &ids {
        min = min.min(elems[i].lengths[0].min(elems[i].lengths[1]));
        max = max.max(elems[i].lengths[0].max(elems[i].lengths[1]));
    }
    let margin = 0.1 * reach * min;
    let h1 = chamfer_plane(solid, &elems[ids[0]], reach)?;
    let h2 = chamfer_plane(solid, &elems[ids[1]], reach)?;
    let h3 = chamfer_plane(solid, &elems[ids[2]], reach)?;
    let plane = solid.faces[m.face].plane().unwrap();
    let n = plane.normal();
    let planes = [
        h1,
        h2,
        HalfSpace {
            n,
            d: n.dot(plane.origin) + margin,
        },
        HalfSpace {
            n: h3.n,
            d: h3.d + margin,
        },
    ];
    let (s, idx) = convex_polyhedron(&planes, solid.vertices[m.vertex], 10.0 * max)
        .ok_or_else(|| refuse("the chamfers at this vertex of mixed convexity do not meet"))?;
    let tags = idx
        .iter()
        .map(|&k| match k {
            0 => ToolTag::Chamfer(elems[ids[0]].edge),
            1 => ToolTag::Chamfer(elems[ids[1]].edge),
            _ => ToolTag::Aux,
        })
        .collect();
    Ok((s, tags))
}

fn all_faces(elems: &[Element]) -> Vec<FaceId> {
    let mut v: Vec<FaceId> = elems.iter().flat_map(|el| el.faces).collect();
    v.sort_unstable();
    v.dedup();
    v
}
