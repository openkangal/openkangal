// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a drawing needs to be a sketch: no curve twice, none without a
//! length, and ends that meet in one point.

use super::Line2;
use glam::DVec2;
use kangal_kernel::profile::Curve2;
use std::collections::{HashMap, HashSet};

/// Ends that meet: the curve by its place in the list, and whether it is the
/// second end of it.
pub type Joint = Vec<(usize, bool)>;

fn ends(c: &Curve2) -> Option<[DVec2; 2]> {
    match c {
        Curve2::Line { a, b } => Some([*a, *b]),
        Curve2::Arc { start, end, .. } => Some([*start, *end]),
        Curve2::Ellipse { arc, .. } => *arc,
        Curve2::Spline {
            points,
            closed: false,
            ..
        } => Some([*points.first()?, *points.last()?]),
        _ => None,
    }
}

fn set_end(c: &mut Curve2, second: bool, p: DVec2) {
    let at = match c {
        Curve2::Line { a, b } => Some(if second { b } else { a }),
        Curve2::Arc { start, end, .. } => Some(if second { end } else { start }),
        Curve2::Ellipse { arc: Some(arc), .. } => Some(&mut arc[usize::from(second)]),
        Curve2::Spline { points, .. } if second => points.last_mut(),
        Curve2::Spline { points, .. } => points.first_mut(),
        _ => None,
    };
    if let Some(at) = at {
        *at = p;
    }
}

/// The curve with every length times `k`, then moved by `by`.
pub fn scaled(c: &Curve2, k: f64, by: DVec2) -> Curve2 {
    let f = |p: DVec2| p * k + by;
    match c {
        Curve2::Line { a, b } => Curve2::Line { a: f(*a), b: f(*b) },
        Curve2::Circle { center, radius } => Curve2::Circle {
            center: f(*center),
            radius: radius * k,
        },
        Curve2::Arc { center, start, end } => Curve2::Arc {
            center: f(*center),
            start: f(*start),
            end: f(*end),
        },
        Curve2::Point { p } => Curve2::Point { p: f(*p) },
        Curve2::Spline {
            points,
            closed,
            start_tangent,
            end_tangent,
            shape,
        } => Curve2::Spline {
            points: points.iter().map(|p| f(*p)).collect(),
            closed: *closed,
            start_tangent: *start_tangent,
            end_tangent: *end_tangent,
            shape: shape.mapped(points, f),
        },
        Curve2::Ellipse {
            center,
            major,
            minor,
            arc,
        } => Curve2::Ellipse {
            center: f(*center),
            major: *major * k,
            minor: minor * k,
            arc: arc.map(|a| a.map(f)),
        },
    }
}

/// A key equal for curves that lie on each other, whichever way they run.
fn key(c: &Curve2, step: f64) -> Vec<i64> {
    let n = |x: f64| (x / step).round() as i64;
    let p = |v: DVec2| [n(v.x), n(v.y)];
    let pair = |a: DVec2, b: DVec2| {
        let (a, b) = (p(a), p(b));
        let (a, b) = if a <= b { (a, b) } else { (b, a) };
        [a[0], a[1], b[0], b[1]]
    };
    match c {
        Curve2::Line { a, b } => [&[0][..], &pair(*a, *b)].concat(),
        Curve2::Circle { center, radius } => [&[1][..], &p(*center), &[n(*radius)]].concat(),
        // An arc and the rest of its circle have the same ends the other way.
        Curve2::Arc { center, start, end } => {
            [&[2][..], &p(*center), &p(*start), &p(*end)].concat()
        }
        Curve2::Point { p: q } => [&[3][..], &p(*q)].concat(),
        Curve2::Spline { points, .. } => {
            let mut all: Vec<[i64; 2]> = points.iter().map(|q| p(*q)).collect();
            if all.last() < all.first() {
                all.reverse();
            }
            [&[4][..], &all.concat()].concat()
        }
        Curve2::Ellipse {
            center,
            major,
            minor,
            arc,
        } => {
            let [a, b] = arc.unwrap_or_default();
            [
                &[5][..],
                &p(*center),
                &p(*major),
                &[n(*minor)],
                &p(a),
                &p(b),
            ]
            .concat()
        }
    }
}

/// The size of the drawing: the larger side of the box of its ends and
/// centres.
fn size(lines: &[Line2]) -> f64 {
    let (mut lo, mut hi) = (DVec2::INFINITY, DVec2::NEG_INFINITY);
    let mut take = |p: DVec2, r: f64| {
        lo = lo.min(p - DVec2::splat(r));
        hi = hi.max(p + DVec2::splat(r));
    };
    for l in lines {
        match &l.curve {
            Curve2::Circle { center, radius } => take(*center, *radius),
            Curve2::Ellipse { center, major, .. } => take(*center, major.length()),
            Curve2::Spline { points, .. } => points.iter().for_each(|p| take(*p, 0.0)),
            Curve2::Point { p } => take(*p, 0.0),
            c => ends(c).into_iter().flatten().for_each(|p| take(p, 0.0)),
        }
    }
    (hi - lo).max_element().max(0.0)
}

/// Leaves out curves without a length, with numbers that are none, and those
/// that lie on another one.
pub fn tidy(lines: &mut Vec<Line2>) {
    lines.retain(|l| {
        let n = scaled(&l.curve, 1.0, DVec2::ZERO);
        let box_of = size(&[Line2 {
            curve: n,
            help: false,
        }]);
        let point = matches!(l.curve, Curve2::Point { .. });
        box_of.is_finite() && (box_of > 0.0 || point)
    });
    let step = (size(lines) * 1.0e-9).max(f64::MIN_POSITIVE);
    lines.retain(|l| match &l.curve {
        Curve2::Line { a, b } => a.distance(*b) > step,
        Curve2::Arc { center, start, end } => {
            start.distance(*end) > step && start.distance(*center) > step
        }
        Curve2::Circle { radius, .. } => *radius > step,
        _ => true,
    });
    let mut seen = HashSet::new();
    lines.retain(|l| seen.insert(key(&l.curve, step * 10.0)));
}

/// Brings ends no farther apart than `tol` into one point and tells which
/// they are. A line gives way to an arc, whose ends lie on its circle.
pub fn join(lines: &mut [Line2], tol: f64) -> Vec<Joint> {
    let cell = |p: DVec2| ((p.x / tol).floor() as i64, (p.y / tol).floor() as i64);
    let mut places: Vec<(DVec2, Joint)> = Vec::new();
    let mut grid: HashMap<(i64, i64), Vec<usize>> = HashMap::new();
    // Arcs first: their ends say where a joint is.
    let round = |l: &Line2| !matches!(l.curve, Curve2::Line { .. });
    let mut order: Vec<usize> = (0..lines.len()).collect();
    order.sort_by_key(|i| !round(&lines[*i]));
    for i in order {
        let Some(own) = ends(&lines[i].curve) else {
            continue;
        };
        for (second, p) in [(false, own[0]), (true, own[1])] {
            let (x, y) = cell(p);
            let near = (-1..=1)
                .flat_map(|dx| (-1..=1).map(move |dy| (dx, dy)))
                .filter_map(|(dx, dy)| grid.get(&(x.saturating_add(dx), y.saturating_add(dy))))
                .flatten()
                .copied()
                // The two ends of one short curve are never one joint.
                .filter(|k| places[*k].0.distance(p) <= tol)
                .filter(|k| !places[*k].1.iter().any(|(j, _)| *j == i))
                .min_by(|a, b| {
                    let d = |k: usize| places[k].0.distance(p);
                    d(*a).total_cmp(&d(*b))
                });
            match near {
                Some(k) => places[k].1.push((i, second)),
                None => {
                    grid.entry((x, y)).or_default().push(places.len());
                    places.push((p, vec![(i, second)]));
                }
            }
        }
    }
    places.retain(|(_, joint)| joint.len() > 1);
    for (p, joint) in &places {
        for (i, second) in joint {
            set_end(&mut lines[*i].curve, *second, *p);
        }
    }
    places.into_iter().map(|(_, joint)| joint).collect()
}
