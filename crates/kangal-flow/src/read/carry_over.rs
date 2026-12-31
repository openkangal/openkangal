// SPDX-License-Identifier: AGPL-3.0-or-later
//! A flow computed in other cells, as something to begin from: that of cells twice as large
//! brings the finer ones near the end in a few rounds.

use super::near::Near;
use crate::{parallel, Flow, Mesh, Start, Walls};
use glam::DVec3;

/// Balls free of walls on the way from one middle to another, at most; with more it runs along
/// a wall.
const BALLS: usize = 24;
/// A ball smaller than this part of the way stands on a wall.
const LEAST: f64 = 1e-3;

/// Is there no wall between two places in the fluid? Followed ball by ball, so a sheet is not
/// missed however thin it is.
fn sees(walls: &dyn Walls, a: DVec3, b: DVec3) -> bool {
    let long = a.distance(b);
    let mut far = 0.0;
    for _ in 0..BALLS {
        let free = walls.nearest(a.lerp(b, far / long)).distance;
        if far + free >= long {
            return true;
        }
        if free < LEAST * long {
            return false;
        }
        far += free;
    }
    false
}

/// The cell of `own` whose middle is nearest to that of each cell of `new`, on the same side of
/// the walls; behind a thin wall that hides all of them the nearest.
pub(crate) fn parents(own: &Mesh, new: &Mesh, walls: &dyn Walls) -> Vec<u32> {
    let fluid = Near::new(own.centre[..own.fluid].to_vec());
    parallel::collect(new.fluid, 3000, |i| {
        let at = new.centre[i];
        let near = fluid.weights(at);
        let seen = |n: &&(u32, f64)| sees(walls, at, own.centre[n.0 as usize]);
        near.iter().find(seen).or(near.first()).map_or(0, |n| n.0)
    })
}

impl Flow {
    /// To begin the flow in the cells of `new` from this one, computed in those of `own`: in
    /// each cell the mean of the nearest earlier ones on its side of the walls, so that no
    /// value leaves what they had.
    pub fn carried_over(&self, own: &Mesh, new: &Mesh, walls: &dyn Walls) -> Start {
        let fluid = Near::new(own.centre[..own.fluid].to_vec());
        let from = parallel::collect(new.fluid, 3000, |i| {
            let at = new.centre[i];
            let mut near = fluid.weights(at);
            let nearest = near.first().copied();
            near.retain(|(o, _)| sees(walls, at, own.centre[*o as usize]));
            let sum: f64 = near.iter().map(|n| n.1).sum();
            match nearest {
                // Behind a thin wall all are on the other side: better that than nothing.
                Some((o, _)) if near.is_empty() => vec![(o, 1.0)],
                _ => near.into_iter().map(|(o, w)| (o, w / sum)).collect(),
            }
        });
        let mean = |v: &[f64]| -> Vec<f64> {
            if v.len() < own.fluid {
                return Vec::new();
            }
            let one = |f: &Vec<(u32, f64)>| f.iter().map(|(o, w)| v[*o as usize] * w).sum();
            from.iter().map(one).collect()
        };
        let velocity = |f: &Vec<(u32, f64)>| -> DVec3 {
            f.iter().map(|(o, w)| self.velocity[*o as usize] * *w).sum()
        };
        let mut temperature = mean(&self.temperature);
        if !temperature.is_empty() && new.cells() > new.fluid {
            temperature = match own.cells() > own.fluid && self.temperature.len() == own.cells() {
                true => {
                    let solid = Near::new(own.centre[own.fluid..].to_vec());
                    let there = &new.centre[new.fluid..];
                    let one = |p: &DVec3| {
                        let o = solid.nearest(*p).unwrap_or(0) as usize;
                        self.temperature[own.fluid + o]
                    };
                    temperature.extend(there.iter().map(one));
                    temperature
                }
                false => Vec::new(),
            };
        }
        let t = self.turbulence.as_ref();
        Start {
            velocity: from.iter().map(velocity).collect(),
            pressure: mean(&self.pressure),
            temperature,
            k: t.map_or(Vec::new(), |t| mean(&t.k)),
            omega: t.map_or(Vec::new(), |t| mean(&t.omega)),
            burnt: Vec::new(),
            gases: self.gases.iter().map(|g| mean(g)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{blocks, Block, NoWalls};

    fn flow_on(mesh: &Mesh, of: impl Fn(DVec3) -> f64) -> Flow {
        Flow {
            velocity: mesh.centre.iter().map(|p| DVec3::X * of(*p)).collect(),
            pressure: mesh.centre.iter().map(|p| of(*p)).collect(),
            ..Flow::default()
        }
    }

    #[test]
    fn finer_cells_begin_within_what_the_larger_ones_had() {
        let [coarse, fine] = [4, 8].map(|n| blocks([n; 3], [false; 3], |p| p));
        let start = flow_on(&coarse, |p| p.x).carried_over(&coarse, &fine, &NoWalls);
        assert_eq!(start.velocity.len(), fine.fluid);
        assert!(start.k.is_empty() && start.temperature.is_empty());
        for (u, p) in start.velocity.iter().zip(&fine.centre) {
            assert!((0.125 - 1e-12..=0.875 + 1e-12).contains(&u.x));
            assert!((u.x - p.x).abs() < 0.2, "{p} {}", u.x);
        }
        // On the same cells nothing changes.
        let same = flow_on(&coarse, |p| p.y).carried_over(&coarse, &coarse, &NoWalls);
        for (p, c) in same.pressure.iter().zip(&coarse.centre) {
            assert!((p - c.y).abs() < 1e-12);
        }
    }

    #[test]
    fn a_halved_cell_knows_which_one_it_was() {
        let [coarse, fine] = [4, 8].map(|n| blocks([n; 3], [false; 3], |p| p));
        let from = parents(&coarse, &fine, &NoWalls);
        assert_eq!(from.len(), fine.fluid);
        for (c, p) in from.iter().zip(&fine.centre) {
            let way = *p - coarse.centre[*c as usize];
            assert!((way.abs() - DVec3::splat(1.0 / 16.0)).length() < 1e-12);
        }
    }

    #[test]
    fn a_wall_between_two_streams_keeps_them_apart() {
        let [coarse, fine] = [4, 8].map(|n| blocks([n; 3], [false; 3], |p| p));
        let wall = Block {
            low: DVec3::new(-1.0, 0.49, -1.0),
            high: DVec3::new(2.0, 0.51, 2.0),
            face: 0,
        };
        let side = |p: DVec3| if p.y > 0.5 { 1.0 } else { -1.0 };
        let start = flow_on(&coarse, side).carried_over(&coarse, &fine, &wall);
        for (u, p) in start.velocity.iter().zip(&fine.centre) {
            assert!((u.x - side(*p)).abs() < 1e-12, "{p} {}", u.x);
        }
    }
}
