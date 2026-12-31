// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flat piece as it is handed to the cutter (docs/design/sheet-order.md,
//! "The file of a piece"): how it lies, which of its bends are marked and
//! how, and what is written on it.

use super::flat_drawing::{folds, signs, strokes, Sign};
use crate::drawing::BendNote;
use glam::DVec2;
use kangal_exchange::export::dxf::cut::Class;
use kangal_kernel::draw2d::{Anchor, Prim};
use kangal_kernel::sheet::FlatPattern;
use std::f64::consts::PI;

/// How the piece lies in its file.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Lay {
    #[default]
    AsDrawn,
    /// Its longest straight side along X.
    LongSide,
    /// In the box that takes the least of a sheet, the longer side along X.
    LeastBox,
}

impl Lay {
    pub const ALL: [Lay; 3] = [Lay::AsDrawn, Lay::LongSide, Lay::LeastBox];
}

/// What shows where to bend.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum FoldLines {
    /// The whole middle line of the bend.
    #[default]
    Whole,
    /// Only its two ends.
    Ends,
    None,
}

impl FoldLines {
    pub const ALL: [FoldLines; 3] = [FoldLines::Whole, FoldLines::Ends, FoldLines::None];
}

#[derive(Clone, Debug, PartialEq)]
pub struct CutAsk {
    pub lay: Lay,
    pub folds: FoldLines,
    /// How long an end is, mm; at most a quarter of the bend.
    pub end: f64,
    /// The direction, angle and radius beside each bend.
    pub notes: bool,
    /// What is written on the piece; empty: nothing.
    pub text: String,
    pub height: f64,
    /// Seen from the other side.
    pub turned: bool,
}

impl Default for CutAsk {
    fn default() -> Self {
        CutAsk {
            lay: Lay::default(),
            folds: FoldLines::default(),
            end: 5.0,
            notes: false,
            text: String::new(),
            height: 6.0,
            turned: false,
        }
    }
}

/// What a piece needs besides cutting and bending along lines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forms {
    pub stamps: usize,
    /// On the upper face of the flat sheet, on the lower one.
    pub marks: [usize; 2],
    /// It is rolled: no line tells where to bend.
    pub rolled: bool,
}

impl Forms {
    pub fn of(flat: &FlatPattern) -> Forms {
        let walls = &flat.part.walls;
        let marks = |top: bool| {
            let all = walls.iter().flat_map(|w| &w.marks);
            all.filter(|m| m.top == top).count()
        };
        Forms {
            stamps: walls.iter().map(|w| w.stamps.len()).sum(),
            marks: [true, false].map(marks),
            rolled: (flat.part.formed.as_ref()).is_some_and(|f| f.lines.is_empty()),
        }
    }
}

/// The lines of a piece, its lower left corner at the origin.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CutPiece {
    pub items: Vec<(Class, Prim)>,
    pub size: DVec2,
    /// mm2.
    pub area: f64,
    /// All that is cut, mm.
    pub cut: f64,
    /// There was no room for what is to be written on it.
    pub text_left_out: bool,
}

/// The least height of a text that can still be read, mm.
const LEAST_TEXT: f64 = 2.0;
/// The largest height of the note of a bend, mm.
const NOTE: f64 = 5.0;

fn corners(points: &[DVec2]) -> [DVec2; 2] {
    let lo = points.iter().copied().fold(DVec2::INFINITY, DVec2::min);
    [
        lo,
        points.iter().copied().fold(DVec2::NEG_INFINITY, DVec2::max),
    ]
}

/// The corners of the convex hull, against the clock.
fn hull(points: &[DVec2]) -> Vec<DVec2> {
    let mut p = points.to_vec();
    p.sort_by(|a, b| a.x.total_cmp(&b.x).then(a.y.total_cmp(&b.y)));
    p.dedup();
    let half = |p: &mut dyn Iterator<Item = DVec2>| {
        let mut out: Vec<DVec2> = Vec::new();
        for q in p {
            while let [.., a, b] = out[..] {
                if (b - a).perp_dot(q - a) > 0.0 {
                    break;
                }
                out.pop();
            }
            out.push(q);
        }
        out.pop();
        out
    };
    let mut out = half(&mut p.iter().copied());
    out.extend(half(&mut p.iter().rev().copied()));
    out
}

/// The turn (radians, above -pi to pi) that puts `points` in the least box: one
/// side of it lies on a side of their hull. Of equal ones that with the longer
/// side along X, then the smallest turn.
pub fn least_turn(points: &[DVec2]) -> f64 {
    let ring = hull(points);
    let mut best: Option<(f64, f64)> = None;
    for (i, a) in ring.iter().enumerate() {
        let side = ring[(i + 1) % ring.len()] - *a;
        for quarter in 0..4 {
            let turn = f64::from(quarter) * PI / 2.0 - side.to_angle();
            let turn = turn - 2.0 * PI * ((turn - PI) / (2.0 * PI)).ceil();
            let by = DVec2::from_angle(turn);
            let laid: Vec<DVec2> = ring.iter().map(|p| by.rotate(*p)).collect();
            let [lo, hi] = corners(&laid);
            let size = hi - lo;
            if size.y > size.x + 1e-9 {
                continue;
            }
            let area = size.element_product();
            let better = best.is_none_or(|(least, t)| {
                let same = (area - least).abs() <= 1e-9 * least.max(1.0);
                (area < least && !same) || (same && turn.abs() < t.abs() - 1e-12)
            });
            if better {
                best = Some((area, turn));
            }
        }
    }
    best.map_or(0.0, |b| b.1)
}

/// The turn that puts the longest line of `prims` along X, the piece above it.
fn long_side(prims: &[Prim], middle: DVec2) -> f64 {
    let mut best: Option<(f64, f64)> = None;
    for p in prims {
        let Prim::Line { a, b } = p else { continue };
        let long = a.distance(*b);
        if best.is_none_or(|b| long > b.0 + 1e-9) {
            // The piece lies to the left of its side.
            let d = match (*b - *a).perp_dot(middle - *a) >= 0.0 {
                true => *b - *a,
                false => *a - *b,
            };
            best = Some((long, -d.to_angle()));
        }
    }
    best.map_or(0.0, |b| b.1)
}

fn length(p: &Prim) -> f64 {
    match p {
        Prim::Line { a, b } => a.distance(*b),
        Prim::Circle { radius, .. } => 2.0 * PI * radius,
        Prim::Arc {
            radius, start, end, ..
        } => radius * (end - start),
        Prim::Polyline { points, .. } => points.windows(2).map(|w| w[0].distance(w[1])).sum(),
        _ => 0.0,
    }
}

/// Straight pieces along `p`; of a text its box.
fn chords(p: &Prim) -> Vec<[DVec2; 2]> {
    let round = |c: DVec2, r: f64, from: f64, to: f64| -> Vec<DVec2> {
        let at = |i: i32| from + (to - from) * f64::from(i) / 24.0;
        (0..=24).map(|i| c + DVec2::from_angle(at(i)) * r).collect()
    };
    let points = match p {
        Prim::Line { a, b } => vec![*a, *b],
        Prim::Circle { center, radius } => round(*center, *radius, 0.0, 2.0 * PI),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => round(*center, *radius, *start, *end),
        Prim::Polyline { points, .. } => points.clone(),
        Prim::Text {
            at,
            height,
            angle,
            text,
            ..
        } => {
            // Those of marks hang at their middle.
            let wide = kangal_exchange::export::sheet2d::text_width(text, *height);
            let half = DVec2::new(wide, *height) / 2.0;
            let corner = |(x, y): (f64, f64)| {
                *at + DVec2::from_angle(*angle).rotate(half * DVec2::new(x, y))
            };
            [
                (-1.0, -1.0),
                (1.0, -1.0),
                (1.0, 1.0),
                (-1.0, 1.0),
                (-1.0, -1.0),
            ]
            .map(corner)
            .to_vec()
        }
        _ => Vec::new(),
    };
    points.windows(2).map(|w| [w[0], w[1]]).collect()
}

fn to_segment(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = ((p - a).dot(d) / d.length_squared().max(1e-300)).clamp(0.0, 1.0);
    p.distance(a + d * t)
}

/// The largest circle in `region` that keeps clear of `lines`, found by
/// halving squares: its middle and radius within a hundredth of a millimetre.
fn widest(region: &[Vec<DVec2>], lines: &[[DVec2; 2]]) -> Option<(DVec2, f64)> {
    let far = |p: DVec2| {
        let mut least = f64::MAX;
        for ring in region {
            for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
                least = least.min(to_segment(p, *a, *b));
            }
        }
        for [a, b] in lines {
            least = least.min(to_segment(p, *a, *b));
        }
        let own = region.iter().enumerate().all(|(i, ring)| {
            let inside = kangal_kernel::profile::contains(ring, p);
            inside == (i == 0)
        });
        if own {
            least
        } else {
            -least
        }
    };
    let [lo, hi] = corners(region.first()?);
    let start = (hi - lo).max_element() / 2.0;
    let mut best = ((lo + hi) / 2.0, far((lo + hi) / 2.0));
    let mut squares = vec![((lo + hi) / 2.0, start, best.1)];
    for _ in 0..4000 {
        let reach = |s: &(DVec2, f64, f64)| s.2 + s.1 * std::f64::consts::SQRT_2;
        let next =
            (0..squares.len()).max_by(|a, b| reach(&squares[*a]).total_cmp(&reach(&squares[*b])));
        let Some(next) = next else { break };
        let (at, half, d) = squares.swap_remove(next);
        if reach(&(at, half, d)) < best.1 + 0.01 {
            break;
        }
        for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
            let p = at + DVec2::new(x, y) * (0.5 * half);
            let d = far(p);
            if d > best.1 {
                best = (p, d);
            }
            squares.push((p, 0.5 * half, d));
        }
    }
    (best.1 > 0.0).then_some(best)
}

/// `flat` as `ask` wants it.
pub fn cut_piece(flat: &FlatPattern, ask: &CutAsk) -> CutPiece {
    let mirrored = |p: DVec2| DVec2::new(if ask.turned { -p.x } else { p.x }, p.y);
    let outline: Vec<DVec2> = flat
        .region
        .outer
        .outline()
        .into_iter()
        .map(mirrored)
        .collect();
    let mut plain = Vec::new();
    strokes(&flat.region.outer, &mirrored, ask.turned, &mut plain);
    let middle = outline.iter().sum::<DVec2>() / outline.len().max(1) as f64;
    let turn = match ask.lay {
        Lay::AsDrawn => 0.0,
        Lay::LongSide => long_side(&plain, middle),
        Lay::LeastBox => least_turn(&outline),
    };
    let by = DVec2::from_angle(turn);
    let laid: Vec<DVec2> = outline.iter().map(|p| by.rotate(*p)).collect();
    let [lo, hi] = corners(&laid);
    let at = |p: DVec2| by.rotate(mirrored(p)) - lo;
    let mut items: Vec<(Class, Prim)> = Vec::new();
    for hole in &flat.region.holes {
        let mut prims = Vec::new();
        strokes(hole, &at, ask.turned, &mut prims);
        items.extend(prims.into_iter().map(|p| (Class::Inner, p)));
    }
    // What a stamp needs cut is cut before the piece comes off.
    let (cuts, signs): (Vec<_>, Vec<_>) = signs(flat, ask.turned, &at)
        .into_iter()
        .partition(|s| s.0 == Sign::Cut);
    items.extend(cuts.into_iter().map(|s| (Class::Inner, s.1)));
    let mut prims = Vec::new();
    strokes(&flat.region.outer, &at, ask.turned, &mut prims);
    items.extend(prims.into_iter().map(|p| (Class::Outer, p)));
    let cut = items.iter().map(|i| length(&i.1)).sum();
    let marks = signs.iter().filter(|s| s.0 == Sign::Mark);
    let marks: Vec<[DVec2; 2]> = marks.flat_map(|s| chords(&s.1)).collect();
    items.extend(signs.into_iter().map(|(sign, prim)| match sign {
        Sign::Mark => (Class::Mark, prim),
        _ => (Class::Stamp, prim),
    }));
    for (line, note) in folds(flat) {
        let [a, b] = line.map(at);
        let up = note.up != ask.turned;
        let class = if up { Class::BendUp } else { Class::BendDown };
        let along = b - a;
        let end = along.normalize_or_zero() * ask.end.min(along.length() / 4.0);
        let shown = match ask.folds {
            FoldLines::Whole => vec![[a, b]],
            FoldLines::Ends => vec![[a, a + end], [b - end, b]],
            FoldLines::None => Vec::new(),
        };
        items.extend(shown.into_iter().map(|[a, b]| (class, Prim::Line { a, b })));
        if ask.notes {
            // Read from below or from the right.
            let back = along.x < -1e-9 || (along.x.abs() <= 1e-9 && along.y < 0.0);
            let along = if back { -along } else { along };
            let height = NOTE.min(along.length() / 12.0);
            let text = Prim::Text {
                at: (a + b) / 2.0 + along.normalize_or_zero().perp() * (0.4 * height),
                height,
                angle: along.to_angle(),
                anchor: Anchor::BottomCenter,
                text: BendNote { up, ..note }.text(),
            };
            items.push((Class::Text, text));
        }
    }
    let mut out = CutPiece {
        items,
        size: hi - lo,
        area: flat.region.outer.exact_area().abs()
            - (flat.region.holes.iter())
                .map(|h| h.exact_area().abs())
                .sum::<f64>(),
        cut,
        text_left_out: false,
    };
    if !ask.text.is_empty() {
        let mut rings = vec![laid.iter().map(|p| *p - lo).collect::<Vec<_>>()];
        for h in &flat.region.holes {
            rings.push(h.outline().into_iter().map(at).collect());
        }
        // Not on a stamp and not over a mark.
        for (wall, iso) in flat.part.walls.iter().zip(&flat.walls) {
            let of = |s: &kangal_kernel::sheet::Stamp| {
                let ring = s.outline().outline().into_iter();
                ring.map(|p| at(iso.apply(p))).collect()
            };
            rings.extend(wall.stamps.iter().map(of));
        }
        // Not over a bend: its strip is between the two limits.
        let mut lines: Vec<[DVec2; 2]> = flat.bend_lines().iter().map(|l| l.map(at)).collect();
        if flat.part.formed.is_some() {
            lines.extend(folds(flat).into_iter().map(|(line, _)| line.map(at)));
        }
        lines.extend(marks);
        match text_on(&rings, &lines, ask) {
            Some(text) => out.items.push((Class::Text, text)),
            None => out.text_left_out = true,
        }
    }
    out
}

/// The text in the widest place, as large as asked or as fits there.
fn text_on(rings: &[Vec<DVec2>], lines: &[[DVec2; 2]], ask: &CutAsk) -> Option<Prim> {
    let (at, radius) = widest(rings, lines)?;
    let wide = kangal_exchange::export::sheet2d::text_width(&ask.text, 1.0);
    // The corners of its box lie on the circle at most.
    let height = ask.height.min(2.0 * radius / wide.hypot(1.0));
    (height >= LEAST_TEXT).then(|| Prim::Text {
        at,
        height,
        angle: 0.0,
        anchor: Anchor::Center,
        text: ask.text.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLATE: [(f64, f64); 6] = [
        (0.0, 0.0),
        (80.0, 0.0),
        (80.0, 30.0),
        (50.0, 30.0),
        (50.0, 45.0),
        (0.0, 45.0),
    ];

    /// An L of 80 x 45 turned by 27 degrees goes back into 80 x 45.
    #[test]
    fn a_turned_plate_finds_its_least_box() {
        let by = DVec2::from_angle(27f64.to_radians());
        let p: Vec<DVec2> = PLATE.map(|p| by.rotate(p.into())).to_vec();
        let turn = least_turn(&p);
        assert!((turn.to_degrees() + 27.0).abs() < 1e-9, "{turn}");
        let back = DVec2::from_angle(turn);
        let laid: Vec<DVec2> = p.iter().map(|p| back.rotate(*p)).collect();
        let [lo, hi] = corners(&laid);
        assert!((hi - lo).distance(DVec2::new(80.0, 45.0)) < 1e-9);
    }

    #[test]
    fn the_widest_place_keeps_clear_of_a_line() {
        let ring = vec![[(0.0, 0.0), (100.0, 0.0), (100.0, 40.0), (0.0, 40.0)]
            .map(DVec2::from)
            .to_vec()];
        let (_, r) = widest(&ring, &[]).unwrap();
        assert!((r - 20.0).abs() < 0.02, "{r}");
        // A line along the middle halves it.
        let line = [DVec2::new(0.0, 20.0), DVec2::new(100.0, 20.0)];
        let (at, r) = widest(&ring, &[line]).unwrap();
        assert!(
            (r - 10.0).abs() < 0.02 && (at.y - 20.0).abs() > 9.0,
            "{at} {r}"
        );
    }
}
