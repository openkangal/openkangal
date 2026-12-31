// SPDX-License-Identifier: AGPL-3.0-or-later
//! The operations of Surface Design on sheets and curves
//! (surfaces S1c, docs/design/join.md): Join, Invert Orientation,
//! Disassemble, and Translate, Rotate, Symmetry and Scaling of a surface or
//! curve. Each is a geometry feature in a geometrical set whose result is
//! a sheet or a wire of its own; its inputs are whole geometry features
//! (`Reference::Plane(id)`), hidden when the feature is made, as usual.
//!
//! Names: every face (and every edge of a wire) of a result is the face or
//! edge it comes from, copied by the feature ([`crate::naming::FaceName::copied`],
//! the copy number being the input's place, 1, 2, ...), so a face keeps
//! its name while the inputs change their faces, and references to the
//! result look it up in the result.

mod healing;

pub use healing::*;

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{
    Document, FeatureId, FeatureKind, Reference, Rotation, Scaling, Symmetry, Translation,
};
use crate::naming::{FaceName, SubRef};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::sew::{self, JoinError, JoinOptions};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

pub use crate::surface_sweep::BodyOf;

/// A Join: surfaces sewn along the edges they share, or curves end to end, into
/// one sheet or wire.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Join {
    /// Whole sheet or wire features, in order; the result is oriented like
    /// the first.
    pub elements: Vec<Reference>,
    /// Refuse a result in several pieces (Check connexity).
    pub connexity: bool,
    /// Refuse sharp edges where elements meet (Check tangency).
    pub tangency: bool,
    /// Elements closer than this are joined, mm (Merging distance).
    pub distance: f64,
    /// Merge coplanar faces and straight edges end to end on one line
    /// (Simplify the result).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub simplify: bool,
    /// Simplify merges curved faces on one surface too.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub simplify_curved: bool,
    /// Faces of surfaces or edges of curves among the elements that are left
    /// out of the result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<Reference>,
    /// What Check tangency still takes as tangent, radians.
    #[serde(default = "tangent_angle", skip_serializing_if = "is_tangent_angle")]
    pub angle: f64,
}

fn yes() -> bool {
    true
}

fn is_yes(v: &bool) -> bool {
    *v
}

fn tangent_angle() -> f64 {
    JoinOptions::default().angle
}

fn is_tangent_angle(angle: &f64) -> bool {
    *angle == tangent_angle()
}

impl Default for Join {
    fn default() -> Self {
        let o = JoinOptions::default();
        Join {
            elements: Vec::new(),
            connexity: o.connexity,
            tangency: o.tangency,
            distance: o.distance,
            simplify: false,
            simplify_curved: true,
            left_out: Vec::new(),
            angle: o.angle,
        }
    }
}

impl Join {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let all = self.elements.iter().chain(&self.left_out);
        all.flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.elements.iter_mut().chain(&mut self.left_out)
    }
}

/// Invert Orientation: a surface turned over, or a curve run the other way.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Invert {
    pub element: Reference,
}

/// Disassemble: one piece of a surface or curve, a domain (a connected piece)
/// or a cell (one face or edge). The command makes one feature per piece.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Disassemble {
    pub element: Reference,
    /// Every face or edge apart (All Cells), else connected pieces
    /// (Domains Only).
    pub cells: bool,
    /// Which piece, from 0, in the order of their first face or edge.
    pub index: u32,
}

/// How a Moved feature moves its element: the data of a Part Design
/// transformation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Motion {
    Translation(Translation),
    Rotation(Rotation),
    Symmetry(Symmetry),
    Scaling(Scaling),
}

impl Motion {
    /// The Part Design feature that moves a body the same way.
    pub fn as_kind(&self) -> FeatureKind {
        match self {
            Motion::Translation(x) => FeatureKind::Translation(x.clone()),
            Motion::Rotation(x) => FeatureKind::Rotation(x.clone()),
            Motion::Symmetry(x) => FeatureKind::Symmetry(x.clone()),
            Motion::Scaling(x) => FeatureKind::Scaling(x.clone()),
        }
    }

    /// The main reference of the motion (the direction, the axis, the
    /// symmetry or scaling element), as the dialog shows it.
    pub fn reference(&self) -> Option<&Reference> {
        match self {
            Motion::Translation(x) => x.direction.as_ref(),
            Motion::Rotation(x) => x.axis.as_ref(),
            Motion::Symmetry(x) => Some(&x.reference),
            Motion::Scaling(x) => Some(&x.reference),
        }
    }

    /// Every reference the motion is built from.
    pub fn references(&self) -> Vec<&Reference> {
        match self {
            Motion::Translation(x) => x.used(),
            Motion::Rotation(x) => x.used(),
            Motion::Symmetry(x) => vec![&x.reference],
            Motion::Scaling(x) => vec![&x.reference],
        }
    }

    /// Every reference it holds, for remapping.
    pub fn references_mut(&mut self) -> Box<dyn Iterator<Item = &mut Reference> + '_> {
        match self {
            Motion::Translation(x) => Box::new(x.all_mut()),
            Motion::Rotation(x) => Box::new(x.all_mut()),
            Motion::Symmetry(x) => Box::new(std::iter::once(&mut x.reference)),
            Motion::Scaling(x) => Box::new(std::iter::once(&mut x.reference)),
        }
    }
}

/// Translate, Rotate, Symmetry or Scaling of a surface or curve: the element
/// moved into a result of its own.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    pub element: Reference,
    pub motion: Motion,
}

impl Moved {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.element.features().into_iter().chain(
            self.motion
                .references()
                .into_iter()
                .flat_map(|r| r.features()),
        )
    }
}

/// The result of whole geometry feature `r` (or the curves or points of a
/// sketch, a reference Line or Point), or why it cannot be an input.
pub fn input(
    doc: &Document,
    built: &Build,
    r: &Reference,
    body_of: BodyOf,
) -> Result<Arc<Body>, Failure> {
    if let Reference::Element { sketch, element } = r {
        return crate::wireframe::sketch_element_body(doc, built, body_of, *sketch, *element)
            .map(Arc::new);
    }
    let Reference::Plane(id) = r else {
        return Err("err_gsd_op_input".into());
    };
    if let Some(made) = crate::wireframe::element_body(doc, built, body_of, *id) {
        return made.map(Arc::new);
    }
    let f = doc.feature(*id).ok_or("err_ref_missing")?;
    if !f.kind.is_geometry_feature() {
        return Err("err_gsd_op_input".into());
    }
    let body = body_of(*id).ok_or("err_upstream")?;
    match body.solid.kind() {
        Some(BodyKind::Sheet | BodyKind::Wire) => Ok(body),
        _ => Err("err_gsd_op_input".into()),
    }
}

/// `names` copied by `feature` as copy `number`; names that would be the
/// same are told apart by their piece number.
pub fn copied(names: impl Iterator<Item = (FaceName, u32)>, feature: FeatureId) -> Vec<FaceName> {
    let mut out: Vec<FaceName> = Vec::new();
    for (name, number) in names {
        let mut n = name.copied(feature, number);
        while out.contains(&n) {
            n.piece += 1;
        }
        out.push(n);
    }
    out
}

/// `wire` as a body whose edges are named after `names` (in their order),
/// copied by `feature`.
pub(crate) fn named_wire(
    wire: kangal_kernel::brep::Solid,
    names: impl Iterator<Item = (FaceName, u32)>,
    feature: FeatureId,
) -> Body {
    let lone = copied(names, feature)
        .into_iter()
        .enumerate()
        .map(|(e, n)| (SubRef::Edge(e), n))
        .collect();
    Body::with_lone(wire, lone)
}

/// The name of edge `e` of a wire `body`.
pub(crate) fn edge_name(body: &Body, e: usize, feature: FeatureId) -> FaceName {
    body.lone
        .iter()
        .find(|(s, _)| *s == SubRef::Edge(e))
        .map(|(_, n)| *n)
        .unwrap_or_else(|| crate::extract::element_name(feature, e))
}

/// `body` with every name copied by `feature`.
pub fn renamed(body: &Body, solid: kangal_kernel::brep::Solid, feature: FeatureId) -> Body {
    let faces = copied(body.faces.iter().map(|n| (*n, 1)), feature);
    let lone_names = copied(body.lone.iter().map(|(_, n)| (*n, 1)), feature);
    let lone = body.lone.iter().map(|(s, _)| *s).zip(lone_names).collect();
    Body {
        solid,
        faces,
        merged: Vec::new(),
        lone,
    }
}

/// A kernel refusal as the feature's message.
fn join_failed(e: JoinError) -> Failure {
    // A gap below a thousandth is written with its exponent: 0.000001
    // reads like a rounding of zero.
    let mm = |x: f64| {
        Detail::raw(if x > 0.0 && x < 1e-3 {
            format!("{x:.1e} mm")
        } else {
            format!("{x:.4} mm")
        })
    };
    match e {
        JoinError::Empty => "err_gsd_missing".into(),
        JoinError::BadDistance => "err_gsd_join_distance".into(),
        JoinError::NotJoinable { .. } => "err_gsd_op_input".into(),
        JoinError::Mixed => "err_gsd_join_mixed".into(),
        JoinError::NonManifold { .. } => "err_gsd_join_manifold".into(),
        JoinError::NonOrientable => "err_gsd_join_orientation".into(),
        JoinError::Inexact { gap } => Failure {
            key: "err_gsd_join_inexact",
            detail: Some(mm(gap)),
        },
        JoinError::Gap { gap } => Failure {
            key: "err_gsd_join_gap",
            detail: Some(mm(gap)),
        },
        JoinError::NotTangent { angle, .. } => Failure {
            key: "err_gsd_join_tangency",
            detail: Some(Detail::raw(format!("{:.2}°", angle.to_degrees()))),
        },
        JoinError::Overlap { .. } => "err_gsd_join_overlap".into(),
        // No distance: a face could not be rebuilt through its moved edges.
        JoinError::Unhealable { gap } if gap <= 0.0 => "err_gsd_heal_refit".into(),
        JoinError::Unhealable { gap } => Failure {
            key: "err_gsd_heal_failed",
            detail: Some(mm(gap)),
        },
        JoinError::Frozen { .. } => "err_gsd_heal_frozen_moves".into(),
        JoinError::Invalid(d) => Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(kangal_kernel::check::said(&d))),
        },
    }
}

/// The sheet or wire a Join makes.
pub fn join(
    doc: &Document,
    built: &Build,
    def: &Join,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if def.elements.is_empty() {
        return Err("err_gsd_missing".into());
    }
    let mut seen: Vec<&Reference> = Vec::new();
    for r in &def.elements {
        if seen.contains(&r) {
            return Err("err_gsd_join_twice".into());
        }
        seen.push(r);
    }
    let bodies = def
        .elements
        .iter()
        .map(|r| input(doc, built, r, body_of))
        .collect::<Result<Vec<_>, _>>()?;
    let bodies = without(&def.elements, bodies, &def.left_out)?;
    if !(def.angle > 0.0 && def.angle < std::f64::consts::PI) {
        return Err("err_join_angle".into());
    }
    let solids: Vec<&kangal_kernel::brep::Solid> = bodies.iter().map(|b| &b.solid).collect();
    let options = JoinOptions {
        distance: def.distance,
        connexity: def.connexity,
        tangency: def.tangency,
        angle: def.angle,
    };
    let mut joined = sew::join(&solids, &options).map_err(join_failed)?;
    if def.simplify && joined.body.kind() == Some(BodyKind::Sheet) {
        let s = if def.simplify_curved {
            kangal_kernel::simplify::simplify_curved(&joined.body)
        } else {
            kangal_kernel::simplify::simplify(&joined.body)
        };
        joined.faces = s.faces.iter().map(|&f| joined.faces[f]).collect();
        joined.body = s.body;
    }
    Ok(sewn(&bodies, joined, feature))
}

/// The bodies of the elements without the faces or edges `left_out` names; an
/// element of which nothing stays is gone.
fn without(
    elements: &[Reference],
    bodies: Vec<Arc<Body>>,
    left_out: &[Reference],
) -> Result<Vec<Arc<Body>>, Failure> {
    let mut gone: Vec<Vec<usize>> = vec![Vec::new(); bodies.len()];
    for r in left_out {
        let owner = r.features().last().copied();
        let element = (elements.iter())
            .position(|e| matches!(e, Reference::Plane(id) if Some(*id) == owner))
            .ok_or("err_join_left_out")?;
        let Reference::Sub(name) = r else {
            return Err("err_join_left_out".into());
        };
        let body = &bodies[element];
        let sheet = body.solid.kind() == Some(BodyKind::Sheet);
        match body.resolve(name)? {
            SubRef::Face(f) if sheet => gone[element].push(f),
            SubRef::Edge(e) if !sheet => gone[element].push(e),
            _ => return Err("err_join_left_out".into()),
        }
    }
    let mut out = Vec::new();
    for (body, gone) in bodies.into_iter().zip(gone) {
        if gone.is_empty() {
            out.push(body);
            continue;
        }
        let stay = |n: usize| -> Vec<usize> { (0..n).filter(|k| !gone.contains(k)).collect() };
        let failed = |e: kangal_kernel::body::BodyError| Failure {
            key: "err_gsd_failed",
            detail: Some(Detail::raw(e.to_string())),
        };
        if body.solid.kind() == Some(BodyKind::Sheet) {
            let faces = stay(body.solid.faces.len());
            if !faces.is_empty() {
                let part =
                    kangal_kernel::body::extract_faces(&body.solid, &faces).map_err(failed)?;
                let names = part.faces.iter().map(|&f| body.faces[f]).collect();
                out.push(Arc::new(Body::new(part.sheet, names)));
            }
        } else {
            let edges = stay(body.solid.edges.len());
            if !edges.is_empty() {
                let curves: Vec<_> = (edges.iter())
                    .map(|&e| &body.solid.edges[e])
                    .map(|e| (e.curve.clone(), [e.t0, e.t1]))
                    .collect();
                let wire = kangal_kernel::body::wire(&curves).map_err(failed)?;
                let lone = (edges.iter().enumerate())
                    .map(|(i, &e)| (SubRef::Edge(i), edge_name(&body, e, FeatureId(0))))
                    .collect();
                out.push(Arc::new(Body::with_lone(wire, lone)));
            }
        }
    }
    if out.is_empty() {
        return Err("err_join_nothing_left".into());
    }
    Ok(out)
}

/// The body of a Join or Healing, its faces (or a wire's edges) named
/// after the elements they come from.
fn sewn(bodies: &[Arc<Body>], joined: sew::Joined, feature: FeatureId) -> Body {
    let number = |k: usize| k as u32 + 1;
    if joined.body.kind() == Some(BodyKind::Wire) {
        let names = copied(
            joined
                .edges
                .iter()
                .map(|&(k, e)| (edge_name(&bodies[k], e, feature), number(k))),
            feature,
        );
        let lone = names
            .into_iter()
            .enumerate()
            .map(|(e, n)| (SubRef::Edge(e), n))
            .collect();
        return Body::with_lone(joined.body, lone);
    }
    let faces = copied(
        joined
            .faces
            .iter()
            .map(|&(k, f)| (bodies[k].faces[f], number(k))),
        feature,
    );
    Body::new(joined.body, faces)
}

/// The surface an Invert Orientation makes.
pub fn invert(
    doc: &Document,
    built: &Build,
    def: &Invert,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let body = input(doc, built, &def.element, body_of)?;
    match body.solid.kind() {
        Some(BodyKind::Sheet) => {
            let mut solid = body.solid.clone();
            solid.invert_faces();
            Ok(renamed(&body, solid, feature))
        }
        // A curve runs the other way: its edges reversed and in the other
        // order, each keeping its name.
        Some(BodyKind::Wire) => {
            let mut solid = body.solid.clone();
            let old_of = solid.invert_wire();
            let name_of = |e: usize| {
                body.lone
                    .iter()
                    .find(|(s, _)| *s == SubRef::Edge(e))
                    .map(|(_, n)| *n)
            };
            let mut turned = body.as_ref().clone();
            turned.lone = old_of
                .iter()
                .enumerate()
                .filter_map(|(new, &old)| Some((SubRef::Edge(new), name_of(old)?)))
                .chain(
                    body.lone
                        .iter()
                        .filter(|(s, _)| !matches!(s, SubRef::Edge(_)))
                        .copied(),
                )
                .collect();
            Ok(renamed(&turned, solid, feature))
        }
        _ => Err("err_gsd_invert_curve".into()),
    }
}

/// The pieces of the element of a Disassemble.
pub fn pieces(
    doc: &Document,
    built: &Build,
    element: &Reference,
    cells: bool,
    body_of: BodyOf,
) -> Result<(Arc<Body>, Vec<sew::Cell>), Failure> {
    let body = input(doc, built, element, body_of)?;
    let cells = sew::disassemble(&body.solid, cells).map_err(join_failed)?;
    Ok((body, cells))
}

/// The piece a Disassemble keeps.
pub fn disassemble(
    doc: &Document,
    built: &Build,
    def: &Disassemble,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let (body, cells) = pieces(doc, built, &def.element, def.cells, body_of)?;
    let cell = cells
        .into_iter()
        .nth(def.index as usize)
        .ok_or("err_gsd_disassemble_lost")?;
    if cell.faces.is_empty() {
        let names = copied(
            cell.edges
                .iter()
                .map(|&e| (edge_name(&body, e, feature), 1)),
            feature,
        );
        let lone = names
            .into_iter()
            .enumerate()
            .map(|(e, n)| (SubRef::Edge(e), n))
            .collect();
        return Ok(Body::with_lone(cell.body, lone));
    }
    let faces = copied(cell.faces.iter().map(|&f| (body.faces[f], 1)), feature);
    Ok(Body::new(cell.body, faces))
}

/// The element a Moved feature moves, moved.
pub fn moved(
    doc: &Document,
    built: &Build,
    def: &Moved,
    feature: Option<FeatureId>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let me = feature.unwrap_or(FeatureId(0));
    let body = input(doc, built, &def.element, body_of)?;
    // A face, edge or vertex reference is looked up in its own result.
    // (Every face, edge or vertex reference of one motion is of one
    // result: the first one's.)
    let first_sub = def
        .motion
        .references()
        .into_iter()
        .find(|r| matches!(r, Reference::Sub(_)));
    let reference_body = match first_sub {
        Some(r) => {
            let owner = *r.features().last().ok_or("err_ref_missing")?;
            Some(body_of(owner).ok_or("err_upstream")?)
        }
        None => None,
    };
    let kind = def.motion.as_kind();
    let solid = if let FeatureKind::Scaling(s) = &kind {
        let scaling =
            crate::transformation::scaling_of(doc, built, reference_body.as_deref(), feature, s)?;
        crate::transformation::scale_body(doc, &body, &scaling)?.solid
    } else {
        let t = crate::transformation::transform_of(
            doc,
            built,
            reference_body.as_deref(),
            feature,
            &kind,
        )?;
        body.solid.transformed(&t)
    };
    Ok(renamed(&body, solid, me))
}

/// The inputs a new feature hides, as usual: its elements.
pub fn hidden_inputs(kind: &FeatureKind) -> Vec<FeatureId> {
    let whole = |r: &Reference| match r {
        Reference::Plane(id) => Some(*id),
        _ => None,
    };
    match kind {
        FeatureKind::Join(x) => x.elements.iter().filter_map(whole).collect(),
        FeatureKind::Healing(x) => x.elements.iter().filter_map(whole).collect(),
        FeatureKind::Invert(x) => whole(&x.element).into_iter().collect(),
        FeatureKind::Disassemble(x) => whole(&x.element).into_iter().collect(),
        FeatureKind::Moved(x) => whole(&x.element).into_iter().collect(),
        _ => Vec::new(),
    }
}
