// SPDX-License-Identifier: AGPL-3.0-or-later
//! Interior grid points of doubly curved and spline faces.

use super::*;

/// Distance from `q` to the segment `a b` in space.
fn segment_distance3(q: DVec3, a: DVec3, b: DVec3) -> f64 {
    let ab = b - a;
    let t = if ab.length_squared() > 0.0 {
        ((q - a).dot(ab) / ab.length_squared()).clamp(0.0, 1.0)
    } else {
        0.0
    };
    q.distance(a + ab * t)
}

impl Strips {
    pub(super) fn new(rings: &[Vec<(DVec2, DVec3)>]) -> Strips {
        let segs: Vec<(DVec2, DVec2)> = rings
            .iter()
            .flat_map(|l| (0..l.len()).map(move |k| (l[k].0, l[(k + 1) % l.len()].0)))
            .collect();
        let (lo, hi) = segs
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), s| {
                (lo.min(s.0.y), hi.max(s.0.y))
            });
        let count = (segs.len() / 4).clamp(1, 4096);
        let h = ((hi - lo) / count as f64).max(1e-300);
        let mut strips = vec![Vec::new(); count];
        for &(a, b) in &segs {
            let k0 = (((a.y.min(b.y) - lo) / h).floor() as i64).clamp(0, count as i64 - 1);
            let k1 = (((a.y.max(b.y) - lo) / h).floor() as i64).clamp(0, count as i64 - 1);
            for k in k0..=k1 {
                strips[k as usize].push((a, b));
            }
        }
        Strips { lo, h, strips }
    }

    fn inside(&self, q: DVec2) -> bool {
        let k = ((q.y - self.lo) / self.h).floor();
        if !(k >= 0.0 && (k as usize) < self.strips.len()) {
            return false;
        }
        let mut inside = false;
        for &(a, b) in &self.strips[k as usize] {
            if (a.y > q.y) != (b.y > q.y) {
                let x = a.x + (q.y - a.y) / (b.y - a.y) * (b.x - a.x);
                if x > q.x {
                    inside = !inside;
                }
            }
        }
        inside
    }
}

impl Cells {
    pub(super) fn new(rings: &[Vec<(DVec2, DVec3)>], cell: f64) -> Cells {
        let segs: Vec<(DVec3, DVec3)> = rings
            .iter()
            .flat_map(|l| (0..l.len()).map(move |k| (l[k].1, l[(k + 1) % l.len()].1)))
            .collect();
        let key = |p: DVec3| {
            let c = (p / cell).floor();
            (c.x as i64, c.y as i64, c.z as i64)
        };
        let mut map: HashMap<(i64, i64, i64), Vec<usize>> = HashMap::new();
        for (i, &(a, b)) in segs.iter().enumerate() {
            // Pieces no longer than a cell: each touches the cells of its box.
            let n = ((a.distance(b) / cell).ceil() as usize).clamp(1, 1 << 16);
            for k in 0..n {
                let (p, q) = (
                    a.lerp(b, k as f64 / n as f64),
                    a.lerp(b, (k + 1) as f64 / n as f64),
                );
                let (lo, hi) = (key(p.min(q)), key(p.max(q)));
                for x in lo.0..=hi.0 {
                    for y in lo.1..=hi.1 {
                        for z in lo.2..=hi.2 {
                            let v = map.entry((x, y, z)).or_default();
                            if v.last() != Some(&i) {
                                v.push(i);
                            }
                        }
                    }
                }
            }
        }
        Cells { cell, map, segs }
    }

    fn near(&self, p: DVec3, r: f64) -> bool {
        let c = (p / self.cell).floor();
        let (cx, cy, cz) = (c.x as i64, c.y as i64, c.z as i64);
        for x in cx - 1..=cx + 1 {
            for y in cy - 1..=cy + 1 {
                for z in cz - 1..=cz + 1 {
                    if let Some(v) = self.map.get(&(x, y, z)) {
                        for &i in v {
                            let (a, b) = self.segs[i];
                            if segment_distance3(p, a, b) < r {
                                return true;
                            }
                        }
                    }
                }
            }
        }
        false
    }
}

/// Interior grid points of a torus face in its parameter plane, one segment
/// angle apart, inside the face and not closer than half a cell to its
/// boundary.
pub(super) fn torus_grid(
    surface: &Surface,
    rings: &[Vec<(DVec2, DVec3)>],
    steps: Steps,
) -> Vec<DVec2> {
    let [along, step] = [steps.u, steps.v].map(|n| TAU / n as f64);
    // With steps of their own the cells round the axis can be the smaller
    // ones.
    let (minor, round) = match surface {
        Surface::Torus(t) => (t.minor, t.major),
        Surface::Sphere(s) => (s.radius, s.radius),
        _ => return Vec::new(),
    };
    let all: Vec<DVec2> = rings.iter().flatten().map(|q| q.0).collect();
    let (mut lo, mut hi) = (all[0], all[0]);
    for &q in &all {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let strips = Strips::new(rings);
    let gap = match steps.u == steps.v {
        true => 0.5 * step * minor,
        false => 0.5 * (step * minor).min(along * round),
    };
    let cells = Cells::new(rings, gap);
    let mut out = Vec::new();
    let mut j = (lo.y / step).floor() as i64 + 1;
    while (j as f64) * step < hi.y {
        let v = j as f64 * step;
        let mut i = (lo.x / along).floor() as i64 + 1;
        while (i as f64) * along < hi.x {
            let q = DVec2::new(i as f64 * along, v);
            if strips.inside(q) && !cells.near(surface.eval(q), gap) {
                out.push(q);
            }
            i += 1;
        }
        j += 1;
    }
    out
}

/// Interior grid points of a B-spline face: `2·degree` pieces in each
/// direction, and at least one on every knot span (at most `segments` lines;
/// a surface fitted with many spans bends little on each of them), the
/// points inside the face and not closer than a third of a cell to its
/// boundary. They put vertices on every polynomial piece, so the chord
/// refinement starts from triangles no larger than a span.
pub(super) fn bspline_grid(
    surface: &Surface,
    b: &crate::bspline::BsplineSurface,
    rings: &[Vec<(DVec2, DVec3)>],
    steps: Steps,
) -> Vec<DVec2> {
    let all: Vec<DVec2> = rings.iter().flatten().map(|q| q.0).collect();
    if all.is_empty() {
        return Vec::new();
    }
    let (mut lo, mut hi) = (all[0], all[0]);
    for &q in &all {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let lines = |dir: usize, lo: f64, hi: f64| -> Vec<f64> {
        let br = b.breaks(dir);
        let pieces = (2 * b.degree()[dir].max(1)).div_ceil(br.len().max(2) - 1);
        let mut out = Vec::new();
        for w in br.windows(2) {
            for k in 0..pieces {
                out.push(w[0] + (w[1] - w[0]) * k as f64 / pieces as f64);
            }
        }
        out.push(*br.last().unwrap_or(&hi));
        out.retain(|&t| t > lo && t < hi);
        let cap = steps.u.max(2);
        if out.len() > cap {
            let step = out.len() as f64 / cap as f64;
            out = (0..cap).map(|k| out[(k as f64 * step) as usize]).collect();
        }
        out
    };
    let (us, vs) = (lines(0, lo.x, hi.x), lines(1, lo.y, hi.y));
    if us.is_empty() || vs.is_empty() {
        return Vec::new();
    }
    // A third of the smallest cell, measured in space at the face's centre.
    let [su, sv] = b.d1((lo + hi) / 2.0);
    let du = (hi.x - lo.x) / (us.len() + 1) as f64;
    let dv = (hi.y - lo.y) / (vs.len() + 1) as f64;
    let gap = (su.length() * du).min(sv.length() * dv) / 3.0;
    if !gap.is_finite() || gap <= tol::LINEAR {
        return Vec::new();
    }
    let strips = Strips::new(rings);
    let cells = Cells::new(rings, gap);
    let mut out = Vec::new();
    for &v in &vs {
        for &u in &us {
            let q = DVec2::new(u, v);
            if strips.inside(q) && !cells.near(surface.eval(q), gap) {
                out.push(q);
            }
        }
    }
    out
}

/// Interior grid points of a sphere face (a latitude / longitude grid of the
/// sphere's frame, about one segment apart on the sphere), as positions of the
/// stereographic chart, inside the face and not closer than half a cell to
/// its boundary.
pub(super) fn sphere_grid(
    chart: &Chart,
    sphere: &Sphere,
    rings: &[Vec<(DVec2, DVec3)>],
    steps: Steps,
) -> Vec<DVec2> {
    let step = TAU / steps.v as f64;
    let gap = 0.5 * step * sphere.radius;
    let strips = Strips::new(rings);
    let cells = Cells::new(rings, gap);
    let surface = Surface::Sphere(*sphere);
    let mut out = Vec::new();
    let rows = (PI / step).ceil() as i64;
    for j in 1..rows {
        let v = -FRAC_PI_2 + j as f64 * PI / rows as f64;
        let du = (step / v.cos().abs().max(1e-3)).min(FRAC_PI_4);
        let cols = (TAU / du).ceil() as i64;
        for i in 0..cols {
            let u = i as f64 * TAU / cols as f64;
            let p = surface.eval(DVec2::new(u, v));
            let w = chart.project(p);
            if w.is_finite() && strips.inside(w) && !cells.near(p, gap) {
                out.push(w);
            }
        }
    }
    out
}
