// SPDX-License-Identifier: AGPL-3.0-or-later
//! Extract: faces, edges or vertices of a result copied into a body of
//! their own (Surface Design's Extract), the first feature whose result is not a
//! solid (surfaces S0, gap G2; docs/design/open-bodies.md, "Results in the
//! core").
//!
//! Faces make a sheet, edges a wire, vertices a point body. The result
//! lives in a geometrical set and follows its elements at every update; it
//! is named like any result: face `i` of the sheet (the `i`-th element)
//! is `Extract.1\Extracted.i`, its edges by the faces around them, a wire's
//! edges and a point body's vertices by the element they copy
//! ([`Body::lone`]).
//!
//! The Extract command (S1b, commands/wireframe.rs) makes it with a
//! propagation: the picked edges or faces and those joined to them, found again
//! at every update; the core API is also [`crate::session::Session::extract`].

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{FeatureId, Reference};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::sketch::ElementId;
use kangal_kernel::body as kbody;
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// An Extract: the elements it copies, faces, edges or vertices of one result
/// (a body's solid or another feature's sheet, wire or points), all of one
/// kind.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Extract {
    pub elements: Vec<Reference>,
    /// What else is copied: edges connected or continuing tangentially, faces
    /// joined or tangent. Absent: none.
    #[serde(default, skip_serializing_if = "is_none")]
    pub propagation: crate::wireframe::Propagation,
    /// Everything of the result but the elements, of their kind (the
    /// Complementary mode).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub complement: bool,
    /// `Tangent`: edges or faces turning by at most this continue each other
    ///  (the angular threshold), radians. Parameter
    /// `TangencyAngle`.
    #[serde(default = "new_angle", skip_serializing_if = "is_new_angle")]
    pub angle: f64,
}

/// The angle a new Extract starts with.
pub const NEW_ANGLE: f64 = kangal_kernel::wireframe::TANGENT_ANGLE;

impl Default for Extract {
    fn default() -> Extract {
        Extract {
            elements: Vec::new(),
            propagation: Default::default(),
            complement: false,
            angle: NEW_ANGLE,
        }
    }
}

fn new_angle() -> f64 {
    NEW_ANGLE
}

fn is_new_angle(angle: &f64) -> bool {
    *angle == NEW_ANGLE
}

fn is_none(p: &crate::wireframe::Propagation) -> bool {
    *p == crate::wireframe::Propagation::None
}

impl Extract {
    /// The features whose results the elements are named in.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.elements.iter().flat_map(|r| r.features())
    }
}

/// The name of what element `i` (from 0) of `feature`'s Extract became: a
/// face of the sheet, a curve of the wire or a point.
pub fn element_name(feature: FeatureId, i: usize) -> FaceName {
    FaceName::new(feature, Role::Extracted, ElementId(i as u32 + 1), 0)
}

/// The body an Extract makes. `body` gives the result a face, edge or
/// vertex of a feature is looked up in (during the update: as it is at
/// this point of the update order).
pub fn extract(
    built: &Build,
    def: &Extract,
    feature: FeatureId,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Result<Body, Failure> {
    if def.elements.is_empty() {
        return Err("err_extract_empty".into());
    }
    // Every element in one result: the one its name's latest feature is
    // shown in.
    let mut home: Option<FeatureId> = None;
    let mut names: Vec<&SubName> = Vec::with_capacity(def.elements.len());
    for r in &def.elements {
        let Reference::Sub(name) = r else {
            return Err("err_extract_not_sub".into());
        };
        let owner = *r.features().last().ok_or("err_ref_missing")?;
        let here = built.home(owner);
        if home.is_some_and(|h| h != here) {
            return Err("err_extract_bodies".into());
        }
        home = Some(here);
        names.push(name);
    }
    let owner = *def.elements[0].features().last().ok_or("err_ref_missing")?;
    let source = body(owner).ok_or("err_upstream")?;
    let subs = names
        .iter()
        .map(|n| source.resolve(n))
        .collect::<Result<Vec<SubRef>, _>>()?;
    let mixed = subs
        .iter()
        .any(|s| std::mem::discriminant(s) != std::mem::discriminant(&subs[0]));
    if mixed {
        return Err("err_extract_mixed".into());
    }
    if !(0.0..=std::f64::consts::FRAC_PI_2).contains(&def.angle) {
        return Err("err_extract_angle".into());
    }
    let subs = crate::wireframe::propagate(&source.solid, &subs, def.propagation, def.angle);
    let subs = if def.complement {
        others(&source.solid, &subs)?
    } else {
        subs
    };
    let failed = |e: kbody::BodyError| Failure {
        key: "err_extract_failed",
        detail: Some(Detail::raw(e.to_string())),
    };
    let twice = || Failure::from("err_extract_twice");
    let solid = &source.solid;
    match subs[0] {
        SubRef::Face(_) => {
            let faces = subs
                .iter()
                .map(|s| match s {
                    SubRef::Face(f) => Ok(*f),
                    _ => Err(Failure::from("err_extract_mixed")),
                })
                .collect::<Result<Vec<usize>, _>>()?;
            if has_twice(&faces) {
                return Err(twice());
            }
            let done = kbody::extract_faces(solid, &faces).map_err(failed)?;
            let names = (0..faces.len()).map(|i| element_name(feature, i)).collect();
            Ok(Body::new(done.sheet, names))
        }
        SubRef::Edge(_) => {
            let edges = subs
                .iter()
                .map(|s| match s {
                    SubRef::Edge(e) => Ok(*e),
                    _ => Err(Failure::from("err_extract_mixed")),
                })
                .collect::<Result<Vec<usize>, _>>()?;
            if has_twice(&edges) {
                return Err(twice());
            }
            let curves: Vec<_> = edges
                .iter()
                .map(|&e| {
                    let edge = &solid.edges[e];
                    (edge.curve.clone(), [edge.t0, edge.t1])
                })
                .collect();
            let wire = kbody::wire(&curves).map_err(failed)?;
            let lone = (0..edges.len())
                .map(|i| (SubRef::Edge(i), element_name(feature, i)))
                .collect();
            Ok(Body::with_lone(wire, lone))
        }
        SubRef::Vertex(_) => {
            let vertices = subs
                .iter()
                .map(|s| match s {
                    SubRef::Vertex(v) => Ok(*v),
                    _ => Err(Failure::from("err_extract_mixed")),
                })
                .collect::<Result<Vec<usize>, _>>()?;
            if has_twice(&vertices) {
                return Err(twice());
            }
            let points: Vec<_> = vertices.iter().map(|&v| solid.vertices[v]).collect();
            let done = kbody::point_body(&points).map_err(failed)?;
            let lone = (0..vertices.len())
                .map(|i| (SubRef::Vertex(i), element_name(feature, i)))
                .collect();
            Ok(Body::with_lone(done, lone))
        }
    }
}

/// The faces, edges or vertices of `solid` that are not among `subs`.
fn others(solid: &kangal_kernel::brep::Solid, subs: &[SubRef]) -> Result<Vec<SubRef>, Failure> {
    let (count, make): (usize, fn(usize) -> SubRef) = match subs.first() {
        Some(SubRef::Edge(_)) => (solid.edges.len(), SubRef::Edge),
        Some(SubRef::Vertex(_)) => (solid.vertices.len(), SubRef::Vertex),
        _ => (solid.faces.len(), SubRef::Face),
    };
    let rest: Vec<SubRef> = (0..count).map(make).filter(|s| !subs.contains(s)).collect();
    if rest.is_empty() {
        return Err("err_extract_no_complement".into());
    }
    Ok(rest)
}

/// Does an element appear twice in `ids`?
fn has_twice(ids: &[usize]) -> bool {
    let mut sorted = ids.to_vec();
    sorted.sort_unstable();
    sorted.windows(2).any(|w| w[0] == w[1])
}
