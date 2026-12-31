// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage: an element shaped by the points of the box round it, three to each
//! side or more (docs/design/surface-options.md §22). The box follows its moved
//! points as a Bezier volume, a polynomial, so the map is smooth
//! everywhere and a moved corner takes the element's corner along whole.

use super::*;
use crate::body::bounds;
use glam::{DMat3, DVec3};
use kangal_kernel::brep::Solid;
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};

/// Points along X, Y and Z of a cage when nothing else is said.
pub const CAGE_SIDES: [usize; 3] = [3; 3];
/// A side has at least two and at most so many points.
pub const MOST_ON_SIDE: usize = 9;

/// A moved point of the cage.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CagePoint {
    /// Its number from 0: `x + a (y + b z)`, each counted from 0 at the low
    /// side of the box to the high one, with `a` points along X and `b` along
    /// Y: `x + 3 y + 9 z` for three to each side.
    pub point: usize,
    /// mm along X, Y and Z (parameters `Point.<n>\\X`, `\\Y`, `\\Z`).
    pub by: [f64; 3],
}

impl Deform {
    /// How many points its cage has.
    pub fn cage_points(&self) -> usize {
        self.cage_sides.iter().product()
    }

    /// How far cage point `n` is moved.
    pub fn cage_at(&self, n: usize) -> [f64; 3] {
        let own = self.cage.iter().find(|c| c.point == n);
        own.map_or([0.0; 3], |c| c.by)
    }

    /// Moves cage point `n` by `by` in all; a point that stays is not kept.
    pub fn set_cage(&mut self, n: usize, by: [f64; 3]) {
        self.cage.retain(|c| c.point != n);
        if n < self.cage_points() && by != [0.0; 3] {
            let at = self.cage.partition_point(|c| c.point < n);
            self.cage.insert(at, CagePoint { point: n, by });
        }
    }
}

/// The place of point `n` in the box, 0 to 1 each way.
fn place([a, b, c]: [usize; 3], n: usize) -> DVec3 {
    let part = |i: usize, of: usize| i as f64 / (of - 1) as f64;
    DVec3::new(part(n % a, a), part(n / a % b, b), part(n / (a * b), c))
}

/// The Bernstein polynomials of a side with `points` points at `t`.
fn weights(points: usize, t: f64) -> [f64; MOST_ON_SIDE] {
    let mut out = [0.0; MOST_ON_SIDE];
    out[0] = 1.0;
    for n in 1..points {
        for i in (0..=n).rev() {
            let before = if i > 0 { out[i - 1] } else { 0.0 };
            out[i] = (1.0 - t) * out[i] + t * before;
        }
    }
    out
}

/// The cubic B-splines (or of less degree, with fewer points) of a side with
/// `points` points at `t`, each 0 far from its point.
fn near_weights(points: usize, t: f64) -> [f64; MOST_ON_SIDE] {
    let degree = 3.min(points - 1);
    let spans = points - degree;
    let t = t.clamp(0.0, 1.0);
    // Knots: both ends as often as they need, the others at even steps.
    let knot = |k: usize| (k.saturating_sub(degree).min(spans)) as f64 / spans as f64;
    let span = degree + ((t * spans as f64) as usize).min(spans - 1);
    let mut own = [0.0; 4];
    own[0] = 1.0;
    for d in 1..=degree {
        let mut kept = 0.0;
        for r in 0..d {
            let (a, b) = (knot(span + 1 + r - d), knot(span + 1 + r));
            let part = own[r] / (b - a);
            own[r] = kept + (b - t) * part;
            kept = (t - a) * part;
        }
        own[d] = kept;
    }
    let mut out = [0.0; MOST_ON_SIDE];
    for (r, w) in own.iter().take(degree + 1).enumerate() {
        out[span - degree + r] = *w;
    }
    out
}

/// The way into the axes of the cage's box; `None`: the part's own.
fn frame(
    doc: &Document,
    built: &Build,
    def: &Deform,
    body_of: BodyOf,
) -> Result<Option<Transform>, Failure> {
    let Some(r) = &def.cage_frame else {
        return Ok(None);
    };
    let p = wf::plane(doc, built, body_of, r)?;
    let (x, z) = (p.x.normalize_or_zero(), p.normal().normalize_or_zero());
    let turn = DMat3::from_cols(x, z.cross(x), z).transpose();
    Transform::from_parts(turn, -(turn * p.origin))
        .map(Some)
        .ok_or_else(|| "err_gsd_failed".into())
}

/// The borders that stay, as a share of the change at each place.
fn held(
    doc: &Document,
    built: &Build,
    def: &Deform,
    body_of: BodyOf,
) -> Result<impl Fn(DVec3) -> f64, Failure> {
    if !def.held.is_empty() && !(def.radius.is_finite() && def.radius > 0.0) {
        return Err("err_deform_value".into());
    }
    let borders = (def.held.iter())
        .map(|r| curves(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?;
    let (reach, hold) = (def.radius, def.hold);
    Ok(move |p: DVec3| {
        // Each run of curves by the nearest of its places.
        (borders.iter())
            .map(|run| {
                let off = |(c, [a, b]): &Piece| c.eval(c.project_in(p, *a, *b)).distance(p);
                let near = run.iter().map(off).fold(f64::INFINITY, f64::min);
                hold.grows(near / reach)
            })
            .product()
    })
}

/// The map of a cage round `element`.
pub(super) fn cage(
    doc: &Document,
    built: &Build,
    def: &Deform,
    element: &Solid,
    body_of: BodyOf,
) -> Result<impl Fn(DVec3) -> DVec3, Failure> {
    let into = frame(doc, built, def, body_of)?;
    let kept = held(doc, built, def, body_of)?;
    let (lo, hi) = match &into {
        Some(t) => bounds(&element.transformed(t)),
        None => bounds(element),
    }
    .ok_or("err_gsd_missing")?;
    let sides = def.cage_sides;
    if !sides.iter().all(|n| (2..=MOST_ON_SIDE).contains(n)) {
        return Err("err_deform_value".into());
    }
    let mut by = vec![DVec3::ZERO; def.cage_points()];
    for c in &def.cage {
        let v = DVec3::from_array(c.by);
        if !v.is_finite() {
            return Err("err_deform_value".into());
        }
        if let Some(at) = by.get_mut(c.point) {
            *at = v;
        }
    }
    let size = hi - lo;
    // A flat element lies in the middle layer of its cage.
    let share = move |x: f64, k: usize| {
        if size[k] > kangal_kernel::tol::LINEAR {
            (x - lo[k]) / size[k]
        } else {
            0.5
        }
    };
    let of = if def.cage_local {
        near_weights
    } else {
        weights
    };
    let back = into.as_ref().map(Transform::inverse);
    Ok(move |place: DVec3| {
        let p = into.as_ref().map_or(place, |t| t.point(place));
        let [a, b, c] = [0, 1, 2].map(|k| of(sides[k], share(p[k], k)));
        let [x, y, _] = sides;
        let moved = by.iter().enumerate();
        let moved = moved.map(|(n, by)| *by * (a[n % x] * b[n / x % y] * c[n / (x * y)]));
        let moved = moved.sum::<DVec3>();
        let moved = back.as_ref().map_or(moved, |t| t.vector(moved));
        place + moved * kept(place)
    })
}

/// `by`, a way in the part, along the axes of the cage's box.
pub fn cage_way(
    doc: &Document,
    built: &Build,
    def: &Deform,
    body_of: BodyOf,
    by: DVec3,
) -> Result<DVec3, Failure> {
    let into = frame(doc, built, def, body_of)?;
    Ok(into.map_or(by, |t| t.vector(by)))
}

/// Where the cage points of `def` stand now, for the view.
pub fn cage_places(
    doc: &Document,
    built: &Build,
    def: &Deform,
    body_of: BodyOf,
) -> Result<Vec<DVec3>, Failure> {
    let (solid, _) = super::deform::element(doc, built, def, body_of)?;
    let into = frame(doc, built, def, body_of)?;
    let (lo, hi) = match &into {
        Some(t) => bounds(&solid.transformed(t)),
        None => bounds(&solid),
    }
    .ok_or("err_gsd_missing")?;
    let back = into.as_ref().map(Transform::inverse);
    let sides = def.cage_sides;
    if !sides.iter().all(|n| (2..=MOST_ON_SIDE).contains(n)) {
        return Err("err_deform_value".into());
    }
    let at = |n: usize| lo + (hi - lo) * place(sides, n) + DVec3::from_array(def.cage_at(n));
    let there = |p: DVec3| back.as_ref().map_or(p, |t| t.point(p));
    Ok((0..def.cage_points()).map(at).map(there).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_side_shares_itself_out_among_its_points() {
        let [a, b, c, rest @ ..] = weights(3, 0.25);
        assert_eq!([a, b, c], [0.5625, 0.375, 0.0625]);
        assert!(rest.iter().all(|w| *w == 0.0));
        for points in 2..=MOST_ON_SIDE {
            let all = weights(points, 0.3);
            assert!((all.iter().sum::<f64>() - 1.0).abs() < 1e-14);
            // The points as they stand give the place back.
            let at = |i: usize| i as f64 / (points - 1) as f64;
            let place: f64 = (0..points).map(|i| all[i] * at(i)).sum();
            assert!((place - 0.3).abs() < 1e-14);
        }
        for points in 2..=MOST_ON_SIDE {
            for k in 0..=20 {
                let all = near_weights(points, f64::from(k) / 20.0);
                assert!((all.iter().sum::<f64>() - 1.0).abs() < 1e-14);
                assert!(all.iter().filter(|w| **w > 0.0).count() <= 4);
            }
        }
        // Up to four points the same as those that act everywhere.
        let (near, far) = (near_weights(4, 0.3), weights(4, 0.3));
        assert!(near.iter().zip(far).all(|(a, b)| (a - b).abs() < 1e-14));
        assert_eq!(place([4, 3, 2], 23), DVec3::ONE);
        assert_eq!(place([5, 3, 2], 5 + 2), DVec3::new(0.5, 0.5, 0.0));
    }
}
