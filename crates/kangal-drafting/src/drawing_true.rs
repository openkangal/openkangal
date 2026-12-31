// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which numbers of a view are true (docs/design/drafting.md, "10.
//! Dimensions", Slanted views). A view that looks at the part aslant, as an
//! isometric one does (ISO 5456-3), draws every length and angle by its own
//! measure: an edge of 100 is 81.65 long on it. What is measured there is
//! refused, and what an older drawing has is named. A few things are true from
//! any side: a circle drawn as a circle, and the distance between the two
//! outlines of a cylinder.

use crate::drawing::{CachedPrim, Drawing, View, ViewKind, THREAD_SOURCE};
use crate::drawing_annot::AnnotKind;
use crate::drawing_dim::{parallel, DimKind, Dimension, GeomRef};
use crate::drawing_source::{Resolved, Sources};
use glam::DVec3;
use kangal_kernel::surface::Surface;

/// Two directions whose cosine is this near to one are the same.
const SAME: f64 = 1.0 - 1e-9;

/// The error of a measure a slanted view would tell wrong.
pub const REFUSED: &str = "err_drw_slanted";

fn along(a: DVec3, b: DVec3) -> bool {
    a.dot(b).abs() >= SAME
}

/// Does view `v` of `d` look at what it shows aslant? A detail, a section or
/// a projection of such a view does too.
pub fn slanted(d: &Drawing, v: &View, sources: &Sources) -> bool {
    let mut v = v;
    // A view stands below its parent: no more steps than views.
    for _ in 0..=d.views().count() {
        match (&v.kind, v.kind.parent()) {
            (ViewKind::Isometric { .. }, _) => return true,
            (ViewKind::Front, _) => {
                let source = v.source.as_deref().and_then(|id| sources.get(id));
                return source.is_some_and(|s| kept_aslant(v, s));
            }
            (_, Some(parent)) => match d.view(parent) {
                Some((_, p)) => v = p,
                None => return false,
            },
            _ => return false,
        }
    }
    false
}

/// Is `v` made like a view kept with its document that looks along no axis
/// and square at no flat face? A view on a plane that was picked is meant so.
fn kept_aslant(v: &View, source: &Resolved) -> bool {
    let look = v.frame.view_frame().look().normalize_or_zero();
    if DVec3::AXES.iter().any(|a| along(*a, look)) {
        return false;
    }
    let kept = source.views.iter().filter_map(|k| k.axes);
    let as_kept = |[x, y]: [DVec3; 2]| along(x.cross(y).normalize_or_zero(), look);
    if !kept.into_iter().any(as_kept) {
        return false;
    }
    let mut faces = source.solids.iter().flat_map(|s| &s.faces);
    !faces.any(
        |f| matches!(&f.surface, Surface::Plane(p) if along(p.normal().normalize_or_zero(), look)),
    )
}

/// The curved face a reference's line is an outline of, as (solid, face,
/// which outline): a silhouette of a cylinder or cone in this view.
pub fn outline_of(r: &GeomRef) -> Option<(usize, usize, usize)> {
    if r.point.is_some() || r.crossing.is_some() || r.edge[0] == THREAD_SOURCE {
        return None;
    }
    let (face, k) = kangal_kernel::hlr::silhouette_of(r.edge[1])?;
    Some((r.edge[0], face, k))
}

/// Are `a` and `b` the two parallel outlines of one face (the two sides
/// of a cylinder seen side-on)? Their distance is its diameter.
pub fn outlines_of_one_face(a: &GeomRef, b: &GeomRef) -> bool {
    let (Some(fa), Some(fb)) = (outline_of(a), outline_of(b)) else {
        return false;
    };
    let (Some(la), Some(lb)) = (a.line(), b.line()) else {
        return false;
    };
    (fa.0, fa.1) == (fb.0, fb.1) && fa.2 != fb.2 && parallel(la, lb)
}

/// Would `x` tell a wrong number in a slanted view? Not when its text was
/// typed, nor when it was generated from the 3D, which keeps only true ones.
pub fn is_false(x: &Dimension) -> bool {
    if x.value.is_some() || x.generated.is_some() {
        return false;
    }
    match (x.kind, x.refs.as_slice()) {
        (DimKind::Radius | DimKind::Diameter, _) => false,
        (DimKind::Curve, [one]) => matches!(one.last, CachedPrim::Polyline { .. }),
        (DimKind::Linear { .. }, [a, b]) => !outlines_of_one_face(a, b),
        _ => true,
    }
}

/// How many dimensions and coordinates of view `v` tell a wrong number
/// because it looks aslant.
pub fn false_count(d: &Drawing, v: &View, sources: &Sources) -> usize {
    let coordinates = |k: &AnnotKind| matches!(k, AnnotKind::Coordinate { .. });
    let count = v.dimensions.iter().filter(|x| is_false(x)).count()
        + (v.annotations.iter().filter(|a| coordinates(&a.kind))).count();
    if count > 0 && slanted(d, v, sources) {
        count
    } else {
        0
    }
}
