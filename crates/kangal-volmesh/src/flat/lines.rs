// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sides the triangles have to keep: outlines, rays and circles, cut
//! where they meet and divided as the sizes ask.

use super::chains::{pieces, Chain};
use super::plane::{add, angle_of, distance, length, mix, polar, times, wrapped, P};
use super::size::Sizes;
use super::{Domain, FlatMeshError, Gap, Line};
use std::collections::HashMap;
use std::f64::consts::TAU;
use std::ops::Range;

/// The smallest size walls, bends and short pieces may ask for without a gap,
/// as a part of the largest.
const SMALLEST: f64 = 0.05;
/// So much of a piece more than a whole number asks for no other one.
const NEARLY: f64 = 0.01;
/// A wall gets sizes of this part of its thickness.
const OF_WALL: f64 = 0.6;

/// Points that are the same when they are close.
struct Store {
    points: Vec<P>,
    within: f64,
    cells: HashMap<[i64; 2], Vec<u32>>,
}

impl Store {
    fn cell(&self, p: P) -> [i64; 2] {
        p.map(|x| (x / (4.0 * self.within)).floor() as i64)
    }

    fn near(&self, p: P) -> Option<u32> {
        let [i, j] = self.cell(p);
        let around = (-1..=1).flat_map(|a| (-1..=1).map(move |b| [i + a, j + b]));
        let all = around.filter_map(|c| self.cells.get(&c)).flatten().copied();
        let far = |n: &u32| distance(self.points[*n as usize], p);
        all.filter(|n| far(n) <= self.within)
            .min_by(|a, b| far(a).total_cmp(&far(b)))
    }

    /// A point of its own, whatever is close.
    fn push(&mut self, p: P) -> u32 {
        let n = self.points.len() as u32;
        self.points.push(p);
        self.cells.entry(self.cell(p)).or_default().push(n);
        n
    }

    fn add(&mut self, p: P) -> u32 {
        self.near(p).unwrap_or_else(|| self.push(p))
    }
}

/// A side and where its middle lies.
#[derive(Clone, Copy, Debug)]
pub(super) struct Side {
    pub ends: [u32; 2],
    pub middle: P,
    /// The outlines it belongs to, with the mark there; two when they touch.
    pub of: [Option<Line>; 2],
}

impl Side {
    fn free(ends: [u32; 2], middle: P) -> Side {
        Side {
            ends,
            middle,
            of: [None; 2],
        }
    }
}

pub(super) struct Lines {
    pub points: Vec<P>,
    /// On the circle in the gap, by rising angle.
    pub ring: Vec<Side>,
    /// On the two rays, outwards, alike.
    pub rays: [Vec<Side>; 2],
    pub rim: Vec<Side>,
    pub others: Vec<Side>,
    pub sizes: Sizes,
}

/// The parts of a way from 0 to `long` with sizes as `h` asks: so many that
/// each is no longer.
fn divided(long: f64, least: usize, h: impl Fn(f64) -> f64) -> Vec<f64> {
    const STEPS: usize = 64;
    let step = long / STEPS as f64;
    let mut sum = vec![0.0];
    for i in 0..STEPS {
        sum.push(sum[i] + step / h((i as f64 + 0.5) * step));
    }
    let count = (sum[STEPS].ceil() as usize).max(least);
    let mut out = vec![0.0];
    for k in 1..count {
        let wanted = sum[STEPS] * k as f64 / count as f64;
        let i = (sum.partition_point(|s| *s <= wanted).max(1) - 1).min(STEPS - 1);
        let t = (wanted - sum[i]) / (sum[i + 1] - sum[i]);
        out.push(step * (i as f64 + t));
    }
    out.push(long);
    out
}

struct Builder<'a> {
    d: &'a Domain<'a>,
    chains: Vec<Chain>,
    /// The outline of each.
    owners: Vec<u32>,
    store: Store,
    /// Points where ways end or cross.
    knots: Vec<P>,
}

impl Builder<'_> {
    fn within(&self) -> f64 {
        self.store.within
    }

    /// The radii this side of the gap covers.
    fn reach(&self) -> [f64; 2] {
        match self.d.gap {
            Some(g) if g.within => [0.0, g.ring],
            Some(g) => [g.ring, g.outside],
            None => [0.0, f64::INFINITY],
        }
    }

    /// Does `p` lie in the domain, its edge with it?
    fn has(&self, p: P) -> bool {
        let Some(g) = self.d.gap else { return true };
        let r = length(p);
        let [low, high] = self.reach();
        let e = self.within();
        if r < low - e || r > high + e {
            return false;
        }
        if !g.is_sector || r <= e {
            return true;
        }
        let e = e / r;
        wrapped(angle_of(p) - g.start + e, TAU) <= g.span + 2.0 * e
    }

    fn ray(&self, g: &Gap, k: usize) -> Chain {
        let angle = g.start + g.span * k as f64;
        let [low, high] = self.reach();
        Chain::new(vec![polar(low, angle), polar(high, angle)])
    }

    fn find_knots(&mut self) {
        let mut out: Vec<P> = Vec::new();
        for c in &self.chains {
            out.extend(c.ends());
        }
        for (i, a) in self.chains.iter().enumerate() {
            for b in &self.chains[i + 1..] {
                a.crossings(b, &mut out);
            }
        }
        if let Some(g) = self.d.gap.filter(|g| g.is_sector) {
            let rays = [self.ray(&g, 0), self.ray(&g, 1)];
            for ray in &rays {
                self.chains.iter().for_each(|c| c.crossings(ray, &mut out));
            }
        }
        out.retain(|p| self.has(*p));
        self.knots = out;
    }

    /// Radii at which something meets one of the rays, the same for both.
    fn on_rays(&self, g: &Gap) -> Vec<f64> {
        let [low, high] = self.reach();
        let e = self.within();
        let rays = [self.ray(g, 0), self.ray(g, 1)];
        let on = |p: &&P| rays.iter().any(|r| r.place(**p, e).is_some());
        let mut all: Vec<f64> = self.knots.iter().filter(on).map(|p| length(*p)).collect();
        all.sort_by(f64::total_cmp);
        let mut out = vec![low];
        for r in all {
            if r > out[out.len() - 1] + 2.0 * e && r < high - 2.0 * e {
                out.push(r);
            }
        }
        out.push(high);
        out
    }

    /// The smallest size walls and bends may ask for.
    fn least(&self) -> f64 {
        let at_gap = |g: Gap| 0.5 * g.ring * g.span / g.ring_elements as f64;
        self.d.gap.map_or(SMALLEST * self.d.size, at_gap)
    }

    /// The size `c` of outline `owner` was asked to have, or its bend asks for.
    fn asked(&self, c: &Chain, owner: u32) -> Option<f64> {
        let d = self.d;
        let own = c.mark.map(|m| [owner, m]);
        let wanted = d.wanted.iter().filter(|w| Some(w.0) == own).map(|w| w.1);
        let bend = d.per_circle.and_then(|n| Some(TAU * c.radius()? / n));
        let bend = bend.map(|h| h.max(self.least()));
        let h = wanted.chain(bend).reduce(f64::min)?;
        Some(h.min(d.size))
    }

    /// Sizes small enough for the walls between the ways.
    fn sizes(&self) -> Sizes {
        let d = self.d;
        let at_gap = d
            .gap
            .map(|g| [g.ring * g.span / g.ring_elements as f64, g.ring]);
        let far = d.size / OF_WALL;
        let least = self.least();
        let segments: Vec<[P; 2]> = self.chains.iter().flat_map(Chain::segments).collect();
        let mut sources = Vec::new();
        for (c, own) in self.chains.iter().zip(&self.owners) {
            if let Some(h) = self.asked(c, *own) {
                let count = (c.length() / h).ceil().clamp(1.0, 1e4);
                let at = |i: usize| c.at(c.length() * (i as f64 + 0.5) / count);
                sources.extend(
                    (0..count as usize)
                        .map(at)
                        .filter(|p| self.has(*p))
                        .map(|p| (p, h)),
                );
            }
            let count = (3.0 * c.length() / d.size).ceil().max(3.0);
            for i in 0..count as usize {
                let way = c.length() * (i as f64 + 0.5) / count;
                let (p, n) = (c.at(way), c.across(way));
                if !self.has(p) {
                    continue;
                }
                for n in [n, times(-1.0, n)] {
                    let ray = [p, add(p, times(far, n))];
                    let hits = segments.iter().filter_map(|s| {
                        // Too far away to look at.
                        let reach = far + distance(s[0], s[1]);
                        if (s[0][0] - p[0]).abs() > reach || (s[0][1] - p[1]).abs() > reach {
                            return None;
                        }
                        Some(far * super::plane::crossing(ray, *s)?.0)
                    });
                    let near = hits.filter(|t| *t > 3.0 * self.within());
                    if let Some(t) = near.reduce(f64::min) {
                        sources.push((p, (OF_WALL * t).max(least)));
                        sources.push((mix(p, ray[1], 0.5 * t / far), (OF_WALL * t).max(least)));
                    }
                }
            }
            // A short piece is not passed over.
            for p in c.ends() {
                sources.push((p, c.length().clamp(least, d.size)));
            }
        }
        let Some(g) = d.gap else {
            let all: Vec<P> = segments.iter().flatten().copied().collect();
            return Sizes::new(None, d.size, Chain::new(all).bounds(), &sources);
        };
        let r = self.reach()[1];
        let mut bounds = [[-r, -r], [r, r]];
        if g.is_sector {
            let steps = 32;
            let mut all: Vec<P> = (0..=steps)
                .map(|i| polar(r, g.start + g.span * f64::from(i) / f64::from(steps)))
                .collect();
            all.extend([0.0, g.span].map(|a| polar(self.reach()[0], g.start + a)));
            let c = Chain::new(all);
            let e = 0.02 * r;
            bounds = c.bounds();
            bounds[0] = bounds[0].map(|x| x - e);
            bounds[1] = bounds[1].map(|x| x + e);
        }
        Sizes::new(at_gap, d.size, bounds, &sources)
    }

    /// Divides the rays alike and puts their nodes first, so that all others
    /// that are close come to them.
    fn rays(&mut self, g: &Gap, sizes: &Sizes) -> [Vec<Side>; 2] {
        let angles = [g.start, g.start + g.span];
        let radii = self.on_rays(g);
        let mut ways = vec![radii[0]];
        for w in radii.windows(2) {
            let h = |x: f64| {
                let own = angles.map(|a| sizes.at(polar(w[0] + x, a)));
                own[0].min(own[1])
            };
            let own = divided(w[1] - w[0], 1, h);
            ways.extend(own[1..].iter().map(|x| w[0] + x));
        }
        angles.map(|a| {
            let nodes: Vec<u32> = ways.iter().map(|r| self.store.add(polar(*r, a))).collect();
            nodes
                .windows(2)
                .zip(ways.windows(2))
                .map(|(n, r)| Side::free([n[0], n[1]], polar(0.5 * (r[0] + r[1]), a)))
                .collect()
        })
    }

    /// Evenly divided sides on a circle all the way of the domain.
    fn circle(&mut self, g: &Gap, radius: f64, count: usize) -> Vec<Side> {
        let angle = |i: f64| g.start + g.span * i / count as f64;
        let nodes: Vec<u32> = (0..=count)
            .map(|i| self.store.add(polar(radius, angle(i as f64))))
            .collect();
        (0..count)
            .map(|i| {
                let ends = [nodes[i], nodes[i + 1]];
                Side::free(ends, polar(radius, angle(i as f64 + 0.5)))
            })
            .collect()
    }

    /// Cuts the outlines at the knots and divides them.
    fn others(&mut self, sizes: &Sizes, known: &[Side]) -> Vec<Side> {
        let e = self.within();
        let ids: Vec<u32> = std::mem::take(&mut self.knots)
            .into_iter()
            .map(|p| self.store.add(p))
            .collect();
        let mut ids = ids;
        ids.extend(known.iter().flat_map(|s| s.ends));
        ids.sort_unstable();
        ids.dedup();
        // The middle of each way that is made, and its sides in `out`.
        let mut made: HashMap<[u32; 2], Vec<(P, Range<usize>)>> = HashMap::new();
        let sorted = |[a, b]: [u32; 2]| if a < b { [a, b] } else { [b, a] };
        for s in known {
            made.entry(sorted(s.ends))
                .or_default()
                .push((s.middle, 0..0));
        }
        let mut out: Vec<Side> = Vec::new();
        let owners = std::mem::take(&mut self.owners);
        for (c, owner) in std::mem::take(&mut self.chains).into_iter().zip(owners) {
            let own = c.mark.map(|m| [owner, m]);
            let asked = self.asked(&c, owner);
            let mut on: Vec<(f64, u32)> = ids
                .iter()
                .filter_map(|n| Some((c.place(self.store.points[*n as usize], e)?, *n)))
                .collect();
            on.sort_by(|a, b| a.0.total_cmp(&b.0));
            for w in on.windows(2) {
                let ([from, to], ends) = ([w[0].0, w[1].0], [w[0].1, w[1].1]);
                let long = to - from;
                if long <= e || ends[0] == ends[1] && long < 6.0 * e {
                    continue;
                }
                let middle = c.at(0.5 * (from + to));
                if !self.has(middle) {
                    continue;
                }
                // Two bodies that touch have this way in common.
                let same = made.entry(sorted(ends)).or_default();
                if let Some((_, sides)) = same.iter().find(|m| distance(m.0, middle) <= 4.0 * e) {
                    for s in &mut out[sides.clone()] {
                        s.of[1] = s.of[1].or(own);
                    }
                    continue;
                }
                // Between the places a size was asked at the sizes rise, so the
                // number of pieces is held by itself.
                let least = if ends[0] == ends[1] { 3 } else { 1 };
                let pieces = asked.map_or(1.0, |h| (long / h - NEARLY).ceil());
                let least = least.max(pieces as usize);
                let ways = divided(long, least, |x| sizes.at(c.at(from + x)));
                let last = ways.len() - 1;
                let nodes: Vec<u32> = (0..=last)
                    .map(|i| match i {
                        0 => ends[0],
                        i if i == last => ends[1],
                        i => self.store.push(c.at(from + ways[i])),
                    })
                    .collect();
                same.push((middle, out.len()..out.len() + last));
                out.extend((0..last).map(|i| Side {
                    ends: [nodes[i], nodes[i + 1]],
                    middle: c.at(from + 0.5 * (ways[i] + ways[i + 1])),
                    of: [own, None],
                }));
            }
        }
        out
    }
}

impl Lines {
    pub fn of(d: &Domain) -> Result<Lines, FlatMeshError> {
        let tiny = 1e-3 * d.off;
        let mut chains: Vec<Chain> = Vec::new();
        let mut owners: Vec<u32> = Vec::new();
        for (n, outline) in (0u32..).zip(d.outlines) {
            for (i, l) in outline.loops.iter().enumerate() {
                let marks = d.marks.get(n as usize).and_then(|m| m.get(i));
                chains.extend(pieces(l, marks.map_or(&[], Vec::as_slice), tiny));
                owners.resize(chains.len(), n);
            }
        }
        let mut b = Builder {
            d,
            chains,
            owners,
            store: Store {
                points: Vec::new(),
                within: 3.0 * d.off,
                cells: HashMap::new(),
            },
            knots: Vec::new(),
        };
        // A long way can pass through a narrow sector between any few places
        // of it: every one of its points is looked at, and both rays.
        let rays = d.gap.filter(|g| g.is_sector);
        let rays = rays.map(|g| [b.ray(&g, 0), b.ray(&g, 1)]);
        let own = |c: &Chain| {
            let mut cuts = Vec::new();
            for ray in rays.iter().flatten() {
                c.crossings(ray, &mut cuts);
            }
            c.points.iter().chain(&cuts).any(|p| b.has(*p))
        };
        let keep: Vec<bool> = b.chains.iter().map(own).collect();
        let mut kept = keep.iter();
        b.chains.retain(|_| kept.next() == Some(&true));
        let mut kept = keep.iter();
        b.owners.retain(|_| kept.next() == Some(&true));
        b.find_knots();
        let sizes = b.sizes();
        // The circles go through the ends of the rays.
        let mut rays = [Vec::new(), Vec::new()];
        let (mut ring, mut rim) = (Vec::new(), Vec::new());
        if let Some(g) = d.gap {
            if g.is_sector {
                rays = b.rays(&g, &sizes);
            }
            ring = b.circle(&g, g.ring, g.ring_elements);
            if !g.within {
                let count = (g.outside * g.span / sizes.at(polar(g.outside, g.start))).ceil();
                rim = b.circle(&g, g.outside, (count as usize).max(8));
            }
        }
        let known: Vec<Side> = [&rays[0], &rays[1], &ring, &rim]
            .into_iter()
            .flatten()
            .copied()
            .collect();
        let others = b.others(&sizes, &known);
        if ring.iter().any(|s| s.ends[0] == s.ends[1]) {
            return Err(FlatMeshError::Failed(
                "the gap is too thin to be meshed".into(),
            ));
        }
        Ok(Lines {
            points: b.store.points,
            ring,
            rays,
            rim,
            others,
            sizes,
        })
    }
}
