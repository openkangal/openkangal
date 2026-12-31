// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways round an outline and in a pocket (docs/design/tool-paths.md,
//! "Outline", "Pocket"). Rings are at an even distance from the border and from
//! each other; that is all that is asked of them.

use crate::moves::{along, Move};
use crate::offset::{offset, Broken};
use crate::piece::{distance, from_nearest, reversed, Piece, Ring};
use glam::{DVec2, DVec3, Vec3Swizzles};

/// The most rings looked for.
const MOST: usize = 5000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Refused {
    /// The border does not close, or goes through itself.
    Broken,
    /// The tool does not fit.
    TooWide,
    /// The step leaves strips standing at the corners: at most this one.
    Step(f64),
    /// A size is missing or impossible.
    Size,
}

impl From<Broken> for Refused {
    fn from(_: Broken) -> Self {
        Refused::Broken
    }
}

/// The heights of the ways from `top` down to `bottom`: equal steps no deeper
/// than `step`.
pub fn depths(top: f64, bottom: f64, step: f64) -> Vec<f64> {
    let deep = top - bottom;
    let good = deep > 1e-9 && step > 0.0;
    if !good {
        return Vec::new();
    }
    let n = (deep / step - 1e-9).ceil().max(1.0);
    (1..=n as usize)
        .map(|k| top - deep * k as f64 / n)
        .collect()
}

/// The sharpest corner the tool meets, radians: the least angle between two
/// pieces where the border turns into what is cut; half a turn when none does.
fn sharpest(border: &[Ring]) -> f64 {
    let mut least = std::f64::consts::PI;
    for ring in border {
        for (i, s) in ring.iter().enumerate() {
            let next = &ring[(i + 1) % ring.len()];
            // What is cut lies left: a corner of it turns left.
            let turn = s.heading(1.0).angle_to(next.heading(0.0));
            if turn > 1e-6 {
                least = least.min(std::f64::consts::PI - turn);
            }
        }
    }
    least
}

/// The widest step between rings that leaves nothing standing between them:
/// `r (1 + sin(b/2))`, b the sharpest corner.
pub fn widest_step(border: &[Ring], radius: f64) -> f64 {
    radius * (1.0 + (0.5 * sharpest(border)).sin())
}

/// What stays in a corner of the angle `corner` (radians), seen from above.
pub fn left_in_corner(radius: f64, corner: f64) -> f64 {
    radius * radius * (1.0 / (0.5 * corner).tan() - (std::f64::consts::PI - corner) / 2.0)
}

/// The rings that clear what lies left of `border` with a tool of `radius`, the
/// first at the border, `extra` left standing there. The last ones follow the
/// middle when the ring before does not reach it.
pub fn rings(
    border: &[Ring],
    radius: f64,
    extra: f64,
    step: f64,
) -> Result<Vec<Vec<Ring>>, Refused> {
    let good = radius > 0.0 && step > 0.0 && radius + extra > 0.0;
    if !good {
        return Err(Refused::Size);
    }
    let widest = widest_step(border, radius);
    if step > widest + 1e-9 {
        return Err(Refused::Step(widest));
    }
    let mut out = Vec::new();
    let mut d = radius + extra;
    loop {
        // Just where two sides meet the line is hard to close.
        let level = offset(border, d).or_else(|_| offset(border, d - 1e-4))?;
        if level.is_empty() || out.len() >= MOST {
            break;
        }
        out.push(level);
        d += step;
    }
    if out.is_empty() {
        return Err(Refused::TooWide);
    }
    // As deep as a ring can go.
    let last = d - step;
    let (mut lo, mut hi) = (last, d);
    for _ in 0..30 {
        let middle = (lo + hi) / 2.0;
        match offset(border, middle) {
            Ok(found) if !found.is_empty() => lo = middle,
            _ => hi = middle,
        }
    }
    // What is left inside the last ring is as wide as that, to either side.
    if lo - last > radius - 1e-6 {
        let middle = offset(border, lo - 1e-3)?;
        if !middle.is_empty() {
            out.push(middle);
        }
    }
    Ok(out)
}

/// Where the tool may go without a cut: how high.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Heights {
    /// Above everything.
    pub travel: f64,
    /// Where the feed begins.
    pub start: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Feeds {
    pub cut: f64,
    pub down: f64,
}

/// How the tool gets to the depth of a ring: the moves from above `ring`'s first
/// point at the height `from` down to `z` on it. They end at that point.
pub type Entry<'a> = &'a dyn Fn(&Ring, f64, f64) -> Vec<Move>;

/// Straight down: the tool must be able to cut with its middle.
pub fn plunge(feed: f64) -> impl Fn(&Ring, f64, f64) -> Vec<Move> {
    move |ring, _, z| {
        ring.first().map_or_else(Vec::new, |p| {
            vec![Move::Line {
                to: p.start().extend(z),
                feed,
            }]
        })
    }
}

/// May the tool go straight from `a` to `b` where all it meets is cut?
fn may_cross(border: &[Ring], a: DVec2, b: DVec2, keep: f64) -> bool {
    let step = 0.25;
    let n = (a.distance(b) / step).ceil().max(1.0) as usize;
    // Between two places looked at a corner may come nearer by so much.
    let more = step * step / (8.0 * keep);
    (0..=n).all(|i| {
        let more = if i % n == 0 { -1e-6 } else { more };
        distance(border, a.lerp(b, i as f64 / n as f64)) >= keep + more
    })
}

/// The moves that clear a pocket: at each height the rings from the middle to
/// the border. `climb` has the wall on the right of the tool, `rings` as
/// [`rings`] gives them.
#[allow(clippy::too_many_arguments)]
pub fn pocket(
    border: &[Ring],
    rings: &[Vec<Ring>],
    keep: f64,
    zs: &[f64],
    top: f64,
    heights: Heights,
    feeds: Feeds,
    climb: bool,
    entry: Entry,
) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    let mut above = top;
    for &z in zs {
        for level in rings.iter().rev() {
            let mut left: Vec<&Ring> = level.iter().collect();
            while !left.is_empty() {
                let p = at.map_or(DVec2::ZERO, |a| a.xy());
                let near = |r: &Ring| distance(std::slice::from_ref(r), p);
                let next = (0..left.len())
                    .min_by(|a, b| near(left[*a]).total_cmp(&near(left[*b])))
                    .unwrap_or(0);
                let ring = left.remove(next);
                let ring = if climb { ring.clone() } else { reversed(ring) };
                let ring = from_nearest(&ring, p);
                let Some(first) = ring.first() else { continue };
                let start = first.start();
                let stays =
                    at.is_some_and(|a| (a.z - z).abs() < 1e-9) && may_cross(border, p, start, keep);
                if stays {
                    out.push(Move::Line {
                        to: start.extend(z),
                        feed: feeds.cut,
                    });
                } else {
                    let from = above + (heights.start - top);
                    lifted(&mut out, at, start, from, heights.travel);
                    out.extend(entry(&ring, above, z));
                }
                out.extend(along(&ring, z, feeds.cut));
                at = Some(start.extend(z));
            }
        }
        above = z;
    }
    if let Some(a) = at {
        out.push(Move::Rapid(a.xy().extend(heights.travel)));
    }
    out
}

/// Up, over to `to` and down to `z`, all fast.
pub fn lifted(out: &mut Vec<Move>, at: Option<DVec3>, to: DVec2, z: f64, travel: f64) {
    if let Some(a) = at {
        out.push(Move::Rapid(a.xy().extend(travel)));
    }
    out.push(Move::Rapid(to.extend(travel)));
    out.push(Move::Rapid(to.extend(z)));
}

/// The way of the tool's middle beside `border`, whose free side lies left:
/// one ring for each outline that leaves room for it.
pub fn beside(border: &[Ring], radius: f64, extra: f64) -> Result<Vec<Ring>, Refused> {
    let good = radius >= 0.0 && (radius + extra).is_finite();
    if !good {
        return Err(Refused::Size);
    }
    if radius + extra <= 1e-9 {
        return Ok(border.to_vec());
    }
    let found = offset(border, radius + extra)?;
    match found.is_empty() {
        true => Err(Refused::TooWide),
        false => Ok(found),
    }
}

/// The moves round each of `ways` at every height of `zs`.
pub fn outline(
    ways: &[Ring],
    zs: &[f64],
    top: f64,
    heights: Heights,
    feeds: Feeds,
    climb: bool,
    entry: Entry,
) -> Vec<Move> {
    let mut out = Vec::new();
    let mut at: Option<DVec3> = None;
    for way in ways {
        let ring = if climb { way.clone() } else { reversed(way) };
        let Some(start) = ring.first().map(Piece::start) else {
            continue;
        };
        let mut above = top;
        for &z in zs {
            if at.is_none_or(|a| a.xy().distance(start) > 1e-9) {
                lifted(&mut out, at, start, heights.start, heights.travel);
            }
            out.extend(entry(&ring, above, z));
            out.extend(along(&ring, z, feeds.cut));
            at = Some(start.extend(z));
            above = z;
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
    use crate::piece::tests::{plate, polygon};
    use crate::piece::{area, length};
    use std::f64::consts::{FRAC_1_SQRT_2, PI};

    /// The place not reached by a tool of 5 in the plate, on a grid of 0.5:
    /// beside the four corners, and elsewhere.
    fn missed(step: f64) -> (f64, f64) {
        let ways = offset_ways(step);
        let cell = 0.5;
        let (mut corners, mut inside) = (0.0, 0.0);
        for i in 0..200 {
            for j in 0..120 {
                let p = (DVec2::new(f64::from(i), f64::from(j)) + 0.5) * cell;
                if distance(&ways, p) <= 5.0 + 1e-9 {
                    continue;
                }
                let edge = p.min(DVec2::new(100.0, 60.0) - p);
                match edge.max_element() < 5.0 {
                    true => corners += cell * cell,
                    false => inside += cell * cell,
                }
            }
        }
        (corners, inside)
    }

    fn offset_ways(step: f64) -> Vec<Ring> {
        let found = rings(&[plate()], 5.0, 0.0, step).unwrap();
        found.into_iter().flatten().collect()
    }

    #[test]
    fn rings_leave_nothing_but_the_corners() {
        for step in [4.0, 8.0, 8.5] {
            let (corners, inside) = missed(step);
            assert!((corners - (4.0 - PI) * 25.0).abs() < 2.5, "{corners}");
            assert_eq!(inside, 0.0, "{step}");
        }
        let widest = widest_step(&[plate()], 5.0);
        assert!((widest - 5.0 * (1.0 + FRAC_1_SQRT_2)).abs() < 1e-9);
        assert_eq!(rings(&[plate()], 5.0, 0.0, 8.7), Err(Refused::Step(widest)));
        assert_eq!(rings(&[plate()], 31.0, 0.0, 5.0), Err(Refused::TooWide));
    }

    #[test]
    fn what_stays_in_a_corner() {
        let of = |a: f64| left_in_corner(5.0, a.to_radians());
        assert!((of(60.0) - 17.1213).abs() < 5e-5);
        assert!((of(120.0) - 1.3438).abs() < 5e-5);
        assert!((4.0 * of(90.0) - 21.460).abs() < 5e-4);
    }

    #[test]
    fn a_pocket_is_cut_from_the_middle_and_the_tool_keeps_to_it() {
        let island = polygon(&[(40.0, 20.0), (40.0, 40.0), (60.0, 40.0), (60.0, 20.0)]);
        let border = [plate(), island];
        let ways = rings(&border, 3.0, 0.2, 2.4).unwrap();
        let heights = Heights {
            travel: 20.0,
            start: 2.0,
        };
        let feeds = Feeds {
            cut: 500.0,
            down: 100.0,
        };
        let zs = depths(0.0, -5.0, 2.0);
        assert_eq!(zs.len(), 3);
        let entry = plunge(100.0);
        let all = pocket(&border, &ways, 3.2, &zs, 0.0, heights, feeds, true, &entry);
        let mut at = DVec3::new(0.0, 0.0, 20.0);
        for m in &all {
            let to = m.end(at);
            if to.z < 0.0 || at.z < 0.0 {
                let way = crate::moves::seen_from_above(m, at).unwrap();
                for k in 0..=10 {
                    let p = way.at(f64::from(k) / 10.0);
                    assert!(distance(&border, p) > 3.2 - 1e-5, "{m:?}");
                }
                // Down in the metal only with feed.
                let fast = matches!(m, Move::Rapid(_));
                assert!(!fast || to.z > at.z || to.z >= zs[1], "{m:?}");
            }
            at = to;
        }
        assert_eq!(at.z, 20.0);
    }

    #[test]
    fn an_outline_has_the_part_on_its_right() {
        let free = reversed(&plate());
        let way = beside(&[free], 5.0, 0.0).unwrap();
        assert!((length(&way[0]) - (320.0 + 10.0 * PI)).abs() < 1e-5);
        assert!(area(&way[0]) < 0.0, "with the clock");
    }
}
