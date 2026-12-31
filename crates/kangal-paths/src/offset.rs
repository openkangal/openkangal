// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rings moved sideways (docs/design/tool-paths.md, "Offset"). Every piece is
//! moved, gaps at the corners are closed, all is cut where it crosses, and what
//! comes nearer to the ring than the distance is dropped: what is left is
//! exactly the line at that distance. Arcs stay arcs.

use crate::piece::{Piece, Ring};
use glam::DVec2;

/// A middle this much nearer than the distance is still on it, mm.
const NEAR: f64 = 1e-7;
/// Ends so close are one, mm.
const JOIN: f64 = 1e-5;
/// Rings shorter than this are what cutting left over, mm.
const CRUMB: f64 = 1e-4;

/// The moved ring does not close: the rings given do not, or go through each
/// other.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Broken;

/// The pieces of `ring` moved by `d` to their left, with what closes the gaps.
fn moved(ring: &[Piece], d: f64, out: &mut Vec<Piece>) {
    for (i, s) in ring.iter().enumerate() {
        let shift = |t: f64| s.at(t) + s.heading(t).perp() * d;
        let (a, b) = (shift(0.0), shift(1.0));
        match *s {
            Piece::Line { .. } => out.push(Piece::Line { a, b }),
            Piece::Arc { centre, ccw, .. } => {
                let r = s.start().distance(centre) - if ccw { d } else { -d };
                if r.abs() > 1e-9 {
                    // Past its centre it runs the other way.
                    let ccw = if r > 0.0 { ccw } else { !ccw };
                    out.push(Piece::Arc { a, b, centre, ccw });
                }
            }
        }
        let next = &ring[(i + 1) % ring.len()];
        let (from, to) = (s.heading(1.0), next.heading(0.0));
        let c = next.start() + to.perp() * d;
        if b.distance(c) <= 1e-9 {
            continue;
        }
        // The corner turns away: around it; else straight across, which the
        // distance takes out again.
        out.push(match from.perp_dot(to) * d < 0.0 {
            true => Piece::Arc {
                a: b,
                b: c,
                centre: s.end(),
                ccw: d < 0.0,
            },
            false => Piece::Line { a: b, b: c },
        });
    }
}

/// Where two pieces meet; none for pieces that run along each other.
fn meets(a: &Piece, b: &Piece) -> Vec<DVec2> {
    let found = match (*a, *b) {
        (Piece::Line { a: p, b: q }, Piece::Line { a: r, b: s }) => {
            let (d, e) = (q - p, s - r);
            let turn = d.perp_dot(e);
            if turn.abs() < 1e-12 {
                return Vec::new();
            }
            vec![p + d * ((r - p).perp_dot(e) / turn)]
        }
        (Piece::Line { a: p, b: q }, Piece::Arc { a: r, centre, .. })
        | (Piece::Arc { a: r, centre, .. }, Piece::Line { a: p, b: q }) => {
            let u = (q - p).normalize_or_zero();
            let foot = p + u * (centre - p).dot(u);
            let half = r.distance_squared(centre) - foot.distance_squared(centre);
            if half < 0.0 {
                return Vec::new();
            }
            [1.0, -1.0].map(|k| foot + u * (k * half.sqrt())).to_vec()
        }
        (
            Piece::Arc {
                a: p, centre: m, ..
            },
            Piece::Arc {
                a: q, centre: n, ..
            },
        ) => {
            let (r, s, d) = (p.distance(m), q.distance(n), m.distance(n));
            if d < 1e-9 || d > r + s || d < (r - s).abs() {
                return Vec::new();
            }
            let x = (d * d + r * r - s * s) / (2.0 * d);
            let y = (r * r - x * x).max(0.0).sqrt();
            let u = (n - m) / d;
            [1.0, -1.0].map(|k| m + u * x + u.perp() * (k * y)).to_vec()
        }
    };
    let on = |s: &Piece, p: DVec2| (-1e-9..=1.0 + 1e-9).contains(&s.share(p));
    found
        .into_iter()
        .filter(|p| on(a, *p) && on(b, *p))
        .collect()
}

fn apart(a: &[DVec2; 2], b: &[DVec2; 2], by: f64) -> bool {
    let by = DVec2::splat(by);
    (a[1] + by).cmplt(b[0]).any() || (b[1] + by).cmplt(a[0]).any()
}

/// Does `p` stay `d` away from all of `rings`?
fn is_clear(source: &[(Piece, [DVec2; 2])], p: DVec2, d: f64) -> bool {
    let mut near = source.iter().filter(|(_, b)| !apart(b, &[p, p], d));
    !near.any(|(s, _)| s.distance(p) < d - NEAR)
}

/// The line `d` beside `rings`, to their left: when what is to be cut lies left
/// of all rings, the line the middle of a tool of radius `d` goes. Its rings have
/// what is cut on their left again. None: nothing is that far away.
pub fn offset(rings: &[Ring], d: f64) -> Result<Vec<Ring>, Broken> {
    let closes = |r: &Ring| {
        let next = r.iter().cycle().skip(1);
        r.iter()
            .zip(next)
            .all(|(a, b)| a.end().distance(b.start()) < JOIN)
    };
    if !rings.iter().all(closes) {
        return Err(Broken);
    }
    let boxed = |s: Piece| (s, s.bounds());
    let source: Vec<_> = rings.iter().flatten().copied().map(boxed).collect();
    let mut raw = Vec::new();
    for ring in rings.iter().filter(|r| !r.is_empty()) {
        moved(ring, d, &mut raw);
    }
    let raw: Vec<_> = raw.into_iter().map(boxed).collect();
    let mut kept: Vec<Piece> = Vec::new();
    for (i, (s, own)) in raw.iter().enumerate() {
        let mut at = vec![0.0, 1.0];
        for (j, (o, other)) in raw.iter().enumerate() {
            if i != j && !apart(own, other, 1e-6) {
                at.extend(meets(s, o).into_iter().map(|p| s.share(p).clamp(0.0, 1.0)));
            }
        }
        at.sort_by(f64::total_cmp);
        let long = s.length();
        for t in at.windows(2) {
            if (t[1] - t[0]) * long > 1e-6 && is_clear(&source, s.at((t[0] + t[1]) / 2.0), d.abs())
            {
                kept.push(s.part(t[0], t[1]));
            }
        }
    }
    let mut out = Vec::new();
    while !kept.is_empty() {
        let mut ring = vec![kept.remove(0)];
        let mut long = ring[0].length();
        loop {
            let end = ring[ring.len() - 1].end();
            if long > CRUMB && ring[0].start().distance(end) < JOIN {
                out.push(ring);
                break;
            }
            let next = (0..kept.len()).find(|i| kept[*i].start().distance(end) < JOIN);
            let Some(next) = next else {
                if long > CRUMB {
                    return Err(Broken);
                }
                break;
            };
            long += kept[next].length();
            ring.push(kept.remove(next));
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piece::tests::{plate, polygon};
    use crate::piece::{area, length, reversed};
    use std::f64::consts::{FRAC_PI_2, PI};

    fn close(a: f64, b: f64, within: f64) {
        assert!((a - b).abs() < within, "{a} {b}");
    }

    /// The plate with corners rounded by 8.
    fn rounded() -> Ring {
        let mut out = Vec::new();
        for (i, (x, y)) in [(92.0, 8.0), (92.0, 52.0), (8.0, 52.0), (8.0, 8.0)]
            .into_iter()
            .enumerate()
        {
            let centre = DVec2::new(x, y);
            let at = |k: usize| centre + DVec2::from_angle(k as f64 * FRAC_PI_2 - FRAC_PI_2) * 8.0;
            out.push(Piece::Arc {
                a: at(i),
                b: at(i + 1),
                centre,
                ccw: true,
            });
        }
        let straight: Vec<Piece> = (0..4)
            .map(|i| Piece::Line {
                a: out[i].end(),
                b: out[(i + 1) % 4].start(),
            })
            .collect();
        out.into_iter()
            .zip(straight)
            .flat_map(|(a, b)| [a, b])
            .collect()
    }

    #[test]
    fn around_a_plate_the_corners_become_arcs() {
        for ring in [
            offset(&[plate()], -5.0).unwrap(),
            offset(&[reversed(&plate())], 5.0).unwrap(),
        ] {
            assert_eq!(ring.len(), 1);
            close(length(&ring[0]), 351.415_927, 1e-5);
            close(area(&ring[0]).abs(), 7678.539_816, 1e-5);
        }
    }

    #[test]
    fn inside_rounded_corners_the_arcs_get_smaller_and_vanish() {
        let ring = offset(&[rounded()], 5.0).unwrap();
        assert_eq!(ring.len(), 1);
        close(length(&ring[0]), 274.849_556, 1e-5);
        let ring = offset(&[rounded()], 10.0).unwrap();
        assert_eq!(ring.len(), 1);
        close(length(&ring[0]), 240.0, 1e-5);
        assert!(offset(&[rounded()], 31.0).unwrap().is_empty());
    }

    #[test]
    fn two_rooms_with_a_narrow_door_come_apart() {
        let rooms = polygon(&[
            (0.0, 0.0),
            (40.0, 0.0),
            (40.0, 16.0),
            (60.0, 16.0),
            (60.0, 0.0),
            (100.0, 0.0),
            (100.0, 40.0),
            (60.0, 40.0),
            (60.0, 24.0),
            (40.0, 24.0),
            (40.0, 40.0),
            (0.0, 40.0),
        ]);
        let one = offset(std::slice::from_ref(&rooms), 3.0).unwrap();
        assert_eq!(one.len(), 1);
        close(area(&one[0]), 2371.725_7, 1e-3);
        let two = offset(&[rooms], 5.0).unwrap();
        assert_eq!(two.len(), 2);
        for ring in &two {
            close(area(ring), 904.817_6, 1e-3);
        }
    }

    #[test]
    fn an_island_is_gone_round() {
        let island = polygon(&[(40.0, 20.0), (40.0, 40.0), (60.0, 40.0), (60.0, 20.0)]);
        let rings = offset(&[plate(), island], 5.0).unwrap();
        let mut areas: Vec<f64> = rings.iter().map(|r| area(r)).collect();
        areas.sort_by(f64::total_cmp);
        assert_eq!(areas.len(), 2);
        close(areas[0], -(800.0 + 25.0 * PI), 1e-5);
        close(areas[1], 4500.0, 1e-5);
    }

    #[test]
    fn a_ring_that_does_not_close_is_refused() {
        let mut open = plate();
        open.pop();
        assert_eq!(offset(&[open], 5.0), Err(Broken));
    }
}
