// SPDX-License-Identifier: AGPL-3.0-or-later
//! The closest point of a B-spline surface: seeds near the point, then a
//! safeguarded Newton search from each.

use super::*;
use std::cell::Cell;

impl BsplineSurface {
    /// The parameters of the point of the surface closest to `p` (for a
    /// point on the surface this inverts [`BsplineSurface::eval`]). The
    /// result may lie in the extension of a clamped direction; periodic
    /// parameters are wrapped into the domain.
    ///
    /// The nearest points of a grid fixed at construction (every knot span
    /// sampled) seed a safeguarded Newton iteration on the squared distance
    /// (Gauss–Newton where the Hessian is not positive definite, a
    /// one-dimensional step along a bound it presses against, halved steps
    /// while the distance grows); the best of the four nearest seeds wins.
    ///
    /// The search covers the extension past the domain too. Between answers
    /// about equally near ([`TWIN`]) the one inside the domain wins:
    /// the wide foot of a thread runs, extended, onto its own next turn, and
    /// a point of one turn's edge must not get the parameters of the other.
    /// Where the four nearest seeds all lie on one turn and lead to its
    /// extension, or to no point of the surface, the other places the seeds
    /// come near `p` are searched as well ([`Self::other_basins`]), and so
    /// are the sharp bends near it ([`Self::on_bends`]). Near a pole the
    /// seeds beside it are searched too ([`Self::beside_a_pole`]).
    pub fn project(&self, p: DVec3) -> DVec2 {
        let best4 = self.nearest_seeds(p);
        let strayed = Cell::new(false);
        // (distance, how far outside the domain, parameters)
        let mut best = (f64::INFINITY, f64::INFINITY, best4[0].1);
        let search = |best: &mut (f64, f64, DVec2), seed: DVec2| {
            let known = best.0.is_finite().then_some(best.2);
            // Mostly the seeds lead to the same point: nothing new then.
            let Some((mut uv, mut at)) = self.newton(p, seed, known, self.cache.extend) else {
                return;
            };
            // On what runs back over the surface: from its end once more.
            if !self.is_carried_on(uv) {
                strayed.set(true);
                let end = self.within_past(uv);
                match self.newton(p, end, known, self.cache.past) {
                    Some(found) => (uv, at) = found,
                    None => return,
                }
            }
            let d = at.distance(p);
            let out = self.outside(uv);
            let better = if (d - best.0).abs() <= TWIN && out != best.1 {
                out < best.1
            } else {
                d < best.0
            };
            if better {
                *best = (d, out, uv);
            }
        };
        for &(d, seed) in &best4 {
            if d.is_finite() {
                search(&mut best, seed);
            }
        }
        if strayed.get() {
            let of_surface = |uv: DVec2, _: DVec3| self.is_carried_on(uv);
            for seed in self.nearest_seeds_where(p, of_surface) {
                search(&mut best, seed);
            }
        }
        // A point a little off the surface found its own turn: another one is
        // at least a good part of the seeds' spacing away.
        if best.1 > 0.0 || best.0 > 0.05 * self.cache.cell {
            for seed in self.other_basins(p, best.0, &best4) {
                search(&mut best, seed);
            }
        }
        if best.1 > 0.0 || best.0 > tol::LINEAR {
            for seed in self.beside_a_pole(p, &best4) {
                search(&mut best, seed);
            }
        }
        if best.0 > tol::LINEAR && !self.cache.near.bends.is_empty() {
            for seed in self.on_bends(p, best.0, best.2) {
                search(&mut best, seed);
            }
        }
        self.params(best.2)
    }

    /// The four seeds nearest to `p` that are not the pole, where several of
    /// the nearest seeds `known` are one: a whole row of the parameters is
    /// one point there, and all four can be it. None of them knows which way
    /// round `p` lies, and the search from them ended at the pole or past it,
    /// a good part of a seed's cell from the closest point.
    fn beside_a_pole(&self, p: DVec3, known: &[(f64, DVec2); 4]) -> Vec<DVec2> {
        let one = |w: &[(f64, DVec2)]| {
            // Squared distances, sorted: one point is nearly one distance.
            let alike = w[1].0 - w[0].0 <= 1e-6 * w[1].0 + tol::LINEAR * tol::LINEAR;
            let ends = || [self.eval(w[0].1), self.eval(w[1].1)];
            let [a, b] = (w[1].0.is_finite() && alike).then(ends)?;
            (a.distance(b) <= tol::LINEAR).then_some(a)
        };
        let Some(pole) = known.windows(2).find_map(one) else {
            return Vec::new();
        };
        self.nearest_seeds_where(p, |_, q| q.distance(pole) > tol::LINEAR)
    }

    /// The four seeds nearest to `p` among those `taken`.
    fn nearest_seeds_where(&self, p: DVec3, taken: impl Fn(DVec2, DVec3) -> bool) -> Vec<DVec2> {
        let p = self.cache.home(p);
        let near = &self.cache.near;
        let mut out = [(f64::INFINITY, DVec2::ZERO); 4];
        for g in &near.groups {
            let gap = (g.0.distance(p) - g.1).max(0.0) * (1.0 - 1e-9);
            if gap * gap > out[3].0 {
                continue;
            }
            for i in g.2..g.3 {
                let q = near.seeds[i];
                let d = q.distance_squared(p);
                if d < out[3].0 {
                    let uv = near.uv(i);
                    if taken(uv, self.cache.here(q)) {
                        out[3] = (d, uv);
                        out.sort_by(|a, b| a.0.total_cmp(&b.0));
                    }
                }
            }
        }
        let found = out.into_iter().filter(|x| x.0.is_finite());
        found.map(|x| x.1).collect()
    }

    /// Seeds besides `known` where the surface may come nearer to `p` than
    /// `within`: nearer than their neighbours on the seed grid, and no
    /// farther than `within` and half the grid's widest cell; the nearest
    /// four.
    fn other_basins(&self, p: DVec3, within: f64, known: &[(f64, DVec2); 4]) -> Vec<DVec2> {
        let p = self.cache.home(p);
        let near = &self.cache.near;
        let (seeds, columns) = (&near.seeds, near.columns());
        let reach = within + self.cache.cell;
        let mut out: Vec<(f64, DVec2)> = Vec::new();
        for g in &near.groups {
            if g.0.distance(p) - g.1 > reach {
                continue;
            }
            for i in g.2..g.3 {
                let d = seeds[i].distance_squared(p);
                if d > reach * reach {
                    continue;
                }
                let uv = near.uv(i);
                if known.iter().any(|k| k.1 == uv) {
                    continue;
                }
                // Ties go to the earlier seed.
                let nearer = |j: usize| (seeds[j].distance_squared(p), j) < (d, i);
                let column = i % columns;
                let covered = (column > 0 && nearer(i - 1))
                    || (column + 1 < columns && nearer(i + 1))
                    || (i >= columns && nearer(i - columns))
                    || (i + columns < seeds.len() && nearer(i + columns));
                if !covered {
                    out.push((d, uv));
                }
            }
        }
        out.sort_by(|a, b| a.0.total_cmp(&b.0));
        out.truncate(4);
        out.into_iter().map(|x| x.1).collect()
    }

    /// `uv` moved to where the surface or what carries it on is, off what runs
    /// back over it past that.
    fn within_past(&self, uv: DVec2) -> DVec2 {
        let d = self.domain();
        let of = |k: usize| {
            let e = self.cache.past[k];
            match self.periodic[k] {
                true => uv[k],
                false => uv[k].clamp(d[k][0] - e, d[k][1] + e),
            }
        };
        DVec2::new(of(0), of(1))
    }

    fn is_carried_on(&self, uv: DVec2) -> bool {
        self.within_past(uv) == uv
    }

    /// About how far `uv` lies outside the domain (mm, from the speed
    /// bounds); 0 up to the tolerance.
    fn outside(&self, uv: DVec2) -> f64 {
        let d = self.domain();
        let past = |k: usize| {
            if self.periodic[k] {
                0.0
            } else {
                (d[k][0] - uv[k]).max(uv[k] - d[k][1]).max(0.0) * self.cache.speed[k]
            }
        };
        let far = past(0).max(past(1));
        if far <= 10.0 * tol::LINEAR {
            0.0
        } else {
            far
        }
    }

    /// The parameters of `p` searched from `seed` alone, when that finds a
    /// point of the surface within `within` of it: for a run of places on the
    /// surface, each near the one before.
    pub fn project_from(&self, p: DVec3, seed: DVec2, within: f64) -> Option<DVec2> {
        let (uv, at) = self.newton(p, seed, None, self.cache.extend)?;
        (at.distance(p) <= within && self.is_carried_on(uv)).then(|| self.params(uv))
    }

    /// The point of the sides of the parameter rectangle (the non-periodic
    /// directions') nearest to `p`, each side searched from `seed` by a
    /// damped Gauss–Newton run along it: its parameters and distance.
    /// Sides surely farther from `p` than `within` are left out: `None`
    /// when all are, and for a surface periodic both ways.
    pub fn nearest_side_within(&self, p: DVec3, seed: DVec2, within: f64) -> Option<(DVec2, f64)> {
        let d = self.domain();
        let mut best: Option<(DVec2, f64)> = None;
        for fixed_dir in 0..2 {
            if self.periodic[fixed_dir] {
                continue;
            }
            let run = 1 - fixed_dir;
            let [lo, hi] = d[run];
            for (end, fixed) in d[fixed_dir].into_iter().enumerate() {
                if self.side_beyond(fixed_dir, end, p, within) {
                    continue;
                }
                let at = |t: f64| {
                    let mut uv = DVec2::ZERO;
                    uv[fixed_dir] = fixed;
                    uv[run] = t;
                    uv
                };
                // A step this short is rounding, and so is what it changes.
                let still = STILL * (1.0 + (hi - lo));
                let mut t = seed[run].clamp(lo, hi);
                let mut here = self.ders(at(t));
                let mut f = here[0].distance_squared(p);
                for _ in 0..40 {
                    let g = here[1 + run];
                    let den = g.dot(g);
                    if den <= 0.0 {
                        break;
                    }
                    let step = -(here[0] - p).dot(g) / den;
                    if step.abs() <= still {
                        break;
                    }
                    let mut h = 1.0;
                    let mut next = (t + step).clamp(lo, hi);
                    let mut there = self.ders(at(next));
                    let mut fnext = there[0].distance_squared(p);
                    while fnext > f && h > 1e-4 {
                        h *= 0.5;
                        next = (t + step * h).clamp(lo, hi);
                        there = self.ders(at(next));
                        fnext = there[0].distance_squared(p);
                    }
                    if fnext > f {
                        break;
                    }
                    let moved = (next - t).abs();
                    (t, here, f) = (next, there, fnext);
                    if moved <= still {
                        break;
                    }
                }
                let dist = f.sqrt();
                if best.map_or(true, |(_, b)| dist < b) {
                    best = Some((at(t), dist));
                }
            }
        }
        best
    }

    /// The four seeds nearest to `p`, nearest first (ties: the earlier
    /// seed first), the same as scanning every seed: runs of seeds whose
    /// bounding sphere lies farther than the fourth nearest seed already
    /// known are skipped.
    pub(crate) fn nearest_seeds(&self, p: DVec3) -> [(f64, DVec2); 4] {
        let p = self.cache.home(p);
        let near = &self.cache.near;
        let groups = &near.groups;
        let insert = |best4: &mut [(f64, DVec2); 4], from: usize, to: usize| {
            for (k, q) in near.seeds[from..to].iter().enumerate() {
                let d = q.distance_squared(p);
                if d < best4[3].0 {
                    best4[3] = (d, near.uv(from + k));
                    let mut k = 3;
                    while k > 0 && best4[k].0 < best4[k - 1].0 {
                        best4.swap(k, k - 1);
                        k -= 1;
                    }
                }
            }
        };
        let mut best4: [(f64, DVec2); 4] = [(f64::INFINITY, DVec2::ZERO); 4];
        if groups.len() <= 1 {
            insert(&mut best4, 0, near.seeds.len());
            return best4;
        }
        // A bound from the run with the nearest centre: its fourth nearest
        // seed is no nearer than the fourth nearest of all.
        let mut bound = f64::INFINITY;
        if let Some(g) = groups
            .iter()
            .min_by(|a, b| a.0.distance_squared(p).total_cmp(&b.0.distance_squared(p)))
        {
            let mut first = [(f64::INFINITY, DVec2::ZERO); 4];
            insert(&mut first, g.2, g.3);
            bound = first[3].0;
        }
        for g in groups {
            // The nearest a seed of the run can be, rounded down a little
            // so that rounding never skips a seed the full scan would take.
            let gap = (g.0.distance(p) - g.1).max(0.0) * (1.0 - 1e-9);
            if gap * gap > bound.min(best4[3].0) {
                continue;
            }
            insert(&mut best4, g.2, g.3);
        }
        best4
    }

    /// The safeguarded Newton iteration of [`BsplineSurface::project`].
    /// The parameters it ends at and the point there; `None` once it comes to
    /// `known`, where an earlier search ended (from so near the last steps
    /// lead there too).
    /// It stays in the domain grown by `past`.
    fn newton(
        &self,
        p: DVec3,
        seed: DVec2,
        known: Option<DVec2>,
        past: [f64; 2],
    ) -> Option<(DVec2, DVec3)> {
        let d = self.domain();
        let bound = |k: usize| {
            if self.periodic[k] {
                [f64::NEG_INFINITY, f64::INFINITY]
            } else {
                [d[k][0] - past[k], d[k][1] + past[k]]
            }
        };
        let (bu, bv) = (bound(0), bound(1));
        let clamp = |uv: DVec2| DVec2::new(uv.x.clamp(bu[0], bu[1]), uv.y.clamp(bv[0], bv[1]));
        let scale = DVec2::new(d[0][1] - d[0][0], d[1][1] - d[1][0]);
        let mut uv = seed;
        // The derivatives come with the point: a step that is taken, as
        // nearly all are, needs no second evaluation where it ends.
        let mut here = self.ders2(uv);
        let mut f = here[0].distance_squared(p);
        for _ in 0..60 {
            let [s, su, sv, suu, suv, svv] = here;
            let r = s - p;
            let g = DVec2::new(su.dot(r), sv.dot(r));
            let (a0, b0, c0) = (su.dot(su), su.dot(sv), sv.dot(sv));
            let (a1, b1, c1) = (a0 + suu.dot(r), b0 + suv.dot(r), c0 + svv.dot(r));
            let (a, b, c) = if a1 > 0.0 && a1 * c1 - b1 * b1 > 0.0 {
                (a1, b1, c1)
            } else {
                (a0, b0, c0)
            };
            let fix_u = (uv.x <= bu[0] && g.x > 0.0) || (uv.x >= bu[1] && g.x < 0.0);
            let fix_v = (uv.y <= bv[0] && g.y > 0.0) || (uv.y >= bv[1] && g.y < 0.0);
            let step = match (fix_u, fix_v) {
                (true, true) => break,
                (true, false) if c > 0.0 => DVec2::new(0.0, -g.y / c),
                (false, true) if a > 0.0 => DVec2::new(-g.x / a, 0.0),
                (false, false) => {
                    let det = a * c - b * b;
                    if det > 1e-14 * a * c && det > 0.0 {
                        DVec2::new(-(c * g.x - b * g.y) / det, -(a * g.y - b * g.x) / det)
                    } else if a + c > 0.0 {
                        -g / (a + c)
                    } else {
                        break;
                    }
                }
                _ => break,
            };
            if !step.is_finite() {
                break;
            }
            // At a pole the surface goes nowhere along the row, and the step
            // that way is rounding over rounding: it ran some 1e12 turns off,
            // where a parameter tells no places apart any more.
            let round = |k: usize, by: f64| match self.periodic[k] {
                true if by.abs() > 0.5 * scale[k] => 0.0,
                _ => by,
            };
            let step = DVec2::new(round(0, step.x), round(1, step.y));
            let mut h = 1.0;
            let mut next = clamp(uv + step);
            let mut at = self.ders2(next);
            let mut fnext = at[0].distance_squared(p);
            let mut halvings = 0;
            while fnext > f * (1.0 + 1e-12) + 1e-300 && halvings < 12 {
                h *= 0.5;
                next = clamp(uv + step * h);
                at = self.ders2(next);
                fnext = at[0].distance_squared(p);
                halvings += 1;
            }
            if fnext > f * (1.0 + 1e-12) + 1e-300 {
                break;
            }
            let moved = (next - uv).abs();
            uv = next;
            f = fnext;
            here = at;
            if known.is_some_and(|k| {
                let off = (uv - k).abs();
                off.x <= SAME * scale.x && off.y <= SAME * scale.y
            }) {
                return None;
            }
            // Rounding keeps the last steps near 1e-15: asking for less than
            // this ran the iteration to its limit at many points.
            if moved.x <= STILL * (1.0 + scale.x) && moved.y <= STILL * (1.0 + scale.y) {
                break;
            }
        }
        Some((uv, here[0]))
    }
}
