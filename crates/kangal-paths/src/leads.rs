// SPDX-License-Identifier: AGPL-3.0-or-later
//! In and out beside an outline, and bridges that hold the piece
//! (docs/design/tool-paths.md, "Leads", "Bridges").

use crate::moves::{seen_from_above, Move};
use crate::piece::{distance, from_nearest, length, Piece, Ring};
use glam::{DVec2, DVec3};
use std::f64::consts::FRAC_PI_2;

/// How often a smaller lead is tried.
const TRIES: usize = 6;

/// `way` beginning and ending in the free, to its left, by quarter circles of
/// `radius` that touch it at the middle of its longest piece. Where they would
/// come nearer to `border` than `keep` smaller ones are taken; `way` itself
/// when none fits.
pub fn with_leads(way: &Ring, border: &[Ring], radius: f64, keep: f64) -> Ring {
    let longest = way.iter().max_by(|a, b| a.length().total_cmp(&b.length()));
    let Some(longest) = longest.filter(|_| radius > 0.0) else {
        return way.clone();
    };
    let ring = from_nearest(way, longest.at(0.5));
    let Some(first) = ring.first() else {
        return way.clone();
    };
    let (touch, left) = (first.start(), first.heading(0.0).perp());
    let mut r = radius;
    for _ in 0..TRIES {
        let centre = touch + left * r;
        let at = |turn: f64| centre + DVec2::from_angle(turn).rotate(touch - centre);
        let (start, end) = (at(-FRAC_PI_2), at(FRAC_PI_2));
        let arc = |a, b| Piece::Arc {
            a,
            b,
            centre,
            ccw: true,
        };
        let (into, out) = (arc(start, touch), arc(touch, end));
        let back = Piece::Line { a: end, b: start };
        let clear = |p: &Piece| {
            // As near as the way itself is where it touches.
            (0..=16).all(|i| distance(border, p.at(f64::from(i) / 16.0)) >= keep - 1e-4)
        };
        if [into, out, back].iter().all(clear) {
            let mut all = vec![into];
            all.extend(ring);
            all.extend([out, back]);
            return all;
        }
        r *= 0.6;
    }
    way.clone()
}

/// Bridges that stay between the piece and the rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bridges {
    pub count: usize,
    /// Along the outline and up from the bottom, mm.
    pub wide: f64,
    pub high: f64,
}

/// The middles of the bridges on `way`, evenly along it. `None`: they do not
/// fit, or one is where the tool goes down.
pub fn places(way: &Ring, bridges: Bridges, radius: f64) -> Option<Vec<DVec2>> {
    let reach = bridges.wide / 2.0 + radius;
    let whole = length(way);
    if whole < 4.0 * reach * bridges.count as f64 {
        return None;
    }
    let start = way.first()?.start();
    let mut out = Vec::new();
    for k in 0..bridges.count {
        let mut along = (k as f64 + 0.5) / bridges.count as f64 * whole;
        for p in way {
            let own = p.length();
            if along <= own {
                out.push(p.at(along / own.max(1e-12)));
                break;
            }
            along -= own;
        }
    }
    let clear = out.iter().all(|p| p.distance(start) > reach);
    (clear && out.len() == bridges.count).then_some(out)
}

/// The shares of `way` that lie nearer than `reach` to one of `places`.
fn near(way: &Piece, places: &[DVec2], reach: f64) -> Vec<[f64; 2]> {
    let inside = |t: f64| places.iter().any(|p| p.distance(way.at(t)) < reach);
    let n = (way.length() / 0.25).ceil().clamp(1.0, 1e5) as usize;
    let share = |i: usize| i as f64 / n as f64;
    // Where it changes between `a` and `b`.
    let change = |mut a: f64, mut b: f64| {
        let first = inside(a);
        for _ in 0..40 {
            let middle = (a + b) / 2.0;
            match inside(middle) == first {
                true => a = middle,
                false => b = middle,
            }
        }
        (a + b) / 2.0
    };
    let mut out = Vec::new();
    let mut from = inside(0.0).then_some(0.0);
    for i in 1..=n {
        let (a, b) = (share(i - 1), share(i));
        match (from, inside(b)) {
            (None, true) => from = Some(change(a, b)),
            (Some(s), false) => {
                out.push([s, change(a, b)]);
                from = None;
            }
            _ => {}
        }
    }
    out.extend(from.map(|s| [s, 1.0]));
    out
}

/// `moves` going over the bridges at `places`: nearer than `reach` to one the
/// tool stays above `top`. `down` is the feed back into the metal.
pub fn over(moves: &[Move], places: &[DVec2], reach: f64, top: f64, down: f64) -> Vec<Move> {
    let mut out = Vec::new();
    // Where the tool was meant to be, and how high it is.
    let mut meant = DVec3::ZERO;
    let mut real = 0.0;
    for m in moves {
        let (was, to) = (meant, m.end(meant));
        meant = to;
        let (Move::Line { feed, .. } | Move::Arc { feed, .. }) = m else {
            real = to.z;
            out.push(m.clone());
            continue;
        };
        let way = seen_from_above(m, was).filter(|w| w.length() > 1e-9);
        let Some(way) = way else {
            // Straight up or down.
            real = to.z;
            out.push(m.clone());
            continue;
        };
        let zones = match was.z.min(to.z) < top {
            true => near(&way, places, reach),
            false => Vec::new(),
        };
        let height = |t: f64| was.z + (to.z - was.z) * t;
        let mut parts = Vec::new();
        let mut done = 0.0;
        for [a, b] in zones {
            parts.push((done, a, false));
            parts.push((a, b, true));
            done = b;
        }
        parts.push((done, 1.0, false));
        for (a, b, bridge) in parts {
            if (b - a) * way.length() < 1e-6 {
                continue;
            }
            let high = |t: f64| match bridge {
                true => height(t).max(top),
                false => height(t),
            };
            if (real - high(a)).abs() > 1e-9 {
                out.push(Move::Line {
                    to: way.at(a).extend(high(a)),
                    feed: if high(a) < real { down } else { *feed },
                });
            }
            real = high(b);
            let to = way.at(b).extend(real);
            out.push(match way.part(a, b) {
                Piece::Line { .. } => Move::Line { to, feed: *feed },
                Piece::Arc { centre, ccw, .. } => Move::Arc {
                    to,
                    centre,
                    ccw,
                    feed: *feed,
                },
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mill::{beside, depths, outline, plunge, Feeds, Heights};
    use crate::piece::reversed;
    use crate::piece::tests::{plate, polygon};
    use std::f64::consts::PI;

    #[test]
    fn a_lead_touches_the_way_and_stays_in_the_free() {
        let border = [reversed(&plate())];
        let way = beside(&border, 5.0, 0.0).unwrap().remove(0);
        let ring = with_leads(&way, &border, 4.0, 5.0);
        assert!((length(&ring) - length(&way) - 4.0 * PI - 8.0).abs() < 1e-6);
        // Smooth where it touches, and it closes.
        assert!(ring[0].heading(1.0).distance(ring[1].heading(0.0)) < 1e-9);
        for (a, b) in ring.iter().zip(ring.iter().cycle().skip(1)) {
            assert!(a.end().distance(b.start()) < 1e-6);
        }
        assert!(distance(&border, ring[0].start()) > 8.9);
        // In a narrow opening it gets smaller, or there is none.
        let slot = [polygon(&[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 12.0),
            (0.0, 12.0),
        ])];
        let way = beside(&slot, 5.0, 0.0).unwrap().remove(0);
        for p in with_leads(&way, &slot, 4.0, 5.0) {
            assert!((0..=8).all(|i| distance(&slot, p.at(f64::from(i) / 8.0)) > 4.999));
        }
    }

    #[test]
    fn bridges_are_left_standing() {
        let border = [reversed(&plate())];
        let way = beside(&border, 5.0, 0.0).unwrap().remove(0);
        let bridges = Bridges {
            count: 4,
            wide: 6.0,
            high: 1.5,
        };
        let at = places(&way, bridges, 5.0).unwrap();
        let heights = Heights {
            travel: 20.0,
            start: 2.0,
        };
        let feeds = Feeds {
            cut: 300.0,
            down: 100.0,
        };
        let zs = depths(0.0, -10.0, 2.5);
        let entry = plunge(100.0);
        let all = outline(&[way], &zs, 0.0, heights, feeds, true, &entry);
        let all = over(&all, &at, 8.0, -8.5, 100.0);
        let mut was = DVec3::ZERO;
        let mut lifted = 0;
        for m in &all {
            let to = m.end(was);
            if let Some(way) = seen_from_above(m, was) {
                for i in 0..=20 {
                    let t = f64::from(i) / 20.0;
                    let z = was.z + (to.z - was.z) * t;
                    let near = at.iter().any(|p| p.distance(way.at(t)) < 8.0 - 1e-3);
                    assert!(!near || z >= -8.5 - 1e-9, "{m:?}");
                }
            }
            lifted += usize::from((to.z + 8.5).abs() < 1e-9 && was.z < -9.0);
            was = to;
        }
        assert_eq!(lifted, 4);
        let many = Bridges {
            count: 12,
            ..bridges
        };
        let way = beside(&border, 5.0, 0.0).unwrap().remove(0);
        assert_eq!(places(&way, many, 5.0), None);
    }
}
