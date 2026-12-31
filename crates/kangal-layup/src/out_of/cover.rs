// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the height of the solid lies between two values: the shape of a ply.
//!
//! The contours are found on the net, each point of them then to 1e-7 mm on the
//! solid itself; [`super::line`] makes sides of them.

use super::grid::Grid;
use super::heights::Heights;
use super::{line, rim, strip};
use crate::area::{Area, Loop, Side};
use crate::error::LayupError;
use crate::skin::Spot;
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};

/// How near a point of a contour is found, mm.
const FINE: f64 = 1e-7;

/// A height that jumps by more within that is a wall, mm.
const WALL: f64 = 1e-3;

/// Heights from the first one up to below the second one, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Band {
    pub low: f64,
    pub high: f64,
}

impl Band {
    /// Above 0 within.
    pub fn value(&self, height: f64) -> f64 {
        (height - self.low).min(self.high - height)
    }

    pub fn holds(&self, height: f64) -> bool {
        self.value(height) > 0.0
    }
}

/// What all the searches read.
pub(super) struct Ground<'a> {
    pub heights: Heights<'a>,
    pub grid: Grid,
    pub whole: Area,
}

/// One connected part of a band.
#[derive(Clone, Debug)]
pub(super) struct Part {
    /// The outer contour first.
    pub area: Area,
    /// Of the skin itself, mm².
    pub size: f64,
    /// Length of all its contours, mm.
    pub around: f64,
    /// Triangles over it, for sums. Some at its edge run the other way: they take
    /// away what the net covers beyond the contour.
    pub cells: Vec<[Corner; 3]>,
}

/// The size of a triangle, below 0 when it runs against its normals.
fn signed([a, b, c]: [DVec3; 3], cell: &[Corner; 3]) -> f64 {
    let own = (b - a).cross(c - a);
    let up = cell[0].normal + cell[1].normal + cell[2].normal;
    0.5 * own.length().copysign(own.dot(up))
}

/// A corner of a triangle of a part.
#[derive(Clone, Copy, Debug)]
pub(super) struct Corner {
    pub point: DVec3,
    pub normal: DVec3,
    pub height: f64,
}

impl Part {
    /// The mean width of a strip as large and as long around.
    pub fn width(&self) -> f64 {
        2.0 * self.size / self.around.max(f64::MIN_POSITIVE)
    }

    /// Its area at the height `z` over the skin, mm². Refused where the normals
    /// of a hollow skin have met by the height `top`.
    pub fn size_at(&self, z: f64, top: f64) -> Result<f64, LayupError> {
        let mut sum = 0.0;
        for cell in &self.cells {
            let at = |z: f64| cell.map(|c| c.point + c.normal * z);
            let (below, above) = (at(0.0), at(top));
            for k in 0..3 {
                let edge = |p: &[DVec3; 3]| p[(k + 1) % 3] - p[k];
                let own = edge(&below);
                if own.length() > line::SHORT && own.dot(edge(&above)) <= 0.0 {
                    return Err(LayupError::Value(
                        "the surface is bent so much that its normals meet inside the solid: start from the other side",
                    ));
                }
            }
            sum += signed(at(z), cell);
        }
        Ok(sum)
    }
}

/// What a band covers.
#[derive(Clone, Debug, Default)]
pub(super) struct Cover {
    pub parts: Vec<Part>,
    /// Length over height where its edge is steepest, walls aside.
    pub slope: Option<f64>,
}

/// Where a contour crosses an edge of the net.
#[derive(Clone, Copy)]
struct Crossing {
    spot: Spot,
    wall: bool,
    /// Its point inside.
    inner: usize,
}

/// One step on the way round: where to, and whether along the rim.
#[derive(Clone, Copy)]
struct Step {
    to: usize,
    rim: bool,
}

impl Ground<'_> {
    /// Is a place of the skin within the band?
    pub fn within(&self, spot: &Spot, band: &Band) -> bool {
        let there = self.heights.plain(spot);
        there.is_some_and(|r| band.holds(r.height))
    }

    /// The end of the band between a place inside, share 0, and one outside,
    /// share 1: the share, and whether the height jumps there. `None`: these two
    /// are not on two sides of it.
    pub fn end(&self, at: &dyn Fn(f64) -> Spot, length: f64, band: &Band) -> Option<(f64, bool)> {
        let value = |t: f64| self.heights.plain(&at(t)).map(|r| band.value(r.height));
        let (mut a, mut b) = (0.0, 1.0);
        let (mut fa, mut fb) = (value(a)?, value(b)?);
        if fa <= 0.0 || fb > 0.0 {
            return None;
        }
        let fine = FINE / length.max(FINE);
        // By turns through the two values, which is exact on a slope, and halved,
        // which finds the foot of a wall.
        for n in 0..90 {
            if b - a <= fine {
                break;
            }
            let straight = a + (b - a) * fa / (fa - fb);
            let t = match n % 3 {
                0 => straight,
                // Past it by a little, so that the other end comes near as well.
                1 if straight - a < 0.5 * (b - a) => straight + 0.4 * fine,
                1 => straight - 0.4 * fine,
                _ => 0.5 * (a + b),
            };
            let t = t.clamp(a, b);
            let Some(f) = value(t) else {
                break;
            };
            match f > 0.0 {
                true => (a, fa) = (t, f),
                false => (b, fb) = (t, f),
            }
        }
        Some((0.5 * (a + b), fa - fb > WALL))
    }

    fn crossing(&self, inner: usize, outer: usize, band: &Band) -> Crossing {
        let (skin, grid) = (self.heights.skin, &self.grid);
        let (p, q) = (&grid.nodes[inner], &grid.nodes[outer]);
        let length = p.spot.point.distance(q.spot.point);
        let try_at = |beside: bool| {
            let at = |t: f64| grid.between(skin, [inner, outer], t, beside);
            self.end(&at, length, band).map(|(t, wall)| (at(t), wall))
        };
        let found = try_at(true).or_else(|| try_at(false));
        // Not to be found between them: one of the two stands on the end.
        let (mut spot, wall) = found.unwrap_or((q.asked, true));
        if grid.is_rim(inner, outer) {
            spot.point = rim::nearest(&self.whole, spot.point);
        }
        Crossing { spot, wall, inner }
    }

    pub fn cover(&self, band: &Band) -> Result<Cover, LayupError> {
        let nodes = &self.grid.nodes;
        let first = nodes.len();
        let inside: Vec<bool> = (nodes.iter()).map(|n| band.holds(n.reach.height)).collect();
        if !inside.contains(&true) {
            return Ok(Cover::default());
        }
        let mut crossings: Vec<Crossing> = Vec::new();
        let mut known: HashMap<(usize, usize), usize> = HashMap::new();
        let mut next: HashMap<usize, Vec<Step>> = HashMap::new();
        let mut groups = Groups::new(first);
        // The polygon of every triangle that is not all outside.
        let mut rings: Vec<Vec<usize>> = Vec::new();
        let mut slope: Option<f64> = None;
        for t in &self.grid.tris {
            if kangal_kernel::interrupt::stopped() {
                return Err(LayupError::Value("stopped"));
            }
            let mut ring = Vec::with_capacity(4);
            let mut cuts = Vec::with_capacity(2);
            for k in 0..3 {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                let on_rim = self.grid.rim.contains(&(a, b));
                if inside[a] {
                    ring.push(a);
                }
                let mut met = None;
                if inside[a] != inside[b] {
                    let (inner, outer) = if inside[a] { (a, b) } else { (b, a) };
                    let id = *known.entry((a.min(b), a.max(b))).or_insert_with(|| {
                        crossings.push(self.crossing(inner, outer, band));
                        first + crossings.len() - 1
                    });
                    ring.push(id);
                    cuts.push((id, inside[a]));
                    met = Some(id);
                }
                if inside[a] && inside[b] {
                    groups.join(a, b);
                }
                let along = match (inside[a], inside[b]) {
                    (true, true) => Some((a, b)),
                    (true, false) => met.map(|m| (a, m)),
                    (false, true) => met.map(|m| (m, b)),
                    (false, false) => None,
                };
                if let Some((from, to)) = along.filter(|_| on_rim) {
                    next.entry(from).or_default().push(Step { to, rim: true });
                }
            }
            if let [one, other] = cuts[..] {
                // From where the way round leaves to where it comes back.
                let (from, to) = if one.1 {
                    (one.0, other.0)
                } else {
                    (other.0, one.0)
                };
                next.entry(from).or_default().push(Step { to, rim: false });
                if !crossings[from - first].wall && !crossings[to - first].wall {
                    let own = self.slope(t);
                    slope = Some(slope.map_or(own, |s: f64| s.min(own)));
                }
            }
            if ring.len() > 2 {
                rings.push(ring);
            }
        }
        let corner = |id: usize| match id.checked_sub(first) {
            None => Corner {
                point: nodes[id].spot.point,
                normal: nodes[id].spot.normal,
                height: nodes[id].reach.height,
            },
            Some(c) => Corner {
                point: crossings[c].spot.point,
                normal: crossings[c].spot.normal,
                height: nodes[crossings[c].inner].reach.height,
            },
        };
        // The height at a crossing is that of the band, not of its point.
        let own_corner = |id: usize| {
            let c = corner(id);
            Corner {
                height: match id < first {
                    true => c.height,
                    false => self.height_at(&crossings[id - first], band, c.height),
                },
                ..c
            }
        };
        let home = |id: usize| match id.checked_sub(first) {
            None => id,
            Some(c) => crossings[c].inner,
        };
        let mut parts: BTreeMap<usize, (Vec<Loop>, Vec<[Corner; 3]>)> = BTreeMap::new();
        for ring in &rings {
            let own = parts.entry(groups.of(home(ring[0]))).or_default();
            for k in 1..ring.len() - 1 {
                own.1.push([ring[0], ring[k], ring[k + 1]].map(own_corner));
            }
        }
        let place = |id: usize| match id.checked_sub(first) {
            None => nodes[id].spot,
            Some(c) => crossings[c].spot,
        };
        // The first one that is left, so that the result is the same every time.
        while let Some(start) = (next.iter().filter(|s| !s.1.is_empty()))
            .map(|s| *s.0)
            .min()
        {
            let mut way: Vec<(usize, bool)> = Vec::new();
            let mut at = start;
            loop {
                let Some(step) = next.get_mut(&at).and_then(Vec::pop) else {
                    // The net is one of a sheet that has passed its check.
                    return Err(LayupError::Body("a contour does not close".into()));
                };
                way.push((at, step.rim));
                at = step.to;
                if at == start {
                    break;
                }
            }
            let group = groups.of(home(start));
            let net: Vec<Corner> = (way.iter().map(|w| own_corner(w.0))).collect();
            let way: Vec<(Spot, bool)> = way.iter().map(|w| (place(w.0), w.1)).collect();
            if let Some(own) = self.sides(&way, band)? {
                let points: Vec<DVec3> = own.points().collect();
                let part = parts.entry(group).or_default();
                part.1.extend(strip::between(&net, &points));
                part.0.push(own);
            }
        }
        let all = !inside.contains(&false) && parts.len() == 1;
        let mut out = Vec::new();
        for (loops, cells) in parts.into_values() {
            if loops.is_empty() {
                continue;
            }
            out.push(self.part(loops, cells, all));
        }
        out.sort_by(|a, b| b.size.total_cmp(&a.size));
        Ok(Cover { parts: out, slope })
    }

    fn part(&self, mut loops: Vec<Loop>, cells: Vec<[Corner; 3]>, all: bool) -> Part {
        let long = |l: &Loop| l.sides.iter().map(Side::length).sum::<f64>();
        loops.sort_by(|a, b| long(b).total_cmp(&long(a)));
        let around = loops.iter().map(long).sum();
        let size = cells.iter().map(|c| signed(c.map(|c| c.point), c)).sum();
        Part {
            area: match all {
                true => self.whole.clone(),
                false => Area::turned(loops, false),
            },
            size,
            around,
            cells,
        }
    }

    /// The height of the solid at the end of a band, seen from inside.
    fn height_at(&self, c: &Crossing, band: &Band, inner: f64) -> f64 {
        if c.wall {
            return inner;
        }
        match (inner - band.low).abs() <= (band.high - inner).abs() {
            true => band.low,
            false => band.high,
        }
    }

    /// Length over height of the far side over a triangle.
    fn slope(&self, t: &[usize; 3]) -> f64 {
        let [a, b, c] = t.map(|n| &self.grid.nodes[n]);
        let (u, v) = (b.asked.point - a.asked.point, c.asked.point - a.asked.point);
        let normal = u.cross(v);
        let up = [b, c].map(|n| n.reach.height - a.reach.height);
        let rise = (v.cross(normal) * up[0] + normal.cross(u) * up[1]) / normal.length_squared();
        1.0 / rise.length().max(1e-12)
    }

    /// Sides from a way round: the rim as it is, contours in smooth pieces.
    fn sides(&self, way: &[(Spot, bool)], band: &Band) -> Result<Option<Loop>, LayupError> {
        let n = way.len();
        if way.iter().all(|w| w.1) {
            return Ok(rim::around(&self.whole, way[0].0.point));
        }
        // Begin where the kind changes, if it does anywhere.
        let change = (0..n).find(|&k| way[k].1 != way[(k + n - 1) % n].1);
        let Some(change) = change else {
            let spots: Vec<Spot> = way.iter().map(|w| w.0).collect();
            let sides = line::sides(self, spots, true, band);
            return Ok(Loop::new(sides).ok());
        };
        let turned = |k: usize| way[(change + k) % n];
        let mut out: Vec<Side> = Vec::new();
        let mut k = 0;
        while k < n {
            let kind = turned(k).1;
            let mut spots = vec![turned(k).0];
            while k < n && turned(k).1 == kind {
                k += 1;
                spots.push(turned(k).0);
            }
            if !kind {
                out.extend(line::sides(self, spots, false, band));
                continue;
            }
            let (from, to) = (spots[0].point, spots[spots.len() - 1].point);
            let long = spots.windows(2).map(|w| w[0].point.distance(w[1].point));
            out.extend(rim::along(&self.whole, from, to, long.sum()));
        }
        Ok(Loop::new(out).ok())
    }
}

/// Points of the net that hang together.
struct Groups(Vec<usize>);

impl Groups {
    fn new(n: usize) -> Groups {
        Groups((0..n).collect())
    }

    fn of(&self, mut n: usize) -> usize {
        while self.0[n] != n {
            n = self.0[n];
        }
        n
    }

    fn join(&mut self, a: usize, b: usize) {
        for mut n in [a, b] {
            // Shorter ways for the next one who asks.
            while self.0[n] != n {
                self.0[n] = self.0[self.0[n]];
                n = self.0[n];
            }
        }
        let (a, b) = (self.of(a), self.of(b));
        self.0[a.max(b)] = a.min(b);
    }
}
