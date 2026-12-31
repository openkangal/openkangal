// SPDX-License-Identifier: AGPL-3.0-or-later
//! A top cut flat: straight ways side by side over the whole of it
//! (docs/design/tool-paths.md, "Flat").

use crate::mill::{lifted, Feeds, Heights, Refused};
use crate::moves::Move;
use glam::{DVec2, DVec3, Vec2Swizzles, Vec3Swizzles};

/// How far beyond the edge the tool leaves the metal before it turns, mm.
const CLEAR: f64 = 1.0;

/// The ends of the ways over the box from `lo` to `hi`, forth and back along
/// its longer side, at most `step` apart; with the last one all is cut.
pub fn ways(lo: DVec2, hi: DVec2, radius: f64, step: f64) -> Result<Vec<[DVec2; 2]>, Refused> {
    let size = hi - lo;
    let good = radius > 0.0 && step > 0.0 && size.min_element() > 0.0;
    if !good {
        return Err(Refused::Size);
    }
    if step > 2.0 * radius {
        return Err(Refused::Step(2.0 * radius));
    }
    let along_x = size.x >= size.y;
    let turned = |p: DVec2| if along_x { p } else { p.yx() };
    let (lo, hi) = (turned(lo), turned(hi));
    let wide = hi.y - lo.y;
    let n = (wide / step - 1e-9).ceil().max(1.0) as usize;
    let out = radius + CLEAR;
    Ok((0..n)
        .map(|k| {
            let y = lo.y + (k as f64 + 0.5) * wide / n as f64;
            let ends = [DVec2::new(lo.x - out, y), DVec2::new(hi.x + out, y)];
            let [a, b] = ends.map(turned);
            if k % 2 == 0 {
                [a, b]
            } else {
                [b, a]
            }
        })
        .collect())
}

/// The moves along `ways` at every height of `zs`. Down and from way to way the
/// tool is beside the metal.
pub fn moves(ways: &[[DVec2; 2]], zs: &[f64], heights: Heights, feeds: Feeds) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    for (level, &z) in zs.iter().enumerate() {
        // Every other level begins where the last one ended.
        let back = level % 2 == 1;
        let count = ways.len();
        for k in 0..count {
            let [a, b] = match back {
                true => {
                    let [a, b] = ways[count - 1 - k];
                    [b, a]
                }
                false => ways[k],
            };
            if at.is_none() {
                lifted(&mut out, None, a, heights.start, heights.travel);
            }
            if at != Some(a.extend(z)) {
                let feed = match k {
                    0 => feeds.down,
                    _ => feeds.cut,
                };
                let to = a.extend(z);
                out.push(Move::Line { to, feed });
            }
            out.push(Move::Line {
                to: b.extend(z),
                feed: feeds.cut,
            });
            at = Some(b.extend(z));
        }
    }
    if let Some(a) = at {
        out.push(Move::Rapid(a.xy().extend(heights.travel)));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field::Field;

    const HEIGHTS: Heights = Heights {
        travel: 20.0,
        start: 5.0,
    };
    const FEEDS: Feeds = Feeds {
        cut: 500.0,
        down: 100.0,
    };

    #[test]
    fn the_whole_top_is_cut_and_nothing_below() {
        for size in [DVec2::new(100.0, 60.0), DVec2::new(30.0, 70.0)] {
            let ways = ways(DVec2::ZERO, size, 5.0, 8.0).unwrap();
            let across = size.min_element();
            assert_eq!(ways.len(), (across / 8.0).ceil() as usize);
            let zs = [2.0, 1.0, 0.0];
            let all = moves(&ways, &zs, HEIGHTS, FEEDS);
            let mut raw = Field::new(DVec2::ZERO, size, 3.0, 0.5);
            assert!(raw.run(&all, 5.0).is_empty(), "no rapid move in the metal");
            let want = size.x * size.y * 3.0;
            assert!((raw.removed() - want).abs() < 1e-6 * want);
            // From level to level it goes on where it is.
            let fast = all.iter().filter(|m| matches!(m, Move::Rapid(_)));
            assert_eq!(fast.count(), 3);
        }
    }

    #[test]
    fn a_step_wider_than_the_cutter_is_refused() {
        let of = |step| ways(DVec2::ZERO, DVec2::splat(50.0), 5.0, step);
        assert_eq!(of(10.5), Err(Refused::Step(10.0)));
        assert_eq!(of(0.0), Err(Refused::Size));
    }
}
