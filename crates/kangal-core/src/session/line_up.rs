// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lining up with what the sketch has (Options, Sketcher; off unless asked
//! for; docs/design/sketch-inference.md, "Lining up"): a point being placed
//! that snaps to nothing goes level with or above another point, onto the run
//! of a line past its end or the circle of an arc.

use super::Session;
use crate::geom2;
use crate::options::sketcher::LINE_UP;
use crate::session_projection::SnapTarget;
use crate::sketch::{Ref, Sketch, SketchEntity};
use glam::DVec2;

/// Where a point lines up, and what the view draws to it.
#[derive(Clone, Debug, PartialEq)]
pub struct LinedUp {
    pub at: DVec2,
    pub target: SnapTarget,
    /// The points it stands level with or above, or the end of the line it
    /// is on the run of.
    pub from: Vec<DVec2>,
}

/// The point of the run of `curve` past its ends nearest to `p`, and the end
/// it is past.
fn past_end(curve: &SketchEntity, p: DVec2) -> Option<(DVec2, DVec2)> {
    let at = match *curve {
        SketchEntity::Line { a, b } => {
            let d = (b - a).try_normalize()?;
            a + d * (p - a).dot(d)
        }
        SketchEntity::Arc { .. } => {
            let (c, r) = geom2::circle_of(curve)?;
            c + (p - c).try_normalize()? * r
        }
        _ => return None,
    };
    let (a, b) = geom2::ends(curve)?;
    let end = if a.distance(at) <= b.distance(at) {
        a
    } else {
        b
    };
    (geom2::distance(curve, at) > 1.0e-9).then_some((at, end))
}

/// What `p` lines up with within `tol`: a crossing of two such lines before
/// one alone, the run of a curve before a level.
fn line_up(sketch: &Sketch, p: DVec2, tol: f64) -> Option<LinedUp> {
    let run = (sketch.elements.iter())
        .filter(|e| !e.infinite)
        .filter_map(|e| Some((past_end(&e.curve, p)?, Ref::curve(e.id))))
        .filter(|((at, _), _)| at.distance(p) <= tol)
        .min_by(|x, y| x.0 .0.distance(p).total_cmp(&y.0 .0.distance(p)));
    // The nearest point to line up with along each axis: of those as close
    // to level the one that is nearer.
    let points = sketch.snap_targets();
    let nearest = |axis: usize| {
        let mut close: Vec<(f64, DVec2)> = (points.iter())
            .map(|(_, q)| ((q[axis] - p[axis]).abs(), *q))
            .filter(|(off, _)| *off <= tol)
            .collect();
        close.sort_by(|x, y| {
            let near = |c: &(f64, DVec2)| (c.0 / tol.max(1.0e-12) * 4.0).round();
            let far = |c: &(f64, DVec2)| c.1.distance(p);
            (near(x).total_cmp(&near(y))).then(far(x).total_cmp(&far(y)))
        });
        close.first().map(|c| c.1)
    };
    let (above, level) = (nearest(0), nearest(1));
    if let Some(((at, end), r)) = run {
        return Some(LinedUp {
            at,
            target: SnapTarget::Curve(r),
            from: vec![end],
        });
    }
    if above.is_none() && level.is_none() {
        return None;
    }
    Some(LinedUp {
        at: DVec2::new(above.map_or(p.x, |q| q.x), level.map_or(p.y, |q| q.y)),
        target: SnapTarget::None,
        from: above.into_iter().chain(level).collect(),
    })
}

impl Session {
    /// Where a point at `p` would line up with the sketch being edited, when
    /// the option is on.
    pub(crate) fn lined_up(&self, p: DVec2, tol: f64) -> Option<LinedUp> {
        if tol <= 0.0 || !self.cx.options.flag(&LINE_UP) {
            return None;
        }
        let sketch = self.cx.active_sketch.and_then(|s| self.cx.doc.sketch(s))?;
        line_up(sketch, p, tol)
    }

    /// The lines to show from what the point at `p` lines up with, as (from,
    /// to); empty when it snaps to something else.
    pub fn line_up_marks(&self, p: DVec2, tol: f64) -> Vec<(DVec2, DVec2)> {
        let tol = self.smartpick_tol(tol);
        let Some(found) = self.lined_up(p, tol) else {
            return Vec::new();
        };
        if self.snap_hit(p, tol) != (found.at, found.target) {
            return Vec::new();
        }
        found.from.iter().map(|q| (*q, found.at)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::Support;

    #[test]
    fn a_point_stands_above_one_level_with_another_or_on_a_run() {
        let v = DVec2::new;
        let mut s = Sketch::new(Support::Plane(crate::doc::FeatureId(1)));
        let slant = s.add(SketchEntity::Line {
            a: v(10.0, 10.0),
            b: v(20.0, 15.0),
        });
        s.add(SketchEntity::Point { p: v(-30.0, 40.0) });
        let at = line_up(&s, v(20.4, 39.8), 0.5).unwrap();
        assert_eq!(at.at, v(20.0, 40.0));
        assert_eq!(at.from.len(), 2);
        let run = line_up(&s, v(40.1, 25.2), 0.5).unwrap();
        assert_eq!(run.target, SnapTarget::Curve(Ref::curve(slant)));
        assert!((run.at - v(10.0, 10.0)).perp_dot(v(2.0, 1.0)).abs() < 1e-9);
        assert_eq!(run.from, vec![v(20.0, 15.0)]);
        assert_eq!(line_up(&s, v(33.0, 33.0), 0.5), None);
    }
}
