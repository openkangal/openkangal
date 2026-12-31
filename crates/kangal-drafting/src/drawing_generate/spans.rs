// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the lengths of a drawing give, in the space of the part: two levels
//! along a direction. Two views show the same height, and it is given once;
//! and the overall sizes of the part, where no length gives them yet.

use super::matching::{edges, tol_of};
use super::{DesignDim, DesignKind};
use crate::drawing::{View, ViewKind};
use crate::drawing_dim::{DimKind, DimOrientation, Dimension, GeomRef, RefPoint};
use crate::drawing_generate::view_box;
use glam::{DVec2, DVec3};

/// Two levels along a direction of the part's space.
#[derive(Clone, Copy, Debug)]
pub(super) struct Span {
    dir: DVec3,
    lo: f64,
    hi: f64,
}

impl Span {
    fn new(dir: DVec3, a: f64, b: f64) -> Span {
        Span {
            dir,
            lo: a.min(b),
            hi: a.max(b),
        }
    }

    /// What length `d` of view `v` runs between.
    pub fn of(v: &View, d: &Dimension) -> Option<Span> {
        let (p, q, along) = d.linear_frame()?;
        let f = v.frame.view_frame();
        let dir = (f.x * along.x + f.y * along.y).try_normalize()?;
        let level = |p: DVec2| (f.origin + f.x * p.x + f.y * p.y).dot(dir);
        Some(Span::new(dir, level(p), level(q)))
    }

    pub fn same(&self, o: &Span) -> bool {
        let turn = self.dir.dot(o.dir);
        let o = if turn < 0.0 {
            Span::new(-o.dir, -o.lo, -o.hi)
        } else {
            *o
        };
        let tol = 1e-5 * (1.0 + self.lo.abs().max(self.hi.abs()));
        self.dir.cross(o.dir).length() < 1e-6
            && (self.lo - o.lo).abs() <= tol
            && (self.hi - o.hi).abs() <= tol
    }

    /// Whether what `kind` measures round its axis is as wide as this, from
    /// one side of it to the other: a diameter gives the size of a round
    /// part whichever way it is looked at.
    fn is_round(&self, kind: &DesignKind) -> bool {
        let (axis, at, radius) = match *kind {
            DesignKind::Turned { axis, radius, at } => (axis, at[0], radius),
            DesignKind::Round {
                center,
                normal,
                radius,
                ..
            } => (normal, center, radius),
            _ => return false,
        };
        let level = at.dot(self.dir);
        axis.normalize_or_zero().dot(self.dir).abs() < 1e-6
            && self.same(&Span::new(self.dir, level - radius, level + radius))
    }
}

/// The name of the overall size along `dir`.
fn name(dir: DVec3) -> String {
    let axes = [(DVec3::X, "X"), (DVec3::Y, "Y"), (DVec3::Z, "Z")];
    let own = axes.iter().find(|(a, _)| a.dot(dir).abs() > 1.0 - 1e-9);
    match own {
        Some((_, letter)) => format!("Overall\\{letter}"),
        None => format!("Overall\\{:.3} {:.3} {:.3}", dir.x, dir.y, dir.z),
    }
}

/// An edge of `all` at `level` along `d`: the longest line square to it,
/// else an end of one.
fn at_level(all: &[(GeomRef, bool)], d: DVec2, level: f64) -> Option<GeomRef> {
    let mut lines: Vec<(f64, &GeomRef)> = Vec::new();
    let mut ends: Option<GeomRef> = None;
    for (r, _) in all {
        let Some((p, q)) = r.line() else { continue };
        let on = |p: DVec2| (p.dot(d) - level).abs() <= tol_of(p);
        match (on(p), on(q)) {
            (true, true) => lines.push((p.distance(q), r)),
            (false, false) => {}
            (first, _) => {
                let point = if first {
                    RefPoint::Start
                } else {
                    RefPoint::End
                };
                ends.get_or_insert(GeomRef {
                    point: Some(point),
                    ..r.clone()
                });
            }
        }
    }
    let longest = lines.into_iter().max_by(|a, b| a.0.total_cmp(&b.0));
    longest.map(|(_, r)| r.clone()).or(ends)
}

/// An overall size to add: the view it goes in by index, its name, and the
/// dimension; `None` where no edge of the view stands at an end of it.
pub(super) type Overall = (usize, String, Option<Dimension>);

/// The width, height and depth of the part as `views` show them, those that
/// neither one of `given` nor a diameter of `designs` gives.
pub(super) fn overall(views: &[&View], given: &[Span], designs: &[&DesignDim]) -> Vec<Overall> {
    let mut out: Vec<Overall> = Vec::new();
    let mut looked: Vec<DVec3> = Vec::new();
    for (i, v) in views.iter().enumerate() {
        let whole = matches!(v.kind, ViewKind::Front | ViewKind::Projection { .. });
        if !whole || v.shape.limit.is_some() {
            continue;
        }
        let Some((lo, hi)) = view_box(v) else {
            continue;
        };
        let f = v.frame.view_frame();
        let along = [
            (DVec2::X, f.x, lo.x, hi.x, DimOrientation::Horizontal),
            (DVec2::Y, f.y, lo.y, hi.y, DimOrientation::Vertical),
        ];
        let mut all = None;
        for (d, dir, from, to, orientation) in along {
            if looked.iter().any(|l| l.dot(dir).abs() > 1.0 - 1e-9) {
                continue;
            }
            looked.push(dir);
            let zero = f.origin.dot(dir);
            let span = Span::new(dir, zero + from, zero + to);
            let round = || designs.iter().any(|x| span.is_round(&x.kind));
            if to - from <= 1e-6 || given.iter().any(|g| g.same(&span)) || round() {
                continue;
            }
            let all = all.get_or_insert_with(|| edges(v));
            let made = at_level(all, d, from)
                .zip(at_level(all, d, to))
                .filter(|(a, b)| a != b)
                .map(|(a, b)| {
                    let at = (lo + hi) / 2.0;
                    let kind = DimKind::Linear { orientation };
                    Dimension::new(0, kind, vec![a, b], at)
                })
                .filter(|m| {
                    m.measured()
                        .is_some_and(|x| (x - (to - from)).abs() <= 1e-5 * (1.0 + x))
                });
            out.push((i, name(dir), made));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_span_is_the_same_from_either_side_and_a_diameter_gives_a_width() {
        let a = Span::new(DVec3::X, -5.0, 5.0);
        assert!(a.same(&Span::new(-DVec3::X, 5.0, -5.0)));
        assert!(!a.same(&Span::new(DVec3::X, -5.0, 6.0)));
        assert!(!a.same(&Span::new(DVec3::Y, -5.0, 5.0)));
        let round = |radius: f64| DesignKind::Turned {
            axis: DVec3::Z,
            radius,
            at: [DVec3::ZERO, DVec3::Z],
        };
        assert!(a.is_round(&round(5.0)));
        assert!(!a.is_round(&round(4.0)));
        assert_eq!(name(-DVec3::Z), "Overall\\Z");
    }
}
