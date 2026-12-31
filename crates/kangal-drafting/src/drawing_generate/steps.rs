// SPDX-License-Identifier: AGPL-3.0-or-later
//! The diameters of a turned part: found on its outlines, each value given
//! once with the number of steps that have it.

use super::matching::{in_plane, line_ref, orientation_along, round, tol_of, whole_line};
use super::{DesignDim, DesignKind, SQUARE};
use crate::drawing::View;
use crate::drawing_dim::{DimKind, DimOrientation, Dimension, GeomRef, StoredTolerance};
use glam::{DVec2, DVec3};

/// The diameter `radius` makes round `axis` between the points `at` of it:
/// across its two outlines, along its rim, or on its circle.
pub(super) fn turned(
    v: &View,
    all: &[(GeomRef, bool)],
    (axis, at): (DVec3, [DVec3; 2]),
    radius: f64,
) -> Option<Dimension> {
    let f = v.frame.view_frame();
    let [p, q] = at.map(|a| f.to_plane(a));
    let Some(d) = in_plane(&f, axis) else {
        let faces = axis.normalize().dot(f.look()).abs() > 1.0 - SQUARE;
        return faces.then(|| round(v, all, (p, radius), true)).flatten();
    };
    let out = DVec2::new(-d.y, d.x) * radius;
    let pair = |side: &dyn Fn(f64) -> Option<GeomRef>| Some(vec![side(1.0)?, side(-1.0)?]);
    let refs = if p.distance(q) > tol_of(p) {
        pair(&|s| line_ref(all, p + out * s, q + out * s))
    } else {
        None
    };
    // The rim at the point given; hidden behind a larger step, the outlines
    // that end or pass there.
    let rim = || Some(vec![whole_line(all, p - out, p + out)?]);
    let outlines = || pair(&|s| reaching(all, p + out * s, d));
    let refs = refs.or_else(rim).or_else(outlines)?;
    let orientation = match refs.len() {
        2 => DimOrientation::Auto,
        _ => orientation_along(out.normalize()),
    };
    let mut made = Dimension::new(0, DimKind::Linear { orientation }, refs, p);
    made.prefix = "Ø".into();
    Some(made)
}

/// The line along `d` that passes `p` or ends there.
fn reaching(all: &[(GeomRef, bool)], p: DVec2, d: DVec2) -> Option<GeomRef> {
    let tol = tol_of(p);
    all.iter().find_map(|(r, _)| {
        let (a, b) = r.line()?;
        let along = [a, b].iter().all(|e| (*e - p).perp_dot(d).abs() <= tol);
        let (s, t) = ((a - p).dot(d), (b - p).dot(d));
        (along && s.min(t) <= tol && s.max(t) >= -tol).then(|| r.clone())
    })
}

/// The edge that tells the step `made` measures from the others of its
/// diameter: its outline, or what it was found on.
pub(super) fn place_of(
    v: &View,
    all: &[(GeomRef, bool)],
    dim: &DesignDim,
    made: &Dimension,
) -> Option<GeomRef> {
    let DesignKind::Turned { axis, radius, at } = dim.kind else {
        return None;
    };
    let f = v.frame.view_frame();
    let outline = in_plane(&f, axis).and_then(|d| {
        let middle = f.to_plane((at[0] + at[1]) / 2.0);
        reaching(all, middle + DVec2::new(-d.y, d.x) * radius, d)
    });
    outline.or_else(|| made.refs.first().cloned())
}

/// A diameter that is on the drawing.
struct Step {
    view: usize,
    axis: (DVec3, DVec3),
    radius: f64,
    tolerance: StoredTolerance,
    places: Vec<GeomRef>,
    /// Which of the dimensions made in this run gives it.
    made: Option<usize>,
}

/// The diameters given so far.
#[derive(Default)]
pub(super) struct Steps(Vec<Step>);

impl Steps {
    /// The dimension that gives the diameter `dim` already, round the same
    /// axis and as exact, with the number of its steps, `place` among them.
    /// None when it is new, given from now on by `made`; or no diameter of a
    /// turned part.
    pub fn given(
        &mut self,
        view: usize,
        place: Option<GeomRef>,
        dim: &DesignDim,
        made: Option<usize>,
    ) -> Option<(Option<usize>, usize)> {
        let DesignKind::Turned { axis, radius, at } = dim.kind else {
            return None;
        };
        let (place, axis) = (place?, axis.normalize());
        let same = |s: &&mut Step| {
            let (point, dir) = s.axis;
            s.view == view
                && dir.cross(axis).length() < 1e-9
                && (at[0] - point).cross(dir).length() < 1e-6
                && (s.radius - radius).abs() <= 1e-6 * (1.0 + radius)
                && s.tolerance == dim.tolerance
        };
        let Some(step) = self.0.iter_mut().find(same) else {
            self.0.push(Step {
                view,
                axis: (at[0], axis),
                radius,
                tolerance: dim.tolerance.clone(),
                places: vec![place],
                made,
            });
            return None;
        };
        if !step.places.contains(&place) {
            step.places.push(place);
        }
        Some((step.made, step.places.len()))
    }
}
