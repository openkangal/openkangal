// SPDX-License-Identifier: AGPL-3.0-or-later
//! The first face a ray meets, on the exact faces: what walls are measured
//! with (`measure::Walls`).

use super::{line_window, SolidDistance};
use crate::boolean::chart::Where;
use crate::brep::FaceId;
use crate::curve::{Curve, Line};
use crate::intersect::{curve_surface_in, Contact};
use crate::tol;
use glam::{DVec2, DVec3};

impl SolidDistance {
    /// The first place the ray from `p` along the unit vector `d` crosses the
    /// boundary, past `p` itself: the distance and the face. A face the ray
    /// only touches, or runs along, is no crossing. `Err` when a face on the
    /// way could not be asked: what is nearest is not known then.
    #[allow(clippy::result_unit_err)]
    pub fn first_crossing(&self, p: DVec3, d: DVec3) -> Result<Option<(f64, FaceId)>, ()> {
        let past = 10.0 * tol::LINEAR;
        let line = Curve::Line(Line { origin: p, dir: d });
        let mut met: Vec<(f64, f64, FaceId)> = (self.faces.iter().enumerate())
            .filter_map(|(f, face)| {
                let [lo, hi] = line_window(p, d, &face.bx)?;
                (hi > past).then_some((lo.max(0.0), hi, f))
            })
            .collect();
        met.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut best: Option<(f64, FaceId)> = None;
        for (from, to, f) in met {
            // Its box begins behind the nearest place met.
            if best.is_some_and(|b| from > b.0) {
                break;
            }
            let chart = &self.faces[f].chart;
            let r = curve_surface_in(&line, 0.0, to, &chart.surface).map_err(|_| ())?;
            for h in r.hits {
                if h.t > past
                    && h.contact == Contact::Transversal
                    && best.is_none_or(|b| h.t < b.0)
                    && chart.contains(h.point) != Where::Out
                {
                    best = Some((h.t, f));
                }
            }
        }
        Ok(best)
    }

    /// Every place past `p` itself where the ray along the unit vector `d`
    /// crosses the boundary, the nearest first: the distance, the face, and
    /// whether the ray leaves the solid there. Where two faces meet in the place
    /// both are named. `Err` as in [`SolidDistance::first_crossing`].
    #[allow(clippy::result_unit_err)]
    pub fn crossings(&self, p: DVec3, d: DVec3) -> Result<Vec<(f64, FaceId, bool)>, ()> {
        let past = 10.0 * tol::LINEAR;
        let line = Curve::Line(Line { origin: p, dir: d });
        let mut out = Vec::new();
        for (f, face) in self.faces.iter().enumerate() {
            let Some([_, to]) = line_window(p, d, &face.bx).filter(|w| w[1] > past) else {
                continue;
            };
            let chart = &face.chart;
            let r = curve_surface_in(&line, 0.0, to, &chart.surface).map_err(|_| ())?;
            for h in r.hits {
                if h.t > past
                    && h.contact == Contact::Transversal
                    && chart.contains(h.point) != Where::Out
                {
                    let along = chart.surface.normal(h.uv).dot(d);
                    out.push((h.t, f, (along > 0.0) != chart.reversed));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        Ok(out)
    }

    /// The bounds of face `f` in the parameters of its surface.
    pub(crate) fn face_bounds(&self, f: FaceId) -> Option<[DVec2; 2]> {
        self.faces.get(f).map(|e| [e.chart.lo, e.chart.hi])
    }

    /// Places spread over face `f`, about `count` of them and at least one,
    /// each with the outward normal there.
    pub fn places(&self, f: FaceId, count: usize) -> Vec<(DVec3, DVec3)> {
        let Some(chart) = self.faces.get(f).map(|e| &e.chart) else {
            return Vec::new();
        };
        let (lo, hi) = (chart.lo, chart.hi);
        let mut out = Vec::new();
        // Finer until enough of the grid lies on a face with holes in its box.
        let mut n = (count as f64).sqrt().ceil() as usize;
        for _ in 0..5 {
            out.clear();
            for i in 0..n * n {
                let cell = DVec2::new((i % n) as f64 + 0.5, (i / n) as f64 + 0.5);
                let uv = lo + (hi - lo) * cell / n as f64;
                if chart.contains_at(uv) == Where::In {
                    let n = chart.surface.normal(uv);
                    let n = if chart.reversed { -n } else { n };
                    out.push((chart.surface.eval(uv), n));
                }
            }
            if 2 * out.len() >= count {
                break;
            }
            n *= 2;
        }
        out
    }

    /// Whether the place `uv` of its surface belongs to face `f`, its edges
    /// included.
    pub(crate) fn face_has(&self, f: FaceId, uv: DVec2) -> bool {
        let chart = self.faces.get(f).map(|e| &e.chart);
        chart.is_some_and(|c| c.contains_at(uv) != Where::Out)
    }
}
