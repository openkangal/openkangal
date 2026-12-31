// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nodes that are fixed to the surface of a wall or of a solid and turn with it.
//! Design: `docs/design/walls-in-a-blow.md`, "Joints".
//!
//! `x = shares of the corners + above * mean of the normals around`. With the
//! normal of one triangle alone the turning would jump from one to the next, and a
//! wall laid on another would seem to be stretched.

use crate::bodies::{Bodies, State};
use crate::skin::{Facet, Skin};
use crate::vec3::{add_to, cross, dot, doubled, length, scale, sub, unit, V3};
use std::collections::BTreeMap;

/// Triangles that lie flatter than this to the one under the node, as the cosine
/// between both, belong to the same surface.
pub(crate) const LEVEL: f64 = 0.7;

/// How a node is fixed.
#[derive(Clone)]
pub(crate) struct Fixed {
    /// The place in the plane of its triangle.
    shares: V3,
    /// How far off it stands along the mean normal.
    above: f64,
    /// The triangles that make the mean, with their parts; none when it lies in the
    /// plane.
    around: Vec<(Facet, f64)>,
}

/// A triangle now: its normal, and the slopes of the shares of its corners.
pub(crate) struct Plane {
    pub normal: V3,
    pub slopes: [V3; 3],
}

impl Plane {
    /// `None` for one without an area.
    pub fn of(t: [V3; 3]) -> Option<Plane> {
        let twice = doubled(t);
        let normal = unit(twice)?;
        let size = 1.0 / length(twice);
        let slope = |i: usize| {
            let side = sub(t[(i + 2) % 3], t[(i + 1) % 3]);
            scale(cross(normal, side), size)
        };
        Some(Plane {
            normal,
            slopes: [slope(0), slope(1), slope(2)],
        })
    }
}

/// The triangles around each node of all surfaces.
pub(crate) type Around = BTreeMap<u32, Vec<Facet>>;

/// Those around the corners of `on`.
pub(crate) fn around(bodies: &Bodies, skin: &Skin, on: impl Iterator<Item = Facet>) -> Around {
    let mut out: Around = on.flatten().map(|n| (n, Vec::new())).collect();
    if !out.is_empty() {
        let thin = bodies.sheets.iter().flat_map(|s| s.triangles.iter());
        for facet in skin.facets.iter().flatten().chain(thin) {
            for n in facet {
                if let Some(own) = out.get_mut(n) {
                    own.push(*facet);
                }
            }
        }
    }
    out
}

impl Fixed {
    /// Fixes the drawn node `x` to the triangle `facet`, at whose corners it has the
    /// shares `weights`. `free`: may this triangle hand on what turns the node?
    pub fn new(
        bodies: &Bodies,
        around: &Around,
        (x, facet, weights): (V3, Facet, V3),
        free: impl Fn(&Facet) -> bool,
    ) -> Option<Fixed> {
        let drawn = |f: Facet| f.map(|n| bodies.places[n as usize]);
        let t = drawn(facet);
        let own = Plane::of(t)?;
        let height = dot(own.normal, sub(x, t[0]));
        let mut parts: BTreeMap<Facet, f64> = BTreeMap::new();
        if height.abs() > 1e-6 * length(doubled(t)).sqrt() {
            for (n, w) in facet.iter().zip(weights) {
                // Those that lie level, seen from the same side.
                let level = |f: &Facet| {
                    let along = dot(unit(doubled(drawn(*f)))?, own.normal);
                    let [a, b, c] = *f;
                    let seen = if along > 0.0 { [a, b, c] } else { [a, c, b] };
                    (along.abs() > LEVEL && free(f)).then_some(seen)
                };
                let all = around.get(n).into_iter().flatten();
                let near: Vec<Facet> = all.filter_map(level).collect();
                let size = |f: &Facet| length(doubled(drawn(*f)));
                let whole: f64 = near.iter().map(size).sum();
                for f in near {
                    *parts.entry(f).or_default() += w * size(&f) / whole;
                }
            }
            if parts.is_empty() {
                parts.insert(facet, 1.0);
            }
        }
        let mut mean = [0.0; 3];
        for (f, part) in &parts {
            add_to(&mut mean, unit(doubled(drawn(*f)))?, *part);
        }
        // Along the mean normal down to the plane.
        let above = match parts.is_empty() {
            true => 0.0,
            false => height / dot(own.normal, mean),
        };
        let mut foot = x;
        add_to(&mut foot, mean, -above);
        let shares = [0, 1, 2].map(|i| dot(own.slopes[i], sub(foot, t[(i + 1) % 3])));
        let mut around: Vec<(Facet, f64)> = parts.into_iter().collect();
        around.retain(|p| p.1 != 0.0);
        Some(Fixed {
            shares,
            above,
            around,
        })
    }

    /// The nodes that turn it.
    pub fn leans_on(&self) -> impl Iterator<Item = u32> + '_ {
        self.around.iter().flat_map(|p| p.0)
    }

    fn planes<'a>(
        &'a self,
        bodies: &'a Bodies,
        state: &'a State,
    ) -> impl Iterator<Item = (&'a Facet, f64, Plane)> + 'a {
        self.around.iter().filter_map(move |(f, part)| {
            let t = f.map(|c| bodies.at(state, c as usize));
            // A triangle that was crushed is told elsewhere.
            Some((f, self.above * part, Plane::of(t)?))
        })
    }

    /// Where it is.
    pub fn place(&self, bodies: &Bodies, state: &State, facet: Facet) -> V3 {
        let mut out = [0.0; 3];
        for (c, w) in facet.iter().zip(self.shares) {
            add_to(&mut out, bodies.at(state, *c as usize), w);
        }
        for (_, by, plane) in self.planes(bodies, state) {
            add_to(&mut out, plane.normal, by);
        }
        out
    }

    /// Its speed by those of the others.
    pub fn speed(&self, bodies: &Bodies, state: &State, facet: Facet) -> V3 {
        let mut out = [0.0; 3];
        for (c, w) in facet.iter().zip(self.shares) {
            add_to(&mut out, state.v[*c as usize], w);
        }
        for (f, by, plane) in self.planes(bodies, state) {
            for (c, slope) in f.iter().zip(plane.slopes) {
                let up = dot(plane.normal, state.v[*c as usize]);
                add_to(&mut out, slope, -by * up);
            }
        }
        out
    }

    /// Gives the force `own` on it to the others.
    pub fn give(
        &self,
        (bodies, state): (&Bodies, &State),
        facet: Facet,
        own: V3,
        force: &mut [V3],
    ) {
        for (c, w) in facet.iter().zip(self.shares) {
            add_to(&mut force[*c as usize], own, w);
        }
        for (f, by, plane) in self.planes(bodies, state) {
            for (c, slope) in f.iter().zip(plane.slopes) {
                add_to(&mut force[*c as usize], plane.normal, -by * dot(slope, own));
            }
        }
    }

    /// How strongly the way of each node around reaches it by the turning.
    pub fn turned_by(&self, bodies: &Bodies, state: &State) -> BTreeMap<u32, f64> {
        let mut out = BTreeMap::new();
        for (f, by, plane) in self.planes(bodies, state) {
            for (c, slope) in f.iter().zip(plane.slopes) {
                *out.entry(*c).or_default() += by.abs() * length(slope);
            }
        }
        out
    }
}
