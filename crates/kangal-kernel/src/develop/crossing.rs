// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve that crosses all rulings of a surface and is laid flat for all of
//! it (docs/design/develop.md): a point of every ruling. The middles of the
//! rulings would not do: they run in a bend where a ruling leaves the surface at
//! another side of it.

use super::ruled::Line;
use super::DevelopError;
use glam::DVec3;

/// A step square to the rulings that is shorter than this part of the step
/// between their middles has come near the edge the rulings all touch.
const SHRUNK: f64 = 0.25;

/// A point of every ruling. From that of the ruling `middle` on to both sides
/// always square across, where that goes well.
pub(super) fn crossing(
    lines: &[Line],
    ways: &[DVec3],
    middle: usize,
    is_closed: bool,
) -> Result<Vec<DVec3>, DevelopError> {
    let square = squarely(lines, ways, middle)?;
    // Square to the tangents of a helix the curve winds off like a thread: it
    // runs into the helix, where the surface ends, stops there and turns back.
    // Closed ones stay as they are, for a slanted curve does not come round.
    let shrinks = (1..lines.len()).any(|k| {
        let across = |a: DVec3, b: DVec3| {
            let way = (ways[k - 1] + ways[k]).normalize_or_zero();
            (b - a).reject_from_normalized(way).length()
        };
        across(square[k - 1], square[k]) < SHRUNK * across(lines[k - 1].point, lines[k].point)
    });
    match shrinks && !is_closed {
        true => Ok(slanted(lines, ways).unwrap_or(square)),
        false => Ok(square),
    }
}

fn squarely(lines: &[Line], ways: &[DVec3], middle: usize) -> Result<Vec<DVec3>, DevelopError> {
    let mut out: Vec<DVec3> = lines.iter().map(|l| l.point).collect();
    let mut onto = |from: usize, to: usize| {
        let p = next(out[from], (&lines[to], ways[to]), ways[from], 0.0);
        p.map(|p| out[to] = p).ok_or(DevelopError::Unread)
    };
    for k in middle + 1..lines.len() {
        onto(k - 1, k)?;
    }
    for k in (0..middle).rev() {
        onto(k + 1, k)?;
    }
    Ok(out)
}

/// The point on the ruling `to`, reached from `from` on the ruling along
/// `way`: for every length across, `slant` of it along the rulings.
fn next(from: DVec3, (to, along): (&Line, DVec3), way: DVec3, slant: f64) -> Option<DVec3> {
    // Between both directions: the step is then as exact backwards.
    let mean = (way + along).try_normalize()?;
    let share = along.dot(mean);
    let mut far = 0.0;
    let mut p = to.point;
    // How far across it is hangs on the point itself, a little.
    let rounds = if slant == 0.0 { 1 } else { 4 };
    for _ in 0..rounds {
        let by = ((from - to.point).dot(mean) + slant * far) / share;
        if !(share > 1e-3 && by.is_finite()) {
            return None;
        }
        p = to.point + along * by;
        far = (p - from).reject_from_normalized(mean).length();
    }
    Some(p)
}

/// From the middle of the first ruling to that of the last, at one angle to all
/// of them.
fn slanted(lines: &[Line], ways: &[DVec3]) -> Option<Vec<DVec3>> {
    let run = |slant: f64| -> Option<Vec<DVec3>> {
        let mut out = vec![lines[0].point];
        for k in 1..lines.len() {
            out.push(next(out[k - 1], (&lines[k], ways[k]), ways[k - 1], slant)?);
        }
        Some(out)
    };
    let last = lines.len() - 1;
    // How far past the middle of the last ruling it ends; grows with the slant.
    let past = |slant: f64| {
        let end = run(slant)?[last];
        Some((end - lines[last].point).dot(ways[last]))
    };
    let (mut lo, mut hi) = (-0.1, 0.1);
    while past(lo)? > 0.0 {
        lo *= 2.0;
        (lo > -100.0).then_some(())?;
    }
    while past(hi)? < 0.0 {
        hi *= 2.0;
        (hi < 100.0).then_some(())?;
    }
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if past(mid)? < 0.0 {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    run(0.5 * (lo + hi))
}
