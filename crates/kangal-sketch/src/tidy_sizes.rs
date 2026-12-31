// SPDX-License-Identifier: AGPL-3.0-or-later
//! The values of all sizes of a sketch put in order (docs/design/
//! sketch-dimensions.md, "Sizes tidied"): level and upright ones in rows
//! outside the outline, the short ones inside; radii, angles and slanted ones
//! where they cover nothing. Only labels move, never geometry.

use crate::sketch::{ConstraintId, ConstraintKind, Sketch, SketchEntity};
use crate::sketch_label::{frame, Frame};
use glam::DVec2;

/// A size in this share of its span over another needs a row of its own.
const SHARED: f64 = 1e-9;
/// The width of a character as a share of the height of the text.
const LETTER: f64 = 0.6;
/// The most single moves that improve the free labels.
const MOVES: usize = 200;

/// The upright box of a text: its middle and half its size.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Text {
    at: DVec2,
    half: DVec2,
}

impl Text {
    fn covers(&self, other: &Text) -> f64 {
        let gap = self.half + other.half - (self.at - other.at).abs();
        gap.x.max(0.0) * gap.y.max(0.0)
    }
}

/// How the labels are to be placed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Tidy {
    /// From the outline to the first row and from row to row (mm); a text is
    /// half as high.
    pub spacing: f64,
    /// Labels that have a place already move too.
    pub all: bool,
}

/// A level or upright size: which side of the outline it goes to, and what
/// it spans there.
struct Row {
    id: ConstraintId,
    from: f64,
    to: f64,
    width: f64,
}

/// The side of the outline a size stands on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Side {
    Below,
    Above,
    Left,
    Right,
}

/// The row of each span, counted from 0 at the outline: the shortest first,
/// and each one row out from the highest before it that it shares a part
/// with. The spans are `(from, to)`; the answer is in their order.
pub fn rows(spans: &[(f64, f64)]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..spans.len()).collect();
    let length = |k: usize| spans[k].1 - spans[k].0;
    order.sort_by(|a, b| length(*a).total_cmp(&length(*b)).then(a.cmp(b)));
    let mut out = vec![0; spans.len()];
    for (n, &k) in order.iter().enumerate() {
        let shares = |j: usize| {
            let both = spans[k].1.min(spans[j].1) - spans[k].0.max(spans[j].0);
            both > SHARED * length(k).max(f64::MIN_POSITIVE)
        };
        let before = order[..n].iter().filter(|j| shares(**j)).map(|j| out[*j]);
        out[k] = before.max().map_or(0, |r| r + 1);
    }
    out
}

/// Where the labels of the sizes go. Empty when there is nothing to move.
pub fn places(sketch: &Sketch, how: &Tidy) -> Vec<(ConstraintId, DVec2)> {
    let (min, max) = outline(sketch);
    if !(min.is_finite() && max.is_finite() && how.spacing > 0.0) {
        return Vec::new();
    }
    let middle = (min + max) / 2.0;
    let height = how.spacing / 2.0;
    let mut sides: [(Side, Vec<Row>); 4] =
        [Side::Below, Side::Above, Side::Left, Side::Right].map(|s| (s, Vec::new()));
    let mut free: Vec<(ConstraintId, Text, Vec<DVec2>)> = Vec::new();
    let mut texts: Vec<Text> = Vec::new();
    for c in &sketch.constraints {
        let Some((value, frame)) = c.kind.value().zip(frame(sketch, &c.kind)) else {
            continue;
        };
        let width = letters(value) as f64 * LETTER * height;
        let half = DVec2::new(width, height) / 2.0;
        if let Some(at) = c.label_point(sketch).filter(|_| !how.all) {
            texts.push(Text { at, half });
            continue;
        }
        // A chain has no span of its own: it is placed like a slanted size.
        let chain = matches!(c.kind, ConstraintKind::ChainLength { .. });
        if let (Frame::Linear { mid, dir }, false) = (&frame, chain) {
            let (mid, dir) = (*mid, *dir);
            let level = dir.y.abs() < 1e-9;
            if level || dir.x.abs() < 1e-9 {
                let side = match (level, mid.y <= middle.y, mid.x <= middle.x) {
                    (true, true, _) => Side::Below,
                    (true, false, _) => Side::Above,
                    (false, _, true) => Side::Left,
                    (false, _, false) => Side::Right,
                };
                let at = if level { mid.x } else { mid.y };
                let (from, to) = (at - value.abs() / 2.0, at + value.abs() / 2.0);
                let id = c.id;
                if let Some((_, rows)) = sides.iter_mut().find(|s| s.0 == side) {
                    rows.push(Row {
                        id,
                        from,
                        to,
                        width: if level { width } else { height },
                    });
                }
                continue;
            }
        }
        let at = around(&frame, how.spacing);
        free.push((c.id, Text { at: at[0], half }, at));
    }
    let mut out = Vec::new();
    for (side, sizes) in &sides {
        let spans: Vec<(f64, f64)> = sizes.iter().map(|r| (r.from, r.to)).collect();
        for (r, first) in sizes.iter().zip(rows(&spans)) {
            // A text wider than its size stands beside it.
            let beside = r.width > r.to - r.from;
            let along = if beside {
                r.to + r.width / 2.0 + height / 2.0
            } else {
                (r.from + r.to) / 2.0
            };
            let mut row = first;
            loop {
                let off = how.spacing * (row + 1) as f64;
                let at = match side {
                    Side::Below => DVec2::new(along, min.y - off),
                    Side::Above => DVec2::new(along, max.y + off),
                    Side::Left => DVec2::new(min.x - off, along),
                    Side::Right => DVec2::new(max.x + off, along),
                };
                let level = matches!(side, Side::Below | Side::Above);
                let half = match level {
                    true => DVec2::new(r.width, height) / 2.0,
                    // An upright size's text stays level: it is read from
                    // the front and may reach into the next row.
                    false => DVec2::new(height, height) / 2.0,
                };
                let text = Text { at, half };
                if row > first + sizes.len() + texts.len()
                    || texts.iter().all(|t| t.covers(&text) <= 0.0)
                {
                    texts.push(text);
                    out.push((r.id, at));
                    break;
                }
                row += 1;
            }
        }
    }
    settle(&mut free, &texts);
    out.extend(free.into_iter().map(|(id, text, _)| (id, text.at)));
    out
}

/// The box round the elements: circles and arcs with where they reach out.
fn outline(sketch: &Sketch) -> (DVec2, DVec2) {
    let ways = [DVec2::X, DVec2::Y, DVec2::NEG_X, DVec2::NEG_Y];
    let mut all: Vec<DVec2> = Vec::new();
    for e in &sketch.elements {
        all.extend(e.points().into_iter().map(|(_, p)| p));
        match e.curve {
            SketchEntity::Circle { center, radius } => {
                all.extend(ways.map(|w| center + w * radius));
            }
            SketchEntity::Arc { center, start, end } => {
                let sweep = kangal_kernel::profile::arc_sweep(center, start, end);
                let from = start - center;
                let turn = |w: DVec2| {
                    let a = from.perp_dot(w).atan2(from.dot(w));
                    a.rem_euclid(std::f64::consts::TAU)
                };
                let met = ways.into_iter().filter(|w| turn(*w) <= sweep);
                all.extend(met.map(|w| center + w * from.length()));
            }
            _ => {}
        }
    }
    all.into_iter()
        .fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), p| {
            (a.min(p), b.max(p))
        })
}

/// How many characters a value takes, near enough.
fn letters(value: f64) -> usize {
    let text = format!("{value:.2}");
    text.trim_end_matches('0')
        .trim_end_matches('.')
        .len()
        .max(1)
        + 1
}

/// The places a radius, an angle or a slanted size may go to.
fn around(frame: &Frame, spacing: f64) -> Vec<DVec2> {
    let two = [spacing, 2.0 * spacing];
    match *frame {
        Frame::Radial {
            center,
            radius,
            reference,
        } => two
            .iter()
            .flat_map(|d| {
                (0..8).map(move |k| {
                    let turn = reference + f64::from(k) * std::f64::consts::FRAC_PI_4;
                    center + DVec2::from_angle(turn) * (radius + d)
                })
            })
            .collect(),
        Frame::Linear { mid, dir } => two
            .iter()
            .flat_map(|d| {
                let ways = [1.0, -1.0].map(|w| dir.perp() * *d * w);
                let shifts = [0.0, 1.0, -1.0, 2.0].map(|s| dir * spacing * s);
                ways.into_iter()
                    .flat_map(move |w| shifts.map(|s| mid + w + s))
            })
            .collect(),
        Frame::Angular { apex, start, sweep } => two
            .iter()
            .flat_map(|d| {
                [0.5, 0.35, 0.65, 0.2, 0.8, 0.05, 0.95, 1.3]
                    .map(|f| apex + DVec2::from_angle(start + sweep * f) * (spacing + 2.0 * d))
            })
            .collect(),
    }
}

/// Gives each free label the place where it covers least, one after the
/// other, then moves single ones while that helps.
fn settle(free: &mut [(ConstraintId, Text, Vec<DVec2>)], fixed: &[Text]) {
    let covered = |text: &Text, others: &[Text]| -> f64 {
        fixed.iter().chain(others).map(|t| t.covers(text)).sum()
    };
    let best = |k: usize, free: &[(ConstraintId, Text, Vec<DVec2>)], upto: usize| {
        let others: Vec<Text> = (0..upto).filter(|j| *j != k).map(|j| free[j].1).collect();
        let (_, text, places) = &free[k];
        let tried = places.iter().map(|at| {
            let text = Text { at: *at, ..*text };
            (covered(&text, &others), text)
        });
        // The first of equal ones: the nearest and most usual place.
        let least = tried.reduce(|a, b| if b.0 < a.0 { b } else { a });
        least.map(|l| (covered(text, &others), l))
    };
    for k in 0..free.len() {
        if let Some((_, (_, text))) = best(k, &*free, k) {
            free[k].1 = text;
        }
    }
    for _ in 0..MOVES {
        let gain = (0..free.len())
            .filter_map(|k| {
                let (now, (least, text)) = best(k, &*free, free.len())?;
                (least < now - 1e-9).then_some((now - least, k, text))
            })
            .reduce(|a, b| if b.0 > a.0 { b } else { a });
        let Some((_, k, text)) = gain else {
            break;
        };
        free[k].1 = text;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::constrain::{measure, on_current_branch};
    use crate::sketch::{ElementId, Ref, Support};

    /// Ten of 10, five of 20, 0-50, 50-100, 0-70, 70-100 and 0-100 over 100:
    /// six rows by hand, and no two of a row over one another.
    #[test]
    fn twenty_sizes_take_six_rows() {
        let mut spans: Vec<(f64, f64)> = Vec::new();
        for k in 0..10 {
            spans.push((10.0 * f64::from(k), 10.0 * f64::from(k + 1)));
        }
        for k in 0..5 {
            spans.push((20.0 * f64::from(k), 20.0 * f64::from(k + 1)));
        }
        let long = [
            (0.0, 50.0),
            (50.0, 100.0),
            (0.0, 70.0),
            (70.0, 100.0),
            (0.0, 100.0),
        ];
        spans.extend(long);
        let rows = rows(&spans);
        assert_eq!(rows.iter().max(), Some(&5));
        for (i, a) in spans.iter().enumerate() {
            for (j, b) in spans.iter().enumerate().skip(i + 1) {
                let both = a.1.min(b.1) - a.0.max(b.0);
                assert!(rows[i] != rows[j] || both <= 1e-9, "{a:?} {b:?}");
            }
        }
    }

    fn size(s: &mut Sketch, kind: ConstraintKind) -> ConstraintId {
        let mut kind = on_current_branch(s, kind);
        let now = measure(s, &kind).unwrap();
        kind.set_value(now);
        s.constrain(kind)
    }

    #[test]
    fn a_plate_has_its_sizes_outside_and_keeps_its_shape() {
        let mut s = Sketch::new(Support::Plane(crate::refs::FeatureId(1)));
        let mut line = |a: [f64; 2], b: [f64; 2]| -> ElementId {
            s.add(SketchEntity::Line {
                a: a.into(),
                b: b.into(),
            })
        };
        let below = line([0.0, 0.0], [100.0, 0.0]);
        let right = line([100.0, 0.0], [100.0, 60.0]);
        let short = line([20.0, 0.0], [50.0, 0.0]);
        let center = DVec2::new(50.0, 30.0);
        let hole = s.add(SketchEntity::Circle {
            center,
            radius: 8.0,
        });
        let length = |id| ConstraintKind::Length {
            line: Ref::curve(id),
            value: 0.0,
        };
        let whole = size(&mut s, length(below));
        let part = size(&mut s, length(short));
        let tall = size(&mut s, length(right));
        let circle = Ref::curve(hole);
        let round = size(&mut s, ConstraintKind::Radius { circle, value: 0.0 });
        let how = Tidy {
            spacing: 6.0,
            all: false,
        };
        let found = places(&s, &how);
        let at = |id| found.iter().find(|p| p.0 == id).unwrap().1;
        assert_eq!(at(part), DVec2::new(35.0, -6.0), "the short one inside");
        assert_eq!(at(whole), DVec2::new(50.0, -12.0));
        assert_eq!(at(tall), DVec2::new(106.0, 30.0));
        assert!((at(round).distance(center) - 14.0).abs() < 1e-9);
        // What has a place stays unless asked.
        for (id, p) in &found {
            assert!(s.place_label(*id, *p));
        }
        assert!(places(&s, &how).is_empty());
        assert_eq!(places(&s, &Tidy { all: true, ..how }).len(), 4);
    }
}
