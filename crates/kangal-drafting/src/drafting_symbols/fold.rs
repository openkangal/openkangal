// SPDX-License-Identifier: AGPL-3.0-or-later
//! The shortened plane of a broken view (docs/design/drawing-views.md):
//! bands of a long part are taken out of the drawing and what lies beyond
//! them moves closer, a gap being left. Points of the view plane go to paper
//! and back through a [`Fold`]; what a dimension says is always measured
//! between the points as they were.

use glam::DVec2;
use kangal_kernel::draw2d::{prim_points, ClipRegion, Prim};

/// Longer than any drawing, view-plane mm.
const FAR: f64 = 1e6;

/// The bands taken out along one axis, in order, apart from each other.
#[derive(Clone, Debug, PartialEq, Default)]
struct Bands {
    bands: Vec<[f64; 2]>,
    gap: f64,
    /// Where 0 goes before it is put back on 0.
    zero: f64,
}

impl Bands {
    fn new(given: &[[f64; 2]], gap: f64) -> Bands {
        let mut bands: Vec<[f64; 2]> = Vec::new();
        let mut sorted: Vec<[f64; 2]> = given
            .iter()
            .map(|[a, b]| [a.min(*b), a.max(*b)])
            .filter(|[a, b]| b - a > 1e-9)
            .collect();
        sorted.sort_by(|a, b| a[0].total_cmp(&b[0]));
        for b in sorted {
            match bands.last_mut() {
                Some(l) if b[0] <= l[1] + 1e-9 => l[1] = l[1].max(b[1]),
                _ => bands.push(b),
            }
        }
        let mut out = Bands {
            bands,
            gap: gap.max(0.0),
            zero: 0.0,
        };
        out.zero = out.to(0.0);
        out
    }

    /// What is left of band `b` on paper.
    fn left(&self, b: &[f64; 2]) -> f64 {
        self.gap.min(b[1] - b[0])
    }

    fn to(&self, x: f64) -> f64 {
        let mut gone = 0.0;
        for b in &self.bands {
            if x <= b[0] {
                break;
            }
            let left = self.left(b);
            if x < b[1] {
                return b[0] - gone + (x - b[0]) / (b[1] - b[0]) * left - self.zero;
            }
            gone += b[1] - b[0] - left;
        }
        x - gone - self.zero
    }

    fn from(&self, y: f64) -> f64 {
        let y = y + self.zero;
        let mut gone = 0.0;
        for b in &self.bands {
            let start = b[0] - gone;
            if y <= start {
                break;
            }
            let left = self.left(b);
            if y < start + left {
                return b[0] + (y - start) / left * (b[1] - b[0]);
            }
            gone += b[1] - b[0] - left;
        }
        y + gone
    }

    /// `x`, or beside the nearer side of the band it lies in: two gaps off.
    fn beside(&self, x: f64) -> f64 {
        let inside = self.bands.iter().find(|b| b[0] < x && x < b[1]);
        match inside {
            Some([a, b]) if x - a <= b - x => a - 2.0 * self.gap,
            Some([_, b]) => b + 2.0 * self.gap,
            None => x,
        }
    }

    /// The stretches that stay.
    fn kept(&self) -> Vec<[f64; 2]> {
        let mut out = Vec::new();
        let mut from = -FAR;
        for b in &self.bands {
            out.push([from, b[0]]);
            from = b[1];
        }
        out.push([from, FAR]);
        out
    }

    /// How far stretch `k` moves.
    fn moves(&self, k: [f64; 2]) -> f64 {
        let at = if k[0] > -FAR { k[0] } else { k[1].min(0.0) };
        self.to(at) - at
    }
}

/// A view plane with bands taken out across its x and its y, or across two
/// directions turned from them.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Fold {
    x: Bands,
    y: Bands,
    /// How far the directions are turned from x and y, radians.
    turn: f64,
}

impl Fold {
    /// `x` and `y`: the stretches taken out along each axis; `gap`: what is
    /// left of each, all in view-plane mm. The origin keeps its place.
    pub fn new(x: &[[f64; 2]], y: &[[f64; 2]], gap: f64) -> Fold {
        Fold {
            x: Bands::new(x, gap),
            y: Bands::new(y, gap),
            turn: 0.0,
        }
    }

    /// The same bands across directions turned by `angle` (radians) about
    /// the origin: for a part that lies aslant in its view.
    pub fn turned(self, angle: f64) -> Fold {
        Fold {
            turn: angle,
            ..self
        }
    }

    /// `p` along the directions of the bands, and back.
    fn along(&self, p: DVec2) -> DVec2 {
        DVec2::from_angle(-self.turn).rotate(p)
    }

    fn back(&self, q: DVec2) -> DVec2 {
        DVec2::from_angle(self.turn).rotate(q)
    }

    /// Nothing is taken out.
    pub fn is_flat(&self) -> bool {
        self.x.bands.is_empty() && self.y.bands.is_empty()
    }

    /// A point of the view plane as it is drawn.
    pub fn to_paper(&self, p: DVec2) -> DVec2 {
        if self.is_flat() {
            return p;
        }
        let q = self.along(p);
        self.back(DVec2::new(self.x.to(q.x), self.y.to(q.y)))
    }

    /// Where a dimension placed at `p` goes on paper: not into a gap, where
    /// it would run over the break lines.
    pub fn beside(&self, p: DVec2) -> DVec2 {
        if self.is_flat() {
            return p;
        }
        let q = self.along(p);
        self.to_paper(self.back(DVec2::new(self.x.beside(q.x), self.y.beside(q.y))))
    }

    /// The point of the view plane drawn at `p`.
    pub fn from_paper(&self, p: DVec2) -> DVec2 {
        if self.is_flat() {
            return p;
        }
        let q = self.along(p);
        self.back(DVec2::new(self.x.from(q.x), self.y.from(q.y)))
    }

    /// What is left of `prim`, each piece at its place.
    pub fn pieces(&self, prim: &Prim) -> Vec<Prim> {
        if self.is_flat() {
            return vec![prim.clone()];
        }
        let mut out = Vec::new();
        for x in self.x.kept() {
            for y in self.y.kept() {
                let corner = |i: usize, j: usize| self.back(DVec2::new(x[i], y[j]));
                let cell = [corner(0, 0), corner(1, 0), corner(1, 1), corner(0, 1)];
                let by = self.back(DVec2::new(self.x.moves(x), self.y.moves(y)));
                let cell = ClipRegion::Polygon(cell.to_vec());
                out.extend(prim.clipped(&cell, true).iter().map(|p| p.placed(1.0, by)));
            }
        }
        out
    }

    /// Where the break lines of `prims` go: for each side of each band the
    /// two ends on paper, across what the band cuts.
    pub fn cuts<'a>(&self, prims: impl Iterator<Item = &'a Prim>) -> Vec<[DVec2; 2]> {
        let mut spans: Vec<(bool, f64, f64, f64)> = Vec::new();
        for (across, bands) in [(true, &self.x), (false, &self.y)] {
            for b in &bands.bands {
                for at in b {
                    spans.push((across, *at, f64::INFINITY, f64::NEG_INFINITY));
                }
            }
        }
        for prim in prims {
            for (across, at, lo, hi) in &mut spans {
                let turned = |s: f64, t: f64| {
                    self.back(if *across {
                        DVec2::new(s, t)
                    } else {
                        DVec2::new(t, s)
                    })
                };
                let side = ClipRegion::Polygon(vec![
                    turned(*at, -FAR),
                    turned(*at, FAR),
                    turned(FAR, FAR),
                    turned(FAR, -FAR),
                ]);
                for piece in prim.clipped(&side, true) {
                    for p in prim_points(&piece) {
                        let p = self.along(p);
                        let (s, t) = if *across { (p.x, p.y) } else { (p.y, p.x) };
                        if (s - *at).abs() < 1e-6 {
                            *lo = lo.min(t);
                            *hi = hi.max(t);
                        }
                    }
                }
            }
        }
        spans
            .into_iter()
            .filter(|(_, _, lo, hi)| lo < hi)
            .map(|(across, at, lo, hi)| {
                [lo, hi].map(|t| {
                    self.to_paper(self.back(if across {
                        DVec2::new(at, t)
                    } else {
                        DVec2::new(t, at)
                    }))
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 300 mm shaft from -150 to 150, 100 to 40 mm left of its middle and
    /// 20 to 120 mm right of it taken out, 4 mm left of each.
    fn shaft() -> Fold {
        Fold::new(&[[20.0, 120.0], [-100.0, -40.0]], &[], 4.0)
    }

    #[test]
    fn what_lies_beyond_the_bands_moves_in_and_back() {
        let f = shaft();
        let x = |v: f64| f.to_paper(DVec2::new(v, 7.0)).x;
        assert_eq!(x(0.0), 0.0);
        assert!((x(150.0) - 54.0).abs() < 1e-9, "{}", x(150.0));
        assert!((x(-150.0) + 94.0).abs() < 1e-9, "{}", x(-150.0));
        for v in [-150.0, -70.0, -40.0, 0.0, 20.0, 33.0, 119.0, 150.0] {
            let p = DVec2::new(v, 7.0);
            assert!((f.from_paper(f.to_paper(p)) - p).length() < 1e-9, "{v}");
        }
    }

    #[test]
    fn a_dimension_keeps_out_of_the_gap() {
        let f = shaft();
        let x = |v: f64| f.beside(DVec2::new(v, 7.0)).x;
        // Right of the middle the band is 20 to 120: 8 before it, 8 after it.
        assert_eq!(x(12.0), 12.0);
        assert!((x(60.0) - 12.0).abs() < 1e-9, "{}", x(60.0));
        assert!((x(100.0) - 32.0).abs() < 1e-9, "{}", x(100.0));
    }

    #[test]
    fn a_line_across_two_bands_comes_in_three_pieces() {
        let f = shaft();
        let line = |y: f64| Prim::Line {
            a: DVec2::new(-150.0, y),
            b: DVec2::new(150.0, y),
        };
        let pieces = f.pieces(&line(15.0));
        let long: f64 = pieces
            .iter()
            .map(|p| match p {
                Prim::Line { a, b } => a.distance(*b),
                _ => panic!("{p:?}"),
            })
            .sum();
        assert_eq!(pieces.len(), 3);
        assert!((long - 140.0).abs() < 1e-9, "{long}");
        // A break line on each side of each band, over the shaft's height.
        let both = [line(-15.0), line(15.0)];
        let cuts = f.cuts(both.iter());
        assert_eq!(cuts.len(), 4);
        assert!(cuts
            .iter()
            .all(|[a, b]| a.distance(*b) == 30.0 && a.x == b.x));
    }

    /// The shaft lying at 30 degrees, broken along itself: the same pieces
    /// and break lines, turned.
    #[test]
    fn a_shaft_that_lies_aslant_is_broken_along_itself() {
        let angle = 30f64.to_radians();
        let turned = |p: DVec2| DVec2::from_angle(angle).rotate(p);
        let (flat, f) = (shaft(), shaft().turned(angle));
        for x in [-150.0, -70.0, 0.0, 60.0, 150.0] {
            let p = DVec2::new(x, 7.0);
            let on = f.to_paper(turned(p));
            assert!((on - turned(flat.to_paper(p))).length() < 1e-9, "{x}");
            assert!((f.from_paper(on) - turned(p)).length() < 1e-9, "{x}");
        }
        let line = |y: f64| Prim::Line {
            a: turned(DVec2::new(-150.0, y)),
            b: turned(DVec2::new(150.0, y)),
        };
        let pieces = f.pieces(&line(15.0));
        let long = |p: &Prim| match p {
            Prim::Line { a, b } => a.distance(*b),
            _ => panic!("{p:?}"),
        };
        assert_eq!(pieces.len(), 3);
        let sum: f64 = pieces.iter().map(long).sum();
        assert!((sum - 140.0).abs() < 1e-6, "{sum}");
        let both = [line(-15.0), line(15.0)];
        let cuts = f.cuts(both.iter());
        assert_eq!(cuts.len(), 4);
        for [a, b] in cuts {
            assert!((a.distance(b) - 30.0).abs() < 1e-6, "{a} {b}");
            assert!((b - a).dot(turned(DVec2::X)).abs() < 1e-6, "square to it");
        }
    }

    #[test]
    fn bands_that_meet_are_one() {
        let f = Fold::new(&[[0.0, 10.0], [8.0, 30.0]], &[], 0.0);
        assert!((f.to_paper(DVec2::new(40.0, 0.0)).x - 10.0).abs() < 1e-9);
    }
}
