// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part as triangles, seen from the spindle, and how low a cutter may stand
//! on it (docs/design/tool-paths-forms.md, "Where the tool rests").
//!
//! The cutter comes down on faces, edges and corners. Along an edge the height at
//! which it touches is a concave function of the place, so its top is found
//! exactly, by formula or by halving.

use super::cutter::Cutter;
use glam::{DVec2, DVec3, Vec3Swizzles};

/// The most bins along one side.
const BINS: f64 = 256.0;
/// Flatter than this in plan a face stands upright.
const UPRIGHT: f64 = 1e-9;

/// A cutter that rests on something.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rest {
    /// The height of its tip.
    pub tip: f64,
    /// Where it touches, seen from above.
    pub at: DVec2,
}

#[derive(Clone, Debug, Default)]
pub struct Skin {
    triangles: Vec<[DVec3; 3]>,
    pub lo: DVec3,
    pub hi: DVec3,
    cell: f64,
    size: [usize; 2],
    /// By bin, the triangles over it, one list after the other.
    first: Vec<u32>,
    lists: Vec<u32>,
}

fn lower_and_upper(t: &[DVec3; 3]) -> [DVec3; 2] {
    [t[0].min(t[1]).min(t[2]), t[0].max(t[1]).max(t[2])]
}

/// The better of what is known and one more.
fn higher(best: &mut Option<Rest>, tip: f64, at: DVec2) {
    if tip.is_finite() && best.is_none_or(|b| tip > b.tip) {
        *best = Some(Rest { tip, at });
    }
}

fn is_over(t: &[DVec3; 3], q: DVec2) -> bool {
    let side = |a: DVec3, b: DVec3| (b.xy() - a.xy()).perp_dot(q - a.xy());
    let s = [side(t[0], t[1]), side(t[1], t[2]), side(t[2], t[0])];
    s.iter().all(|v| *v >= 0.0) || s.iter().all(|v| *v <= 0.0)
}

fn on_face(t: &[DVec3; 3], x: DVec2, c: &Cutter, best: &mut Option<Rest>) {
    let n = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let n = if n.z < 0.0 { -n } else { n };
    if n.z < UPRIGHT {
        return;
    }
    let steep = n.xy().length();
    let far = match steep < 1e-12 {
        true => 0.0,
        false => c.flat + c.round * steep,
    };
    let at = x - n.xy() / steep.max(1e-12) * far;
    if is_over(t, at) {
        let z = t[0].z - n.xy().dot(at - t[0].xy()) / n.z;
        higher(best, z - (c.round - c.round * n.z), at);
    }
}

fn on_edge(a: DVec3, b: DVec3, x: DVec2, c: &Cutter, best: &mut Option<Rest>) {
    let radius = c.radius();
    let way = b.xy() - a.xy();
    let long = way.length();
    if long < 1e-12 {
        let far = a.xy().distance(x);
        if far <= radius {
            higher(best, a.z.max(b.z) - c.rise(far), a.xy());
        }
        return;
    }
    let way = way / long;
    let foot = (x - a.xy()).dot(way);
    let off = (x - a.xy()).perp_dot(way).abs();
    if off > radius {
        return;
    }
    let half = (radius * radius - off * off).sqrt();
    let (lo, hi) = ((foot - half).max(0.0), (foot + half).min(long));
    if lo > hi {
        return;
    }
    let up = (b.z - a.z) / long;
    let s = if up.abs() < 1e-15 {
        foot.clamp(lo, hi)
    } else if c.round <= 0.0 {
        if up > 0.0 {
            hi
        } else {
            lo
        }
    } else if c.flat <= 0.0 {
        (foot + half * up / (1.0 + up * up).sqrt()).clamp(lo, hi)
    } else {
        // The slope of the height falls along the edge.
        let rises = |s: f64| {
            let far = off.hypot(s - foot);
            up - c.slope(far) * (s - foot) / far.max(1e-300) > 0.0
        };
        let (mut a, mut b) = (lo, hi);
        for _ in 0..50 {
            let m = 0.5 * (a + b);
            match rises(m) {
                true => a = m,
                false => b = m,
            }
        }
        0.5 * (a + b)
    };
    let tip = a.z + up * s - c.rise(off.hypot(s - foot));
    higher(best, tip, a.xy() + way * s);
}

impl Skin {
    pub fn new(triangles: impl IntoIterator<Item = [DVec3; 3]>) -> Skin {
        let triangles: Vec<[DVec3; 3]> = triangles.into_iter().collect();
        let mut lo = DVec3::splat(f64::INFINITY);
        let mut hi = -lo;
        for t in &triangles {
            let [a, b] = lower_and_upper(t);
            (lo, hi) = (lo.min(a), hi.max(b));
        }
        if triangles.is_empty() {
            return Skin::default();
        }
        let span = (hi - lo).xy().max(DVec2::splat(1e-6));
        let along = (triangles.len() as f64).sqrt().clamp(1.0, BINS);
        let cell = span.max_element() / along;
        let size = [span.x, span.y].map(|s| (s / cell).floor() as usize + 1);
        let mut out = Skin {
            triangles,
            lo,
            hi,
            cell,
            size,
            first: vec![0; size[0] * size[1] + 1],
            lists: Vec::new(),
        };
        // Counted, then filled in.
        let mut put = Vec::new();
        for (k, t) in out.triangles.iter().enumerate() {
            let [a, b] = lower_and_upper(t);
            let [from, to] = out.bins(a.xy(), b.xy());
            for j in from[1]..=to[1] {
                for i in from[0]..=to[0] {
                    put.push((j * size[0] + i, k as u32));
                }
            }
        }
        put.sort_unstable();
        for (bin, _) in &put {
            out.first[bin + 1] += 1;
        }
        for i in 1..out.first.len() {
            out.first[i] += out.first[i - 1];
        }
        out.lists = put.into_iter().map(|p| p.1).collect();
        out
    }

    pub fn is_empty(&self) -> bool {
        self.triangles.is_empty()
    }

    fn bins(&self, lo: DVec2, hi: DVec2) -> [[usize; 2]; 2] {
        [lo, hi].map(|p| {
            let at = (p - self.lo.xy()) / self.cell;
            let into = |v: f64, n: usize| (v.max(0.0) as usize).min(n - 1);
            [into(at.x, self.size[0]), into(at.y, self.size[1])]
        })
    }

    /// Where `cutter` rests with its axis at `x`; `None`: nothing is below it.
    pub fn rest(&self, x: DVec2, cutter: &Cutter) -> Option<Rest> {
        let radius = cutter.radius();
        let (lo, hi) = (x - radius, x + radius);
        let beside = lo.cmpgt(self.hi.xy()).any() || hi.cmplt(self.lo.xy()).any();
        if beside || self.is_empty() {
            return None;
        }
        let mut best: Option<Rest> = None;
        let [from, to] = self.bins(lo, hi);
        for j in from[1]..=to[1] {
            for i in from[0]..=to[0] {
                let bin = j * self.size[0] + i;
                let own = self.first[bin] as usize..self.first[bin + 1] as usize;
                for k in &self.lists[own] {
                    let t = &self.triangles[*k as usize];
                    let [a, b] = lower_and_upper(t);
                    // One that lies over several bins is looked at in the first.
                    let [f, _] = self.bins(a.xy(), b.xy());
                    if [f[0].max(from[0]), f[1].max(from[1])] != [i, j] {
                        continue;
                    }
                    let far = a.xy().cmpgt(hi).any() || b.xy().cmplt(lo).any();
                    // The tip is never higher than what it stands on.
                    if far || best.is_some_and(|r| b.z <= r.tip) {
                        continue;
                    }
                    on_face(t, x, cutter, &mut best);
                    for e in 0..3 {
                        on_edge(t[e], t[(e + 1) % 3], x, cutter, &mut best);
                    }
                }
            }
        }
        best
    }

    /// The heights at which more than `area` lies flat and looks up: such a
    /// floor is worth a layer of its own.
    pub fn flats(&self, area: f64) -> Vec<f64> {
        let mut all: Vec<(f64, f64)> = Vec::new();
        for t in &self.triangles {
            let [a, b] = lower_and_upper(t);
            if b.z - a.z > 1e-6 {
                continue;
            }
            // Those that look down lie under something.
            let n = (t[1] - t[0]).cross(t[2] - t[0]);
            if n.z > 0.0 {
                all.push((a.z, 0.5 * n.z));
            }
        }
        all.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut out: Vec<(f64, f64)> = Vec::new();
        for (z, own) in all {
            match out.last_mut().filter(|o| (o.0 - z).abs() < 1e-5) {
                Some(o) => o.1 += own,
                None => out.push((z, own)),
            }
        }
        out.into_iter()
            .filter(|o| o.1 > area)
            .map(|o| o.0)
            .collect()
    }
}

/// A cutter over a part: what it leaves, what it keeps away from, and how deep
/// it goes where nothing is below it.
#[derive(Clone, Copy, Debug)]
pub struct Over<'a> {
    pub skin: &'a Skin,
    pub cutter: Cutter,
    /// Left standing on all sides, mm.
    pub left: f64,
    /// Faces nothing may come nearer to than so much.
    pub away: Option<(&'a Skin, f64)>,
    pub lowest: f64,
}

impl Over<'_> {
    /// The lowest the tip may be at `x`.
    pub fn tip(&self, x: DVec2) -> f64 {
        let on = |skin: &Skin, by: f64| {
            let rest = skin.rest(x, &self.cutter.grown(by));
            rest.map_or(f64::NEG_INFINITY, |r| r.tip + by)
        };
        let far = self.away.map_or(f64::NEG_INFINITY, |(s, by)| on(s, by));
        on(self.skin, self.left).max(far).max(self.lowest)
    }
}
