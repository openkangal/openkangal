// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interruptions of the extension lines of a dimension (docs/design/
//! drafting.md, "Interrupted and moved dimensions"): which stretch of which
//! line is left out, so that it does not run through a text or an arrow. A
//! stretch is kept by its distance from the measured point, so it stays
//! where it is when the part or the dimension moves.

use crate::drawing::View;
use crate::drawing_dim::{dimension_strokes, Dimension, PICK_TOLERANCE};
use glam::DVec2;
use kangal_kernel::draw2d::{Prim, Stroke};
use serde::{Deserialize, Serialize};

/// A stretch of an extension line that is not drawn.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DimGap {
    /// The line of which measured point, in their order.
    pub line: usize,
    /// View-plane mm from that point towards the dimension line.
    pub from: f64,
    pub to: f64,
}

/// Where an extension line starts and which way it runs (a unit vector).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ray {
    pub from: DVec2,
    pub dir: DVec2,
}

impl Ray {
    fn along(&self, p: DVec2) -> f64 {
        (p - self.from).dot(self.dir)
    }

    fn holds(&self, p: DVec2) -> bool {
        let off = (p - self.from).perp_dot(self.dir).abs();
        off <= 1e-6 * (1.0 + (p - self.from).length())
    }
}

/// `strokes` with `gaps` left out of the lines that lie on `rays`.
pub fn interrupted(strokes: Vec<Stroke>, rays: &[Ray], gaps: &[DimGap]) -> Vec<Stroke> {
    if gaps.is_empty() {
        return strokes;
    }
    let mut out = Vec::new();
    for s in strokes {
        let Prim::Line { a, b } = s.prim else {
            out.push(s);
            continue;
        };
        let on = rays.iter().position(|r| r.holds(a) && r.holds(b));
        let Some((k, ray)) = on.map(|k| (k, rays[k])) else {
            out.push(s);
            continue;
        };
        let (lo, hi) = (
            ray.along(a).min(ray.along(b)),
            ray.along(a).max(ray.along(b)),
        );
        let mut cuts: Vec<(f64, f64)> = gaps
            .iter()
            .filter(|g| g.line == k)
            .map(|g| (g.from.min(g.to), g.from.max(g.to)))
            .collect();
        cuts.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut start = lo;
        cuts.push((hi, hi));
        for (from, to) in cuts {
            let end = from.min(hi);
            if end > start + 1e-9 {
                let prim = Prim::Line {
                    a: ray.from + ray.dir * start,
                    b: ray.from + ray.dir * end,
                };
                out.push(Stroke { prim, pen: s.pen });
            }
            start = start.max(to);
        }
    }
    out
}

/// The extension line of `d`, a dimension of `v`, under `p` (sheet mm): its
/// number, and how far from its point `p` is, view-plane mm; with the
/// distance on paper.
pub fn line_at(v: &View, d: &Dimension, p: DVec2) -> Option<(usize, f64, f64)> {
    let on_sheet = |q: DVec2| v.position() + q * v.scale;
    let rays: Vec<Ray> = (d.extension_rays(&v.fold()).into_iter())
        .map(|r| Ray {
            from: on_sheet(r.from),
            ..r
        })
        .collect();
    let mut best: Option<(usize, f64, f64)> = None;
    for s in dimension_strokes(v, d) {
        let Prim::Line { a, b } = s.prim else {
            continue;
        };
        let Some(k) = rays.iter().position(|r| r.holds(a) && r.holds(b)) else {
            continue;
        };
        let t = ((p - a).dot(b - a) / (b - a).length_squared().max(1e-12)).clamp(0.0, 1.0);
        let off = p.distance(a + (b - a) * t);
        if off <= PICK_TOLERANCE && best.is_none_or(|x| off < x.2) {
            best = Some((k, rays[k].along(p) / v.scale, off));
        }
    }
    best
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Pen;

    fn lines(s: &[Stroke]) -> Vec<(DVec2, DVec2)> {
        let line = |s: &Stroke| match s.prim {
            Prim::Line { a, b } => (a, b),
            _ => unreachable!(),
        };
        s.iter().map(line).collect()
    }

    #[test]
    fn a_stretch_is_left_out_of_its_own_line_only() {
        let line = |ax, ay, bx, by| Stroke {
            prim: Prim::Line {
                a: DVec2::new(ax, ay),
                b: DVec2::new(bx, by),
            },
            pen: Pen::default(),
        };
        let strokes = vec![
            line(0.0, 1.0, 0.0, 20.0),
            line(30.0, 1.0, 30.0, 20.0),
            line(0.0, 18.0, 30.0, 18.0),
        ];
        let ray = |x| Ray {
            from: DVec2::new(x, 0.0),
            dir: DVec2::Y,
        };
        let rays = [ray(0.0), ray(30.0)];
        let gap = |line, from, to| DimGap { line, from, to };
        // Given from either end, one inside the other, one past the line.
        let gaps = [gap(1, 9.0, 5.0), gap(1, 6.0, 7.0), gap(1, 19.0, 40.0)];
        let made = lines(&interrupted(strokes, &rays, &gaps));
        let p = DVec2::new;
        assert_eq!(
            made,
            [
                (p(0.0, 1.0), p(0.0, 20.0)),
                (p(30.0, 1.0), p(30.0, 5.0)),
                (p(30.0, 9.0), p(30.0, 19.0)),
                (p(0.0, 18.0), p(30.0, 18.0)),
            ]
        );
    }
}
