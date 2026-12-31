// SPDX-License-Identifier: AGPL-3.0-or-later
//! How high the layers reach over each point of the wall.
//!
//! As high as asked for, but no higher than half of the largest ball of fluid that touches
//! the wall there: every point nearer to the wall than that ball is large has only this one
//! nearest point, so columns that stand on their feet never cross. In a square corner the
//! ball is as large as the way to the edge, and the layers run out in it as a wedge; in a slit
//! each side takes a quarter. Nowhere does the height change faster than by [`SLOPE`] along
//! the wall.

use super::super::halving::Halved;
use super::super::rims::Rims;
use super::Why;
use crate::layers::Layers;
use crate::region::{Nearest, Opening};
use crate::{parallel, FlowError};
use glam::DVec3;
use std::collections::HashMap;

/// Of the ball, the part the layers take.
const SHARE: f64 = 0.5;
/// How much higher the layers get per length along the wall, at most: 17 degrees.
const SLOPE: f64 = 0.3;
/// Walls that turn by less than this seen from each other are one smooth wall in flat
/// pieces: the cosine of 20 degrees.
const SMOOTH: f64 = 0.939_692_620_785_908_4;
/// And such a wall rises no steeper from one of its points to another: the sine of the same.
const RISE: f64 = 0.342_020_143_325_668_7;
/// So many cells beside an opening the wall is as the cells know it: there it is taken
/// farther inside (`closing.rs`).
const FREE: f64 = 3.0;
/// Of the first layer, lower than this there is none.
const LEAST: f64 = 0.5;
/// A stop that says no more than this much less than those known is left out.
const NEWS: f64 = 0.9;
/// Operations for a look at one place of the wall.
const WORK: usize = 20_000;

/// A place where the layers cannot be as high as asked for.
#[derive(Clone, Copy, Debug)]
struct Stop {
    at: DVec3,
    height: f64,
    why: Why,
}

pub(in super::super) struct Reach {
    layers: Layers,
    total: f64,
    /// The size of the smallest cells.
    fine: f64,
    openings: Vec<Rim>,
    stops: Vec<Stop>,
    /// The stops by the box they lie in, and how large the boxes are: beyond the next one a
    /// stop says nothing.
    boxes: HashMap<[i64; 3], Vec<u32>>,
    side: f64,
}

struct Rim {
    through: DVec3,
    radius: f64,
    rings: Vec<Vec<DVec3>>,
}

impl Rim {
    /// How far a point of a wall is from the rim, if that is less than `far`.
    fn away(&self, p: DVec3, far: f64) -> Option<f64> {
        if p.distance(self.through) > self.radius + far {
            return None;
        }
        let sides = (self.rings.iter()).flat_map(|r| r.iter().zip(r.iter().cycle().skip(1)));
        let away = sides.map(|(a, b)| {
            let along = *b - *a;
            let t = (p - *a).dot(along) / along.length_squared().max(1e-300);
            (*a + along * t.clamp(0.0, 1.0)).distance(p)
        });
        Some(away.fold(f64::INFINITY, f64::min)).filter(|a| *a < far)
    }
}

impl Reach {
    /// `walls`: as they are; `halved`: cells made for them.
    pub fn new(
        layers: &Layers,
        walls: &Rims,
        halved: &Halved,
        openings: &[Opening],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Reach, FlowError> {
        if !layers.is_usable() {
            return Err(FlowError::BadInput("the flat cells along the walls"));
        }
        let total = layers.total();
        let sizes = halved.cells.iter().map(|k| halved.extent(*k).1);
        let fine = sizes.fold(f64::INFINITY, |a, s| a.min(s.min_element()));
        let rim = |o: &Opening| Rim {
            through: o.through,
            radius: (o.rim.iter().flatten())
                .map(|r| r.distance(o.through))
                .fold(0.0, f64::max),
            rings: o.rim.clone(),
        };
        let mut out = Reach {
            layers: layers.clone(),
            total,
            fine,
            openings: openings.iter().map(rim).collect(),
            stops: Vec::new(),
            boxes: HashMap::new(),
            side: total / SLOPE,
        };
        let keep = halved.lines.keep;
        let found = parallel::collect(halved.cells.len(), WORK, |i| {
            let (middle, size) = halved.extent(halved.cells[i]);
            let n = walls.bare(middle);
            let away = n.distance.abs();
            if away > 0.5 * size.length() {
                return None;
            }
            let free = (0..3).filter(|a| !keep[*a]).map(|a| size[a]);
            let size = free.fold(0.0, kangal_field::larger).max(fine);
            // On the wall itself the way out of it is not known; a cell beside it tells.
            let out_of = (middle - n.point) * n.distance.signum();
            let normal = (away > 1e-6 * size).then(|| out_of / away)?;
            out.stop(walls, &n, normal, size)
        });
        if stopped() {
            return Err(FlowError::Stopped);
        }
        let mut found: Vec<Stop> = found.into_iter().flatten().collect();
        found.sort_by(|a, b| a.height.total_cmp(&b.height));
        for s in found {
            if s.height <= NEWS * out.by_stops(s.at).0 || s.height == 0.0 {
                let (own, number) = (out.box_of(s.at), out.stops.len() as u32);
                out.boxes.entry(own).or_default().push(number);
                out.stops.push(s);
            }
        }
        Ok(out)
    }

    pub fn layers(&self) -> &Layers {
        &self.layers
    }

    /// The height of all layers where they have room.
    pub fn total(&self) -> f64 {
        self.total
    }

    /// Whether the wall lets them have that height at a point of it.
    fn stop(&self, walls: &Rims, n: &Nearest, normal: DVec3, size: f64) -> Option<Stop> {
        let stop = |height, why| {
            Some(Stop {
                at: n.point,
                height,
                why,
            })
        };
        if !self.layers.has(n.face) {
            return stop(0.0, Why::Beside);
        }
        // A wall the cells lose between their corners has none on either side.
        let inside = |deep: f64| walls.bare(n.point - normal * deep).distance < 0.0;
        if !(inside(0.5 * size) && inside(size)) {
            return stop(0.0, Why::Thin);
        }
        let height = SHARE * ball(walls, n.point, normal, self.total / SHARE);
        if height < self.total * (1.0 - 1e-9) {
            return stop(height, Why::Room);
        }
        None
    }

    fn box_of(&self, p: DVec3) -> [i64; 3] {
        (p / self.side).floor().as_i64vec3().to_array()
    }

    /// The height the stops around a point leave, and why it is less than asked for.
    fn by_stops(&self, p: DVec3) -> (f64, Option<Why>) {
        let mut out = (self.total, None);
        if self.stops.is_empty() {
            return out;
        }
        let [x, y, z] = self.box_of(p);
        for c in 0..27 {
            let there = [x + c % 3 - 1, y + c / 3 % 3 - 1, z + c / 9 - 1];
            for i in self.boxes.get(&there).into_iter().flatten() {
                let s = &self.stops[*i as usize];
                let height = s.height + SLOPE * s.at.distance(p);
                if height < out.0 {
                    out = (height, Some(s.why));
                }
            }
        }
        out
    }

    /// The height over a point of the wall, and why it is less than asked for.
    pub fn told(&self, n: &Nearest) -> (f64, Option<Why>) {
        if !self.layers.has(n.face) {
            return (0.0, Some(Why::Beside));
        }
        let mut out = self.by_stops(n.point);
        let beside = FREE * self.fine;
        for o in &self.openings {
            let Some(away) = o.away(n.point, beside + self.side) else {
                continue;
            };
            let height = SLOPE * (away - beside).max(0.0);
            if height < out.0 {
                out = (height, Some(Why::Opening));
            }
        }
        if out.0 < LEAST * self.layers.first {
            out.0 = 0.0;
        }
        out
    }

    pub fn at(&self, n: &Nearest) -> f64 {
        self.told(n).0
    }

    /// How far a point lies above the layers over its foot, negative within them. Right on
    /// their upper side counts as a little within: a level that runs through the corners of
    /// cells would have its pieces between the cells and in none of them.
    pub fn level(&self, n: &Nearest) -> f64 {
        let height = self.at(n);
        let above = n.distance - height;
        let near = 1e-3 * self.fine;
        if height > 0.0 && above.abs() < near {
            -near
        } else {
            above
        }
    }
}

/// The radius of the largest ball of fluid that touches the wall in `foot`, no more than
/// `most`. `normal`: out of the wall there.
fn ball(walls: &Rims, foot: DVec3, normal: DVec3, most: f64) -> f64 {
    let mut r = most;
    for _ in 0..30 {
        let middle = foot + normal * r;
        let n = walls.bare(middle);
        let away = middle.distance(n.point);
        if n.distance > 0.0 && away >= r * (1.0 - 1e-6) {
            break;
        }
        let out_of = (middle - n.point) * n.distance.signum();
        let way = n.point - foot;
        let up = way.dot(normal);
        // The far side of a wall opposite looks the same way too, but stands above.
        let smooth = out_of.dot(normal) > SMOOTH * away && up < RISE * way.length();
        if smooth || up <= 0.0 {
            break;
        }
        // The ball through both points that touches the wall in the first.
        let next = way.length_squared() / (2.0 * up);
        if next >= r * (1.0 - 1e-9) {
            break;
        }
        r = next;
    }
    r
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::walls::{Block, Joined};
    use crate::Walls;

    fn largest(walls: &dyn Walls, foot: DVec3, normal: DVec3) -> f64 {
        ball(&Rims::new(walls, &[]), foot, normal, 10.0)
    }

    #[test]
    fn the_ball_is_as_large_as_the_room() {
        let block = |low: [f64; 3], high: [f64; 3], face| Block {
            low: low.into(),
            high: high.into(),
            face,
        };
        let floor = || block([-9.0, -1.0, -9.0], [9.0, 0.0, 9.0], 1);
        // In a square corner as large as the way to the edge.
        let corner = Joined(vec![
            Box::new(floor()),
            Box::new(block([-9.0, -1.0, -9.0], [0.0, 9.0, 9.0], 2)),
        ]);
        let r = largest(&corner, DVec3::X * 0.3, DVec3::Y);
        assert!((r - 0.3).abs() < 1e-5, "{r}");
        // In a slit half as large as it is wide.
        let slit = Joined(vec![
            Box::new(floor()),
            Box::new(block([-9.0, 0.2, -9.0], [9.0, 1.0, 9.0], 2)),
        ]);
        let r = largest(&slit, DVec3::ZERO, DVec3::Y);
        assert!((r - 0.1).abs() < 1e-5, "{r}");
        // Above a flat floor there is no end.
        assert_eq!(largest(&floor(), DVec3::ZERO, DVec3::Y), 10.0);
    }
}
