// SPDX-License-Identifier: AGPL-3.0-or-later
//! Point in solid by ray casting (docs/design/booleans.md §6).
//!
//! A ray from the point is intersected exactly with every face's surface
//! (`curve_surface_in` on a line) and every hit is located in its face
//! ([`FaceChart::contains`]). The parity of the hits inside faces decides.
//! A ray that grazes a surface (tangent or singular contact inside a face),
//! hits a face boundary, lies in a surface, or starts on a surface is not
//! trusted: another direction is tried. After all directions the answer is
//! "undecided", never a guess.

use super::chart::{FaceChart, Where};
use super::imprint::line_window;
use crate::curve::{Curve, Line};
use crate::intersect::{curve_surface_in, Aabb, Contact};
use crate::tol;
use glam::DVec3;

/// Fixed, well spread ray directions (a deterministic sequence, so results
/// do not depend on the run).
fn directions() -> Vec<DVec3> {
    let mut state: u64 = 0x9e37_79b9_7f4a_7c15;
    let mut next = || {
        state = state
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (state >> 11) as f64 / (1u64 << 53) as f64
    };
    let mut out = Vec::new();
    while out.len() < 24 {
        let v = DVec3::new(next() * 2.0 - 1.0, next() * 2.0 - 1.0, next() * 2.0 - 1.0);
        let l = v.length();
        if l > 0.2 && l <= 1.0 {
            out.push(v / l);
        }
    }
    out
}

/// Whether `p` is inside the region bounded by `faces` (charts and boxes of
/// a closed set of faces). `None` when no ray gave a trustworthy answer.
pub(crate) fn point_in(
    charts: &[&FaceChart],
    boxes: &[Aabb],
    bbox: &Aabb,
    p: DVec3,
) -> Option<bool> {
    if !bbox.contains(p, 10.0 * tol::LINEAR) {
        return Some(false);
    }
    let reach = p.distance(bbox.center()) + bbox.diagonal() + 1.0;
    'dirs: for d in directions() {
        crate::interrupt::stop_here();
        let line = Curve::Line(Line { origin: p, dir: d });
        let mut count = 0usize;
        for (chart, bx) in charts.iter().zip(boxes) {
            let Some(w) = line_window(p, d, bx) else {
                continue;
            };
            if w[1] < 0.0 || w[0] > reach {
                continue;
            }
            let Ok(r) = curve_surface_in(&line, 0.0, reach, &chart.surface) else {
                continue 'dirs;
            };
            if r.on_surface.is_some() {
                continue 'dirs;
            }
            for h in r.hits {
                let at = chart.contains(h.point);
                if at == Where::Out {
                    continue;
                }
                if h.t <= 10.0 * tol::LINEAR || h.contact != Contact::Transversal || at != Where::In
                {
                    continue 'dirs;
                }
                count += 1;
            }
        }
        return Some(count % 2 == 1);
    }
    None
}
