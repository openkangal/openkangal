// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bulk of the metal, layer by layer (docs/design/tool-paths-forms.md,
//! "Layers"): at each height rows through what is free, then along its border.
//!
//! Nothing stays between them as long as the rows lie no farther apart than the
//! cutter is wide: every free place is within half a row of a row that is free
//! there, or the border lies between, and the cutter goes along that.

use super::chain::{next, without_idle, Chain};
use super::contour::Tips;
use super::finish::rows;
use super::skin::Over;
use crate::entry::ramp_length;
use crate::mill::{lifted, Feeds, Heights};
use crate::moves::Move;
use glam::{DVec2, DVec3, Vec3Swizzles};

/// A way so short that it had to be gone oftener to get down is not ramped.
const TIMES: f64 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Layers {
    /// Top of the raw piece.
    pub top: f64,
    /// Its sides, seen from above.
    pub lo: DVec2,
    pub hi: DVec2,
    /// Between rows, mm.
    pub apart: f64,
    /// Of the rows to X, radians.
    pub angle: f64,
    /// Of a ramp into the metal, radians; `None`: straight down.
    pub ramp: Option<f64>,
    /// The wall on the right of the cutter.
    pub climb: bool,
    /// How near the borders are followed.
    pub sag: f64,
}

/// The heights of the layers: `down` apart from `top`, one more on each of
/// `floors` (told with what is left on them), the last at `lowest`.
pub fn heights(top: f64, lowest: f64, down: f64, floors: &[f64]) -> Vec<f64> {
    let good = down > 0.0 && top > lowest;
    if !good {
        return Vec::new();
    }
    let n = ((top - lowest) / down - 1e-9).ceil() as usize;
    let mut out: Vec<f64> = (1..n).map(|k| top - down * k as f64).collect();
    let own = floors.iter().copied();
    out.extend(own.filter(|z| *z > lowest + 1e-6 && *z < top - 1e-6));
    out.push(lowest);
    out.sort_by(|a, b| b.total_cmp(a));
    out.dedup_by(|a, b| (*a - *b).abs() < 1e-6);
    out
}

/// The free stretches of the straight way from `a` to `b` at the height `z`.
fn free(over: &Over, [a, b]: [DVec2; 2], z: f64, cell: f64) -> Vec<[DVec2; 2]> {
    let n = (a.distance(b) / cell).ceil().max(1.0) as usize;
    let at = |t: f64| a.lerp(b, t);
    let is = |t: f64| over.tip(at(t)) <= z;
    let edge = |mut free: f64, mut shut: f64| {
        for _ in 0..40 {
            let m = 0.5 * (free + shut);
            match is(m) {
                true => free = m,
                false => shut = m,
            }
        }
        free
    };
    let mut out = Vec::new();
    let mut from = is(0.0).then_some(0.0);
    for k in 1..=n {
        let (s, t) = ((k - 1) as f64 / n as f64, k as f64 / n as f64);
        match (from, is(t)) {
            (None, true) => from = Some(edge(t, s)),
            (Some(f), false) => {
                out.push([at(f), at(edge(s, t))]);
                from = None;
            }
            _ => {}
        }
    }
    out.extend(from.map(|f| [at(f), b]));
    out.retain(|p| p[0].distance(p[1]) > 1e-6);
    out
}

/// The moves of `points` at one height from `above` on it: down on a slope to
/// and fro, or round and round, then the whole way once more.
fn sunk(points: &[DVec3], closed: bool, above: f64, angle: f64, feeds: Feeds) -> Vec<Move> {
    let cut = |to: DVec3, feed: f64| Move::Line { to, feed };
    let (Some(start), long) = (
        points.first(),
        points.windows(2).map(|p| p[0].distance(p[1])).sum::<f64>(),
    ) else {
        return Vec::new();
    };
    let z = start.z;
    let needed = ramp_length((above - z).max(0.0), angle);
    let times = (needed / long.max(1e-12)).ceil();
    let mut out = vec![cut(start.xy().extend(above.max(z)), feeds.down)];
    let mut way: Vec<DVec3> = points.to_vec();
    if times > TIMES {
        out.push(cut(*start, feeds.down));
    } else {
        let mut gone = 0.0;
        for _ in 0..times as usize {
            for p in way.windows(2) {
                gone += p[0].distance(p[1]);
                let deep = (above - z) * (gone / (times * long)).min(1.0);
                out.push(cut(p[1].xy().extend(above - deep), feeds.cut));
            }
            if !closed {
                way.reverse();
            }
        }
    }
    out.extend(way[1..].iter().map(|p| cut(*p, feeds.cut)));
    out
}

/// The moves that take the metal over the part away down to each of `zs`.
/// `tips` reach a cutter's radius beyond the raw piece: there it goes down in the
/// free.
pub fn moves(
    tips: &Tips,
    over: &Over,
    zs: &[f64],
    layers: &Layers,
    heights: Heights,
    feeds: Feeds,
) -> Vec<Move> {
    let radius = over.cutter.radius();
    let (lo, hi) = (layers.lo - radius, layers.hi + radius);
    let all = rows(lo, hi, layers.angle, layers.apart);
    // Beside the raw piece nothing is under the cutter.
    let beside = |p: DVec2| p.distance(p.clamp(layers.lo, layers.hi)) >= radius - 1e-6;
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    let mut above = layers.top;
    for &z in zs {
        let straight = |[a, b]: [DVec2; 2]| Chain {
            points: vec![a.extend(z), b.extend(z)],
            closed: false,
        };
        let through = all.iter().flat_map(|r| free(over, *r, z, tips.cell()));
        let through: Vec<Chain> = through.map(straight).collect();
        let along = tips.borders(z, layers.sag).into_iter().map(|b| {
            let mut points: Vec<DVec3> = b.points.iter().map(|p| p.extend(z)).collect();
            if !layers.climb {
                points.reverse();
            }
            Chain {
                points: without_idle(points),
                closed: b.closed,
            }
        });
        let along: Vec<Chain> = along.filter(|c| c.points.len() > 1).collect();
        for (mut left, turned) in [(through, true), (along, false)] {
            while let Some((mut points, closed)) = next(&mut left, at, turned) {
                let stays = at.is_some_and(|a| {
                    let (a, b) = (a, points[0]);
                    let near = a.distance(b) <= 3.0 * layers.apart;
                    let whole = || free(over, [a.xy(), b.xy()], z, tips.cell());
                    let long = a.distance(b);
                    near && a.z == z
                        && (long < 1e-6
                            || whole()
                                .first()
                                .is_some_and(|w| w[0].distance(w[1]) > long - 1e-6))
                });
                if stays {
                    out.extend(points.iter().map(|p| Move::Line {
                        to: *p,
                        feed: feeds.cut,
                    }));
                    at = points.last().copied();
                    continue;
                }
                // In the free, where one of its ends is.
                let last = points.len() - 1;
                if turned && !beside(points[0].xy()) && beside(points[last].xy()) {
                    points.reverse();
                }
                let from = above + (heights.start - layers.top);
                lifted(&mut out, at, points[0].xy(), from, heights.travel);
                match layers.ramp.filter(|_| !beside(points[0].xy())) {
                    Some(angle) => out.extend(sunk(&points, closed, above, angle, feeds)),
                    None => {
                        out.push(Move::Line {
                            to: points[0],
                            feed: feeds.down,
                        });
                        out.extend(points[1..].iter().map(|p| Move::Line {
                            to: *p,
                            feed: feeds.cut,
                        }));
                    }
                }
                at = out.last().map(|m| m.end(DVec3::ZERO));
            }
        }
        above = z;
    }
    out.extend(at.map(|a| Move::Rapid(a.xy().extend(heights.travel))));
    out
}
