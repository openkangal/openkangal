// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ways through the plane made of many short segments, between two corners:
//! the pieces outlines are cut into.

use super::plane::{add, angle_of, apart, crossing, distance, mix, sub, times, to_segment, P};

/// A turn of more than this is a corner, rad.
const CORNER: f64 = 0.35;
/// Two ways that cross at less than this (the sine) run along each other.
const ALONG: f64 = 0.05;

#[derive(Clone, Debug)]
pub(super) struct Chain {
    pub points: Vec<P>,
    /// The way from the first point to each.
    along: Vec<f64>,
    low: P,
    high: P,
    /// What it is called: the mark of its piece of the outline.
    pub mark: Option<u32>,
}

impl Chain {
    pub fn new(points: Vec<P>) -> Chain {
        let mut along = vec![0.0];
        for w in points.windows(2) {
            along.push(along[along.len() - 1] + distance(w[0], w[1]));
        }
        let pick =
            |k: usize, f: fn(f64, f64) -> f64| points.iter().map(|p| p[k]).reduce(f).unwrap_or(0.0);
        Chain {
            low: [pick(0, f64::min), pick(1, f64::min)],
            high: [pick(0, f64::max), pick(1, f64::max)],
            points,
            along,
            mark: None,
        }
    }

    /// The radius of the circle that turns as much as it does on its way;
    /// `None` for one that is straight.
    pub fn radius(&self) -> Option<f64> {
        let ways = self.points.windows(3).map(|w| {
            let (a, b) = (sub(w[1], w[0]), sub(w[2], w[1]));
            apart(angle_of(b), angle_of(a)).abs()
        });
        let turn: f64 = ways.sum();
        (turn > 0.1).then(|| self.length() / turn)
    }

    pub fn length(&self) -> f64 {
        self.along[self.along.len() - 1]
    }

    pub fn bounds(&self) -> [P; 2] {
        [self.low, self.high]
    }

    pub fn ends(&self) -> [P; 2] {
        [self.points[0], self.points[self.points.len() - 1]]
    }

    pub fn at(&self, way: f64) -> P {
        let last = self.points.len() - 2;
        let i = self.along.partition_point(|a| *a <= way).max(1) - 1;
        let i = i.min(last);
        let own = self.along[i + 1] - self.along[i];
        mix(
            self.points[i],
            self.points[i + 1],
            ((way - self.along[i]) / own).clamp(0.0, 1.0),
        )
    }

    /// Square to the way, to its left.
    pub fn across(&self, way: f64) -> P {
        let i = self.along.partition_point(|a| *a <= way).max(1) - 1;
        let i = i.min(self.points.len() - 2);
        let d = sub(self.points[i + 1], self.points[i]);
        let l = distance(self.points[i + 1], self.points[i]);
        [-d[1] / l, d[0] / l]
    }

    pub fn segments(&self) -> impl Iterator<Item = [P; 2]> + '_ {
        self.points.windows(2).map(|w| [w[0], w[1]])
    }

    /// Where along it `p` lies, when it is no farther than `within`.
    pub fn place(&self, p: P, within: f64) -> Option<f64> {
        let out = |k: usize| p[k] < self.low[k] - within || p[k] > self.high[k] + within;
        if out(0) || out(1) {
            return None;
        }
        let all = self.segments().enumerate().map(|(i, [a, b])| {
            let (d, t) = to_segment(p, a, b);
            (d, self.along[i] + t * (self.along[i + 1] - self.along[i]))
        });
        let near = all.min_by(|a, b| a.0.total_cmp(&b.0))?;
        (near.0 <= within).then_some(near.1)
    }

    /// Where it crosses `other`, not where the two run along each other.
    pub fn crossings(&self, other: &Chain, out: &mut Vec<P>) {
        let clear = |k: usize| self.low[k] > other.high[k] || other.low[k] > self.high[k];
        if clear(0) || clear(1) {
            return;
        }
        for a in self.segments() {
            for b in other.segments() {
                let (u, v) = (sub(a[1], a[0]), sub(b[1], b[0]));
                let sine = (u[0] * v[1] - u[1] * v[0]).abs();
                if sine <= ALONG * distance(a[0], a[1]) * distance(b[0], b[1]) {
                    continue;
                }
                if let Some((s, _)) = crossing(a, b) {
                    out.push(mix(a[0], a[1], s));
                }
            }
        }
    }
}

/// The pieces of a closed outline between its corners and where its `marks`
/// change: one for the way from each point to the next, or none at all. An
/// outline without corners is cut to the left and right of its middle, so that
/// two circles about one point are cut at the same angles.
pub(super) fn pieces(outline: &[P], marks: &[u32], tiny: f64) -> Vec<Chain> {
    let mut l: Vec<P> = Vec::with_capacity(outline.len());
    let mut of: Vec<Option<u32>> = Vec::with_capacity(outline.len());
    for (i, p) in outline.iter().enumerate() {
        let mark = marks.get(i).copied();
        if l.last().is_none_or(|q| distance(*p, *q) > tiny) {
            l.push(*p);
            of.push(mark);
        } else if let Some(last) = of.last_mut() {
            // The way to a point left out has no length.
            *last = mark;
        }
    }
    while l.len() > 1 && distance(l[0], l[l.len() - 1]) <= tiny {
        l.pop();
        of.pop();
    }
    let n = l.len();
    if n < 3 {
        return Vec::new();
    }
    let turn = |i: usize| {
        let (a, b) = (sub(l[i], l[(i + n - 1) % n]), sub(l[(i + 1) % n], l[i]));
        apart(angle_of(b), angle_of(a)).abs()
    };
    let changes = |i: usize| of[i] != of[(i + n - 1) % n];
    let mut cuts: Vec<usize> = (0..n)
        .filter(|i| turn(*i) > CORNER || changes(*i))
        .collect();
    if let [only] = cuts[..] {
        cuts.push((only + n / 2) % n);
        cuts.sort_unstable();
    }
    if cuts.is_empty() {
        of.truncate(1);
        let sum = l.iter().fold([0.0; 2], |s, p| add(s, *p));
        let c = times(1.0 / n as f64, sum);
        let mut round = Vec::with_capacity(n + 2);
        cuts.clear();
        for i in 0..n {
            let (a, b) = (l[i], l[(i + 1) % n]);
            round.push(a);
            if (a[1] > c[1]) != (b[1] > c[1]) {
                let p = mix(a, b, (c[1] - a[1]) / (b[1] - a[1]));
                if distance(p, a) > tiny && distance(p, b) > tiny {
                    round.push(p);
                    cuts.push(round.len() - 1);
                } else {
                    let own = if distance(p, a) <= tiny {
                        round.len() - 1
                    } else {
                        round.len()
                    };
                    cuts.push(own);
                }
            }
        }
        l = round;
        let n = l.len();
        cuts.iter_mut().for_each(|c| *c %= n);
        cuts.sort_unstable();
        cuts.dedup();
        if cuts.len() < 2 {
            cuts = vec![0, n / 2];
        }
    }
    let n = l.len();
    (0..cuts.len())
        .map(|k| {
            let (from, to) = (cuts[k], cuts[(k + 1) % cuts.len()]);
            let count = (to + n - from) % n;
            let mut own = Chain::new((0..=count).map(|i| l[(from + i) % n]).collect());
            own.mark = of.get(from).or(of.first()).copied().flatten();
            own
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flat::plane::polar;

    #[test]
    fn a_square_has_four_pieces_and_a_circle_two() {
        let square = [[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [2.0, 2.0], [0.0, 2.0]];
        let all = pieces(&square, &[], 1e-9);
        assert_eq!(all.len(), 4);
        assert!(all.iter().all(|c| (c.length() - 2.0).abs() < 1e-12));
        let circle: Vec<P> = (0..100)
            .map(|i| polar(3.0, 0.02 + 0.0628 * f64::from(i)))
            .collect();
        let all = pieces(&circle, &[], 1e-9);
        assert_eq!(all.len(), 2);
        assert!(all.iter().all(|c| c.ends()[0][1].abs() < 1e-3));
    }

    #[test]
    fn a_change_of_marks_cuts_and_a_lone_corner_stays() {
        let square = [[0.0, 0.0], [1.0, 0.0], [2.0, 0.0], [2.0, 2.0], [0.0, 2.0]];
        let all = pieces(&square, &[7, 8, 8, 9, 9], 1e-9);
        let marks: Vec<_> = all.iter().filter_map(|c| c.mark).collect();
        assert_eq!(marks, [7, 8, 8, 9, 9]);
        // A drop: one corner on the right, round elsewhere.
        let mut drop: Vec<P> = (0..=60)
            .map(|i| {
                polar(
                    1.0,
                    0.8 + (std::f64::consts::TAU - 1.6) * f64::from(i) / 60.0,
                )
            })
            .collect();
        drop.push([1.0 / 0.8_f64.cos(), 0.0]);
        let all = pieces(&drop, &[], 1e-9);
        assert_eq!(all.len(), 2);
        let tip = |p: P| (p[0] - 1.0 / 0.8_f64.cos()).abs() < 1e-12;
        assert!(all.iter().any(|c| tip(c.ends()[0])));
        // A circle of radius 3 turns like one.
        let half = Chain::new((0..=50).map(|i| polar(3.0, 0.06 * f64::from(i))).collect());
        assert!((half.radius().unwrap() - 3.0).abs() < 0.1);
        assert!(Chain::new(vec![[0.0, 0.0], [1.0, 0.0], [2.0, 0.0]])
            .radius()
            .is_none());
    }

    #[test]
    fn ways_along_each_other_do_not_cross() {
        let a = Chain::new(vec![[0.0, 0.0], [10.0, 0.01]]);
        let b = Chain::new(vec![[0.0, 0.01], [10.0, 0.0]]);
        let c = Chain::new(vec![[4.0, -1.0], [4.0, 1.0]]);
        let mut out = Vec::new();
        a.crossings(&b, &mut out);
        assert!(out.is_empty());
        a.crossings(&c, &mut out);
        assert_eq!(out.len(), 1);
        assert!((a.place(out[0], 1e-6).unwrap() - 4.0).abs() < 1e-4);
    }
}
