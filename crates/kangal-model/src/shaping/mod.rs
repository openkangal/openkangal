// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shape tools (docs/design/surface-options.md §5 to §9), all geometry features
//! of a geometrical set:
//!
//! - [`Network`]: the surface through two crossing families of curves.
//! - [`Corner`]: an arc of a radius between two curves of a plane, or at
//!   every corner of one curve (the Corner feature).
//! - [`Deform`]: a surface, a curve or a body's skin bent, twisted, tapered,
//!   stretched, sheared or pulled softly.
//! - [`Near`]: the piece of a multi-piece result nearest an element (the
//!   Near feature).
//! - [`Untrim`]: faces without their holes, or without any of their borders
//!   (Untrim).
//! - [`SurfacePattern`]: an element repeated in rows, round an axis, at
//!   points or along a curve.

mod bulge;
mod cage;
mod carry;
mod corner;
mod cure;
mod deform;
mod flow;
mod flow_surface;
mod network;
mod pattern;
mod piece;
mod raise;

pub use bulge::bulge_told;
pub use cage::{cage_places, cage_way, CagePoint, CAGE_SIDES, MOST_ON_SIDE};
pub use corner::*;
pub use cure::Cure;
pub use deform::*;
pub use network::*;
pub use pattern::*;
pub use piece::*;

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::wireframe::{self as wf, BodyOf, Geo};
use kangal_kernel::wireframe::Piece;

/// The result of a shape tool.
pub fn build(
    doc: &Document,
    built: &Build,
    kind: &FeatureKind,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    match kind {
        FeatureKind::Network(x) => network(doc, built, x, feature, body_of),
        FeatureKind::Corner(x) => corner(doc, built, x, feature, body_of),
        FeatureKind::Deform(x) => deform(doc, built, x, feature, body_of),
        FeatureKind::Near(x) => near(doc, built, x, feature, body_of),
        FeatureKind::SurfacePattern(x) => surface_pattern(doc, built, x, feature, body_of),
        FeatureKind::Untrim(x) => untrim(doc, built, x, feature, body_of),
        _ => Err("err_gsd_missing".into()),
    }
}

/// The references of a shape tool, in the order of its boxes; none for
/// another feature.
pub fn references(kind: &FeatureKind) -> Vec<&Reference> {
    match kind {
        FeatureKind::Network(x) => (x.first.iter().chain(&x.second))
            .chain(&x.supports)
            .collect(),
        FeatureKind::Corner(x) => [&x.first, &x.second, &x.support, &x.seen]
            .into_iter()
            .flatten()
            .collect(),
        FeatureKind::Deform(x) => [
            &x.element,
            &x.axis,
            &x.direction,
            &x.center,
            &x.onto,
            &x.base,
            &x.cage_frame,
            &x.outline,
        ]
        .into_iter()
        .flatten()
        .chain(&x.held)
        .chain(&x.from)
        .chain(&x.to)
        .collect(),
        FeatureKind::Near(x) => [&x.element, &x.near].into_iter().flatten().collect(),
        FeatureKind::SurfacePattern(x) => x.references().collect(),
        FeatureKind::Untrim(x) => x.element.iter().chain(&x.more).collect(),
        _ => Vec::new(),
    }
}

/// [`references`], to change them.
pub fn references_mut(kind: &mut FeatureKind) -> Vec<&mut Reference> {
    match kind {
        FeatureKind::Network(x) => (x.first.iter_mut().chain(&mut x.second))
            .chain(&mut x.supports)
            .collect(),
        FeatureKind::Corner(x) => [&mut x.first, &mut x.second, &mut x.support, &mut x.seen]
            .into_iter()
            .flatten()
            .collect(),
        FeatureKind::Deform(x) => [
            &mut x.element,
            &mut x.axis,
            &mut x.direction,
            &mut x.center,
            &mut x.onto,
            &mut x.base,
            &mut x.cage_frame,
            &mut x.outline,
        ]
        .into_iter()
        .flatten()
        .chain(&mut x.held)
        .chain(&mut x.from)
        .chain(&mut x.to)
        .collect(),
        FeatureKind::Near(x) => [&mut x.element, &mut x.near]
            .into_iter()
            .flatten()
            .collect(),
        FeatureKind::SurfacePattern(x) => x.references_mut().collect(),
        FeatureKind::Untrim(x) => x.element.iter_mut().chain(&mut x.more).collect(),
        _ => Vec::new(),
    }
}

/// The features a shape tool reads.
pub fn inputs(kind: &FeatureKind) -> Vec<FeatureId> {
    references(kind)
        .into_iter()
        .flat_map(|r| r.features())
        .collect()
}

fn with(key: &'static str, text: String) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(text)),
    }
}

/// The curves `r` stands for, and nothing else.
fn curves(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Vec<Piece>, Failure> {
    let mut geo = Geo::default();
    wf::gather(doc, built, body_of, r, &mut geo)?;
    if geo.curves.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_parallel_curve".into());
    }
    Ok(geo.curves)
}
