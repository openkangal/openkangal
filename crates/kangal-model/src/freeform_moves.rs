// SPDX-License-Identifier: AGPL-3.0-or-later
//! How one edit moves the points of a control net
//! (docs/design/freeform-core.md §12).

use crate::body::Failure;
use crate::freeform::{CpAxis, CpEdit, CpLaw, CpMode, Mirror};
use glam::{DQuat, DVec3};

/// The two halves of a round of smoothing (Taubin 1995): the second undoes the
/// shrinking of the first. Waves of more than about fourteen points stay.
const SMOOTH: [f64; 2] = [0.6307, -0.6732];

/// Points further from their mean plane than this share of their own spread
/// (as variances) have no clear plane.
const CLEAR_PLANE: f64 = 0.5;

/// What an edit needs to know of the net besides its points (row by row,
/// `count[1]` per row).
pub(crate) struct Net<'a> {
    pub count: [usize; 2],
    /// Where along each direction the rows act most.
    pub places: [&'a [f64]; 2],
    /// The normal at a point of the net as it is.
    pub normal: &'a dyn Fn(usize, usize) -> DVec3,
}

/// The way from `p` straight onto the line through `ends`; none when the
/// ends meet.
fn onto_line(p: DVec3, [a, b]: [DVec3; 2]) -> DVec3 {
    let along = (b - a).normalize_or_zero();
    if along == DVec3::ZERO {
        return DVec3::ZERO;
    }
    a + along * (p - a).dot(along) - p
}

/// The share of the move a point `d` points away gets of a reach of `r`.
fn faded(law: CpLaw, d: u32, r: u32) -> f64 {
    if d == 0 {
        1.0
    } else if d >= r {
        0.0
    } else {
        law.weight(f64::from(d) / f64::from(r))
    }
}

/// The share of the move point `at` gets: the largest any picked point gives.
pub(crate) fn share(edit: &CpEdit, at: [u32; 2]) -> f64 {
    let (r, law) = (edit.radius, edit.law);
    let across = edit.across.map_or((r, law), |a| (a.radius, a.law));
    let one = |[u, v]: [u32; 2]| match edit.mode {
        CpMode::Smooth | CpMode::Between => f64::from(u8::from(u == 0 && v == 0)),
        // A whole row is laid straight: the reach counts rows.
        CpMode::StraightU if edit.apart => faded(across.1, v, across.0),
        CpMode::StraightU => faded(law, v, r),
        CpMode::StraightV => faded(law, u, r),
        _ if edit.apart => faded(law, u, r) * faded(across.1, v, across.0),
        _ => faded(law, u.max(v), r),
    };
    edit.picks().map(|b| one(b.away(at))).fold(0.0, f64::max)
}

/// The mean plane of `points`: a point and the unit normal.
fn mean_plane(points: &[DVec3]) -> Result<(DVec3, DVec3), Failure> {
    if points.len() < 3 {
        return Err("err_ff_cp_flat_few".into());
    }
    let middle = points.iter().copied().sum::<DVec3>() / points.len() as f64;
    let mut m = [[0.0; 3]; 3];
    for p in points {
        let d = (*p - middle).to_array();
        for (row, a) in m.iter_mut().zip(d) {
            for (x, b) in row.iter_mut().zip(d) {
                *x += a * b;
            }
        }
    }
    let [(low, normal), (mid, _), (high, _)] = crate::reference::symmetric_eigen(m);
    if mid <= 1e-12 * high {
        return Err("err_ff_cp_flat_few".into());
    }
    if low > CLEAR_PLANE * mid {
        return Err("err_ff_cp_flat_unclear".into());
    }
    Ok((middle, normal))
}

/// `points` smoothed `rounds` times where `free`; all others stay and act as
/// neighbours. The neighbours of a point weigh by one over their distance, so an
/// unevenly spaced straight row stays where it is.
fn smoothed(points: &[DVec3], count: [usize; 2], free: &[bool], rounds: u32) -> Vec<DVec3> {
    let [n, m] = count;
    let toward = |now: &[DVec3], k: usize, a: usize, b: usize| {
        let (p, p0, p1) = (now[k], now[a], now[b]);
        let (da, db) = (p.distance(p0), p.distance(p1));
        if da <= 0.0 || db <= 0.0 {
            return DVec3::ZERO;
        }
        ((p0 - p) / da + (p1 - p) / db) / (1.0 / da + 1.0 / db)
    };
    let mut now = points.to_vec();
    for _ in 0..rounds {
        for share in SMOOTH {
            let before = now.clone();
            for i in 0..n {
                for j in 0..m {
                    let k = i * m + j;
                    if !free[k] {
                        continue;
                    }
                    let u = (i > 0 && i + 1 < n).then(|| toward(&before, k, k - m, k + m));
                    let v = (j > 0 && j + 1 < m).then(|| toward(&before, k, k - 1, k + 1));
                    // On a border only along it.
                    let step = match (u, v) {
                        (Some(u), Some(v)) => 0.5 * (u + v),
                        (Some(s), None) | (None, Some(s)) => s,
                        (None, None) => DVec3::ZERO,
                    };
                    now[k] = before[k] + step * share;
                }
            }
        }
    }
    now
}

/// The places of rows `a..=b`, from 0 at the first to 1 at the last.
fn between(places: &[f64], a: usize, b: usize) -> Vec<f64> {
    let whole = places[b] - places[a];
    let even = |k: usize| (k - a) as f64 / (b - a) as f64;
    (a..=b)
        .map(|k| {
            if whole > 0.0 {
                (places[k] - places[a]) / whole
            } else {
                even(k)
            }
        })
        .collect()
}

/// The points of the box `lo..=hi` as the patch between the rows around it.
fn patched(
    before: &[DVec3],
    net: &Net,
    lo: [usize; 2],
    hi: [usize; 2],
) -> Result<Vec<(usize, DVec3)>, Failure> {
    let [n, m] = net.count;
    let at = |i: usize, j: usize| before[i * m + j];
    let rows = lo[0] > 0 && hi[0] + 1 < n;
    let columns = lo[1] > 0 && hi[1] + 1 < m;
    if !rows || !(columns || m == 1) {
        return Err("err_ff_cp_between".into());
    }
    let (i0, i1) = (lo[0] - 1, hi[0] + 1);
    let xi = between(net.places[0], i0, i1);
    let mut out = Vec::new();
    if m == 1 {
        for i in lo[0]..=hi[0] {
            out.push((i, at(i0, 0).lerp(at(i1, 0), xi[i - i0])));
        }
        return Ok(out);
    }
    let (j0, j1) = (lo[1] - 1, hi[1] + 1);
    let eta = between(net.places[1], j0, j1);
    for i in lo[0]..=hi[0] {
        for j in lo[1]..=hi[1] {
            let (x, y) = (xi[i - i0], eta[j - j0]);
            let along = at(i, j0).lerp(at(i, j1), y) + at(i0, j).lerp(at(i1, j), x);
            let corners = at(i0, j0)
                .lerp(at(i1, j0), x)
                .lerp(at(i0, j1).lerp(at(i1, j1), x), y);
            out.push((i * m + j, along - corners));
        }
    }
    Ok(out)
}

/// `net` moved by one edit, and by its mirror image. A point with no share of
/// the move, or on a held row, is not written at all.
pub(crate) fn apply_edit(
    points: &mut [DVec3],
    net: &Net,
    edit: &CpEdit,
    mirror: Option<&Mirror>,
) -> Result<(), Failure> {
    let [n, m] = net.count;
    let size = [n as u32, m as u32];
    let index = |k: usize| [(k / m) as u32, (k % m) as u32];
    let before = points.to_vec();
    let at = |i: usize, j: usize| before[i * m + j];
    let shares: Vec<f64> = (0..before.len()).map(|k| share(edit, index(k))).collect();
    let kept: Vec<bool> = (0..before.len())
        .map(|k| {
            let held = |k: usize| edit.keeps(index(k), size);
            held(k) || mirror.is_some_and(|x| held(x.opposite(k)))
        })
        .collect();
    let picked: Vec<usize> = (0..before.len())
        .filter(|&k| edit.takes(index(k)))
        .collect();
    if picked.iter().all(|&k| kept[k]) {
        return Err("err_ff_cp_held".into());
    }
    let chosen: Vec<DVec3> = picked.iter().map(|&k| before[k]).collect();
    let middle = chosen.iter().copied().sum::<DVec3>() / chosen.len() as f64;
    let dir = |i: usize, j: usize, d: usize| -> DVec3 {
        let (a, b) = if d == 0 {
            (at(i.saturating_sub(1), j), at((i + 1).min(n - 1), j))
        } else {
            (at(i, j.saturating_sub(1)), at(i, (j + 1).min(m - 1)))
        };
        (b - a).normalize_or_zero()
    };
    let [x, y, z] = edit.vector;
    // Where the point would go with a full share.
    let way: Box<dyn Fn(usize) -> DVec3 + '_> = match edit.mode {
        CpMode::Normal => Box::new(|k| (net.normal)(k / m, k % m) * edit.distance),
        CpMode::Plane => Box::new(|_| DVec3::new(x, y, z)),
        CpMode::MeshLines => Box::new(|k| {
            let (i, j) = (k / m, k % m);
            let second = if m > 1 { dir(i, j, 1) } else { DVec3::ZERO };
            dir(i, j, 0) * x + second * y + (net.normal)(i, j) * z
        }),
        CpMode::StraightU => Box::new(|k| onto_line(before[k], [at(0, k % m), at(n - 1, k % m)])),
        CpMode::StraightV => Box::new(|k| onto_line(before[k], [at(k / m, 0), at(k / m, m - 1)])),
        CpMode::Turn => {
            let axis = match edit.about {
                CpAxis::X => DVec3::X,
                CpAxis::Y => DVec3::Y,
                CpAxis::Z => DVec3::Z,
                CpAxis::Normal => {
                    let all = picked.iter().map(|&k| (net.normal)(k / m, k % m));
                    all.sum::<DVec3>().normalize_or_zero()
                }
            };
            if axis == DVec3::ZERO {
                return Err("err_ff_cp_no_axis".into());
            }
            let turn = DQuat::from_axis_angle(axis, edit.angle);
            Box::new(move |k| {
                let arm = before[k] - middle;
                turn * arm - arm
            })
        }
        CpMode::Scale => {
            let more = DVec3::from_array(edit.factors) - DVec3::ONE;
            Box::new(move |k| (before[k] - middle) * more)
        }
        CpMode::Flatten => {
            let (on, normal) = mean_plane(&chosen)?;
            Box::new(move |k| -normal * (before[k] - on).dot(normal))
        }
        CpMode::Smooth => {
            let free: Vec<bool> = (0..before.len())
                .map(|k| shares[k] > 0.0 && !kept[k])
                .collect();
            let after = smoothed(&before, net.count, &free, edit.rounds);
            Box::new(move |k| after[k] - before[k])
        }
        CpMode::Between => {
            let (mut lo, mut hi) = ([usize::MAX; 2], [0; 2]);
            for b in edit.picks() {
                for d in 0..2 {
                    lo[d] = lo[d].min(b.from[d] as usize);
                    hi[d] = hi[d].max(b.to[d] as usize);
                }
            }
            let laid = patched(&before, net, lo, hi)?;
            Box::new(move |k| {
                let found = laid.iter().find(|(of, _)| *of == k);
                found.map_or(DVec3::ZERO, |(_, p)| *p - before[k])
            })
        }
    };
    let mut moves: Vec<(DVec3, f64)> = (shares.iter().enumerate())
        .map(|(k, &w)| {
            if w > 0.0 {
                (way(k), w)
            } else {
                (DVec3::ZERO, 0.0)
            }
        })
        .collect();
    if let Some(mirror) = mirror {
        moves = mirror.both(&moves);
    }
    for (k, (mv, w)) in moves.into_iter().enumerate() {
        if w > 0.0 && !kept[k] {
            points[k] += mv * w;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
