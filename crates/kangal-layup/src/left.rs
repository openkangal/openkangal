// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is left of a ply when the finished part was drilled, milled or trimmed
//! (docs/design/composites.md, "Cut after curing").
//!
//! The middle of a ply stands for its whole thickness: a place of it is left
//! when the point above it, at the height of its middle, lies in the finished
//! part. The cloth is looked at mesh by mesh; a mesh that is cut is divided
//! until the piece in doubt no longer counts.

use crate::error::LayupError;
use crate::flat::{clipped, moments, Cloth, Pattern};
use crate::net::Net;
use glam::{DVec2, DVec3};

/// So often a mesh is halved both ways.
const DEEPEST: usize = 5;
/// The corners of a piece are looked at this far towards its middle, as a part of
/// the way: on the edge itself nothing says inside or outside.
const INWARDS: f64 = 0.02;

struct Look<'a> {
    net: &'a Net,
    /// Is the ply there, at a place of the skin?
    there: &'a dyn Fn(DVec3) -> Result<bool, LayupError>,
    /// Places in the flat cloth where edges of the finished part pass.
    edges: Vec<DVec2>,
    area: f64,
    first: DVec3,
}

impl Look<'_> {
    fn on_part(&self, flat: DVec2) -> Result<DVec3, LayupError> {
        let missed = LayupError::NotCovered {
            at: self.net.seed(),
        };
        self.net.lifted(flat).ok_or(missed)
    }

    /// The rings within the square from `low`, `size` wide.
    fn look(
        &mut self,
        rings: &[Vec<DVec2>],
        low: DVec2,
        size: f64,
        depth: usize,
    ) -> Result<(), LayupError> {
        let high = low + DVec2::splat(size);
        let cut = |r: &Vec<DVec2>| {
            let own = clipped(&clipped(r, DVec2::X, low.x), -DVec2::X, -high.x);
            clipped(&clipped(&own, DVec2::Y, low.y), -DVec2::Y, -high.y)
        };
        let own: Vec<Vec<DVec2>> = rings.iter().map(cut).filter(|r| r.len() > 2).collect();
        // Holes count against the ring around them.
        let (twice, first) = own
            .iter()
            .map(|r| moments(r))
            .fold((0.0, DVec2::ZERO), |(a, c): (f64, DVec2), (b, d)| {
                (a + b, c + d)
            });
        if twice.abs() <= 1e-12 * size * size {
            return Ok(());
        }
        let centre = first / twice;
        let mut places = vec![centre];
        places.extend(own[0].iter().map(|p| p.lerp(centre, INWARDS)));
        let mut left = 0;
        for p in &places {
            left += usize::from((self.there)(self.on_part(*p)?)?);
        }
        let within = |p: &DVec2| p.cmpge(low).all() && p.cmple(high).all();
        let same = left == 0 || left == places.len();
        if depth == 0 || (same && !self.edges.iter().any(within)) {
            let area = 0.5 * twice * left as f64 / places.len() as f64;
            self.area += area;
            self.first += self.on_part(centre)? * area;
            return Ok(());
        }
        let half = 0.5 * size;
        for x in [0.0, half] {
            for y in [0.0, half] {
                self.look(&own, low + DVec2::new(x, y), half, depth - 1)?;
            }
        }
        Ok(())
    }
}

impl Net {
    /// The cloth of a pattern as far as the ply is still `there`, asked of
    /// places of the skin. `edges`: places of the skin over or under the edges
    /// of the finished part, so that nothing small is passed over. `None`:
    /// nothing is left.
    pub fn cloth_left(
        &self,
        pattern: &Pattern,
        edges: &[DVec3],
        there: &dyn Fn(DVec3) -> Result<bool, LayupError>,
    ) -> Result<Option<Cloth>, LayupError> {
        let rings: Vec<Vec<DVec2>> = pattern.loops.iter().map(|l| Pattern::around(l)).collect();
        let mesh = self.mesh();
        let [low, high] = pattern.bounds();
        let edges = edges.iter().filter_map(|p| Some(self.flat(*p)?.1));
        let mut look = Look {
            net: self,
            there,
            edges: edges.collect(),
            area: 0.0,
            first: DVec3::ZERO,
        };
        let from = (low / mesh).floor();
        let count = (high / mesh).floor() - from;
        for j in 0..=count.y as usize {
            for i in 0..=count.x as usize {
                let at = (from + DVec2::new(i as f64, j as f64)) * mesh;
                look.look(&rings, at, mesh, DEEPEST)?;
            }
        }
        Ok((look.area > 0.0).then(|| Cloth {
            area: look.area,
            centre: look.first / look.area,
        }))
    }
}

#[cfg(test)]
mod tests {
    use crate::net::{Drape, Net};
    use crate::test_skins::{close, plate, rectangle, skin, v};
    use glam::DVec3;

    fn net_of(area: &crate::Area, s: &crate::Skin) -> Net {
        let how = Drape {
            seed: v(50.0, 50.0, 0.0),
            along: DVec3::X,
            mesh: 5.0,
        };
        Net::drape(s, area, &how).unwrap()
    }

    #[test]
    fn a_hole_takes_its_area_out_of_a_ply() {
        let s = skin(&plate(100.0, 100.0));
        let whole = rectangle(&s, [0.0, 100.0], [0.0, 100.0]);
        let net = net_of(&whole, &s);
        let pattern = net.pattern(&whole).unwrap().to_cut().unwrap();
        for (radius, off) in [(10.0, 2.0), (0.7, 0.1)] {
            let middle = v(40.0, 30.0, 0.0);
            let rim: Vec<DVec3> = (0..16)
                .map(|n| middle + radius * DVec3::X.rotate_towards(DVec3::Y, 0.1 * f64::from(n)))
                .collect();
            let there = |p: DVec3| Ok(p.distance(middle) > radius);
            let left = net.cloth_left(&pattern, &rim, &there).unwrap().unwrap();
            let wanted = 10_000.0 - std::f64::consts::PI * radius * radius;
            close(left.area, wanted, off);
        }
        // Milled away beyond x = 85, whatever the meshes.
        let left = net.cloth_left(&pattern, &[], &|p| Ok(p.x < 85.0));
        let left = left.unwrap().unwrap();
        close(left.area, 8500.0, 5.0);
        close(left.centre.x, 42.5, 0.05);
        let none = net.cloth_left(&pattern, &[], &|_| Ok(false)).unwrap();
        assert!(none.is_none());
    }
}
