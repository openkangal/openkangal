// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a kept pattern of sketch elements
//! (docs/design/sketch-options.md).

use super::equations::{equal, linear};
use super::model::Model;
use super::pattern_path::{Layout, Path};
use crate::sketch::{PatternCopy, PatternLayout, Ref, Sketch};
use glam::DVec2;
use kangal_solve::{Kind, ParamId, Point};
use std::f64::consts::PI;

/// How a copy stands to its source: every point is `m · p + c`, where `m` is
/// a rotation (or the identity) and `c` a sum of unknowns with factors, one
/// list per coordinate.
struct Image {
    turn: DVec2,
    shift: [Vec<(ParamId, f64)>; 2],
}

impl Image {
    fn pair(&self, p: Point, q: Point) -> Vec<Kind> {
        let (c, s) = (self.turn.x, self.turn.y);
        let row = |to: ParamId, x: f64, y: f64, shift: &[(ParamId, f64)]| {
            let mut terms = vec![(to, 1.0), (p.0, -x), (p.1, -y)];
            terms.extend(shift.iter().map(|(u, k)| (*u, -k)));
            linear(collected(terms), 0.0)
        };
        vec![
            row(q.0, c, -s, &self.shift[0]),
            row(q.1, s, c, &self.shift[1]),
        ]
    }
}

/// One term per unknown, those that cancel left out.
fn collected(terms: Vec<(ParamId, f64)>) -> Vec<(ParamId, f64)> {
    let mut out: Vec<(ParamId, f64)> = Vec::new();
    for (u, k) in terms {
        match out.iter_mut().find(|t| t.0 == u) {
            Some(t) => t.1 += k,
            None => out.push((u, k)),
        }
    }
    out.retain(|t| t.1 != 0.0);
    out
}

/// The equations of `ConstraintKind::Pattern`.
pub(super) fn equations(
    m: &mut Model,
    source: &[Ref],
    copies: &[PatternCopy],
    layout: &PatternLayout,
) -> Option<Vec<Kind>> {
    let anchor = first_point(m, source.first()?)?;
    let mut out = Vec::new();
    // Where the first point goes at one step of each direction of rows.
    let mut steps: [Option<Point>; 2] = [None, None];
    if let PatternLayout::Rows { directions } = layout {
        for d in 0..2 {
            if copies.iter().all(|c| c.step[d] == 0) {
                continue;
            }
            let at = step_now(m, anchor, copies, d);
            let p = (m.sys.param(at.x), m.sys.param(at.y));
            if let Some(line) = &directions[d].line {
                let (a1, b1) = m.line(line)?;
                out.push(Kind::Angle {
                    a1,
                    b1,
                    a2: anchor,
                    b2: p,
                    angle: if directions[d].reversed { PI } else { 0.0 },
                });
            }
            steps[d] = Some(p);
        }
    }
    let mut path = None;
    if let PatternLayout::Curve {
        curve,
        step,
        reversed,
        turned,
        inset,
    } = *layout
    {
        let layout = Layout {
            curve,
            step,
            reversed,
            turned,
            inset,
        };
        let along = Path::new(m, layout, anchor)?;
        out.extend(along.inset());
        path = Some(along);
    }
    for copy in copies {
        if let Some(path) = &path {
            if copy.elements.len() != source.len() {
                return None;
            }
            for (s, t) in source.iter().zip(&copy.elements) {
                out.extend(element(m, s, t, &On::Path(path, copy.step[0]))?);
            }
            continue;
        }
        let image = match layout {
            // Made above.
            PatternLayout::Curve { .. } => return None,
            PatternLayout::Rows { .. } => {
                let mut shift = [Vec::new(), Vec::new()];
                for (p, k) in steps.iter().zip(copy.step) {
                    let (Some(p), true) = (p, k != 0) else {
                        continue;
                    };
                    let k = f64::from(k);
                    shift[0].extend([(p.0, k), (anchor.0, -k)]);
                    shift[1].extend([(p.1, k), (anchor.1, -k)]);
                }
                Image {
                    turn: DVec2::X,
                    shift,
                }
            }
            PatternLayout::Circle {
                center,
                value,
                turned,
            } => {
                let c = m.point(center)?;
                let turn = DVec2::from_angle(value * f64::from(copy.step[0]));
                // The rotation about the centre, of every point or of the
                // first one, which the others then follow.
                let of = |p: Point, k: f64, x: f64, y: f64| {
                    [
                        vec![(p.0, k * x), (p.1, -k * y)],
                        vec![(p.0, k * y), (p.1, k * x)],
                    ]
                };
                let mut shift = of(c, 1.0, 1.0 - turn.x, -turn.y);
                if !turned {
                    let more = of(anchor, 1.0, turn.x - 1.0, turn.y);
                    for (s, m) in shift.iter_mut().zip(more) {
                        s.extend(m);
                    }
                }
                Image {
                    turn: if *turned { turn } else { DVec2::X },
                    shift,
                }
            }
        };
        if copy.elements.len() != source.len() {
            return None;
        }
        for (s, t) in source.iter().zip(&copy.elements) {
            out.extend(element(m, s, t, &On::Image(&image))?);
        }
    }
    Some(out)
}

/// What gives a copy its place.
enum On<'a> {
    Image(&'a Image),
    /// Along a curve, this many steps on.
    Path(&'a Path, i32),
}

impl On<'_> {
    fn pair(&self, p: Point, q: Point) -> Vec<Kind> {
        match self {
            On::Image(image) => image.pair(p, q),
            On::Path(path, k) => path.pair(*k, p, q),
        }
    }

    /// The arcs' own equations keep their ends on the curve: the direction
    /// from the centre is all that is left.
    fn ray(&self, own: (Point, Point), copy: (Point, Point)) -> Kind {
        match self {
            On::Image(image) => Kind::Angle {
                a1: own.0,
                b1: own.1,
                a2: copy.0,
                b2: copy.1,
                angle: image.turn.y.atan2(image.turn.x),
            },
            On::Path(path, k) => path.ray(*k, own, copy),
        }
    }
}

/// One element and its image.
fn element(m: &Model, s: &Ref, t: &Ref, image: &On) -> Option<Vec<Kind>> {
    let (i, j) = (s.element()?, t.element()?);
    let (u, v) = (m.unknowns(i)?, m.unknowns(j)?);
    if u.len() != v.len() || m.spline(i) != m.spline(j) || m.ellipse_kind(i) != m.ellipse_kind(j) {
        return None;
    }
    let at = |u: &[ParamId], k: usize| (u[k], u[k + 1]);
    let pair = |k: usize| image.pair(at(u, k), at(v, k));
    let ray = |k: usize| image.ray((at(u, 0), at(u, k)), (at(v, 0), at(v, k)));
    let mut out = pair(0);
    if m.spline(i).is_some() {
        for k in 1..u.len() / 2 {
            out.extend(pair(2 * k));
        }
        return Some(out);
    }
    match (m.ellipse_kind(i), u.len()) {
        (Some(arc), _) => {
            out.extend(pair(2));
            out.push(equal(u[4], v[4]));
            if arc {
                out.extend([ray(5), ray(7)]);
            }
        }
        (None, 2) => {}
        (None, 3) => out.push(equal(u[2], v[2])),
        (None, 4) if m.infinite.contains(&i) => return None,
        (None, 4) => out.extend(pair(2)),
        (None, 7) => out.extend([equal(u[2], v[2]), ray(3), ray(5)]),
        _ => return None,
    }
    Some(out)
}

/// The unknowns of an element's first point: a circle's or arc's centre, a
/// line's start, a spline's first point.
fn first_point(m: &Model, r: &Ref) -> Option<Point> {
    let u = m.unknowns(r.element()?)?;
    Some((*u.first()?, *u.get(1)?))
}

/// Where the first point stands at one step of direction `d`, from the first
/// copy moved along it.
fn step_now(m: &Model, anchor: Point, copies: &[PatternCopy], d: usize) -> DVec2 {
    let from = m.at(anchor);
    copies
        .iter()
        .find(|c| c.step[d] != 0 && c.step[1 - d] == 0)
        .and_then(|c| {
            let p = first_point(m, c.elements.first()?)?;
            Some(from + (m.at(p) - from) / f64::from(c.step[d]))
        })
        // Staggered in two rows: no copy stands along the second direction
        // alone, so its step is what the first leaves.
        .or_else(|| {
            let c = copies
                .iter()
                .find(|c| c.step[d] != 0 && c.step[1 - d] != 0)?;
            let has = |c: &&PatternCopy| c.step[1 - d] != 0 && c.step[d] == 0;
            let other = copies.iter().find(has)?;
            let at = |c: &PatternCopy| Some(m.at(first_point(m, c.elements.first()?)?) - from);
            let along = at(other)? / f64::from(other.step[1 - d]);
            Some(from + (at(c)? - along * f64::from(c.step[1 - d])) / f64::from(c.step[d]))
        })
        .unwrap_or(from + if d == 0 { DVec2::X } else { DVec2::Y })
}

/// The angle between two neighbours of a pattern around a centre, as the
/// sketch stands.
pub(super) fn measured(sketch: &Sketch, kind: &crate::sketch::ConstraintKind) -> Option<f64> {
    let crate::sketch::ConstraintKind::Pattern {
        source,
        copies,
        layout: PatternLayout::Circle { center, value, .. },
    } = kind
    else {
        return None;
    };
    let m = Model::new(sketch);
    let c = m.at(m.point(center)?);
    let copy = copies.first()?;
    let u = m.at(first_point(&m, source.first()?)?) - c;
    let v = m.at(first_point(&m, copy.elements.first()?)?) - c;
    let k = f64::from(copy.step[0]);
    if k == 0.0 || u.length() < 1e-9 || v.length() < 1e-9 {
        return None;
    }
    // The turn nearest the value it had, among those a whole turn apart.
    let turn = u.perp_dot(v).atan2(u.dot(v));
    let whole = ((value * k - turn) / std::f64::consts::TAU).round();
    Some((turn + whole * std::f64::consts::TAU) / k)
}
