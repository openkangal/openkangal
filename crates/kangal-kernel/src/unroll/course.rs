// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which places of two borders one straight line of an unrolling sheet joins
//! (docs/design/ducts-and-edits.md §1). A line belongs to such a sheet when
//! one plane touches the sheet all along it:
//! `det(a'(s), b'(t), b(t) - a(s)) = 0`. That is looked for on the lines
//! `s + t = w`, each of which a pairing that never goes back crosses once;
//! the pairing with the shortest lines is taken. Where it leaves the box
//! before both borders end, the end of one stands still: a cone.

use super::side::Side;
use glam::DVec3;

/// Steps of either border.
const STEPS: usize = 200;
/// The condition counts as met below this (it is a sine).
const ZERO: f64 = 1e-9;
/// What a line from an end that stands still costs more.
const FAN: f64 = 4.0;

/// A line of the sheet: `s + t = w`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Rung {
    pub s: f64,
    pub t: f64,
    /// 0, or the side of the box it lies on: `s = 0`, `s = 1`, `t = 0`,
    /// `t = 1`.
    pub edge: u8,
}

impl Rung {
    pub fn w(&self) -> f64 {
        self.s + self.t
    }
}

/// The two borders and the condition between them.
pub(super) struct Pair<'a> {
    pub a: &'a Side,
    pub b: &'a Side,
}

type End = (DVec3, DVec3);

/// The sine of the angle the sheet's plane turns by along the line; `None`
/// where neighbour lines would cross.
fn bend(a: End, b: End) -> (f64, bool) {
    let r = (b.0 - a.0).normalize_or_zero();
    let (na, nb) = (a.1.cross(r), b.1.cross(r));
    (a.1.cross(b.1).dot(r), na.dot(nb) > 1e-12)
}

impl Pair<'_> {
    fn g(&self, s: f64, w: f64) -> (f64, bool) {
        bend(self.a.at(s), self.b.at(w - s))
    }

    /// The angle (radians) the plane turns by along `r`.
    pub fn turn(&self, r: &Rung) -> f64 {
        let (a, b) = (self.a.at(r.s), self.b.at(r.t));
        let line = (b.0 - a.0).normalize_or_zero();
        let (m, n) = (a.1.cross(line), b.1.cross(line));
        // By the sine too: the cosine alone cannot tell 2e-8 from nothing.
        m.cross(n).length().atan2(m.dot(n))
    }

    /// The root between `lo` and `hi` of `s` at `w`, whose signs differ.
    fn halved(&self, w: f64, mut lo: f64, mut hi: f64) -> f64 {
        let low = self.g(lo, w).0;
        for _ in 0..60 {
            let mid = 0.5 * (lo + hi);
            if (self.g(mid, w).0 < 0.0) == (low < 0.0) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        0.5 * (lo + hi)
    }

    /// The rung at `w` between two others.
    pub fn between(&self, a: &Rung, b: &Rung, w: f64) -> Option<Rung> {
        let lo = a.s.max(w - b.t);
        let hi = b.s.min(w - a.t).max(lo);
        let inner = |s: f64| Rung {
            s,
            t: w - s,
            edge: 0,
        };
        let on_edge = |edge: u8| {
            let s = match edge {
                1 => 0.0,
                2 => 1.0,
                3 => w,
                _ => w - 1.0,
            };
            (edge > 0 && s >= lo - 1e-9 && s <= hi + 1e-9).then_some(Rung { s, t: w - s, edge })
        };
        if a.edge > 0 && a.edge == b.edge {
            return on_edge(a.edge);
        }
        const LOOKS: usize = 8;
        let at = |k: usize| lo + (hi - lo) * k as f64 / LOOKS as f64;
        let seen: Vec<(f64, bool)> = (0..=LOOKS).map(|k| self.g(at(k), w)).collect();
        if seen.iter().all(|x| x.0.abs() <= ZERO && x.1) {
            return Some(inner(0.5 * (lo + hi)));
        }
        let middle = |k: &usize| (2 * k + 1).abs_diff(LOOKS);
        let crossed = (0..LOOKS)
            .filter(|&k| seen[k].1 && seen[k + 1].1)
            .filter(|&k| (seen[k].0 < 0.0) != (seen[k + 1].0 < 0.0))
            .min_by_key(middle);
        if let Some(k) = crossed {
            return Some(inner(self.halved(w, at(k), at(k + 1))));
        }
        let least = (0..=LOOKS)
            .filter(|&k| seen[k].1)
            .min_by(|&i, &j| seen[i].0.abs().total_cmp(&seen[j].0.abs()))
            .filter(|&k| seen[k].0.abs() <= 100.0 * ZERO);
        least
            .map(|k| inner(at(k)))
            .or_else(|| on_edge(a.edge))
            .or_else(|| on_edge(b.edge))
    }

    /// All rungs on the line `w = k / STEPS`.
    fn layer(&self, k: usize, a: &[End], b: &[End]) -> Vec<Rung> {
        let w = k as f64 / STEPS as f64;
        let (lo, hi) = (k.saturating_sub(STEPS), k.min(STEPS));
        let rung = |s: f64, edge: u8| Rung { s, t: w - s, edge };
        let closed = self.a.closed;
        if k == 0 || k == 2 * STEPS {
            return vec![rung(if k == 0 { 0.0 } else { 1.0 }, 0)];
        }
        let seen: Vec<(f64, bool)> = (lo..=hi).map(|i| bend(a[i], b[k - i])).collect();
        let s = |i: usize| (lo + i) as f64 / STEPS as f64;
        let mut out = Vec::new();
        for (i, (g, fits)) in seen.iter().enumerate() {
            if *fits && g.abs() <= ZERO {
                out.push(rung(s(i), 0));
            }
        }
        for (i, pair) in seen.windows(2).enumerate() {
            let [(g0, f0), (g1, f1)] = [pair[0], pair[1]];
            if f0 && f1 && g0.abs() > ZERO && g1.abs() > ZERO && (g0 < 0.0) != (g1 < 0.0) {
                out.push(rung(self.halved(w, s(i), s(i + 1)), 0));
            }
        }
        if !closed {
            let first = if k <= STEPS { 1 } else { 4 };
            let last = if k <= STEPS { 3 } else { 2 };
            out.push(rung(s(0), first));
            out.push(rung(s(hi - lo), last));
        }
        out
    }

    /// The course from one end of both borders to the other, and its cost.
    pub fn course(&self) -> Option<(Vec<Rung>, f64)> {
        let at = |side: &Side| -> Vec<End> {
            let step = |k: usize| side.at(k as f64 / STEPS as f64);
            (0..=STEPS).map(step).collect()
        };
        let (a, b) = (at(self.a), at(self.b));
        let long = |r: &Rung| {
            let l = self.a.at(r.s).0.distance(self.b.at(r.t).0);
            l * if r.edge > 0 { FAN } else { 1.0 }
        };
        let mut layers: Vec<Vec<(Rung, f64, f64, usize)>> = Vec::with_capacity(2 * STEPS + 1);
        for k in 0..=2 * STEPS {
            let mut made = Vec::new();
            for r in self.layer(k, &a, &b) {
                let own = long(&r);
                let best = match layers.last() {
                    None => Some((0.0, 0)),
                    Some(before) => (before.iter().enumerate())
                        .filter(|(_, x)| r.s >= x.0.s - 1e-9 && r.t >= x.0.t - 1e-9)
                        .map(|(i, x)| (x.1 + 0.5 * (own + x.2), i))
                        .min_by(|x, y| x.0.total_cmp(&y.0)),
                };
                if let Some((cost, from)) = best {
                    made.push((r, cost, own, from));
                }
            }
            if made.is_empty() {
                return None;
            }
            layers.push(made);
        }
        let mut out = Vec::with_capacity(layers.len());
        let mut i = 0;
        for l in layers.iter().rev() {
            out.push(l[i].0);
            i = l[i].3;
        }
        out.reverse();
        Some((out, layers[layers.len() - 1][0].1))
    }

    /// Where a closed `b` may begin when `a` begins at 0, the nearest first.
    pub fn starts(&self) -> Vec<f64> {
        let a = self.a.at(0.0);
        let at = |k: usize| k as f64 / STEPS as f64;
        let seen: Vec<(f64, bool)> = (0..=STEPS).map(|k| bend(a, self.b.at(at(k)))).collect();
        let mut out: Vec<f64> = (0..STEPS)
            .filter(|&k| seen[k].1 && seen[k].0.abs() <= ZERO)
            .map(at)
            .collect();
        for k in 0..STEPS {
            let ((g0, f0), (g1, f1)) = (seen[k], seen[k + 1]);
            if f0 && f1 && g0.abs() > ZERO && g1.abs() > ZERO && (g0 < 0.0) != (g1 < 0.0) {
                // The line w = t stands for s = 0 only here.
                let (mut lo, mut hi) = (at(k), at(k + 1));
                for _ in 0..60 {
                    let mid = 0.5 * (lo + hi);
                    if (bend(a, self.b.at(mid)).0 < 0.0) == (g0 < 0.0) {
                        lo = mid;
                    } else {
                        hi = mid;
                    }
                }
                out.push(0.5 * (lo + hi));
            }
        }
        let far = |t: &f64| self.b.at(*t).0.distance(a.0);
        out.sort_by(|x, y| far(x).total_cmp(&far(y)));
        let mut kept: Vec<f64> = Vec::new();
        for t in out {
            let apart = |k: &f64| {
                let d = (k - t).abs();
                d.min(1.0 - d) > 0.02
            };
            if kept.len() < 6 && kept.iter().all(apart) {
                kept.push(t);
            }
        }
        kept
    }

    /// Of what sort the rung is: the parts of both borders and the side of
    /// the box. The sheet is smooth while this stays.
    pub fn sort(&self, r: &Rung) -> (usize, usize, u8) {
        (self.a.part(r.s), self.b.part(r.t), r.edge)
    }

    /// `course` with the places where the sort changes found, cut there:
    /// runs of one sort, each starting on the rung the one before ends on.
    pub fn runs(&self, course: &[Rung]) -> Option<Vec<Vec<Rung>>> {
        let mut out: Vec<Vec<Rung>> = vec![vec![course[0]]];
        for pair in course.windows(2) {
            self.step(pair[0], pair[1], &mut out)?;
        }
        // The start is of the sort of what follows it.
        for run in &mut out {
            for r in run {
                r.s = self.a.snapped(r.s, 1e-8);
                r.t = self.b.snapped(r.t, 1e-8);
            }
        }
        out.retain(|r| r.len() > 1 && r[r.len() - 1].w() - r[0].w() > 1e-7);
        Some(out)
    }

    fn step(&self, a: Rung, b: Rung, out: &mut Vec<Vec<Rung>>) -> Option<()> {
        let end = out.len() - 1;
        if self.sort(&a) == self.sort(&b) {
            out[end].push(b);
            return Some(());
        }
        if b.w() - a.w() <= 1e-10 {
            // The run before ends here, the next begins on the same rung.
            out[end].push(b);
            out.push(vec![b]);
            return Some(());
        }
        let mid = self.between(&a, &b, 0.5 * (a.w() + b.w()))?;
        self.step(a, mid, out)?;
        self.step(mid, b, out)
    }
}
