// SPDX-License-Identifier: AGPL-3.0-or-later
//! The corners a larger cutter left, for a smaller one (docs/design/
//! tool-paths.md, "Corners for a smaller tool"): of the smaller one's rings
//! those parts where it still meets something.

use crate::mill::{lifted, rings, Feeds, Heights, Refused};
use crate::moves::{along, Move};
use crate::offset::offset;
use crate::piece::{distance, Piece, Ring};
use glam::{DVec2, DVec3};

/// Pieces one after the other that do not close.
pub type Chain = Vec<Piece>;

/// How much of what is left does not count, mm.
const LITTLE: f64 = 0.01;

/// The ways of a cutter of `radius` in what one of `before` left of the pocket
/// `border`: rings from the border inwards, `step` apart. Both leave `extra`.
/// Each way begins and ends where the larger cutter has been.
pub fn ways(
    border: &[Ring],
    radius: f64,
    before: f64,
    extra: f64,
    step: f64,
) -> Result<Vec<Vec<Chain>>, Refused> {
    if before <= radius {
        return Err(Refused::Size);
    }
    // Where the middle of the larger one could go; nowhere: all is left.
    let been = offset(border, before + extra)?;
    let left = |p: DVec2| {
        let inside = distance(border, p) >= before + extra - 1e-7;
        // The smaller one stands wholly in what is gone.
        !inside && distance(&been, p) > before - radius + LITTLE
    };
    let mut out = Vec::new();
    for level in rings(border, radius, extra, step)? {
        let chains: Vec<Chain> = level.iter().flat_map(|r| parts(r, &left)).collect();
        if chains.is_empty() {
            break;
        }
        out.push(chains);
    }
    Ok(out)
}

/// The stretches of `ring` where `left` holds, each in one.
fn parts(ring: &Ring, left: &dyn Fn(DVec2) -> bool) -> Vec<Chain> {
    let mut out: Vec<Chain> = Vec::new();
    let mut open = false;
    for piece in ring {
        let n = (piece.length() / 0.1).ceil().clamp(1.0, 1e5) as usize;
        let share = |i: usize| i as f64 / n as f64;
        let at = |t: f64| left(piece.at(t));
        let change = |mut a: f64, mut b: f64| {
            let first = at(a);
            for _ in 0..30 {
                let middle = (a + b) / 2.0;
                match at(middle) == first {
                    true => a = middle,
                    false => b = middle,
                }
            }
            (a + b) / 2.0
        };
        let mut from = at(0.0).then_some(0.0);
        open &= from.is_some();
        let mut put = |a: f64, b: f64, open: bool| {
            let own = piece.part(a, b);
            match out.last_mut().filter(|_| open) {
                Some(chain) => chain.push(own),
                None => out.push(vec![own]),
            }
        };
        for i in 1..=n {
            let (a, b) = (share(i - 1), share(i));
            match (from, at(b)) {
                (None, true) => from = Some(change(a, b)),
                (Some(s), false) => {
                    put(s, change(a, b), open && s == 0.0);
                    from = None;
                    open = false;
                }
                _ => {}
            }
        }
        if let Some(s) = from {
            put(s, 1.0, open && s == 0.0);
        }
        open = from.is_some();
    }
    // The last goes on in the first where the ring closes.
    let joins = out.len() > 1 && open && ring.first().is_some_and(|p| left(p.start()));
    if joins {
        let mut last = out.pop().unwrap_or_default();
        last.append(&mut out[0]);
        out[0] = last;
    }
    out
}

/// The moves along `ways` at every height of `zs`: in each corner from the
/// inside to the border, then the next corner.
pub fn moves(ways: &[Vec<Chain>], zs: &[f64], heights: Heights, feeds: Feeds) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    let mut left: Vec<(usize, &Chain)> = Vec::new();
    for (k, level) in ways.iter().enumerate() {
        left.extend(level.iter().map(|c| (k, c)));
    }
    // By corners: what lies on the border, with all that lies inside of it.
    let near = |a: &Chain, b: &Chain| {
        let middle = |c: &Chain| c[c.len() / 2].at(0.5);
        middle(a).distance(middle(b))
    };
    let firsts: Vec<&Chain> = ways.first().into_iter().flatten().collect();
    let corner = |c: &Chain| {
        let all = firsts.iter().enumerate();
        let least = all.min_by(|a, b| near(a.1, c).total_cmp(&near(b.1, c)));
        least.map_or(0, |(i, _)| i)
    };
    left.sort_by_key(|(k, c)| (corner(c), usize::MAX - k));
    for (_, chain) in &left {
        let Some(first) = chain.first() else { continue };
        for &z in zs {
            lifted(&mut out, at, first.start(), heights.start, heights.travel);
            out.push(Move::Line {
                to: first.start().extend(z),
                feed: feeds.down,
            });
            out.extend(along(chain, z, feeds.cut));
            at = chain.last().map(|p| p.end().extend(z));
        }
    }
    out.extend(at.map(|a| Move::Rapid(DVec3::new(a.x, a.y, heights.travel))));
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piece::tests::plate;

    #[test]
    fn a_small_cutter_goes_into_the_corners_only() {
        let border = [plate()];
        let found = ways(&border, 2.0, 5.0, 0.0, 1.6).unwrap();
        assert_eq!(found[0].len(), 4, "one way in each corner");
        let corner = |p: DVec2| {
            let edge = p.min(DVec2::new(100.0, 60.0) - p);
            edge.max_element()
        };
        let all: Vec<&Piece> = found.iter().flatten().flatten().collect();
        for p in &all {
            assert!((0..=8).all(|i| corner(p.at(f64::from(i) / 8.0)) < 5.5));
        }
        // What the large one left beside the corner at 0, 0, on a grid of
        // 0.05: only the corner of the small one stays.
        let mut stays = 0.0;
        for i in 0..100 {
            for j in 0..100 {
                let p = (DVec2::new(f64::from(i), f64::from(j)) + 0.5) * 0.05;
                let large = p.distance(DVec2::splat(5.0)) <= 5.0;
                if !large && all.iter().all(|s| s.distance(p) > 2.0) {
                    stays += 0.05 * 0.05;
                }
            }
        }
        let own = crate::mill::left_in_corner(2.0, std::f64::consts::FRAC_PI_2);
        assert!((stays - own).abs() < 0.08, "{stays} {own}");
        assert_eq!(ways(&border, 5.0, 5.0, 0.0, 2.0), Err(Refused::Size));
    }

    #[test]
    fn it_goes_down_where_the_large_one_has_been() {
        let border = [plate()];
        let found = ways(&border, 2.0, 5.0, 0.0, 1.6).unwrap();
        let heights = Heights {
            travel: 20.0,
            start: 2.0,
        };
        let feeds = Feeds {
            cut: 300.0,
            down: 100.0,
        };
        let all = moves(&found, &[-2.0, -4.0], heights, feeds);
        let been = offset(&border, 5.0).unwrap();
        let mut at = DVec3::ZERO;
        for m in &all {
            let to = m.end(at);
            if to.z < 0.0 && (to.z - at.z).abs() > 1e-9 {
                let p = DVec2::new(to.x, to.y);
                assert!(distance(&been, p) < 3.0 + 0.02, "{m:?}");
            }
            at = to;
        }
        assert_eq!(at.z, 20.0);
    }
}
