// SPDX-License-Identifier: AGPL-3.0-or-later
//! Down into the metal aslant, for a cutter that cannot cut with its middle
//! (docs/design/tool-paths.md, "Down").

use crate::moves::{along, Move};
use crate::piece::{distance, length, reversed, Piece, Ring};
use glam::DVec2;
use std::f64::consts::TAU;

/// How long a ramp of `angle` (radians) is that goes `deep`.
pub fn ramp_length(deep: f64, angle: f64) -> f64 {
    deep / angle.tan()
}

/// How deep a turn of a helix goes; `q` is the radius of the middle's way.
pub fn pitch(q: f64, angle: f64) -> f64 {
    TAU * q * angle.tan()
}

/// The first `long` of `ring`.
fn first_of(ring: &Ring, long: f64) -> Ring {
    let mut left = long;
    let mut out = Vec::new();
    for p in ring {
        let own = p.length();
        if own >= left {
            if left > 1e-9 {
                out.push(p.part(0.0, left / own));
            }
            break;
        }
        out.push(*p);
        left -= own;
    }
    out
}

/// Along `pieces` evenly down from `from` to `to`.
fn sloping(pieces: &[Piece], from: f64, to: f64, feed: f64) -> Vec<Move> {
    let whole = length(pieces).max(1e-12);
    let mut done = 0.0;
    let mut out = Vec::new();
    for p in pieces {
        done += p.length();
        let z = from + (to - from) * (done / whole).min(1.0);
        out.extend(along(std::slice::from_ref(p), z, feed));
    }
    out
}

/// Down along the ring itself, no steeper than `angle`: forth on the slope
/// and back on the floor, or whole turns when the ring is short.
pub fn ramp(angle: f64, feed: f64, down: f64) -> impl Fn(&Ring, f64, f64) -> Vec<Move> {
    move |ring, above, z| {
        let Some(start) = ring.first().map(Piece::start) else {
            return Vec::new();
        };
        let mut out = vec![Move::Line {
            to: start.extend(above),
            feed: down,
        }];
        let (long, whole) = (ramp_length(above - z, angle), length(ring));
        if whole < 1e-6 {
            out.push(Move::Line {
                to: start.extend(z),
                feed: down,
            });
        } else if long <= whole {
            let forth = first_of(ring, long);
            out.extend(sloping(&forth, above, z, feed));
            out.extend(along(&reversed(&forth), z, feed));
        } else {
            let turns = (long / whole).ceil() as usize;
            let all: Vec<Piece> = (0..turns).flat_map(|_| ring.iter().copied()).collect();
            out.extend(sloping(&all, above, z, feed));
        }
        out
    }
}

/// Down on a helix beside the first point of the ring, no steeper than
/// `angle`, where a circle of the radius `q` or a little less keeps `keep`
/// from `border`; else like [`ramp`]. `q` above the radius of the cutter would
/// leave a pin standing.
pub fn helix<'a>(
    border: &'a [Ring],
    keep: f64,
    q: f64,
    angle: f64,
    feed: f64,
    down: f64,
) -> impl Fn(&Ring, f64, f64) -> Vec<Move> + 'a {
    let other = ramp(angle, feed, down);
    move |ring, above, z| {
        let Some(first) = ring.first() else {
            return Vec::new();
        };
        let (start, side) = (first.start(), first.heading(0.0).perp());
        let free = |c: &DVec2, q: f64| distance(border, *c) >= keep + q - 1e-6;
        let sizes = [1.0, 0.8, 0.6].into_iter();
        let found = sizes
            .flat_map(|k| [(q * k, side), (q * k, -side)])
            .map(|(q, side)| (q, start + side * q))
            .find(|(q, c)| free(c, *q));
        let Some((q, centre)) = found else {
            return other(ring, above, z);
        };
        let across = centre * 2.0 - start;
        let halves = [
            Piece::Arc {
                a: start,
                b: across,
                centre,
                ccw: true,
            },
            Piece::Arc {
                a: across,
                b: start,
                centre,
                ccw: true,
            },
        ];
        let turns = ((above - z) / pitch(q, angle)).ceil().max(1.0) as usize;
        let mut out = vec![Move::Line {
            to: start.extend(above),
            feed: down,
        }];
        let all: Vec<Piece> = (0..turns).flat_map(|_| halves).collect();
        out.extend(sloping(&all, above, z, feed));
        // Once more on the floor: the last turn left a slope.
        out.extend(along(&halves, z, feed));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::moves::seen_from_above;
    use crate::piece::tests::{plate, polygon};
    use glam::{DVec3, Vec3Swizzles};

    /// The steepest a cutting move goes down, and where the last one ends.
    fn steepest(moves: &[Move], from: DVec3) -> (f64, DVec3) {
        let mut at = from;
        let mut most = 0.0f64;
        for m in moves {
            let to = m.end(at);
            let long = seen_from_above(m, at).map_or(0.0, |w| w.length());
            if to.z < 0.0 && at.z - to.z > 1e-9 {
                most = most.max(((at.z - to.z) / long.max(1e-12)).atan());
            }
            at = to;
        }
        (most, at)
    }

    #[test]
    fn lengths_and_turns_as_worked_out_by_hand() {
        let angle = 3f64.to_radians();
        assert!((ramp_length(5.0, angle) - 95.4057).abs() < 5e-5);
        assert!((pitch(4.0, angle) - 1.3172).abs() < 5e-5);
        assert!((5.0 / pitch(4.0, angle) - 3.7961).abs() < 5e-5);
    }

    #[test]
    fn a_ramp_is_no_steeper_than_told_and_ends_where_the_ring_begins() {
        let angle = 3f64.to_radians();
        let short = polygon(&[(0.0, 0.0), (8.0, 0.0), (8.0, 8.0), (0.0, 8.0)]);
        for ring in [plate(), short] {
            let from = ring[0].start().extend(2.0);
            let all = ramp(angle, 300.0, 100.0)(&ring, 0.0, -5.0);
            let (most, end) = steepest(&all, from);
            assert!(most > 0.0 && most <= angle + 1e-9, "{most}");
            assert!(end.distance(ring[0].start().extend(-5.0)) < 1e-9);
        }
    }

    #[test]
    fn a_helix_keeps_from_the_wall_or_gives_way_to_a_ramp() {
        let angle = 3f64.to_radians();
        let ring = polygon(&[(30.0, 30.0), (70.0, 30.0), (70.0, 31.0), (30.0, 31.0)]);
        let border = [plate()];
        let from = DVec3::new(30.0, 30.0, 2.0);
        let down = helix(&border, 5.0, 4.0, angle, 300.0, 100.0);
        let all = down(&ring, 0.0, -5.0);
        let (most, end) = steepest(&all, from);
        assert!(most > 0.0 && most <= angle + 1e-9);
        assert!(end.xy().distance(from.xy()) < 1e-9 && end.z == -5.0);
        assert_eq!(all.len(), 1 + 2 * 4 + 2);
        // No room beside the wall: the ring itself is the ramp.
        let down = helix(&border, 29.5, 4.0, angle, 300.0, 100.0);
        assert!(down(&ring, 0.0, -5.0)
            .iter()
            .all(|m| matches!(m, Move::Line { .. })));
    }
}
