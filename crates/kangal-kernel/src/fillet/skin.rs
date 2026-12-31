// SPDX-License-Identifier: AGPL-3.0-or-later
//! The B-spline surface through the sections of a fillet or chamfer along
//! an open or a closed path, refined until it is right between them too
//! (docs/design/fillet-general.md §2, fillet-options.md §2).

use super::fit::no_ball;
use super::general::{GeneralError, FIT};
use super::profile::Profile;
use crate::bspline::{Bspline, BsplineCurve, BsplineSurface};
use glam::{DVec2, DVec3};
use std::collections::BTreeMap;

/// Most sections along one path.
const MAX_SECTIONS: usize = 4_000;

/// A fitted surface with the sections it was fitted through: `u` along the
/// path, `v` in `[0, 1]` across it.
pub(super) struct Skin {
    /// Path parameter, section and surface parameter of every sample.
    pub s: Vec<f64>,
    pub profiles: Vec<Profile>,
    /// One more than the samples when the path is closed: the period.
    pub u: Vec<f64>,
    pub surface: BsplineSurface,
    /// The contacts on side 0 and on side 1.
    pub rows: [BsplineCurve; 2],
}

impl Skin {
    /// The surface parameter of path parameter `s` (between two samples, in
    /// proportion).
    pub fn u_at(&self, s: f64) -> f64 {
        let i = self
            .s
            .partition_point(|x| *x <= s)
            .clamp(1, self.s.len() - 1);
        let f = (s - self.s[i - 1]) / (self.s[i] - self.s[i - 1]);
        self.u[i - 1] + f * (self.u[i] - self.u[i - 1])
    }

    /// The path parameter at surface parameter `u`, as [`Skin::u_at`].
    pub fn s_at(&self, u: f64) -> f64 {
        let i = self
            .u
            .partition_point(|x| *x <= u)
            .clamp(1, self.s.len() - 1);
        let f = (u - self.u[i - 1]) / (self.u[i] - self.u[i - 1]);
        self.s[i - 1] + f * (self.s[i] - self.s[i - 1])
    }

    /// The parameter range along the path.
    pub fn range(&self) -> [f64; 2] {
        [self.u[0], self.u[self.u.len() - 1]]
    }
}

/// The surface through the sections `make` gives at the increasing path
/// parameters `s` and as many between them as it takes. With `period` the
/// path closes after it. `many`: finding a section is worth a thread's work.
pub(super) fn skin(
    make: &(dyn Fn(f64) -> Option<Profile> + Sync),
    s: Vec<f64>,
    period: Option<f64>,
    many: bool,
) -> Result<Skin, GeneralError> {
    fitted(make, s, period, many, false)
}

/// [`skin`] along an open path between two others: it leaves and reaches its
/// ends in the direction the sections themselves go there, so that the skin
/// which goes on from an end has the same tangent planes along it.
pub(super) fn skin_between(
    make: &(dyn Fn(f64) -> Option<Profile> + Sync),
    s: Vec<f64>,
    many: bool,
) -> Result<Skin, GeneralError> {
    fitted(make, s, None, many, true)
}

fn fitted(
    make: &(dyn Fn(f64) -> Option<Profile> + Sync),
    mut s: Vec<f64>,
    period: Option<f64>,
    many: bool,
    clamped: bool,
) -> Result<Skin, GeneralError> {
    let un = GeneralError::Unsupported;
    // Every section is found once: one that shows the surface off becomes
    // a sample.
    let mut known: BTreeMap<u64, Profile> = BTreeMap::new();
    let mut at = |list: &[f64]| -> Result<Vec<Profile>, GeneralError> {
        let new: Vec<f64> = list
            .iter()
            .copied()
            .filter(|x| !known.contains_key(&x.to_bits()))
            .collect();
        let found = crate::parallel::map_if(many, new.len(), |i| make(new[i]));
        for (x, p) in new.iter().zip(found) {
            known.insert(x.to_bits(), p.ok_or_else(no_ball)?);
        }
        Ok(list.iter().map(|x| known[&x.to_bits()]).collect())
    };
    let ends = if clamped {
        let n = s.len();
        let first = leaving(&mut at, s[0], s[1] - s[0])?;
        let last = leaving(&mut at, s[n - 1], s[n - 2] - s[n - 1])?;
        Some([first, last])
    } else {
        None
    };
    let mut profiles = at(&s)?;
    loop {
        let mut u = vec![0.0];
        let next = |i: usize| (i < s.len()).then_some(i).or(period.map(|_| 0));
        for i in 1..=s.len() {
            let Some(j) = next(i) else { break };
            let (a, b) = (&profiles[i - 1].sec.pts, &profiles[j].sec.pts);
            let d = ((a[0] + a[2]) - (b[0] + b[2])).length() / 2.0;
            u.push(u[i - 1] + d.max(1e-9));
        }
        let (surface, rows) = through(&profiles, &u, period.is_some(), ends.as_ref())
            .ok_or(un("the fillet surface could not be made"))?;
        let mids: Vec<f64> = (0..u.len() - 1)
            .map(|i| {
                let end = s.get(i + 1).copied();
                0.5 * (s[i] + end.unwrap_or(s[0] + period.unwrap_or(0.0)))
            })
            .collect();
        let checks = at(&mids)?;
        let right = crate::parallel::map_if(many, mids.len(), |i| {
            let p = &checks[i];
            let across: &[f64] = if p.rows().len() > 3 {
                &[0.25, 0.5, 0.75]
            } else {
                &[0.5]
            };
            let (u0, u1) = (u[i], u[i + 1]);
            [(0, 0), (1, 2)]
                .iter()
                .all(|&(r, k)| passes(&|x| rows[r].eval(x), p.sec.pts[k], u0, u1))
                && across.iter().all(|&v| {
                    let line = |x: f64| surface.eval(DVec2::new(x, v));
                    passes(&line, p.eval(v), u0, u1)
                })
        });
        let insert: Vec<usize> = (0..mids.len()).filter(|&i| !right[i]).collect();
        if insert.is_empty() {
            return Ok(Skin {
                s,
                profiles,
                u,
                surface,
                rows,
            });
        }
        if s.len() + insert.len() > MAX_SECTIONS {
            return Err(un(
                "the fillet surface could not be fitted to the tolerance",
            ));
        }
        for (n, i) in insert.into_iter().enumerate() {
            s.insert(i + 1 + n, mids[i]);
            profiles.insert(i + 1 + n, checks[i]);
        }
    }
}

/// The derivative of every row of a section (its point times the weight, and
/// the weight) along the skin at its end.
type Leaving = Vec<(DVec3, f64)>;

/// How the sections change at path parameter `s`, seen from one side only:
/// `step` reaches to the next section there. Per unit of the skin's own
/// parameter, which grows as the middle of the contacts moves.
fn leaving(
    at: &mut dyn FnMut(&[f64]) -> Result<Vec<Profile>, GeneralError>,
    s: f64,
    step: f64,
) -> Result<Leaving, GeneralError> {
    // One-sided differences of the fourth order.
    const PARTS: [f64; 5] = [-25.0 / 12.0, 4.0, -3.0, 4.0 / 3.0, -0.25];
    let h = 0.02 * step;
    let places = [0.0, 1.0, 2.0, 3.0, 4.0].map(|i| s + h * i);
    let near = at(&places)?;
    let rate = |f: &dyn Fn(&Profile) -> DVec3| {
        let sum = near.iter().zip(PARTS).map(|(p, c)| f(p) * c);
        sum.fold(DVec3::ZERO, |a, b| a + b) / h
    };
    let mid = rate(&|p| 0.5 * (p.sec.pts[0] + p.sec.pts[2]));
    let speed = mid.length();
    if speed <= 1e-9 {
        return Err(no_ball());
    }
    Ok((0..near[0].rows().len())
        .map(|j| {
            let point = rate(&|p| p.rows()[j].0 * p.rows()[j].1);
            let weight = rate(&|p| DVec3::new(p.rows()[j].1, 0.0, 0.0)).x;
            (point / speed, weight / speed)
        })
        .collect())
}

/// The surface through `profiles` at parameters `u` and its first and last
/// row, the contacts; `ends`: how it leaves and reaches its ends.
fn through(
    profiles: &[Profile],
    u: &[f64],
    closed: bool,
    ends: Option<&[Leaving; 2]>,
) -> Option<(BsplineSurface, [BsplineCurve; 2])> {
    let row = |f: &dyn Fn(&Profile) -> DVec3, way: &dyn Fn(&Leaving) -> DVec3| {
        let pts: Vec<DVec3> = profiles.iter().map(f).collect();
        match ends {
            Some(ends) => Bspline::interpolate_clamped(&pts, u, [way(&ends[0]), way(&ends[1])]),
            None => Bspline::interpolate_at(&pts, u, 3, closed),
        }
        .ok()
    };
    let across = profiles[0].rows().len();
    // Homogeneous rows, and the weights of the inner ones.
    let rows: Vec<BsplineCurve> = (0..across)
        .map(|j| row(&|p| p.rows()[j].0 * p.rows()[j].1, &|e| e[j].0))
        .collect::<Option<_>>()?;
    let plain = across > 3;
    let weights: Vec<Option<BsplineCurve>> = (0..across)
        .map(|j| {
            if plain || j == 0 || j == across - 1 {
                return Some(None);
            }
            row(&|p| DVec3::new(p.rows()[j].1, 0.0, 0.0), &|e| {
                DVec3::new(e[j].1, 0.0, 0.0)
            })
            .map(Some)
        })
        .collect::<Option<_>>()?;
    let knots = rows[0].knots();
    let others = rows.iter().chain(weights.iter().flatten());
    if others.into_iter().any(|x| x.knots() != knots) {
        return None;
    }
    let n = rows[0].points().len();
    let mut points = Vec::with_capacity(across * n);
    let mut heavy = Vec::with_capacity(across * n);
    for i in 0..n {
        for (r, w) in rows.iter().zip(&weights) {
            let w = w.as_ref().map_or(1.0, |w| w.points()[i].x);
            if w <= 0.0 {
                return None;
            }
            points.push(r.points()[i] / w);
            heavy.push(w);
        }
    }
    let bezier = |end: f64| vec![end; across];
    let surface = BsplineSurface::new_periodic(
        [rows[0].degree(), across - 1],
        [knots.to_vec(), [bezier(0.0), bezier(1.0)].concat()],
        [n, across],
        points,
        (!plain).then_some(heavy),
        [closed, false],
    )
    .ok()?;
    let mut rows = rows;
    let last = rows.pop()?;
    Some((surface, [rows.swap_remove(0), last]))
}

/// Whether the curve `f` on `[u0, u1]`, a short piece, passes `p` within
/// [`FIT`]: sampled, then the place nearest to `p` is stepped to along the
/// chord there. Where that does not settle, a golden-section search does.
pub(super) fn passes(f: &dyn Fn(f64) -> DVec3, p: DVec3, u0: f64, u1: f64) -> bool {
    const N: usize = 16;
    let h = (u1 - u0) / N as f64;
    let looks: [DVec3; N + 1] =
        std::array::from_fn(|j| f(u0 + (u1 - u0) * j as f64 / N as f64) - p);
    let i = (0..=N)
        .min_by(|&a, &b| looks[a].length().total_cmp(&looks[b].length()))
        .unwrap_or(0);
    if looks[i].length() <= FIT {
        return true;
    }
    let near = u0 + h * i as f64;
    let (mut lo, mut hi) = ((near - h).max(u0), (near + h).min(u1));
    let (before, after) = (i.max(1) - 1, (i + 1).min(N));
    let along = (looks[after] - looks[before]) / (h * (after - before) as f64);
    let (mut u, mut off) = (near, looks[i]);
    for _ in 0..12 {
        let step = -off.dot(along) / along.length_squared();
        let next = (u + step).clamp(lo, hi);
        if !step.is_finite() || next == lo || next == hi {
            break;
        }
        (u, off) = (next, f(next) - p);
        if off.length() <= FIT {
            return true;
        }
        // Settled beside `p`, by more than the last steps can change.
        if step.abs() * along.length() <= 0.01 * FIT && off.length() > 1.5 * FIT {
            return false;
        }
    }
    let far = |u: f64| f(u).distance(p);
    let g = 0.5 * (5f64.sqrt() - 1.0);
    let (mut a, mut b) = (hi - g * (hi - lo), lo + g * (hi - lo));
    let (mut fa, mut fb) = (far(a), far(b));
    for _ in 0..60 {
        if fa.min(fb) <= FIT {
            return true;
        }
        if fa < fb {
            (hi, b, fb) = (b, a, fa);
            a = hi - g * (hi - lo);
            fa = far(a);
        } else {
            (lo, a, fa) = (a, b, fb);
            b = lo + g * (hi - lo);
            fb = far(b);
        }
    }
    far(0.5 * (lo + hi)) <= FIT
}
