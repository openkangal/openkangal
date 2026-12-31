// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constant-radius edge fillet, the kernel operation of the Edge Fillet
//! feature (docs/design/fillet.md).
//!
//! A ball of the fillet radius rolls along every filleted edge, touching
//! both faces. The material between the faces and the ball (convex edges)
//! is removed, the air between them (concave edges) is filled. That region
//! is built as exact **tool solids**, one per edge plus one per corner where
//! three filleted edges meet; the tools of each kind are united and the
//! result is `solid − convex tools ∪ concave tools`, computed by the kernel
//! booleans — the frame of the chamfer (docs/design/chamfer.md), with the
//! rolling ball's arc in the section instead of the chamfer line.
//!
//! | Edge | Faces | Tool | Fillet face |
//! |------|-------|------|-------------|
//! | line | plane / plane | prism of the section (an arc in it), clipped by the end faces' planes | cylinder |
//! | line | plane / cylinder along its axis | the same prism; the ball touches the cylinder's circle | cylinder |
//! | circle or arc | plane ⟂ axis / coaxial cylinder | revolution of the section | torus |
//! | corner of three filleted lines | three planes | corner cell minus the ball | sphere |
//! | line ending on earlier fillets of the same radius | the corner they cut away | corner cell minus the ball | sphere |
//! | concave line running into a cylindrical boss | — | prism run on into the boss | cylinder trimmed by the boss |
//!
//! A closed tangent chain of general edges (neither lines nor circles:
//! ellipses, intersection curves) between two faces is not built by tools
//! but by surgery in `general`: a swept rational B-spline face replaces
//! the chain (docs/design/fillet-general.md).
//!
//! How a line ends at a vertex that is not three planes is decided in
//! `ends` (docs/design/fillet-corners.md).
//!
//! The fillet face is tangent to both faces of its edge: the booleans meet
//! the tangent contact exactly (plane / cylinder along a line, plane or
//! cylinder / coaxial torus along a circle, sphere / cylinder along a
//! circle). The result is then checked against the request as for the
//! chamfer: every face not next to a filleted edge is unchanged, every face
//! next to one is still one face, every fillet face is one face and no
//! auxiliary tool face is left. A fillet that does not fit is an error,
//! never a solid with consumed faces.

mod depth;
mod earlier;
mod ends;
mod error;
use depth::{fillet_analytic, DEPTHS};
pub(crate) use ends::arc_run_on;
pub use error::FilletError;
mod fit;
mod foot_loop;
pub(crate) mod general;
mod holes;
mod law;
pub use law::LawKind;
mod largest;
pub use largest::{largest_that_fits, room, two_digits, up_to_each_other, up_to_the_end, Room};
pub(crate) use law::RadiusLaw;
mod odd_first;
mod onto_larger;
mod open;
mod over_smaller;
pub(crate) mod routes;
mod tritangent;
pub use tritangent::fillet_tritangent;
mod variable;
mod verify;
pub use variable::{fillet_variable, VariableRadius};
pub(crate) mod poly;
mod profile;
pub use profile::SectionShape;
pub(crate) mod root;
pub(crate) mod shaped;
pub use shaped::*;
mod skin;
mod spine;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_cone;
#[cfg(test)]
mod tests_corners;
#[cfg(test)]
mod tests_cross;
#[cfg(test)]
pub(crate) mod tests_freeform;
#[cfg(test)]
mod tests_general;
#[cfg(test)]
mod tests_link;
#[cfg(test)]
mod tests_onto_larger;
#[cfg(test)]
mod tests_open;
#[cfg(test)]
mod tests_parts;
#[cfg(test)]
pub(crate) mod tests_reach;
#[cfg(test)]
mod tests_root;
#[cfg(test)]
mod tests_sides;
#[cfg(test)]
mod tests_tritangent;
#[cfg(test)]
mod tests_variable;
#[cfg(test)]
mod tests_web_and_rib;
mod tight;
mod turns_back;

use crate::boolean::{intersect, subtract, unite, BooleanError, BooleanResult, Operand};
use crate::brep::{CoEdge, EdgeId, FaceId, Solid, VertexId};
use crate::check::check_solid;
use crate::curve::{Circle, Curve};
use crate::dressup::{
    self, compose, local, out_dir, propagate, tangent, three_planes, unite_all, uses,
};
use crate::geom::{Frame, Plane};
use crate::primitive::make_sphere;
use crate::prism::{prism, FaceTag};
use crate::profile::{Loop, LoopKind, Region, Seg};
use crate::revolve::{revolve, RevolveError};
use crate::surface::Surface;
use crate::tol;
use glam::{DVec2, DVec3};
use poly::{convex_polyhedron, HalfSpace};
use std::collections::BTreeMap;
use std::f64::consts::TAU;
use verify::{all_faces, verify};

/// Where a face of the result comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilletFace {
    /// A face of the input; `modified` when it was trimmed (or, at concave
    /// fillets, extended).
    Input { face: FaceId, modified: bool },
    /// The fillet face (cylinder or torus) of input edge `edge`; `merged`
    /// lists further filleted edges whose fillet faces lie on the same
    /// surface and were joined into it (collinear pieces of one chain).
    Fillet { edge: EdgeId, merged: Vec<EdgeId> },
    /// The sphere patch at input vertex `vertex`, where three filleted edges
    /// meet.
    Corner { vertex: VertexId },
    /// With Minimal propagation: the step face where the fillet of input
    /// edge `edge` stops at its vertex `vertex`, because the edge that
    /// continues it tangentially there is not filleted. In the plane ⟂ the
    /// edge at the vertex.
    End { edge: EdgeId, vertex: VertexId },
    /// The end face where the fillet of input edge `edge` stops at the
    /// limit `limit` of its request; `side` tells the ends of one stretch
    /// apart (0 where the edge's chain enters it, 1 where it leaves).
    Stop {
        edge: EdgeId,
        limit: usize,
        side: usize,
    },
}

/// A filleted solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Filleted {
    /// Passes [`check_solid`].
    pub solid: Solid,
    /// For every face of `solid`, where it comes from.
    pub faces: Vec<FilletFace>,
    /// The filleted input edges: the requested ones and the tangent
    /// continuations added by propagation, in that order.
    pub edges: Vec<EdgeId>,
}

/// The geometry of a filleted edge.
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
    /// An arc ending on a face that is not a meridian plane of it: the tool
    /// runs on past the vertex until its whole section lies beyond that
    /// face (in the air for a convex fillet, in the material for a concave
    /// one), and the face trims the fillet; `origin` and `n` are unused.
    run_on: bool,
    /// Minimal propagation: the tool stops here, on the plane ⟂ the edge at
    /// the vertex, because the edge continuing it tangentially is not
    /// filleted; the cap is a face of the result (`ToolTag::End`). The
    /// vertex.
    stop: Option<VertexId>,
}

#[derive(Clone, Debug)]
struct Element {
    edge: EdgeId,
    path: Path,
    /// `[face using the edge forward, face using it reversed]`.
    faces: [FaceId; 2],
    convex: bool,
    /// At the start and the end vertex (none for a closed edge).
    caps: [Option<Cap>; 2],
    /// Further input faces the fillet may change: earlier fillet faces at a
    /// corner they cut away, a boss the fillet runs into.
    extra: Vec<FaceId>,
    /// Cylindrical boss faces a convex edge runs into, and holes a concave
    /// fillet runs over: their cylinders are cut out of the tool, so the
    /// fillet runs out on them.
    trim: Vec<FaceId>,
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

    fn unsupported(&self, what: &'static str) -> FilletError {
        FilletError::Unsupported {
            edge: self.edge,
            faces: self.faces.to_vec(),
            what,
        }
    }
}

/// What made a face of a tool (or of the united tools).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ToolTag {
    Fillet(EdgeId),
    Corner(VertexId),
    /// A side or cap of a tool: never part of the result on its own.
    Aux,
    /// The cap of a tool at a junction inside a tangent chain: removed when
    /// the tools of the chain are stitched together.
    Junction,
    /// The cap where the fillet of an edge stops at a vertex (Minimal
    /// propagation).
    End(EdgeId, VertexId),
}

/// Where a face of an intermediate result comes from, first the source.
type Src = dressup::Src<ToolTag>;

type Origin = dressup::Origin<ToolTag>;

/// What a fillet does besides its edges and radius (the options of
/// the Edge Fillet dialog).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FilletOptions {
    /// Minimal propagation: only the given edges are filleted, not
    /// their tangent-continuous neighbours. Where a straight edge goes on
    /// tangentially into an edge left sharp, its fillet stops on the plane
    /// ⟂ the edge at the vertex, leaving a step face
    /// ([`FilletFace::End`]). Some CAD programs run it on past the vertex instead
    /// (docs/design/fillet.md §1).
    pub minimal: bool,
    /// Fillets that overlap on the face between them may meet in an edge, a
    /// ridge where the face was. Otherwise they are refused.
    pub ridge: bool,
}

/// Fillets `edges` of `solid` with a constant `radius` (see the module
/// docs). Tangent-continuous neighbours of the edges are filleted too
/// (tangency propagation).
pub fn fillet(solid: &Solid, edges: &[EdgeId], radius: f64) -> Result<Filleted, FilletError> {
    fillet_with(solid, edges, radius, &FilletOptions::default())
}

/// [`fillet`] with `options` (Minimal propagation).
pub fn fillet_with(
    solid: &Solid,
    edges: &[EdgeId],
    radius: f64,
    options: &FilletOptions,
) -> Result<Filleted, FilletError> {
    let made = fillet_in(solid, edges, radius, options).or_else(|e| match e {
        FilletError::UnsupportedVertex { .. } if !options.minimal => {
            over_smaller::over_smaller(solid, edges, radius)
                .or_else(|| onto_larger::onto_larger(solid, edges, radius))
                .or_else(|| odd_first::odd_first(solid, edges, &|_| radius))
                .ok_or(e)
        }
        _ => Err(e),
    });
    crate::diag::refused(module_path!(), "fillet", made)
}

/// [`fillet_with`] without the log line of a refusal.
fn fillet_in(
    solid: &Solid,
    edges: &[EdgeId],
    radius: f64,
    options: &FilletOptions,
) -> Result<Filleted, FilletError> {
    if !radius.is_finite() || radius <= 10.0 * tol::LINEAR || radius >= tol::MODEL_SIZE {
        return Err(FilletError::BadRadius);
    }
    if edges.is_empty() {
        return Err(FilletError::NoEdges);
    }
    check_solid(solid).map_err(FilletError::InvalidInput)?;
    if let Some(&e) = edges.iter().find(|&&e| e >= solid.edges.len()) {
        return Err(FilletError::UnknownEdge(e));
    }
    let mut list = if options.minimal {
        let mut own: Vec<EdgeId> = Vec::new();
        for &e in edges {
            if !own.contains(&e) {
                own.push(e);
            }
        }
        own
    } else {
        propagate(solid, edges)
    };
    // Closed chains of general edges are swept directly (`general`), after
    // the booleans of the other edges.
    // Loops whose other face changes at corners (the root of a blade on a
    // hub) are swept in pieces (`root`).
    let mut chains: Vec<general::Chain> = Vec::new();
    let mut roots: Vec<root::RootLoop> = Vec::new();
    // Loops around the foot of a block boss (`foot_loop`).
    let mut feet: Vec<foot_loop::FootLoop> = Vec::new();
    for &e in &list {
        if chains.iter().any(|c| c.edges.contains(&e))
            || roots.iter().any(|l| l.edges().contains(&e))
            || feet.iter().any(|l| l.edges().contains(&e))
        {
            continue;
        }
        if !general::is_general(solid, e) {
            let foot = foot_loop::foot_loop(solid, e, &list);
            if let Some(foot) = foot.filter(|f| f.is_sharp() || f.is_tight(solid, radius)) {
                feet.push(foot);
                continue;
            }
            if let Some(chain) = routes::swept_instead(solid, e, radius, &list) {
                chains.push(chain);
                continue;
            }
            // A root loop of lines and circles whose corners the tools
            // cannot turn (a web standing on a boss) is swept too.
            match root::root_loop(solid, e, Some(&list)) {
                Ok(l) => {
                    if root::sweeps_analytic(solid, &l) {
                        roots.push(l);
                    }
                }
                // Part of such a loop picked: the sweep needs all of it.
                Err(not) => {
                    if root::root_loop(solid, e, None)
                        .is_ok_and(|l| root::sweeps_analytic(solid, &l))
                    {
                        return Err(FilletError::Unsupported {
                            edge: e,
                            faces: solid.edge_faces(e),
                            what: not.what,
                        });
                    }
                }
            }
            continue;
        }
        match general::chain_of(solid, e) {
            Ok(chain) => chains.push(chain),
            Err(what) => match root::root_loop(solid, e, Some(&list)) {
                Ok(l) if routes::adds_material(solid, &l) => roots.push(l),
                Ok(_) => return Err(routes::met_at_its_ends(solid, e)),
                Err(not) => {
                    // An open chain ends on the faces that close it.
                    let whole = root::root_loop(solid, e, None);
                    if !whole.is_ok_and(|l| routes::adds_material(solid, &l)) {
                        if let Ok(chain) = routes::through(solid, e) {
                            if routes::is_met(solid, &chain, &list) {
                                return Err(routes::met_at_its_ends(solid, e));
                            }
                            chains.push(chain);
                            continue;
                        }
                    }
                    return Err(FilletError::Unsupported {
                        edge: e,
                        faces: solid.edge_faces(e),
                        what: if general::smooth_junction(solid, e) {
                            general::SMOOTH_JUNCTION
                        } else if not.specific {
                            not.what
                        } else {
                            what
                        },
                    });
                }
            },
        }
    }
    for c in &chains {
        for &e in &c.edges {
            if !list.contains(&e) {
                list.push(e);
            }
        }
    }
    // The lines and arcs of a swept chain (a wall's root round its drafted
    // corners) are swept with it, not filleted by tools as well.
    let in_chain = |e: EdgeId| chains.iter().any(|c| c.edges.contains(&e));
    let in_root = |e: EdgeId| {
        roots.iter().any(|l| l.edges().contains(&e)) || feet.iter().any(|l| l.edges().contains(&e))
    };
    let analytic: Vec<EdgeId> = list
        .iter()
        .copied()
        .filter(|&e| !general::is_general(solid, e) && !in_root(e) && !in_chain(e))
        .collect();
    let (mut current, mut faces) = if analytic.is_empty() {
        let faces = (0..solid.faces.len())
            .map(|face| FilletFace::Input {
                face,
                modified: false,
            })
            .collect();
        (solid.clone(), faces)
    } else {
        fillet_analytic(solid, &analytic, radius, options.ridge)?
    };
    for chain in &chains {
        let here = general::locate(solid, chain, &current).ok_or(FilletError::DoesNotFit {
            faces: chain.faces(),
        })?;
        let (s, face) = routes::sweep(&current, &here, general::Kind::Fillet(radius))
            .map_err(|e| routes::refused(e, chain.edges[0], chain.faces(), &faces))?;
        for f in here.faces() {
            if let Some(FilletFace::Input { modified, .. }) = faces.get_mut(f) {
                *modified = true;
            }
        }
        debug_assert_eq!(face, faces.len());
        faces.push(FilletFace::Fillet {
            edge: chain.edges[0],
            merged: chain.edges[1..].to_vec(),
        });
        current = s;
    }
    for lp in &roots {
        let edges = lp.edges();
        let here = root::locate(solid, lp, &current)
            .ok_or(FilletError::DoesNotFit { faces: lp.faces() })?;
        let (s, face) = root::sweep_root(&current, &here, radius)
            .map_err(|e| routes::refused(e, edges[0], lp.faces(), &faces))?;
        for f in here.faces() {
            if let Some(FilletFace::Input { modified, .. }) = faces.get_mut(f) {
                *modified = true;
            }
        }
        debug_assert_eq!(face, faces.len());
        faces.push(FilletFace::Fillet {
            edge: edges[0],
            merged: edges[1..].to_vec(),
        });
        current = s;
    }
    for lp in &feet {
        let here = foot_loop::locate(solid, lp, &current)
            .ok_or(FilletError::DoesNotFit { faces: lp.faces() })?;
        let (s, new) = foot_loop::sweep(&current, &here, radius)
            .map_err(|e| routes::refused(e, lp.edges()[0], lp.faces(), &faces))?;
        for f in here.faces() {
            if let Some(FilletFace::Input { modified, .. }) = faces.get_mut(f) {
                *modified = true;
            }
        }
        faces.extend(lp.origins(new, &here));
        current = s;
    }
    Ok(Filleted {
        solid: current,
        faces,
        edges: list,
    })
}

/// [`fillet_analytic`] with tools that reach `depth` radii past the faces.
fn fillet_at_depth(
    solid: &Solid,
    list: &[EdgeId],
    radius: f64,
    depth: f64,
    ridge: bool,
) -> Result<(Solid, Vec<FilletFace>), FilletError> {
    let mut elems = list
        .iter()
        .map(|&e| element(solid, e))
        .collect::<Result<Vec<_>, _>>()?;
    let corners = vertices(solid, &mut elems, radius)?;
    for el in &mut elems {
        let holes = holes::run_over(solid, el, list, radius);
        el.extra.extend(&holes);
        el.trim.extend(holes);
    }
    // The tools.
    let mut tools: [Vec<(Solid, Vec<ToolTag>)>; 2] = [Vec::new(), Vec::new()];
    for mut chain in chains(solid, &elems) {
        // The same tool whichever edge of the chain was picked.
        chain.sort_by_key(|&i| elems[i].edge);
        let pieces = chain
            .iter()
            .map(|&i| tool(solid, &elems[i], radius, depth))
            .collect::<Result<Vec<_>, _>>()?;
        let el = &elems[chain[0]];
        let tool = if pieces.len() == 1 {
            pieces.into_iter().next().unwrap()
        } else {
            stitch(pieces).ok_or_else(|| {
                el.unsupported("the tools of the tangent chain could not be joined")
            })?
        };
        tools[el.convex as usize].push(tool);
    }
    for corner in &corners {
        tools[corner.convex as usize].push(corner_tool(corner, radius, depth)?);
    }

    // solid − convex tools, then ∪ concave tools.
    let mut current = solid.clone();
    let mut origins: Vec<Origin> = (0..solid.faces.len())
        .map(|f| Origin {
            srcs: vec![Src::Input(f)],
            modified: false,
        })
        .collect();
    for convex in [true, false] {
        let group = std::mem::take(&mut tools[convex as usize]);
        let Some((tool, tags)) = unite_all(group).map_err(FilletError::Boolean)? else {
            continue;
        };
        let r = if convex {
            subtract(&current, &tool)
        } else {
            unite(&current, &tool)
        }
        .map_err(|e| run_out_failed(&elems, e))?;
        let BooleanResult::Solid { solid: s, history } = r else {
            return Err(FilletError::DoesNotFit {
                faces: all_faces(&elems),
            });
        };
        origins = compose(&history, &origins, &tags);
        current = s;
    }
    check_solid(&current).map_err(FilletError::InvalidResult)?;
    let faces = verify(solid, &elems, &corners, &origins, &current, ridge)?;
    Ok((current, faces))
}

/// A boolean failure of the fillet booleans, named when a tool runs out on
/// a boss: where a face beside the edge is square to the boss axis, the
/// fillet's curve on the boss touches that face, and the booleans do not
/// place that end exactly enough yet.
fn run_out_failed(elems: &[Element], e: BooleanError) -> FilletError {
    match (&e, elems.iter().find(|el| !el.trim.is_empty())) {
        (BooleanError::InvalidResult(_), Some(el)) => el.unsupported(
            "the fillet's run-out on the cylindrical face could not be computed exactly (a face beside the edge is square to the cylinder's axis, so the fillet meets the cylinder tangentially at that face; not supported yet)",
        ),
        _ => FilletError::Boolean(e),
    }
}

/// A plane ⟂ the circle's axis through the circle.
fn coaxial_plane(s: &Surface, c: &Circle) -> bool {
    match s {
        Surface::Plane(p) => {
            p.normal().cross(c.normal()).length() <= 1e-9
                && (c.center - p.origin).dot(p.normal()).abs() <= tol::LINEAR
        }
        _ => false,
    }
}

/// A cylinder whose axis is the circle's axis.
fn coaxial_cylinder(s: &Surface, c: &Circle) -> bool {
    match s {
        Surface::Cylinder(cy) => {
            let z = cy.frame.z;
            z.cross(c.normal()).length() <= 1e-9
                && (c.center - cy.frame.origin).cross(z).length() <= tol::LINEAR
        }
        _ => false,
    }
}

/// A cone whose axis is the circle's axis (a drafted boss or hole side, a
/// conical step of a shaft).
fn coaxial_cone(s: &Surface, c: &Circle) -> bool {
    match s {
        Surface::Cone(co) => {
            let z = co.frame.z;
            z.cross(c.normal()).length() <= 1e-9
                && (c.center - co.frame.origin).cross(z).length() <= tol::LINEAR
        }
        _ => false,
    }
}

fn element(solid: &Solid, e: EdgeId) -> Result<Element, FilletError> {
    let edge = &solid.edges[e];
    let u = uses(solid, e);
    let faces: Vec<FaceId> = u.iter().map(|x| x.0).collect();
    let unsupported = |what| FilletError::Unsupported {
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
    let surface = |f: FaceId| &solid.faces[f].surface;
    let curved = |f: FaceId| matches!(surface(f), Surface::Sphere(_) | Surface::Torus(_));
    if curved(fwd) || curved(rev) {
        return Err(unsupported(
            "edges on spheres and tori are not supported yet",
        ));
    }
    let path = match &edge.curve {
        Curve::Line(_) => {
            let (p0, p1) = (solid.vertices[edge.start], solid.vertices[edge.end]);
            let t = (p1 - p0).normalize();
            let plane = |f: FaceId| matches!(surface(f), Surface::Plane(_));
            // A ruling of a cylinder (its axis along the edge).
            let ruling = |f: FaceId| match surface(f) {
                Surface::Cylinder(cy) => cy.frame.z.cross(t).length() <= 1e-9,
                _ => false,
            };
            let ok = (plane(fwd) && plane(rev))
                || (plane(fwd) && ruling(rev))
                || (ruling(fwd) && plane(rev));
            if !ok {
                return Err(unsupported(
                    "straight edges are supported between two planes, or a plane and a cylinder along its axis, only",
                ));
            }
            Path::Line {
                p0,
                p1,
                t: (p1 - p0).normalize(),
            }
        }
        Curve::Circle(c) => {
            // In a meridian plane each face is a straight line (a plane ⟂
            // the axis, a coaxial cylinder or cone), so the rolling ball's
            // section is exact and its revolution a torus.
            let (a, b) = (surface(fwd), surface(rev));
            let kind = |s: &Surface| {
                if coaxial_plane(s, c) {
                    Some(0)
                } else if coaxial_cylinder(s, c) {
                    Some(1)
                } else if coaxial_cone(s, c) {
                    Some(2)
                } else {
                    None
                }
            };
            let ok = match (kind(a), kind(b)) {
                (Some(x), Some(y)) => x == 2 || y == 2 || x != y,
                _ => false,
            };
            if !ok {
                return Err(unsupported(
                    "circular edges are supported between planes perpendicular to the axis, coaxial cylinders and coaxial cones only",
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
        caps: [None, None],
        extra: Vec::new(),
        trim: Vec::new(),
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
        run_on: false,
        stop: None,
    }
}

/// The cap of arc element `el` ending at vertex `v` on face `end`, which is
/// not a meridian plane of the arc: the tool runs on past the face. The arc
/// must leave the material through the face (convex) or run into the
/// material behind it (concave), so that the run-on part changes nothing.
fn run_on_cap(solid: &Solid, el: &Element, v: VertexId, end: FaceId) -> Result<Cap, &'static str> {
    let p = solid.vertices[v];
    let beyond = -out_dir(solid, el.edge, v);
    let f = &solid.faces[end];
    let n = f.normal(f.surface.project(p));
    let k = n.dot(beyond);
    if (el.convex && k < 0.05) || (!el.convex && k > -0.05) {
        return Err(
            "the filleted arc ends on a face it does not run through (it would have to turn along it)",
        );
    }
    Ok(Cap {
        origin: p,
        n: beyond,
        face: Some(end),
        run_on: true,
        stop: None,
    })
}

/// The end of element `el` at vertex `v` where an edge left sharp goes on
/// tangentially (Minimal propagation; `None` when none does): the tool
/// stops on the plane ⟂ the edge at the vertex, leaving a step face there,
/// as the chamfer's Minimal does. The cap lies on the continuation's other
/// face, whose boundary it touches.
fn minimal_end(
    solid: &Solid,
    el: &Element,
    v: VertexId,
    faces: &[FaceId],
) -> Result<Option<Cap>, &'static str> {
    let goes_on = solid.edges.iter().enumerate().any(|(f, other)| {
        f != el.edge
            && !other.seam
            && !other.is_closed()
            && (other.start == v || other.end == v)
            && tangent(solid, el.edge, f, v)
    });
    if !goes_on {
        return Ok(None);
    }
    if !matches!(el.path, Path::Line { .. }) {
        return Err("a filleted arc ending where its edge goes on tangentially (Minimal propagation) is not supported yet");
    }
    if faces.len() != 3 {
        return Err("a fillet stops at a tangent edge at a vertex of more than three faces");
    }
    let other = *faces
        .iter()
        .find(|f| !el.faces.contains(f))
        .ok_or("the vertex has no end face")?;
    let mut c = cap(
        el,
        solid.vertices[v],
        out_dir(solid, el.edge, v),
        Some(other),
    );
    c.stop = Some(v);
    Ok(Some(c))
}

/// Whether element `el` ends at `v` on face `end` where the two edges between
/// `end` and the element's faces differ in convexity: the foot of a boss
/// whose side walls meet at a sharp convex edge. The rolling ball would
/// pivot about that edge (a horn-torus blend), which is not built yet;
/// ending the tool on the end face's plane would leave a flat flap there.
fn mixed_end(solid: &Solid, el: &Element, end: FaceId, v: VertexId) -> bool {
    let mut kinds = Vec::new();
    for f in el.faces {
        let shared = (0..solid.edges.len()).find(|&e| {
            let edge = &solid.edges[e];
            (edge.start == v || edge.end == v) && {
                let fs = solid.edge_faces(e);
                fs.contains(&f) && fs.contains(&end)
            }
        });
        if let Some(e) = shared {
            if let Ok(other) = element(solid, e) {
                kinds.push(other.convex);
            }
        }
    }
    kinds.len() == 2 && kinds[0] != kinds[1]
}

/// A vertex blend: the ball touching three planes where three fillets of the
/// same convexity meet, at an input vertex or at a corner earlier fillets
/// cut away (docs/design/fillet-corners.md §2).
#[derive(Clone, Debug)]
struct Corner {
    /// The input vertex the blend is named by: the corner itself, or an end
    /// vertex of a filleted edge at a corner earlier fillets cut away.
    vertex: VertexId,
    /// The corner point (where the three planes meet).
    point: DVec3,
    /// The three planes, normals out of the material.
    planes: [Plane; 3],
    /// From the corner along the three filleted edges.
    dirs: [DVec3; 3],
    convex: bool,
    /// The input faces at the corner (for messages).
    faces: Vec<FaceId>,
}

/// A corner earlier fillets cut away, gathered from the elements ending
/// there.
struct Virtual {
    vertex: VertexId,
    point: DVec3,
    planes: Vec<Plane>,
    dirs: Vec<DVec3>,
    convex: bool,
    faces: Vec<FaceId>,
}

impl Virtual {
    fn add_plane(&mut self, q: Plane) {
        let known = self.planes.iter().any(|p| {
            p.normal().dot(q.normal()) > 1.0 - 1e-9
                && (q.origin - p.origin).dot(p.normal()).abs() <= tol::LINEAR
        });
        if !known {
            self.planes.push(q);
        }
    }

    fn add_dir(&mut self, d: DVec3) {
        if !self.dirs.iter().any(|e| e.dot(d) > 1.0 - 1e-9) {
            self.dirs.push(d);
        }
    }

    /// The vertex blend, when three fillets meet here.
    fn corner(self) -> Option<Corner> {
        if self.dirs.len() != 3 || self.planes.len() != 3 {
            return None;
        }
        Some(Corner {
            vertex: self.vertex,
            point: self.point,
            planes: [self.planes[0], self.planes[1], self.planes[2]],
            dirs: [self.dirs[0], self.dirs[1], self.dirs[2]],
            convex: self.convex,
            faces: self.faces,
        })
    }
}

/// Sets the caps of the elements; returns the vertex blends.
fn vertices(solid: &Solid, elems: &mut [Element], r: f64) -> Result<Vec<Corner>, FilletError> {
    let mut virtuals: Vec<Virtual> = Vec::new();
    let mut at: BTreeMap<VertexId, Vec<(usize, usize)>> = BTreeMap::new();
    for (i, el) in elems.iter().enumerate() {
        if !el.closed() {
            let edge = &solid.edges[el.edge];
            at.entry(edge.start).or_default().push((i, 0));
            at.entry(edge.end).or_default().push((i, 1));
        }
    }
    let mut corners = Vec::new();
    for (&v, list) in &at {
        let faces = solid.vertex_faces(v);
        let refuse = |what| FilletError::UnsupportedVertex {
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
            continue;
        }
        // Minimal propagation: the edge goes on tangentially into one left
        // sharp; the fillet stops at the vertex.
        if list.len() == 1 {
            let (i, end) = list[0];
            if let Some(c) = minimal_end(solid, &elems[i], v, &faces).map_err(refuse)? {
                elems[i].caps[end] = Some(c);
                continue;
            }
        }
        if list.len() > 3 {
            return Err(refuse("more than three filleted edges meet here"));
        }
        // A plain corner: three faces, and the face each edge ends on is a
        // plane. The edge's own faces may be curved (an arc between a
        // plane and a cylinder ending on a radial wall).
        let plain = faces.len() == 3
            && list.iter().all(|&(i, _)| {
                faces
                    .iter()
                    .filter(|f| !elems[i].faces.contains(f))
                    .all(|&f| solid.faces[f].plane().is_some())
            });
        if !plain {
            // The vertex was cut by earlier fillets, or the edge runs into
            // a curved face.
            if list.len() > 1 {
                return Err(refuse(
                    "several filleted edges end at a vertex of more than three faces or on a curved face: fillet the edge standing on the others there first (a rib's edge up a hub), then the others",
                ));
            }
            let (i, end) = list[0];
            // An arc running into a curved face (a boss cut by a crossing
            // port): the tool runs on past it.
            if matches!(elems[i].path, Path::Arc { .. }) && faces.len() == 3 {
                let e = *faces
                    .iter()
                    .find(|f| !elems[i].faces.contains(f))
                    .ok_or_else(|| refuse("the vertex has no end face"))?;
                elems[i].caps[end] = Some(run_on_cap(solid, &elems[i], v, e).map_err(refuse)?);
                continue;
            }
            let how = ends::end(solid, &elems[i], v, r).map_err(refuse)?;
            let all = elems.to_vec();
            let el = &mut elems[i];
            match how {
                ends::End::Inside { face, origin } | ends::End::Trimmed { face, origin } => {
                    let Path::Line { t, .. } = el.path else {
                        unreachable!("only straight edges run into a boss");
                    };
                    el.caps[end] = Some(cap(el, origin, t, Some(face)));
                    el.extra.push(face);
                    if matches!(how, ends::End::Trimmed { .. }) {
                        el.trim.push(face);
                    }
                }
                ends::End::Across { face, far } => {
                    let Path::Line { p0, t, .. } = el.path else {
                        unreachable!("only straight edges run across a hole");
                    };
                    let line = |q: DVec3| (q - p0).cross(t).length() <= 10.0 * tol::LINEAR;
                    let same_planes = |o: &Element| {
                        let planes = |e: &Element| e.faces.map(|f| solid.faces[f].plane());
                        let (a, b) = (planes(el), planes(o));
                        a.iter().all(|x| {
                            b.iter().any(|y| match (x, y) {
                                (Some(x), Some(y)) => {
                                    x.normal().dot(y.normal()) > 1.0 - 1e-9
                                        && (y.origin - x.origin).dot(x.normal()).abs()
                                            <= tol::LINEAR
                                }
                                _ => false,
                            })
                        })
                    };
                    let other = all.iter().enumerate().find(|(j, o)| {
                        *j != i
                            && matches!(o.path, Path::Line { t: u, .. } if u.cross(t).length() <= 1e-9)
                            && line(far)
                            && [solid.edges[o.edge].start, solid.edges[o.edge].end]
                                .iter()
                                .any(|&w| (solid.vertices[w] - far).length() <= 10.0 * tol::LINEAR)
                            && same_planes(o)
                    });
                    let Some((j, _)) = other else {
                        return Err(refuse(
                            "the hole notches the edge less deeply than the radius; select the edge's piece on the other side of the hole too",
                        ));
                    };
                    // The first of the two runs across the notch, the other
                    // ends flush where the first one stops.
                    let origin = if i < j { far } else { p };
                    el.caps[end] = Some(cap(el, origin, t, Some(face)));
                    el.extra.push(face);
                    // A concave edge's tool must leave the notch open.
                    if !el.convex {
                        el.trim.push(face);
                    }
                }
                ends::End::Virtual {
                    face,
                    plane,
                    point,
                    earlier,
                } => {
                    el.caps[end] = Some(cap(el, plane.origin, plane.normal(), Some(face)));
                    el.extra.extend(earlier.iter().map(|e| e.face));
                    let k = match virtuals
                        .iter()
                        .position(|w| (w.point - point).length() <= 10.0 * tol::LINEAR)
                    {
                        Some(k) => k,
                        None => {
                            virtuals.push(Virtual {
                                vertex: v,
                                point,
                                planes: Vec::new(),
                                dirs: Vec::new(),
                                convex: el.convex,
                                faces: Vec::new(),
                            });
                            virtuals.len() - 1
                        }
                    };
                    let w = &mut virtuals[k];
                    if w.convex != el.convex {
                        return Err(refuse(
                            "convex and concave fillets meet at a corner cut by earlier fillets",
                        ));
                    }
                    for f in el.faces {
                        // `ends::end` gives a virtual corner only for an
                        // edge between two planes; refuse rather than trust it.
                        w.add_plane(solid.faces[f].plane().ok_or_else(|| {
                            refuse("a face of an edge ending at a corner cut by earlier fillets is not planar")
                        })?);
                    }
                    w.add_plane(plane);
                    w.add_dir(out_dir(solid, el.edge, v));
                    for e in &earlier {
                        w.add_dir(e.dir);
                    }
                    for f in faces.iter().copied().chain([face]) {
                        if !w.faces.contains(&f) {
                            w.faces.push(f);
                        }
                    }
                }
            }
            continue;
        }
        if list.len() > 1
            && list
                .iter()
                .any(|&(i, _)| elems[i].convex != elems[ea].convex)
        {
            return Err(refuse(
                "convex and concave filleted edges meet here (setback vertex blends are not supported yet)",
            ));
        }
        for &(i, end) in list {
            let el = &elems[i];
            let e = *faces
                .iter()
                .find(|f| !el.faces.contains(f))
                .ok_or_else(|| refuse("the vertex has no end face"))?;
            let Some(plane) = solid.faces[e].plane() else {
                return Err(refuse(
                    "the face at the end of a filleted edge is not planar",
                ));
            };
            // One edge ends flush with the end face's plane; two filleted
            // edges meeting at a sharp edge of the other convexity need the
            // ball to pivot about it.
            if list.len() > 1 && mixed_end(solid, el, e, v) {
                return Err(refuse(
                    "the fillet would have to turn around a sharp edge of the other convexity here (a corner blend pivoting about that edge is not supported yet); fillet that edge too, or stop the fillet before it",
                ));
            }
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
                                "filleted edges meet on a face that does not contain the arc's axis",
                            ));
                        }
                        elems[i].caps[end] =
                            Some(run_on_cap(solid, &elems[i], v, e).map_err(refuse)?);
                        continue;
                    }
                }
            }
            elems[i].caps[end] = Some(cap(&elems[i], plane.origin, n, Some(e)));
        }
        if list.len() == 3 {
            if list
                .iter()
                .any(|&(i, _)| !matches!(elems[i].path, Path::Line { .. }))
            {
                return Err(refuse(
                    "corners of three filleted edges are supported for straight edges only",
                ));
            }
            let mut planes = Vec::new();
            for &f in &faces {
                planes.push(
                    solid.faces[f]
                        .plane()
                        .ok_or_else(|| refuse("a face at the corner is not planar"))?,
                );
            }
            let dirs: Vec<DVec3> = list
                .iter()
                .map(|&(i, _)| out_dir(solid, elems[i].edge, v))
                .collect();
            corners.push(Corner {
                vertex: v,
                point: p,
                planes: [planes[0], planes[1], planes[2]],
                dirs: [dirs[0], dirs[1], dirs[2]],
                convex: elems[ea].convex,
                faces: faces.clone(),
            });
        }
    }
    corners.extend(virtuals.into_iter().filter_map(Virtual::corner));
    Ok(corners)
}

/// The rolling ball's section at the edge point `p` (tangent `t`): the
/// tangent points on the two faces, the ball's centre, and the three further
/// corners of the tool's section — off the faces outside the material
/// (convex) or inside it (concave), and behind the edge.
#[derive(Clone, Copy, Debug)]
struct Section {
    ta: DVec3,
    tb: DVec3,
    c: DVec3,
    /// The corners after `tb`: `tb` moved off face B, the point behind the
    /// edge, `ta` moved off face A.
    rest: [DVec3; 3],
}

fn section(solid: &Solid, el: &Element, p: DVec3, t: DVec3, r: f64, depth: f64) -> Section {
    let (na, ua) = local(solid, el.faces[0], false, p, t);
    let (nb, ub) = local(solid, el.faces[1], true, p, t);
    // The ball lies in the wedge between the directions into the faces (the
    // material of a convex edge, the air of a concave one).
    let half = ua.angle_between(ub) / 2.0;
    let bis = (ua + ub).normalize();
    let c = p + bis * (r / half.sin());
    let d = r / half.tan();
    let (mut ta, mut tb, mut c) = (p + ua * d, p + ub * d, c);
    let s = if el.convex { 1.0 } else { -1.0 };
    let (mut na, mut nb) = (na, nb);
    // A line between a plane and a cylinder along its axis: in the plane
    // normal to the edge the cylinder is a circle; the ball's centre lies
    // on the plane offset by r and on the circle offset by r.
    if matches!(el.path, Path::Line { .. }) {
        let cyl = |f: FaceId| match &solid.faces[f].surface {
            Surface::Cylinder(cy) => Some(*cy),
            _ => None,
        };
        let exact = match (cyl(el.faces[0]), cyl(el.faces[1])) {
            (None, Some(cy)) => ball_on_cylinder(p, t, na, nb, &cy, s, r, c),
            (Some(cy), None) => {
                ball_on_cylinder(p, t, nb, na, &cy, s, r, c).map(|(c, f, g)| (c, g, f))
            }
            _ => None,
        };
        if let Some((cc, fa, fb)) = exact {
            (c, ta, tb) = (cc, fa, fb);
            let normal = |f: FaceId, q: DVec3| {
                let face = &solid.faces[f];
                face.normal(face.surface.project(q))
            };
            (na, nb) = (normal(el.faces[0], ta), normal(el.faces[1], tb));
        }
    }
    let h = depth * r;
    Section {
        ta,
        tb,
        c,
        rest: [tb + nb * (s * h), p - bis * (1.5 * h), ta + na * (s * h)],
    }
}

/// The point of the cylinder's axis nearest `q`.
fn axis_foot(cy: &crate::surface::Cylinder, q: DVec3) -> DVec3 {
    let z = cy.frame.z;
    cy.frame.origin + z * (q - cy.frame.origin).dot(z)
}

/// The ball of radius `r` touching the plane through `p` (outward normal
/// `np`) and the cylinder `cy` (outward normal `nc` at `p`, axis along the
/// edge tangent `t`), on the side `s` (1: in the material, −1: in the air)
/// nearest the planar estimate `guess`: (centre, foot on the plane, foot
/// on the cylinder).
#[allow(clippy::too_many_arguments)]
fn ball_on_cylinder(
    p: DVec3,
    t: DVec3,
    np: DVec3,
    nc: DVec3,
    cy: &crate::surface::Cylinder,
    s: f64,
    r: f64,
    guess: DVec3,
) -> Option<(DVec3, DVec3, DVec3)> {
    let o = axis_foot(cy, p);
    let radial = (p - o).normalize();
    // +1 when the material is inside the cylinder.
    let sigma = nc.dot(radial).signum();
    let rho = cy.radius - s * sigma * r;
    if rho <= tol::LINEAR {
        return None;
    }
    // The offset line: points x of the normal plane with (x − p)·np = −s r,
    // written x = base + λ·w.
    let w = t.cross(np).normalize();
    let base = p - np * (s * r);
    // |base + λ w − o|² = ρ².
    let q = base - o;
    let (b, c) = (q.dot(w), q.dot(q) - rho * rho);
    let disc = b * b - c;
    if disc < 0.0 {
        return None;
    }
    let centre = [-b - disc.sqrt(), -b + disc.sqrt()]
        .map(|l| base + w * l)
        .into_iter()
        .min_by(|x, y| (*x - guess).length().total_cmp(&(*y - guess).length()))?;
    let on_plane = centre + np * (s * r);
    let on_cylinder = o + (centre - o) * (cy.radius / rho);
    Some((centre, on_plane, on_cylinder))
}

/// The section as a counter-clockwise region in `plane`: the arc from `ta`
/// to `tb` (curve 0) and four straight sides (curves 1 to 4).
fn section_region(plane: &Plane, sec: &Section, r: f64) -> Region {
    let to2 = |q: DVec3| {
        DVec2::new(
            (q - plane.origin).dot(plane.x),
            (q - plane.origin).dot(plane.y),
        )
    };
    let (ta, tb, c) = (to2(sec.ta), to2(sec.tb), to2(sec.c));
    let ccw = (ta - c).perp_dot(tb - c) > 0.0;
    let mut points = vec![ta, tb];
    points.extend(sec.rest.iter().map(|&q| to2(q)));
    let mut lp = Loop {
        points,
        kind: LoopKind::Chain,
        src: vec![0, 1, 2, 3, 4],
        segs: vec![
            Seg::Arc {
                center: c,
                radius: r,
                ccw,
            },
            Seg::Line,
            Seg::Line,
            Seg::Line,
            Seg::Line,
        ],
    };
    if lp.exact_area() < 0.0 {
        lp = lp.reversed();
    }
    Region {
        outer: lp,
        holes: Vec::new(),
    }
}

/// The tags of a prism's or revolution's faces: curve 0 of the section is
/// the fillet face; a cap at a junction inside a chain (`StartCap` at the
/// element's start, `EndCap` at its end) is glued away by [`stitch`].
fn side_tags(tags: &[FaceTag], el: &Element) -> Vec<ToolTag> {
    let junction = |k: usize| el.caps[k].is_some_and(|c| c.face.is_none());
    let stop = |k: usize| el.caps[k].and_then(|c| c.stop);
    tags.iter()
        .map(|t| match (t, stop(0), stop(1)) {
            (FaceTag::Side { curve: 0 }, ..) => ToolTag::Fillet(el.edge),
            (FaceTag::StartCap { .. }, Some(v), _) | (FaceTag::EndCap { .. }, _, Some(v)) => {
                ToolTag::End(el.edge, v)
            }
            (FaceTag::StartCap { .. }, ..) if junction(0) => ToolTag::Junction,
            (FaceTag::EndCap { .. }, ..) if junction(1) => ToolTag::Junction,
            _ => ToolTag::Aux,
        })
        .collect()
}

/// The elements grouped into tangent chains (glued at junctions), each in
/// the order of the elements.
fn chains(solid: &Solid, elems: &[Element]) -> Vec<Vec<usize>> {
    let junctions = |el: &Element| -> Vec<VertexId> {
        let e = &solid.edges[el.edge];
        [e.start, e.end]
            .into_iter()
            .zip(el.caps)
            .filter(|(_, c)| c.is_some_and(|c| c.face.is_none()))
            .map(|(v, _)| v)
            .collect()
    };
    let mut group: Vec<usize> = (0..elems.len()).collect();
    fn root(g: &mut [usize], mut i: usize) -> usize {
        while g[i] != i {
            g[i] = g[g[i]];
            i = g[i];
        }
        i
    }
    for i in 0..elems.len() {
        for j in i + 1..elems.len() {
            let (a, b) = (junctions(&elems[i]), junctions(&elems[j]));
            if a.iter().any(|v| b.contains(v)) {
                let (ri, rj) = (root(&mut group, i), root(&mut group, j));
                group[rj] = ri;
            }
        }
    }
    let mut out: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..elems.len() {
        let r = root(&mut group, i);
        out.entry(r).or_default().push(i);
    }
    out.into_values().collect()
}

/// Joins the tools of a tangent chain into one solid: their caps at the
/// junctions (tagged `Junction`, identical sections) are dropped, and the
/// vertices and edges of those sections welded. No boolean is involved:
/// next to a junction the fillet surfaces of two pieces are tangent along
/// the section's arc (a cylinder and a torus), which the surface
/// intersections do not handle in general position.
fn stitch(pieces: Vec<(Solid, Vec<ToolTag>)>) -> Option<(Solid, Vec<ToolTag>)> {
    let mut out = Solid::default();
    let mut tags = Vec::new();
    // Edges of the junction sections already added: (start, end, middle).
    let mut welded: Vec<(VertexId, VertexId, DVec3, EdgeId)> = Vec::new();
    for (s, ptags) in &pieces {
        let vmap: Vec<VertexId> = s
            .vertices
            .iter()
            .map(|&p| {
                out.vertices
                    .iter()
                    .position(|q| (*q - p).length() <= tol::LINEAR)
                    .unwrap_or_else(|| out.add_vertex(p))
            })
            .collect();
        // Edges on a junction cap are welded with the same edge of another
        // piece; all others are copied.
        let on_cap: Vec<bool> = (0..s.edges.len())
            .map(|e| {
                s.faces.iter().zip(ptags).any(|(f, t)| {
                    *t == ToolTag::Junction && f.loops.iter().flatten().any(|c| c.edge == e)
                })
            })
            .collect();
        let mut emap: Vec<(EdgeId, bool)> = Vec::with_capacity(s.edges.len());
        for (e, edge) in s.edges.iter().enumerate() {
            let (a, b) = (vmap[edge.start], vmap[edge.end]);
            let mid = edge.curve.eval((edge.t0 + edge.t1) / 2.0);
            if on_cap[e] {
                let found = welded.iter().find(|&&(x, y, m, _)| {
                    ((x, y) == (a, b) || (x, y) == (b, a))
                        && (m - mid).length() <= 10.0 * tol::LINEAR
                });
                if let Some(&(x, _, _, id)) = found {
                    emap.push((id, x != a));
                    continue;
                }
            }
            let id = out.add_edge(edge.curve.clone(), [edge.t0, edge.t1], a, b, edge.seam);
            if on_cap[e] {
                welded.push((a, b, mid, id));
            }
            emap.push((id, false));
        }
        for (f, face) in s.faces.iter().enumerate() {
            if ptags[f] == ToolTag::Junction {
                continue;
            }
            let loops = face
                .loops
                .iter()
                .map(|lp| {
                    lp.iter()
                        .map(|c| {
                            let (edge, flip) = emap[c.edge];
                            CoEdge {
                                edge,
                                reversed: c.reversed != flip,
                            }
                        })
                        .collect()
                })
                .collect();
            out.add_face(face.surface.clone(), face.reversed, loops);
            tags.push(ptags[f]);
        }
    }
    // Every welded edge must be used by exactly two faces now.
    let faces = (0..out.faces.len()).collect();
    out.add_lump(faces);
    check_solid(&out).ok()?;
    Some((out, tags))
}

/// The tool of one element with the tag of every face.
fn tool(
    solid: &Solid,
    el: &Element,
    r: f64,
    depth: f64,
) -> Result<(Solid, Vec<ToolTag>), FilletError> {
    let (mut s, mut tags) = untrimmed_tool(solid, el, r, depth)?;
    for &f in &el.trim {
        let Surface::Cylinder(cy) = &solid.faces[f].surface else {
            continue;
        };
        // The boss's cylinder, long enough to cover the tool.
        let z = cy.frame.z;
        let along = |p: DVec3| (p - cy.frame.origin).dot(z);
        let (lo, hi) = s
            .vertices
            .iter()
            .fold((f64::MAX, f64::MIN), |(lo, hi), &p| {
                (lo.min(along(p)), hi.max(along(p)))
            });
        let margin = 2.0 * r + 1.0;
        let frame = Frame {
            origin: cy.frame.origin + z * (lo - margin),
            ..cy.frame
        };
        let mut boss =
            crate::primitive::make_cylinder(&frame, cy.radius, hi - lo + 2.0 * margin)
                .map_err(|_| el.unsupported("the fillet tool could not be trimmed by the boss"))?;
        // The boss's own surface (the same cylinder, its origin elsewhere on
        // the axis), so that the booleans meet it exactly.
        for face in &mut boss.faces {
            if matches!(face.surface, Surface::Cylinder(_)) {
                face.surface = solid.faces[f].surface.clone();
            }
        }
        let res = subtract(&s, &boss).map_err(FilletError::Boolean)?;
        let BooleanResult::Solid { solid: t, history } = res else {
            return Err(FilletError::DoesNotFit {
                faces: el.faces.to_vec(),
            });
        };
        tags = history
            .faces
            .iter()
            .map(|h| match h.source.operand {
                Operand::A => tags[h.source.face],
                Operand::B => ToolTag::Aux,
            })
            .collect();
        s = t;
    }
    Ok((s, tags))
}

/// The tool of `el` before bosses are cut out of it.
fn untrimmed_tool(
    solid: &Solid,
    el: &Element,
    r: f64,
    depth: f64,
) -> Result<(Solid, Vec<ToolTag>), FilletError> {
    let not_built = || el.unsupported("the fillet tool could not be built");
    match el.path {
        Path::Line { p0, p1, t } => {
            let sec = section(solid, el, p0, t, r, depth);
            let x = (sec.ta - p0).normalize();
            let plane = Plane {
                origin: p0,
                x,
                y: t.cross(x),
            };
            let region = section_region(&plane, &sec, r);
            let caps = [
                el.caps[0].ok_or_else(not_built)?,
                el.caps[1].ok_or_else(not_built)?,
            ];
            let len = (p1 - p0).length();
            let reach = [sec.ta, sec.tb, sec.c]
                .iter()
                .chain(&sec.rest)
                .map(|q| (*q - p0).length())
                .fold(0.0f64, f64::max);
            // An end ⟂ the edge (always so at a junction) is the prism's own
            // cap; an oblique end clips a longer prism.
            let mut h = [0.0, len];
            let mut clip = Vec::new();
            for (k, c) in caps.iter().enumerate() {
                if c.face.is_none() || c.n.cross(t).length() <= 1e-12 {
                    h[k] = (c.origin - p0).dot(t);
                } else {
                    let slope = c.n.dot(t).abs().max(1e-3);
                    let ext = 2.0 * reach / slope + reach;
                    h[k] = if k == 0 { -ext } else { len + ext };
                    clip.push(k);
                }
            }
            if h[1] - h[0] <= 10.0 * tol::LINEAR {
                return Err(not_built());
            }
            let (s, tags) = prism(&plane, &[region], h[0], h[1]);
            let tags = side_tags(&tags, el);
            if clip.is_empty() {
                return Ok((s, tags));
            }
            let side = 4.0 * reach;
            let mut planes = Vec::new();
            for (k, c) in caps.iter().enumerate() {
                planes.push(if clip.contains(&k) {
                    HalfSpace::through(c.origin, c.n)
                } else {
                    // Beyond the prism's own cap.
                    let d = if k == 0 { -t } else { t };
                    HalfSpace::through(p0 + t * h[k] + d * side, d)
                });
            }
            for d in [plane.x, -plane.x, plane.y, -plane.y] {
                planes.push(HalfSpace::through(p0 + d * side, d));
            }
            let size = h[1] - h[0] + 8.0 * side;
            let (cell, _) = convex_polyhedron(&planes, p0 + t * ((h[0] + h[1]) / 2.0), size)
                .ok_or_else(not_built)?;
            let res = intersect(&s, &cell).map_err(FilletError::Boolean)?;
            let BooleanResult::Solid { solid: s, history } = res else {
                return Err(not_built());
            };
            let tags = history
                .faces
                .iter()
                .map(|f| match f.source.operand {
                    Operand::A => tags[f.source.face],
                    Operand::B => ToolTag::Aux,
                })
                .collect();
            Ok((s, tags))
        }
        Path::Arc {
            circle,
            t0,
            t1,
            closed,
        } => {
            let curve = Curve::Circle(circle);
            let o = curve.eval(t0);
            let sec = section(solid, el, o, curve.d1(t0).normalize(), r, depth);
            let plane = Plane {
                origin: circle.center,
                x: (o - circle.center).normalize(),
                y: circle.normal(),
            };
            let region = section_region(&plane, &sec, r);
            // The ball's centre on the axis (an arc of the fillet radius, as
            // the floor arc a vertical fillet of the same radius leaves): the
            // fillet face is a sphere and the section touches the axis.
            let on_axis = (sec.c - circle.center).dot(plane.x).abs() <= tol::LINEAR;
            let near = if on_axis {
                -tol::LINEAR
            } else {
                10.0 * tol::LINEAR
            };
            if region.outer.outline().iter().any(|q| q.x <= near) {
                return Err(el.unsupported(
                    "the round beside the edge is smaller than the fillet radius, so the ball does not fit into it: use a radius below the round's, or make the round larger",
                ));
            }
            // Run on past end faces that are not meridian planes.
            let outline = region.outer.outline();
            let mut run = [0.0; 2];
            for (k, c) in el.caps.iter().enumerate() {
                if let Some(c) = c.filter(|c| c.run_on) {
                    let (t, dir) = if k == 0 { (t0, -1.0) } else { (t1, 1.0) };
                    run[k] = ends::arc_run_on(
                        solid,
                        c.face.expect("a run-on cap lies on a face"),
                        &circle,
                        t,
                        dir,
                        &outline,
                        el.convex,
                    )
                    .ok_or_else(|| {
                        el.unsupported("the fillet cannot be ended on the face it runs into")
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
            let past_axis = || {
                el.unsupported(
                    "the ball's centre comes nearer to the axis of this round edge than the radius, and the tangent edges it belongs to do not make a chain that can be swept instead: use a radius below half of the round's",
                )
            };
            let (s, tags) =
                revolve(&plane, &[region], DVec2::ZERO, DVec2::Y, angle).map_err(|e| match e {
                    RevolveError::SpindleTorus { .. } => past_axis(),
                    _ => not_built(),
                })?;
            // Such a fillet is no torus: the booleans with its tool would have
            // to follow a free-form face along the faces it is tangent to.
            if (s.faces.iter()).any(|f| matches!(f.surface, Surface::Bspline(_))) {
                return Err(past_axis());
            }
            Ok((s, side_tags(&tags, el)))
        }
    }
}

/// The corner tool at `v` where three filleted straight edges between three
/// planes meet: the cell between the vertex and the planes through the
/// ball's centre ⟂ the edges, reaching beyond the faces, minus the ball
/// touching the three faces. Its sphere face is the vertex blend, tangent to
/// the three edges' cylinders along the circles in those planes.
fn corner_tool(corner: &Corner, r: f64, depth: f64) -> Result<(Solid, Vec<ToolTag>), FilletError> {
    let v = corner.vertex;
    let refuse = |what| FilletError::UnsupportedVertex {
        vertex: v,
        faces: corner.faces.clone(),
        what,
    };
    let planes = corner.planes;
    let convex = corner.convex;
    // The ball's centre: at distance r inside (convex) or outside (concave)
    // every face.
    let s = if convex { -1.0 } else { 1.0 };
    let n = [planes[0].normal(), planes[1].normal(), planes[2].normal()];
    let c = three_planes(
        [
            planes[0].origin + n[0] * (s * r),
            planes[1].origin + n[1] * (s * r),
            planes[2].origin + n[2] * (s * r),
        ],
        n,
    )
    .ok_or_else(|| refuse("the faces at the corner do not meet in a point"))?;
    let p = corner.point;
    let dirs = corner.dirs;
    if dirs.iter().any(|d| d.dot(p - c) >= -tol::LINEAR) {
        return Err(refuse(
            "the ball at the corner does not fit between the edges",
        ));
    }
    let mut cell: Vec<HalfSpace> = dirs.iter().map(|&d| HalfSpace::through(c, d)).collect();
    // The cell reaches past each face on the side the tool does not change
    // (into the material of a concave corner, the air of a convex one):
    // deeper than the edge tools' sections (at most 1.5·depth), so no tool
    // faces coincide, and no deeper, for thin walls.
    let reach = 2.0 * depth * r;
    for k in 0..3 {
        cell.push(HalfSpace::through(
            planes[k].origin - n[k] * (s * reach),
            -n[k] * s,
        ));
    }
    let size = 20.0 * r + (c - p).length();
    let (cell, _) = convex_polyhedron(&cell, p, size)
        .ok_or_else(|| refuse("the corner tool could not be built"))?;
    // Poles and seam of the ball away from the patch.
    let z = (dirs[0] - dirs[1]).normalize();
    let sum = dirs[0] + dirs[1] + dirs[2];
    let x = (sum - z * sum.dot(z)).normalize();
    let frame = Frame {
        origin: c,
        x,
        y: z.cross(x),
        z,
    };
    let ball = make_sphere(&frame, r).map_err(|_| refuse("the corner tool could not be built"))?;
    let res = subtract(&cell, &ball).map_err(FilletError::Boolean)?;
    let BooleanResult::Solid { solid, history } = res else {
        return Err(refuse("the corner tool could not be built"));
    };
    let tags = history
        .faces
        .iter()
        .map(|h| match h.source.operand {
            Operand::A => ToolTag::Aux,
            Operand::B => ToolTag::Corner(v),
        })
        .collect();
    Ok((solid, tags))
}
