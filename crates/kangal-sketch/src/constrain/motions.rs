// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a sketch still leaves free, as motions a person can read: a shift, a
//! turn, then shapes that move as few points as they can, each with the size
//! that would take it away (docs/design/sketch-clashes.md, "Free motions").

use super::model::Model;
use super::on_current_branch;
use super::system::{curve_at, system_of};
use super::{measure, solve};
use crate::sketch::{ConstraintKind, ElementId, Measure, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;
use kangal_solve::linalg::Qrcp;
use kangal_solve::{Freedom, Options, ParamId, Status};
use std::collections::{HashMap, HashSet};

/// A rate below this share of the largest is none.
const SMALL: f64 = 1e-6;

/// The kind of a free motion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    /// Everything of the piece shifts: along H, along V, along a slant.
    AlongH,
    AlongV,
    Shift,
    /// It turns as a whole (about a point the constraints choose).
    Turn,
    /// It changes its shape.
    Shape,
}

/// One motion that changes no constraint, to first order.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    pub way: Way,
    /// The elements that move.
    pub elements: Vec<ElementId>,
    /// The size that changes most along it, at its value of now: added to the
    /// sketch it holds the motion.
    pub size: Option<ConstraintKind>,
    /// The rates of the elements' unknowns; the fastest is 1.
    rates: Vec<(ElementId, Vec<f64>)>,
}

/// The unknowns of a curve that are points: `(x, y)` places in its list, with
/// the part of the element, where it has a name.
fn points(curve: &SketchEntity, count: usize) -> Vec<(usize, Option<Part>)> {
    match curve {
        SketchEntity::Line { .. } => vec![(0, Some(Part::Start)), (2, Some(Part::End))],
        SketchEntity::Circle { .. } => vec![(0, Some(Part::Center))],
        SketchEntity::Arc { .. } => vec![
            (0, Some(Part::Center)),
            (3, Some(Part::Start)),
            (5, Some(Part::End)),
        ],
        SketchEntity::Point { .. } => vec![(0, Some(Part::Curve))],
        SketchEntity::Ellipse { arc, .. } => {
            let mut out = vec![(0, Some(Part::Center)), (2, None)];
            if arc.is_some() {
                out.extend([(5, Some(Part::Start)), (7, Some(Part::End))]);
            }
            out
        }
        SketchEntity::Spline { .. } => (0..count / 2).map(|k| (2 * k, None)).collect(),
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// `v` without its share along the unit vectors `basis`, taken twice.
fn beside(v: &[f64], basis: &[Vec<f64>]) -> Vec<f64> {
    let mut out = v.to_vec();
    for _ in 0..2 {
        for q in basis {
            let share = dot(&out, q);
            out.iter_mut().zip(q).for_each(|(x, y)| *x -= share * y);
        }
    }
    out
}

/// Unit vectors, square to each other and to `held`, that span with it what
/// `vectors` and `held` span.
fn unit_basis(vectors: &[Vec<f64>], held: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let mut all = held.to_vec();
    for v in vectors {
        let whole = dot(v, v).sqrt();
        let rest = beside(v, &all);
        let length = dot(&rest, &rest).sqrt();
        if length > SMALL * whole && length > 0.0 {
            all.push(rest.into_iter().map(|x| x / length).collect());
        }
    }
    all.split_off(held.len())
}

/// The rows combined so that each has a largest entry of 1 where the others
/// have nought: each then moves few unknowns.
fn reduced(mut rows: Vec<Vec<f64>>) -> Vec<Vec<f64>> {
    for k in 0..rows.len() {
        let largest = rows[k..]
            .iter()
            .enumerate()
            .flat_map(|(i, r)| r.iter().enumerate().map(move |(j, v)| (v.abs(), k + i, j)))
            // The first of equal ones, so the answer does not hang on rounding.
            .reduce(|a, b| if b.0 > a.0 * (1.0 + 1e-9) { b } else { a });
        let Some((_, i, j)) = largest.filter(|l| l.0 > 0.0) else {
            break;
        };
        rows.swap(k, i);
        let by = rows[k][j];
        rows[k].iter_mut().for_each(|v| *v /= by);
        let pivot = rows[k].clone();
        for (_, row) in rows.iter_mut().enumerate().filter(|(i, _)| *i != k) {
            let share = row[j];
            row.iter_mut()
                .zip(&pivot)
                .for_each(|(v, p)| *v -= share * p);
        }
    }
    rows
}

/// The groups of freedoms that share an element: what hangs together.
fn pieces(model: &Model, free: &[Freedom]) -> Vec<Vec<usize>> {
    let group = |p: &ParamId| free.iter().position(|f| f.params.binary_search(p).is_ok());
    let mut root: Vec<usize> = (0..free.len()).collect();
    for (_, unknowns) in &model.params {
        let mut of: Vec<usize> = unknowns.iter().filter_map(group).map(|g| root[g]).collect();
        of.sort_unstable();
        of.dedup();
        if let [first, others @ ..] = &of[..] {
            for r in &mut root {
                if others.contains(r) {
                    *r = *first;
                }
            }
        }
    }
    let mut firsts = root.clone();
    firsts.sort_unstable();
    firsts.dedup();
    firsts
        .into_iter()
        .map(|r| (0..root.len()).filter(|g| root[*g] == r).collect())
        .collect()
}

/// The free motions of a solved sketch, the pieces one after the other: the
/// rigid ones first, then the shapes. As many as it has degrees of freedom.
pub fn free_motions(sketch: &Sketch) -> Vec<Motion> {
    let (model, _) = system_of(sketch, &[]);
    let free = model.sys.freedoms(&Options::default());
    pieces(&model, &free)
        .iter()
        .flat_map(|groups| {
            let parts: Vec<&Freedom> = groups.iter().map(|g| &free[*g]).collect();
            piece_motions(sketch, &model, &parts)
        })
        .collect()
}

fn piece_motions(sketch: &Sketch, model: &Model, parts: &[&Freedom]) -> Vec<Motion> {
    // The unknowns that can move, then the others of the same elements: a
    // piece held at one end does not shift as a whole.
    let mut params: Vec<ParamId> = parts.iter().flat_map(|f| f.params.clone()).collect();
    let moving: HashSet<ParamId> = params.iter().copied().collect();
    for (_, u) in &model.params {
        if u.iter().any(|p| moving.contains(p)) {
            params.extend(u.iter().filter(|p| !moving.contains(p)));
        }
    }
    let n = params.len();
    let places: HashMap<ParamId, usize> = params.iter().enumerate().map(|(k, p)| (*p, k)).collect();
    let place = |p: ParamId| places.get(&p).copied();
    let mut all = Vec::new();
    let mut at = 0;
    for f in parts {
        for m in &f.motions {
            let mut v = vec![0.0; n];
            v[at..at + m.len()].copy_from_slice(m);
            all.push(v);
        }
        at += f.params.len();
    }
    let basis = unit_basis(&all, &[]);

    // The points of the piece, by their places in `params`.
    let mut corners: Vec<(usize, usize, DVec2)> = Vec::new();
    for (e, (_, u)) in sketch.elements.iter().zip(&model.params) {
        for (k, _) in points(&e.curve, u.len()) {
            if let (Some(x), Some(y)) = (place(u[k]), place(u[k + 1])) {
                let p = DVec2::new(model.sys.value(u[k]), model.sys.value(u[k + 1]));
                corners.push((x, y, p));
            }
        }
    }
    let middle = corners.iter().map(|c| c.2).sum::<DVec2>() / corners.len().max(1) as f64;
    let reach = corners.iter().map(|c| c.2.distance(middle));
    let span = 2.0 * reach.fold(0.0, f64::max);
    let rigid = |rate: &dyn Fn(DVec2) -> DVec2| {
        let mut v = vec![0.0; n];
        for (x, y, p) in &corners {
            let r = rate(*p - middle);
            (v[*x], v[*y]) = (r.x, r.y);
        }
        let length = dot(&v, &v).sqrt();
        if length > SMALL * span.max(1.0) {
            v.iter_mut().for_each(|x| *x /= length);
            Some(v)
        } else {
            None
        }
    };
    let tries: Vec<(Way, Vec<f64>)> = [
        (Way::AlongH, rigid(&|_| DVec2::X)),
        (Way::AlongV, rigid(&|_| DVec2::Y)),
        (Way::Turn, rigid(&|d| d.perp())),
    ]
    .into_iter()
    .filter_map(|(w, v)| Some((w, v?)))
    .collect();
    // What of each is not free; the mixtures of them that are.
    let outside: Vec<Vec<f64>> = tries
        .iter()
        .map(|(_, t)| {
            let share = unit_share(t, &basis);
            let rest: Vec<f64> = t.iter().zip(&share).map(|(a, b)| a - b).collect();
            if dot(&rest, &rest).sqrt() < SMALL {
                vec![0.0; n]
            } else {
                rest
            }
        })
        .collect();
    let mut motions: Vec<(Way, Vec<f64>)> = Qrcp::with_tolerance(n, &outside, SMALL)
        .null_vectors()
        .into_iter()
        .map(|mix| {
            let mut v = vec![0.0; n];
            for (i, factor) in &mix {
                let t = &tries[*i].1;
                v.iter_mut().zip(t).for_each(|(x, y)| *x += factor * y);
            }
            let way = match mix[..] {
                [(i, _)] => tries[i].0,
                _ if mix.iter().any(|m| tries[m.0].0 == Way::Turn) => Way::Turn,
                _ => Way::Shift,
            };
            (way, v)
        })
        .collect();
    motions.sort_by_key(|m| m.0 as u8);
    let held: Vec<Vec<f64>> = motions.iter().map(|m| m.1.clone()).collect();
    let held = unit_basis(&held, &[]);
    let shapes = reduced(unit_basis(&basis, &held));
    motions.extend(shapes.into_iter().map(|v| (Way::Shape, v)));
    motions
        .into_iter()
        .map(|(way, v)| motion(sketch, model, way, &|p| place(p).map_or(0.0, |k| v[k])))
        .collect()
}

/// The part of `v` along the unit vectors `basis`.
fn unit_share(v: &[f64], basis: &[Vec<f64>]) -> Vec<f64> {
    let mut out = vec![0.0; v.len()];
    for q in basis {
        let share = dot(v, q);
        out.iter_mut().zip(q).for_each(|(x, y)| *x += share * y);
    }
    out
}

fn motion(sketch: &Sketch, model: &Model, way: Way, rate: &dyn Fn(ParamId) -> f64) -> Motion {
    let mut rates: Vec<(ElementId, Vec<f64>)> = model
        .params
        .iter()
        .map(|(id, u)| (*id, u.iter().map(|p| rate(*p)).collect()))
        .collect();
    let largest = |r: &[f64]| r.iter().fold(0.0f64, |m, v| m.max(v.abs()));
    let fastest = rates.iter().map(|(_, r)| largest(r)).fold(0.0, f64::max);
    if fastest > 0.0 {
        for v in rates.iter_mut().flat_map(|(_, r)| r) {
            *v /= fastest;
        }
    }
    rates.retain(|(_, r)| largest(r) > SMALL);
    Motion {
        way,
        elements: rates.iter().map(|r| r.0).collect(),
        size: size_of(sketch, model, &rates),
        rates,
    }
}

/// The size that changes fastest along the rates, at its value of now:
/// lengths and radii before angles and places, when they are equally fast.
fn size_of(
    sketch: &Sketch,
    model: &Model,
    rates: &[(ElementId, Vec<f64>)],
) -> Option<ConstraintKind> {
    let mut sizes: Vec<(f64, ConstraintKind)> = Vec::new();
    let mut turns = Vec::new();
    let mut places = Vec::new();
    for (id, r) in rates {
        let (Some(e), Some(u)) = (sketch.element(*id), model.unknowns(*id)) else {
            continue;
        };
        let curve = Ref::curve(*id);
        let value = 0.0;
        match e.curve {
            SketchEntity::Line { a, b } if !e.infinite => {
                let by = DVec2::new(r[2] - r[0], r[3] - r[1]);
                if let Some(d) = (b - a).try_normalize() {
                    let line = curve;
                    sizes.push((d.dot(by), ConstraintKind::Length { line, value }));
                    let (a, b) = (Ref::H_AXIS, curve);
                    turns.push((d.perp_dot(by), ConstraintKind::Angle { a, b, value }));
                }
            }
            SketchEntity::Circle { .. } | SketchEntity::Arc { .. } => {
                let circle = curve;
                sizes.push((r[2], ConstraintKind::Radius { circle, value }));
            }
            SketchEntity::Ellipse { major, .. } => {
                let ellipse = curve;
                let by = DVec2::new(r[2] - r[0], r[3] - r[1]);
                let along = major.normalize_or_zero().dot(by);
                sizes.push((along, ConstraintKind::SemiMajor { ellipse, value }));
                sizes.push((r[4], ConstraintKind::SemiMinor { ellipse, value }));
            }
            _ => {}
        }
        for (k, part) in points(&e.curve, u.len()) {
            let Some(part) = part else { continue };
            let point = Ref { part, ..curve };
            for (i, dir) in [(k, Measure::Horizontal), (k + 1, Measure::Vertical)] {
                let kind = ConstraintKind::DirectedDistance {
                    a: point,
                    b: Ref::ORIGIN,
                    value,
                    side: 1,
                    dir,
                };
                places.push((r[i], kind));
            }
        }
    }
    sizes.extend(turns);
    sizes.extend(places);
    let (speed, kind) = sizes.into_iter().reduce(|a, b| {
        if b.0.abs() > a.0.abs() * (1.0 + 1e-6) {
            b
        } else {
            a
        }
    })?;
    if speed.abs() <= SMALL {
        return None;
    }
    let mut kind = on_current_branch(sketch, kind);
    let now = measure(sketch, &kind)?;
    kind.set_value(now);
    Some(kind)
}

/// The sketch pushed by `amount` (mm at the fastest place) along `motion` and
/// solved again there; `None` where it cannot go. `sketch` stays as it is.
pub fn pushed(sketch: &Sketch, motion: &Motion, amount: f64) -> Option<Sketch> {
    let model = Model::new(sketch);
    let mut out = sketch.clone();
    for (id, rates) in &motion.rates {
        let u = model.unknowns(*id)?;
        let e = out.elements.iter_mut().find(|e| e.id == *id)?;
        let v = |k: usize| model.sys.value(u[k]) + amount * rates[k];
        e.curve = curve_at(&e.curve, u.len(), v);
    }
    let solved = solve(&mut out, &[]);
    (solved.status != Status::Inconsistent).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::Support;

    fn line(s: &mut Sketch, a: [f64; 2], b: [f64; 2]) -> ElementId {
        s.add(SketchEntity::Line {
            a: a.into(),
            b: b.into(),
        })
    }

    fn add(s: &mut Sketch, kind: ConstraintKind) {
        let kind = on_current_branch(s, kind);
        s.constrain(kind);
    }

    /// 40 x 20 with two level and two upright sides, corners joined.
    fn rectangle() -> (Sketch, [ElementId; 4]) {
        let mut s = Sketch::new(Support::Plane(crate::refs::FeatureId(1)));
        let l = [
            line(&mut s, [5.0, 5.0], [45.0, 5.0]),
            line(&mut s, [45.0, 5.0], [45.0, 25.0]),
            line(&mut s, [45.0, 25.0], [5.0, 25.0]),
            line(&mut s, [5.0, 25.0], [5.0, 5.0]),
        ];
        for i in 0..4 {
            let (a, b) = (Ref::end(l[i]), Ref::start(l[(i + 1) % 4]));
            add(&mut s, ConstraintKind::Coincident { a, b });
            let line = Ref::curve(l[i]);
            let level = ConstraintKind::Horizontal { line };
            let upright = ConstraintKind::Vertical { line };
            add(&mut s, if i % 2 == 0 { level } else { upright });
        }
        (s, l)
    }

    /// By hand: it shifts both ways, does not turn, and has a width and a
    /// height.
    #[test]
    fn a_rectangle_shifts_and_has_a_width_and_a_height() {
        let (s, _) = rectangle();
        let found = free_motions(&s);
        let ways: Vec<Way> = found.iter().map(|m| m.way).collect();
        assert_eq!(ways, [Way::AlongH, Way::AlongV, Way::Shape, Way::Shape]);
        let mut sizes: Vec<f64> = found[2..]
            .iter()
            .map(|m| match m.size {
                Some(ConstraintKind::Length { value, .. }) => value,
                ref other => panic!("not a length: {other:?}"),
            })
            .collect();
        sizes.sort_by(f64::total_cmp);
        assert_eq!(sizes, [20.0, 40.0]);
        // With all four sizes added nothing is left.
        let mut held = s.clone();
        for m in &found {
            held.constrain(m.size.clone().unwrap());
        }
        assert!(free_motions(&held).is_empty());
        assert_eq!(solve(&mut held, &[]).status, Status::Iso);
    }

    #[test]
    fn a_corner_held_at_the_origin_leaves_the_turn() {
        let mut s = Sketch::new(Support::Plane(crate::refs::FeatureId(1)));
        let l = line(&mut s, [0.0, 0.0], [30.0, 0.0]);
        let (a, b) = (Ref::start(l), Ref::ORIGIN);
        add(&mut s, ConstraintKind::Coincident { a, b });
        let line = Ref::curve(l);
        add(&mut s, ConstraintKind::Length { line, value: 30.0 });
        let found = free_motions(&s);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].way, Way::Turn);
        // Pushed, it keeps its length and its end at the origin.
        let moved = pushed(&s, &found[0], 3.0).unwrap();
        let SketchEntity::Line { a, b } = moved.elements[0].curve else {
            panic!("a line stays one");
        };
        assert!(a.length() < 1e-9 && (a.distance(b) - 30.0).abs() < 1e-9);
        assert!(b.y.abs() > 2.0, "{b}");
    }
}
