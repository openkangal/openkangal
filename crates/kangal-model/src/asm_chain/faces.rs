// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces a chain in space goes through: where they are, how wide they touch, and
//! the errors of form and lean a zone lets them have (docs/design/tolerance-chain.md,
//! "Faces that lean").

use super::{Asked, Changed, What};
use crate::asm_constraint::{ConstraintId, Element, ElementRef};
use crate::asm_datum::ElementName;
use crate::asm_flexible::AsBuilt;
use crate::naming::SubRef;
use glam::DVec3;
use kangal_kernel::geom::Plane;

/// The corners of the triangles of face `r`, or the ends of an edge.
pub(super) fn points(built: &AsBuilt, r: &ElementRef) -> Vec<DVec3> {
    let found = || {
        let shape = built.shape_of(r)?;
        let ElementName::Topology(name) = &r.name else {
            return None;
        };
        Some(match shape.resolve(name).ok()? {
            SubRef::Vertex(v) => shape.solid.vertices.get(v).copied().into_iter().collect(),
            SubRef::Edge(e) => {
                let e = shape.solid.edges.get(e)?;
                vec![e.eval(e.t0), e.eval(e.t1)]
            }
            SubRef::Face(f) => {
                let mesh = shape.mesh.lent();
                let own = mesh.tris.iter().filter(|t| t.face as usize == f);
                own.flat_map(|t| t.p).collect()
            }
        })
    };
    found().unwrap_or_default()
}

/// Between which distances along `axis` the points lie.
pub(super) fn reach(points: &[DVec3], axis: DVec3) -> Option<(f64, f64)> {
    let along = || points.iter().map(|p| p.dot(axis));
    Some((along().reduce(f64::min)?, along().reduce(f64::max)?))
}

/// The middle of the box around `r`.
pub(super) fn middle(built: &AsBuilt, r: &ElementRef) -> Option<DVec3> {
    let all = points(built, r);
    let low = all.iter().copied().reduce(DVec3::min)?;
    let high = all.iter().copied().reduce(DVec3::max)?;
    Some((low + high) / 2.0)
}

/// How a face is off.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Along its normal, mm.
    Shift,
    /// About one of its two axes, rad.
    Lean(usize),
}

/// An error of a face that a constraint holds.
#[derive(Clone, Debug, PartialEq)]
pub struct FaceError {
    pub constraint: ConstraintId,
    pub element: ElementRef,
    pub way: Way,
    /// The most to either side.
    pub half: f64,
    pub changed: Changed,
}

/// What a zone of `zone` mm lets the flat faces do that the active constraints of the
/// product hold: half of it along the normal, and a lean of the whole of it over the
/// width on which the two really touch.
pub fn errors(asked: &Asked, zone: f64) -> Vec<FaceError> {
    let p = asked.product;
    let mut out = Vec::new();
    let own = (p.constraints.iter()).filter(|k| k.owner == asked.owner && k.active && !p.rests(k));
    for k in own {
        for (i, r) in k.elements.iter().enumerate() {
            let Some(plane) = plane_of(&asked.built, r) else {
                continue;
            };
            let other = k
                .elements
                .get(1 - i.min(1))
                .filter(|_| k.elements.len() == 2);
            let mine = points(&asked.built, r);
            let theirs = other.map_or_else(Vec::new, |o| points(&asked.built, o));
            let normal = plane.normal();
            let mut centre = plane.origin;
            let mut widths = [0.0; 2];
            for (axis, width) in [plane.x, plane.y].into_iter().zip(&mut widths) {
                let Some((low, high)) = touching(&mine, &theirs, axis) else {
                    continue;
                };
                *width = high - low;
                centre += axis * ((low + high) / 2.0 - centre.dot(axis));
            }
            let mut add = |way, half: f64, moved: &dyn Fn(f64) -> Element| {
                let at = |side: f64| vec![(r.clone(), moved(side * half))];
                let changed = Changed {
                    step: half,
                    what: What::Elements([at(-1.0), at(1.0)]),
                };
                out.push(FaceError {
                    constraint: k.id,
                    element: r.clone(),
                    way,
                    half,
                    changed,
                });
            };
            let shifted = |by: f64| Element::Plane {
                origin: centre + normal * by,
                normal,
            };
            add(Way::Shift, zone / 2.0, &shifted);
            for (i, across) in [plane.y, plane.x].into_iter().enumerate() {
                if widths[i] < 1e-6 {
                    continue;
                }
                let leaning = |by: f64| Element::Plane {
                    origin: centre,
                    normal: glam::DQuat::from_axis_angle(across, by) * normal,
                };
                add(Way::Lean(i), zone / widths[i], &leaning);
            }
        }
    }
    out
}

/// Where the two lie on each other along `axis`; the first alone when they do not.
fn touching(mine: &[DVec3], theirs: &[DVec3], axis: DVec3) -> Option<(f64, f64)> {
    let own = reach(mine, axis)?;
    let both = reach(theirs, axis).map(|o| (own.0.max(o.0), own.1.min(o.1)));
    Some(both.filter(|(l, h)| h - l > 1e-6).unwrap_or(own))
}

/// The flat face `r`, its axes as it was drawn.
fn plane_of(built: &AsBuilt, r: &ElementRef) -> Option<Plane> {
    let ElementName::Topology(name) = &r.name else {
        return None;
    };
    let shape = built.shape_of(r)?;
    let SubRef::Face(f) = shape.resolve(name).ok()? else {
        return None;
    };
    shape.solid.faces.get(f)?.plane()
}
