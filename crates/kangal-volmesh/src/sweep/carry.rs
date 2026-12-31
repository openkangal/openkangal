// SPDX-License-Identifier: AGPL-3.0-or-later
//! The nodes inside a sweep: those of the start carried to each layer by the
//! even map that fits its outline best, and what the outline is off that map
//! spread inwards by the distance (after Staten and others 2011). Done from
//! both ends and mixed by the share of the way.

use super::links::Grid;
use super::section::Section;
use super::way::Way;
use super::Unswept;
use crate::MeshOptions;
use glam::{DMat3, DVec3};
use kangal_geom::brep::Solid;

/// The places of the points of the section on each layer.
pub(crate) type Layers = Vec<Vec<DVec3>>;

/// `v wᵀ`.
fn outer(v: DVec3, w: DVec3) -> DMat3 {
    DMat3::from_cols(v * w.x, v * w.y, v * w.z)
}

/// An outline about its mean place: what a fit needs of it.
struct Outline {
    middle: DVec3,
    normal: DVec3,
    arms: Vec<DVec3>,
}

impl Outline {
    /// `rings`: how many points each of its loops has.
    fn new(points: &[DVec3], rings: &[usize]) -> Outline {
        let middle = points.iter().sum::<DVec3>() / points.len() as f64;
        let arms: Vec<DVec3> = points.iter().map(|p| *p - middle).collect();
        let mut normal = DVec3::ZERO;
        let mut rest = arms.as_slice();
        for n in rings {
            let (own, after) = rest.split_at(*n);
            rest = after;
            for (k, d) in own.iter().enumerate() {
                normal += d.cross(own[(k + 1) % own.len()]);
            }
        }
        Outline {
            middle,
            normal: normal.normalize_or_zero(),
            arms,
        }
    }

    /// The even map that takes this outline nearest to `to`. Along the normal,
    /// of which a flat outline says nothing, it turns with it.
    fn fit(&self, to: &Outline) -> DMat3 {
        let half = self.arms.iter().map(|d| d.length_squared()).sum::<f64>() / 2.0;
        let mut both = outer(to.normal, self.normal) * half;
        let mut own = outer(self.normal, self.normal) * half;
        for (d, e) in self.arms.iter().zip(&to.arms) {
            both += outer(*e, *d);
            own += outer(*d, *d);
        }
        both * own.inverse()
    }
}

/// The way from one outline to those of all layers.
struct Carried<'a> {
    from: &'a Outline,
    /// For each layer the map, and what its outline is off it.
    maps: Vec<(DMat3, DVec3, Vec<DVec3>)>,
}

impl<'a> Carried<'a> {
    fn new(from: &'a Outline, to: &[Outline]) -> Carried<'a> {
        let each = to.iter().map(|o| {
            let map = from.fit(o);
            let off = |(d, e): (&DVec3, &DVec3)| *e - map * *d;
            let rest = from.arms.iter().zip(&o.arms).map(off).collect();
            (map, o.middle, rest)
        });
        Carried {
            from,
            maps: each.collect(),
        }
    }

    /// How much each point of the outline counts at `p`.
    fn weights(&self, p: DVec3) -> Vec<f64> {
        let arm = p - self.from.middle;
        let all = self.from.arms.iter();
        let mut out: Vec<f64> = (all.map(|d| 1.0 / arm.distance_squared(*d).max(1e-300))).collect();
        let sum: f64 = out.iter().sum();
        out.iter_mut().for_each(|w| *w /= sum);
        out
    }

    /// Where `p` comes to on layer `k`.
    fn place(&self, p: DVec3, weights: &[f64], k: usize) -> DVec3 {
        let (map, middle, rest) = &self.maps[k];
        let spread: DVec3 = weights.iter().zip(rest).map(|(w, r)| *w * *r).sum();
        *map * (p - self.from.middle) + *middle + spread
    }
}

pub(crate) fn nodes(
    solid: &Solid,
    opts: &MeshOptions,
    way: &Way,
    section: &Section,
    grids: &[Vec<Grid>],
    steps: &[f64],
) -> Result<Layers, Unswept> {
    let last = steps.len() - 1;
    // The outline: of each side all points but the last, which begins the
    // next one.
    let mut numbers: Vec<u32> = Vec::new();
    let mut rings = Vec::new();
    for ring in &section.rims {
        let before = numbers.len();
        for rim in ring {
            numbers.extend(&rim.nodes[..rim.nodes.len() - 1]);
        }
        rings.push(numbers.len() - before);
    }
    let on_layer = |k: usize| -> Vec<DVec3> {
        let rows = grids.iter().flatten().map(|g| &g.rows[k]);
        rows.flat_map(|row| &row[..row.len() - 1])
            .copied()
            .collect()
    };
    let places: Vec<Vec<DVec3>> = (0..=last).map(on_layer).collect();
    let outlines: Vec<Outline> = places.iter().map(|p| Outline::new(p, &rings)).collect();
    if outlines.iter().any(|o| o.normal == DVec3::ZERO) {
        return super::because("a section along the way has no area");
    }
    let mut out: Layers = vec![section.points.clone(); last + 1];
    let mut on_rim = vec![false; section.points.len()];
    for (i, n) in numbers.iter().enumerate() {
        on_rim[*n as usize] = true;
        for (own, places) in out.iter_mut().zip(&places) {
            own[*n as usize] = places[i];
        }
    }
    let inner: Vec<usize> = (0..on_rim.len()).filter(|n| !on_rim[*n]).collect();
    let up = Carried::new(&outlines[0], &outlines);
    let surface = &solid.faces[way.to].surface;
    for &n in &inner {
        opts.check_stop()?;
        let start = section.points[n];
        let weights = up.weights(start);
        out[last][n] = surface.closest(up.place(start, &weights, last)).1;
        for (k, own) in out.iter_mut().enumerate().take(last).skip(1) {
            own[n] = up.place(start, &weights, k) * (1.0 - steps[k]);
        }
    }
    let down = Carried::new(&outlines[last], &outlines);
    for &n in &inner {
        opts.check_stop()?;
        let end = out[last][n];
        let weights = down.weights(end);
        for (k, own) in out.iter_mut().enumerate().take(last).skip(1) {
            own[n] += down.place(end, &weights, k) * steps[k];
        }
    }
    Ok(out)
}

#[cfg(test)]
#[path = "carry_tests.rs"]
mod tests;
