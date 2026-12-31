// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts through a product kept with it by name (docs/design/assembly.md,
//! "Kept sections"), and where two parts overlap in a cut.

use crate::asm_constraint::ElementRef;
use crate::product::Product;
use glam::DVec2;
use serde::{Deserialize, Serialize};

pub mod held;

/// What the plane of a cut is square to.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Across {
    /// The X, Y or Z axis of the product: 0, 1, 2.
    Axis(usize),
    /// An element of a part; the cut follows it.
    Element(ElementRef),
}

/// A cut as Sectioning made it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeptCut {
    /// From the counter of the components (`Product::next_id`).
    pub id: u64,
    pub name: String,
    pub across: Across,
    /// How far along that direction the plane stands, mm.
    pub at: f64,
    /// Turned about its two directions, radians.
    #[serde(default, skip_serializing_if = "is_level")]
    pub tilt: [f64; 2],
    /// More planes behind the first one.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub planes: u32,
    /// The distance between them, mm.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub step: f64,
    /// The view is cut open there; `flip`: its other side is taken away.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub open: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip: bool,
    /// Only a slice this thick, mm, is left of the view; 0: all behind it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub slice: f64,
    /// Its picture, when it does not follow the plane and the parts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub held: Option<held::HeldCut>,
}

fn is_level(tilt: &[f64; 2]) -> bool {
    *tilt == [0.0; 2]
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Product {
    /// Keeps `cut` in the place of the one with its number, or as a new one
    /// with a number of its own. Gives the number.
    pub fn keep_cut(&mut self, mut cut: KeptCut) -> u64 {
        if let Some(old) = self.sections.iter_mut().find(|o| o.id == cut.id) {
            let id = cut.id;
            *old = cut;
            return id;
        }
        cut.id = self.next_id.max(1);
        self.next_id = cut.id + 1;
        let id = cut.id;
        self.sections.push(cut);
        id
    }
}

/// `Section.1`, the first name none of `taken` has.
pub fn free_name<'a>(word: &str, taken: impl Iterator<Item = &'a str> + Clone) -> String {
    (1..)
        .map(|n| format!("{word}.{n}"))
        .find(|name| taken.clone().all(|t| t != name))
        .unwrap_or_default()
}

/// What two regions of a plane have in common.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Overlap {
    pub area: f64,
    /// Twice the area over the length of its border: how wide it is.
    pub width: f64,
}

type Loop = Vec<DVec2>;

/// The stretches along x a region covers at a height, as pairs of ends.
type Stretches = Vec<[f64; 2]>;

struct Edge {
    lo: DVec2,
    hi: DVec2,
}

impl Edge {
    fn x(&self, y: f64) -> f64 {
        let along = ((y - self.lo.y) / (self.hi.y - self.lo.y)).clamp(0.0, 1.0);
        self.lo.x + (self.hi.x - self.lo.x) * along
    }

    fn rise(&self) -> f64 {
        // Its length for each mm of height.
        (self.hi - self.lo).length() / (self.hi.y - self.lo.y)
    }
}

fn edges(loops: &[&Loop]) -> Vec<Edge> {
    let mut out = Vec::new();
    for lp in loops {
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            if a.y != b.y {
                let (lo, hi) = if a.y < b.y { (a, b) } else { (b, a) };
                out.push(Edge { lo, hi });
            }
        }
    }
    out
}

fn bounds(loops: &[Loop]) -> Option<(DVec2, DVec2)> {
    let mut all = loops.iter().flatten().copied();
    let first = all.next()?;
    Some(all.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// The height at which two edges cross.
fn crossing(a: &Edge, b: &Edge) -> Option<f64> {
    let (u, v) = (a.hi - a.lo, b.hi - b.lo);
    let turn = u.perp_dot(v);
    if turn.abs() < 1e-15 {
        return None;
    }
    let (s, t) = (
        (b.lo - a.lo).perp_dot(v) / turn,
        (b.lo - a.lo).perp_dot(u) / turn,
    );
    ((0.0..=1.0).contains(&s) && (0.0..=1.0).contains(&t)).then(|| a.lo.y + s * u.y)
}

/// The common area of two regions given by closed loops, holes among them
/// (inside is what an odd number of loops goes around). Exact for the loops as
/// they are: between the heights of all corners and crossings the borders are
/// straight and do not cross.
pub fn overlap(a: &[Loop], b: &[Loop]) -> Overlap {
    overlap_pieces(a, b, &mut |_| {})
}

/// [`overlap`]; `each` gets the area in pieces with four corners.
pub fn overlap_pieces(a: &[Loop], b: &[Loop], each: &mut dyn FnMut([DVec2; 4])) -> Overlap {
    let (Some(box_a), Some(box_b)) = (bounds(a), bounds(b)) else {
        return Overlap::default();
    };
    let (lo, hi) = (box_a.0.max(box_b.0), box_a.1.min(box_b.1));
    if lo.x >= hi.x || lo.y >= hi.y {
        return Overlap::default();
    }
    let within = |e: &Edge| e.hi.y > lo.y && e.lo.y < hi.y;
    let of = |loops: &[Loop]| {
        let all: Vec<&Loop> = loops.iter().collect();
        edges(&all).into_iter().filter(within).collect::<Vec<_>>()
    };
    let (ea, eb) = (of(a), of(b));
    let mut heights: Vec<f64> = vec![lo.y, hi.y];
    heights.extend(ea.iter().chain(&eb).flat_map(|e| [e.lo.y, e.hi.y]));
    for x in &ea {
        heights.extend(eb.iter().filter_map(|y| crossing(x, y)));
    }
    heights.retain(|y| (lo.y..=hi.y).contains(y));
    heights.sort_by(f64::total_cmp);
    heights.dedup_by(|x, y| (*x - *y).abs() < 1e-12);

    let (mut area, mut border) = (0.0, 0.0);
    let mut below: Stretches = Vec::new();
    for pair in heights.windows(2) {
        let (y0, y1) = (pair[0], pair[1]);
        let middle = (y0 + y1) / 2.0;
        // The edges that run through the slab, from left to right.
        let through = |list: &'_ [Edge]| {
            let mut own: Vec<(f64, f64, f64, f64)> = list
                .iter()
                .filter(|e| e.lo.y < middle && middle < e.hi.y)
                .map(|e| (e.x(middle), e.x(y0), e.x(y1), e.rise()))
                .collect();
            own.sort_by(|p, q| p.0.total_cmp(&q.0));
            own
        };
        let (of_a, of_b) = (through(&ea), through(&eb));
        let mut top: Stretches = Vec::new();
        let mut bottom: Stretches = Vec::new();
        for p in of_a.chunks_exact(2) {
            for q in of_b.chunks_exact(2) {
                let left = if p[0].0 >= q[0].0 { p[0] } else { q[0] };
                let right = if p[1].0 <= q[1].0 { p[1] } else { q[1] };
                if left.0 >= right.0 {
                    continue;
                }
                let height = y1 - y0;
                area += (right.0 - left.0) * height;
                border += (left.3 + right.3) * height;
                each([
                    DVec2::new(left.1, y0),
                    DVec2::new(right.1, y0),
                    DVec2::new(right.2, y1),
                    DVec2::new(left.2, y1),
                ]);
                bottom.push([left.1, right.1]);
                top.push([left.2, right.2]);
            }
        }
        border += differ(&below, &bottom);
        below = top;
    }
    border += differ(&below, &Vec::new());
    let width = if border > 0.0 {
        2.0 * area / border
    } else {
        0.0
    };
    Overlap { area, width }
}

/// The length that is in one of two sets of stretches and not in the other:
/// the level pieces of a border.
fn differ(a: &Stretches, b: &Stretches) -> f64 {
    let long = |s: &Stretches| s.iter().map(|[x, y]| (y - x).max(0.0)).sum::<f64>();
    let mut common = 0.0;
    for p in a {
        for q in b {
            common += (p[1].min(q[1]) - p[0].max(q[0])).max(0.0);
        }
    }
    (long(a) + long(b) - 2.0 * common).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn round(at: DVec2, r: f64, n: usize) -> Loop {
        let corner =
            |i: usize| at + DVec2::from_angle(std::f64::consts::TAU * i as f64 / n as f64) * r;
        (0..n).map(corner).collect()
    }

    fn block(lo: [f64; 2], hi: [f64; 2]) -> Loop {
        vec![
            DVec2::new(lo[0], lo[1]),
            DVec2::new(hi[0], lo[1]),
            DVec2::new(hi[0], hi[1]),
            DVec2::new(lo[0], hi[1]),
        ]
    }

    #[test]
    fn blocks_overlap_by_their_common_block() {
        let got = overlap(
            &[block([0.0, 0.0], [10.0, 10.0])],
            &[block([8.0, 3.0], [20.0, 30.0])],
        );
        assert!((got.area - 14.0).abs() < 1e-12);
        // Twice 14 over a border of 18.
        assert!((got.width - 28.0 / 18.0).abs() < 1e-12, "{got:?}");
        let beside = overlap(
            &[block([0.0, 0.0], [10.0, 10.0])],
            &[block([10.0, 0.0], [20.0, 10.0])],
        );
        assert_eq!(beside, Overlap::default());
    }

    /// A pin of radius 5 in a plate with a hole of 4.8: pi (25 - 23.04), less
    /// what the corners of the loops cut off.
    #[test]
    fn a_pin_in_a_narrow_hole_overlaps_by_the_ring() {
        let n = 2000;
        let plate = [
            block([-20.0, -20.0], [20.0, 20.0]),
            round(DVec2::ZERO, 4.8, n),
        ];
        let got = overlap(&plate, &[round(DVec2::ZERO, 5.0, n)]);
        let share = (std::f64::consts::TAU / n as f64).sin() * n as f64 / std::f64::consts::TAU;
        let ring = std::f64::consts::PI * (25.0 - 23.04);
        assert!((ring - 6.15752).abs() < 1e-5);
        assert!((got.area - ring * share).abs() < 1e-6 * ring, "{got:?}");
        // 0.2 wide: within what touching parts may cross.
        assert!((got.width - 0.2).abs() < 1e-3, "{got:?}");
    }

    #[test]
    fn a_hole_is_left_out_and_slanted_borders_are_exact() {
        // A square standing on its corner in the middle of a frame.
        let frame = [
            block([-10.0, -10.0], [10.0, 10.0]),
            block([-2.0, -2.0], [2.0, 2.0]),
        ];
        let turned = vec![
            DVec2::new(0.0, -3.0),
            DVec2::new(3.0, 0.0),
            DVec2::new(0.0, 3.0),
            DVec2::new(-3.0, 0.0),
        ];
        // 18 less what is in the hole: 16 without four corners of 1/2.
        let got = overlap(&frame, &[turned]);
        assert!((got.area - (18.0 - 14.0)).abs() < 1e-12, "{got:?}");
    }

    #[test]
    fn names_are_given_once() {
        let taken = ["Section.1", "Section.3"];
        assert_eq!(free_name("Section", taken.into_iter()), "Section.2");
    }
}
