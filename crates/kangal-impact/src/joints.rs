// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a wall ends on something: which corners the joint sees there, and what
//! it does to the step. Design: `docs/design/walls-in-a-blow.md`, "Joints".

use crate::bodies::{Bodies, State};
use crate::bond::Follower;
use crate::fixed::{around, Around, LEVEL};
use crate::skin::{Facet, Skin};
use glam::DVec3;
use kangal_field::larger;
use std::collections::{BTreeMap, BTreeSet};

/// The corner a joint looks at is at least this part of the size of a triangle
/// away from the side that ends there.
const AWAY: f64 = 0.4;

/// The nodes that are fixed to something, and what there is to be fixed to.
pub(crate) struct Ends<'a> {
    bodies: &'a Bodies,
    /// Of each node that is fixed the triangle.
    fixed: BTreeMap<u32, Facet>,
    /// The triangles around each corner of those.
    around: Around,
}

fn place(bodies: &Bodies, n: u32) -> DVec3 {
    DVec3::from_array(bodies.places[n as usize])
}

/// Twice the area along the normal.
fn across(t: [DVec3; 3]) -> DVec3 {
    (t[1] - t[0]).cross(t[2] - t[0])
}

impl<'a> Ends<'a> {
    pub fn new(bodies: &'a Bodies, skin: &Skin, followers: &[Follower]) -> Ends<'a> {
        let own = followers.iter().filter(|f| f.fixed.is_some());
        let fixed: BTreeMap<u32, Facet> = own.map(|f| (f.node, f.facet)).collect();
        let around = around(bodies, skin, fixed.values().copied());
        Ends {
            bodies,
            fixed,
            around,
        }
    }

    pub fn place(&self, n: u32) -> DVec3 {
        place(self.bodies, n)
    }

    /// Does the side `ends` with these corners across it end on something? Then the
    /// corner whose triangle stands off, and those the joint sees on the other
    /// side of it. Where a triangle lies on the other wall with all its corners the
    /// turning goes over by these.
    pub fn of(&self, ends: [u32; 2], corners: &[u32]) -> Option<(u32, Vec<u32>)> {
        let [one, two] = ends.map(|n| self.fixed.get(&n));
        let (one, two) = (one?, two?);
        if corners.iter().any(|c| self.fixed.contains_key(c)) {
            return None;
        }
        let corner = *corners.first()?;
        let [a, b] = ends.map(|n| self.place(n));
        let under = across(one.map(|n| self.place(n)));
        let level = under.try_normalize()?;
        let side = (b - a).cross(level).try_normalize()?;
        let far = AWAY * under.length().sqrt();
        let middle = 0.5 * (a + b);
        let near: BTreeSet<u32> = (one.iter().chain(two))
            .filter_map(|n| self.around.get(n))
            .flatten()
            .filter(|f| {
                let own = across(f.map(|n| self.place(n))).normalize_or_zero();
                own.dot(level).abs() > LEVEL
            })
            .flatten()
            .copied()
            .collect();
        // The nearest on each side.
        let mut best: [Option<(f64, u32)>; 2] = [None; 2];
        for n in near {
            let off = self.place(n) - middle;
            let aside = off.dot(side);
            if aside.abs() < far || ends.contains(&n) || n == corner {
                continue;
            }
            let own = &mut best[usize::from(aside > 0.0)];
            if own.is_none_or(|b| off.length() < b.0) {
                *own = Some((off.length(), n));
            }
        }
        let on: Vec<u32> = best.into_iter().flatten().map(|b| b.1).collect();
        (!on.is_empty()).then_some((corner, on))
    }
}

/// `quick`: what springs add to the square of the frequency of each node. A node
/// that is fixed to others is none of its own: what it has goes to those, and what
/// its triangles pull by the arm over their plane. `fastest` fills in the square of
/// the highest frequency of the triangles at each node.
pub(crate) fn pass_on(
    bodies: &Bodies,
    state: &State,
    followers: &[Follower],
    quick: &mut [f64],
    fastest: impl FnOnce(&mut [f64]),
) {
    if followers.iter().all(|f| f.fixed.is_none()) {
        return;
    }
    let mut own = vec![0.0; quick.len()];
    fastest(&mut own);
    for f in followers.iter().filter(|f| f.fixed.is_some()) {
        let n = f.node as usize;
        let Some(fixed) = &f.fixed else { continue };
        let turned = fixed.turned_by(bodies, state);
        let whole: f64 = 1.0 + turned.values().sum::<f64>();
        let springs = std::mem::take(&mut quick[n]);
        // The share of the mass, and by the turning.
        let mut parts: BTreeMap<u32, [f64; 2]> = BTreeMap::new();
        for (c, w) in f.facet.iter().zip(f.weights) {
            parts.entry(*c).or_default()[0] += w;
        }
        for (c, by) in turned {
            parts.entry(c).or_default()[1] += by;
        }
        for (c, [w, by]) in parts {
            let mass = bodies.inertia[c as usize];
            // Held, or rigid.
            if mass <= 0.0 {
                continue;
            }
            // Its triangles pull along with those of the corner anyway, for the mass
            // that they share; only what the arm adds counts.
            let more = springs * (w + by) * whole + own[n] * ((w + by) * whole - w);
            quick[c as usize] += larger(more, 0.0) * bodies.mass[n] / mass;
        }
    }
}
