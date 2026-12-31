// SPDX-License-Identifier: AGPL-3.0-or-later
//! How large the hole is that broken elements leave in a wall
//! (docs/design/impact-cases.md, "Shields").
//!
//! At a missing element the wall is open when nothing of it is left on the
//! line square through it, from one outside to the other: a wall that lost
//! only a layer is not. Each open element takes of the area its volume over
//! the thickness of the wall there.

use crate::parted::{lumps, middles};
use crate::Meshed;
use glam::DVec3;
use kangal_field::solid::Solid;
use kangal_field::Mesh;
use kangal_geom::geom::{ray_triangle, Ray, Tri};
use std::collections::BTreeMap;

/// An opening through a wall, as the wall was at the start.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Opening {
    /// Along the wall, mm².
    pub area: f64,
    /// The longest way across, along the wall, mm.
    pub width: f64,
}

fn volume(mesh: &Mesh, e: usize) -> f64 {
    let own = Solid::of(mesh, mesh.element_type(e), mesh.element(e));
    own.linear().volume().abs()
}

/// The outside of `mesh` near the box from `lo` to `hi`.
fn outside(mesh: &Mesh, [lo, hi]: [DVec3; 2]) -> Vec<Tri> {
    let of = |own: [u32; 3]| {
        let p = own.map(|n| DVec3::from(mesh.nodes[n as usize]));
        let least = p[0].min(p[1]).min(p[2]);
        let most = p[0].max(p[1]).max(p[2]);
        let near = least.cmple(hi).all() && most.cmpge(lo).all();
        let normal = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize()?;
        near.then_some(Tri { p, normal, face: 0 })
    };
    let sides = mesh.outer_faces().into_iter();
    let cut = sides.flat_map(|(e, side)| mesh.corner_triangles(e as usize, side as usize));
    cut.filter_map(of).collect()
}

/// How far it is from `origin` along `way` to the first of `all`.
fn first(all: &[Tri], origin: DVec3, way: DVec3) -> Option<f64> {
    let ray = Ray { origin, dir: way };
    let met = all.iter().filter_map(|t| ray_triangle(&ray, t));
    met.reduce(f64::min)
}

impl Meshed {
    /// The largest hole in it when only the elements `whole` are left; what
    /// does not hang together with the largest part of them is gone too.
    /// `None` while it is closed.
    pub fn hole(&self, whole: &[bool]) -> Option<Opening> {
        let mesh = &*self.mesh;
        let count = mesh.element_count();
        if whole.len() != count {
            return None;
        }
        let lumps_left = lumps(mesh, whole);
        let mut sizes: BTreeMap<usize, f64> = BTreeMap::new();
        for (e, lump) in lumps_left.iter().enumerate() {
            if let Some(lump) = lump {
                *sizes.entry(*lump).or_default() += volume(mesh, e);
            }
        }
        let wall = sizes.iter().max_by(|a, b| a.1.total_cmp(b.1)).map(|s| *s.0);
        let left: Vec<bool> = (lumps_left.iter())
            .map(|l| l.is_some() && *l == wall)
            .collect();
        let missing: Vec<usize> = (0..count).filter(|e| !left[*e]).collect();
        let nodes = missing.iter().flat_map(|e| mesh.element(*e));
        let places = nodes.map(|n| DVec3::from(mesh.nodes[*n as usize]));
        let bounds = places.map(|p| [p, p]);
        let bounds = bounds.reduce(|a, b| [a[0].min(b[0]), a[1].max(b[1])])?;
        let before = outside(mesh, bounds);
        let now = self.part(&left);
        let now = now.map_or_else(Vec::new, |p| outside(&p.meshed.mesh, bounds));
        // For each open element the normal and the thickness of the wall.
        let mut open = vec![None; count];
        let middles = middles(mesh);
        for &e in &missing {
            let at = middles[e];
            let far = |t: &&Tri| (t.p[0] + t.p[1] + t.p[2]).distance_squared(3.0 * at);
            let nearest = before.iter().min_by(|a, b| far(a).total_cmp(&far(b)));
            let Some(way) = nearest.map(|t| t.normal) else {
                continue;
            };
            let across = [way, -way].map(|w| (first(&before, at, w), first(&now, at, w)));
            let clear = across.iter().all(|(end, wall)| {
                let end = end.unwrap_or(0.0);
                wall.is_none_or(|w| w >= end)
            });
            if let ([(Some(a), _), (Some(b), _)], true) = (across, clear) {
                open[e] = Some((way, a + b));
            }
        }
        largest(mesh, &open)
    }
}

/// The largest of the openings the elements `open` make together.
fn largest(mesh: &Mesh, open: &[Option<(DVec3, f64)>]) -> Option<Opening> {
    let taken: Vec<bool> = open.iter().map(Option::is_some).collect();
    let mut each: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for (e, lump) in lumps(mesh, &taken).into_iter().enumerate() {
        if let Some(lump) = lump {
            each.entry(lump).or_default().push(e);
        }
    }
    let area = |own: &[usize]| -> f64 {
        let part = |e: &usize| open[*e].map_or(0.0, |(_, thick)| volume(mesh, *e) / thick);
        own.iter().map(part).sum()
    };
    let sized = each.values().map(|own| (area(own), own));
    let (area, own) = sized.max_by(|a, b| a.0.total_cmp(&b.0))?;
    // The faces on the two sides look opposite ways.
    let ways = own.iter().filter_map(|e| open[*e]).map(|o| o.0);
    let way = ways.fold(DVec3::ZERO, |sum: DVec3, w| {
        sum + if sum.dot(w) < 0.0 { -w } else { w }
    });
    let way = way.normalize_or_zero();
    let mut nodes: Vec<u32> = (own.iter())
        .flat_map(|e| mesh.element(*e)[..mesh.element_type(*e).corner_count()].iter())
        .copied()
        .collect();
    nodes.sort_unstable();
    nodes.dedup();
    let along = |n: &u32| {
        let p = DVec3::from(mesh.nodes[*n as usize]);
        p - p.dot(way) * way
    };
    let flat: Vec<DVec3> = nodes.iter().map(along).collect();
    let far = |(i, a): (usize, &DVec3)| {
        let rest = flat[i + 1..].iter().map(|b| a.distance_squared(*b));
        rest.fold(0.0, kangal_field::larger)
    };
    let width = flat
        .iter()
        .enumerate()
        .map(far)
        .fold(0.0, kangal_field::larger);
    Some(Opening {
        area,
        width: width.sqrt(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parted::tests::bricks;

    /// A plate of 6 by 6 bricks of 2 mm and two layers of 1 mm.
    fn plate() -> Meshed {
        bricks([6, 6, 2], [2.0, 2.0, 1.0], |_| true)
    }

    /// The elements whose middles `gone` does not take away.
    fn without(m: &Meshed, gone: impl Fn(DVec3) -> bool) -> Vec<bool> {
        middles(&m.mesh).into_iter().map(|p| !gone(p)).collect()
    }

    fn inside(p: DVec3, x: [f64; 2], y: [f64; 2]) -> bool {
        p.x > x[0] && p.x < x[1] && p.y > y[0] && p.y < y[1]
    }

    #[test]
    fn a_hole_has_its_area_and_its_width() {
        let m = plate();
        let whole = without(&m, |p| inside(p, [4.0, 8.0], [4.0, 6.0]));
        let hole = m.hole(&whole).unwrap();
        assert!((hole.area - 8.0).abs() < 1e-9, "{hole:?}");
        assert!((hole.width - 20f64.sqrt()).abs() < 1e-9, "{hole:?}");
        assert!(m.hole(&vec![true; m.elements()]).is_none());
    }

    #[test]
    fn a_lost_layer_is_no_hole_but_a_plug_that_came_loose_is() {
        let m = plate();
        let layer = without(&m, |p| p.z > 1.0 && inside(p, [4.0, 8.0], [4.0, 6.0]));
        assert!(m.hole(&layer).is_none());
        // A ring of bricks broke round four that are whole but loose.
        let ring = without(&m, |p| {
            inside(p, [2.0, 10.0], [2.0, 10.0]) && !inside(p, [4.0, 8.0], [4.0, 8.0])
        });
        let hole = m.hole(&ring).unwrap();
        assert!((hole.area - 64.0).abs() < 1e-9, "{hole:?}");
    }
}
