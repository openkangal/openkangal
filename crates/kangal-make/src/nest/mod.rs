// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat parts laid on sheets (docs/design/nesting.md): as many of each as
//! asked, a gap between them and a border free, turned as allowed.
//!
//! The method is that of no-fit polygons with the lowest place first (Burke,
//! Hellier, Kendall and Whitwell, "A new bottom-left-fill heuristic algorithm
//! for the two-dimensional irregular packing problem", 2006), on convex
//! pieces, so that no union of polygons is needed.

mod hull;
mod improve;
mod place;
mod polygon;

pub(crate) use hull::hull;
pub use polygon::{apart, Shape};

use glam::DVec2;
use std::f64::consts::PI;

/// How a part may be turned on the sheet.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Turns {
    /// As drawn: the grain or the pattern goes one way.
    None,
    /// By half a turn: the direction of rolling stays.
    Half,
    #[default]
    Quarter,
    /// By an eighth of a turn.
    Eighth,
}

impl Turns {
    pub const ALL: [Turns; 4] = [Turns::None, Turns::Half, Turns::Quarter, Turns::Eighth];

    /// Radians, beginning with 0.
    pub fn angles(self) -> Vec<f64> {
        let n = match self {
            Turns::None => 1,
            Turns::Half => 2,
            Turns::Quarter => 4,
            Turns::Eighth => 8,
        };
        (0..n).map(|k| 2.0 * PI * k as f64 / n as f64).collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Ask {
    /// Length and width of a sheet, mm.
    pub sheet: DVec2,
    /// Between two parts, mm.
    pub gap: f64,
    /// Between a part and the edge of the sheet, mm.
    pub border: f64,
    pub turns: Turns,
    /// Parts may lie in openings of others.
    pub openings: bool,
    /// Other orders of the parts that are tried.
    pub tries: usize,
}

/// A part on a sheet: turned about its origin, then moved by `at`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Laid {
    /// Its number among the parts asked for.
    pub part: usize,
    pub sheet: usize,
    pub turn: f64,
    pub at: DVec2,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Nest {
    pub laid: Vec<Laid>,
    pub sheets: usize,
    /// Parts larger than a sheet, one number for each piece.
    pub left: Vec<usize>,
    /// The material of the parts over that of the sheets, 0 to 1.
    pub share: f64,
    /// The same with the last sheet cut off behind its last part.
    pub share_cut: f64,
    /// The boxes around the flat parts over the sheets, the last one cut off:
    /// what the price of a sheet part takes ([`crate::Limit::SheetNest`]).
    pub share_boxes: f64,
}

/// Lays `counts[i]` pieces of `shapes[i]`.
pub fn nest(ask: &Ask, shapes: &[Shape], counts: &[usize]) -> Nest {
    told(ask, shapes, improve::lay(ask, shapes, counts))
}

/// Lays one piece after the other in the order given; `ask.tries` does not
/// count.
pub fn nest_in_order(ask: &Ask, shapes: &[Shape], order: &[usize]) -> Nest {
    told(ask, shapes, place::Table::new(ask, shapes).lay(order))
}

fn told(ask: &Ask, shapes: &[Shape], (laid, left): (Vec<Laid>, Vec<usize>)) -> Nest {
    let sheets = laid.iter().map(|l| l.sheet + 1).max().unwrap_or(0);
    let mut out = Nest {
        sheets,
        left,
        ..Nest::default()
    };
    if sheets > 0 {
        let sum =
            |of: &dyn Fn(&Shape) -> f64| -> f64 { laid.iter().map(|l| of(&shapes[l.part])).sum() };
        let own = sum(&|s| s.area);
        let boxes = sum(&|s| {
            let [lo, hi] = s.extent();
            (hi - lo).element_product()
        });
        let last = laid.iter().filter(|l| l.sheet + 1 == sheets);
        let end = last
            .map(|l| shapes[l.part].turned(l.turn).extent()[1].x + l.at.x + ask.border)
            .fold(0.0, f64::max)
            .min(ask.sheet.x);
        let whole = ask.sheet.element_product();
        let cut = whole * (sheets - 1) as f64 + end * ask.sheet.y;
        out.share = own / (whole * sheets as f64);
        out.share_cut = own / cut;
        out.share_boxes = boxes / cut;
    }
    out.laid = laid;
    out
}

/// The least distance between two parts and between a part and the edge of
/// its sheet, measured on the outlines and not taken from how they were laid.
pub fn least(ask: &Ask, shapes: &[Shape], laid: &[Laid]) -> [Option<f64>; 2] {
    let there = |l: &Laid| {
        let mut s = shapes[l.part].turned(l.turn);
        let rings = std::iter::once(&mut s.outer).chain(&mut s.holes);
        rings.flatten().for_each(|p| *p += l.at);
        s
    };
    let all: Vec<(usize, Shape)> = laid.iter().map(|l| (l.sheet, there(l))).collect();
    let (mut gap, mut border) = (None::<f64>, None::<f64>);
    let less = |of: &mut Option<f64>, v: f64| *of = Some(of.map_or(v, |o| o.min(v)));
    for (i, (sheet, a)) in all.iter().enumerate() {
        let [lo, hi] = a.extent();
        less(&mut border, lo.min(ask.sheet - hi).min_element());
        for (other, b) in &all[i + 1..] {
            let [l, h] = b.extent();
            let clear = (lo - h).max(l - hi).max_element();
            // Boxes farther apart than what was found need no closer look.
            if other == sheet && gap.is_none_or(|g| clear < g) {
                less(&mut gap, apart(a, b));
            }
        }
    }
    [gap, border]
}
