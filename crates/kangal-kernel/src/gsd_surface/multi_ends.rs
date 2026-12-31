// SPDX-License-Identifier: AGPL-3.0-or-later
//! A multi-sections surface that leaves an end section with the curvature of
//! its support (docs/design/gsd-depth.md §1, "Curvature at the ends").
//!
//! A surface tangent to the support all along the end section has the same
//! curvature as the support as soon as one direction across the section
//! bends alike: the curvature along the section and the twist are then the
//! same already. So only the bend across is read off the surface at the end,
//! and what it lacks is added along the support's normal by a term that is
//! flat at the end and gone at the next section.

use super::fitted::Row;
use super::options::MultiOptions;
use crate::bspline::Skin;
use crate::gsd_ops::normal_curvature;
use crate::surface::Surface;
use glam::{DVec2, DVec3};
use std::cell::RefCell;
use std::collections::HashMap;

/// The step of the differences at the end, as a share of the first span.
const STEP: f64 = 2e-3;

/// Places an end is looked at in, and the sine of the largest angle to its
/// support there.
const PLACES: usize = 64;
const TANGENT: f64 = 1e-4;

/// Whether the skin leaves its end sections in the tangent planes of the
/// supports. Its direction there is a spline as coarse as the sections': on a
/// support bent both ways it follows the normals between the poles only so far.
pub(crate) fn tangent(skin: &Skin, opts: &MultiOptions) -> bool {
    let [[ua, ub], [va, vb]] = skin.surface.domain();
    let along = |support: &Surface, v: f64| {
        (0..PLACES).all(|k| {
            let u = ua + (ub - ua) * (k as f64 + 0.5) / PLACES as f64;
            let uv = DVec2::new(u, v);
            let n = support.normal(support.closest(skin.surface.eval(uv)).0);
            let m = skin.surface.normal(uv);
            m.cross(n).length() <= TANGENT * m.length() * n.length()
        })
    };
    let ends = [(&opts.start_support, va), (&opts.end_support, vb)];
    (ends.into_iter()).all(|(support, v)| support.as_ref().is_none_or(|s| along(s, v)))
}

/// The bend an end lacks.
pub(super) struct EndBend<'a> {
    support: Surface,
    /// The place of the end and that of the next section, by the length along
    /// the spine.
    at: f64,
    next: f64,
    /// The first rows from the end.
    rows: [Row<'a>; 4],
    /// What was found for every `u` asked for.
    seen: RefCell<HashMap<u64, DVec3>>,
}

impl<'a> EndBend<'a> {
    /// The end at `at` of a surface with the given rows, the next section at
    /// `next`; `None` when a row cannot be made.
    pub fn new(
        support: &Surface,
        [at, next]: [f64; 2],
        row: &dyn Fn(f64) -> Option<Row<'a>>,
    ) -> Option<EndBend<'a>> {
        let h = STEP * (next - at);
        Some(EndBend {
            support: support.clone(),
            at,
            next,
            rows: [
                row(at)?,
                row(at + h)?,
                row(at + 2.0 * h)?,
                row(at + 3.0 * h)?,
            ],
            seen: RefCell::default(),
        })
    }

    /// The second derivative along the spine that is lacking at `u`.
    fn lack(&self, u: f64) -> DVec3 {
        if let Some(&found) = self.seen.borrow().get(&u.to_bits()) {
            return found;
        }
        let h = STEP * (self.next - self.at);
        let [p, q, r, s] = [0, 1, 2, 3].map(|k| self.rows[k](u));
        let across = (q * 18.0 - p * 11.0 - r * 9.0 + s * 2.0) / (6.0 * h);
        let bend = (p * 2.0 - q * 5.0 + r * 4.0 - s) / (h * h);
        let (uv, _) = self.support.closest(p);
        let n = self.support.normal(uv).normalize_or_zero();
        let way = (across - n * across.dot(n)).normalize_or_zero();
        let wanted = normal_curvature(&self.support, uv, n, way).unwrap_or(0.0);
        let lack = n * (wanted * across.length_squared() - bend.dot(n));
        self.seen.borrow_mut().insert(u.to_bits(), lack);
        lack
    }

    /// What to add at `u` in the row at `at`.
    pub fn at(&self, u: f64, at: f64) -> DVec3 {
        let span = self.next - self.at;
        let x = (at - self.at) / span;
        if x >= 1.0 {
            return DVec3::ZERO;
        }
        // x²/2 at the end, gone with its first two derivatives at the next
        // section; before the end the parabola goes on.
        let fade = if x > 0.0 {
            (1.0 - x).powi(3) * (1.0 + 3.0 * x)
        } else {
            1.0
        };
        self.lack(u) * (0.5 * x * x * fade * span * span)
    }
}
