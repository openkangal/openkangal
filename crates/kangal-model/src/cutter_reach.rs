// SPDX-License-Identifier: AGPL-3.0-or-later
//! A cutting surface that ends inside what it cuts is carried on past its
//! border, tangent to itself, until it cuts through
//! (docs/design/cutting-tools.md, "A cutter that is too short").

use crate::body::{Body, Failure};
use crate::doc::FeatureId;
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::gsd_ops::{
    extrapolate_sheet, Bending, Continuity, ExtOrigin, ExtrapolateSpec, Extremities, Limit,
};
use kangal_kernel::measure::sheet_properties;
use kangal_kernel::wireframe::length;

/// How far a cutter is carried on, in parts of the size of what it cuts:
/// little first, as a short way folds a bent surface least.
const STEPS: [f64; 3] = [0.1, 0.4, 1.2];

/// `element` cut by `cutter` through `cut`; when that parts nothing off,
/// by the cutter carried on past its border.
pub(crate) fn cut_through(
    element: &Body,
    cutter: &Body,
    feature: FeatureId,
    cut: impl Fn(&Body) -> Result<Body, Failure>,
) -> Result<Body, Failure> {
    let whole = size(&element.solid);
    let parted = |made: &Body| size(&made.solid) < whole * (1.0 - 1e-9);
    let first = cut(cutter);
    if first.as_ref().is_ok_and(parted) {
        return first;
    }
    let across = reach(&element.solid);
    for step in STEPS {
        if kangal_kernel::interrupt::stopped() {
            break;
        }
        let Some(longer) = carried_on(cutter, step * across, feature) else {
            break;
        };
        if let Ok(made) = cut(&longer) {
            if parted(&made) {
                return Ok(made);
            }
        }
    }
    first
}

/// The area of a surface, the length of a curve.
pub(crate) fn size(solid: &Solid) -> f64 {
    match solid.kind() {
        Some(BodyKind::Sheet) => sheet_properties(solid).map_or(0.0, |p| p.area),
        _ => (solid.edges.iter())
            .map(|e| length(&e.curve, e.t0, e.t1))
            .sum(),
    }
}

/// The diagonal of the box round the element's edges.
fn reach(solid: &Solid) -> f64 {
    let points = (solid.edges.iter())
        .flat_map(|e| (0..=4).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / 4.0)));
    let ends = points.fold(None, |box_, p| match box_ {
        None => Some((p, p)),
        Some((lo, hi)) => Some((p.min(lo), p.max(hi))),
    });
    ends.map_or(0.0, |(lo, hi): (glam::DVec3, _)| hi.distance(lo))
}

/// `cutter` with its whole border carried on by `by`; `None` when it has
/// none or folds.
fn carried_on(cutter: &Body, by: f64, feature: FeatureId) -> Option<Body> {
    let border = cutter.solid.free_edges();
    if border.is_empty() || by <= kangal_kernel::tol::LINEAR {
        return None;
    }
    let spec = ExtrapolateSpec {
        limit: Limit::Length(by),
        continuity: Continuity::Tangent,
        bending: Bending::Even,
        extremities: Extremities::Tangent,
        assemble: true,
    };
    let made = extrapolate_sheet(&cutter.solid, &border, &spec).ok()?;
    let names = made.origins.iter().map(|o| match o {
        ExtOrigin::Input(f) => cutter.faces[*f],
        ExtOrigin::Extension(k) => FaceName::new(feature, Role::Side, ElementId(*k as u32 + 1), 0),
    });
    let names = names.collect();
    Some(Body::new(made.body, names))
}
