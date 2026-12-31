// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a face is for a fluid at rest: upright, level or round, and how
//! large, read from the solid and its mesh.

use crate::structure::BodyFace;
use crate::supports::set;
use crate::Meshed;
use glam::DVec3;
use kangal_geom::brep::{Face, Solid};
use kangal_geom::surface::Surface as Shape;
use kangal_heat::Surface;
use std::collections::BTreeMap;

/// A flat face steeper than this against the ground (the sine of 45°) counts
/// as upright.
const STEEP: f64 = std::f64::consts::FRAC_1_SQRT_2;

/// The surface that the faces of one body are together in still fluid, `up`
/// being away from the ground. The first face says which kind it is; `None`
/// when a face is not on the body or the shape has no usual formula.
pub fn surface_in_still_fluid(
    solid: &Solid,
    meshed: &Meshed,
    faces: &[BodyFace],
    up: DVec3,
) -> Option<Surface> {
    let up = up.try_normalize()?;
    let first = solid.faces.get(faces.first()?.face)?;
    let (low, high, area, outline) = extent(meshed, faces, up)?;
    let upright = Surface::Upright { height: high - low };
    match &first.surface {
        Shape::Cylinder(c) => {
            if c.frame.z.dot(up).abs() > STEEP {
                Some(upright)
            } else {
                Some(Surface::LyingCylinder {
                    diameter: 2.0 * c.radius,
                })
            }
        }
        Shape::Sphere(s) => Some(Surface::Ball {
            diameter: 2.0 * s.radius,
        }),
        _ => {
            let level = area.normalize_or_zero().dot(up);
            let size = area.length() / outline;
            Some(if level.abs() < STEEP {
                upright
            } else if level > 0.0 {
                Surface::LooksUp { size }
            } else {
                Surface::LooksDown { size }
            })
        }
    }
}

/// The lowest and highest point along `up`, the area as a vector and the
/// length of the outline.
fn extent(meshed: &Meshed, faces: &[BodyFace], up: DVec3) -> Option<(f64, f64, DVec3, f64)> {
    let mesh = &meshed.mesh;
    let at = |n: u32| DVec3::from(mesh.nodes[n as usize]);
    let (mut low, mut high, mut area) = (f64::MAX, f64::MIN, DVec3::ZERO);
    let mut edges: BTreeMap<(u32, u32), usize> = BTreeMap::new();
    for f in faces {
        for &(element, side) in mesh.side_sets.get(&set(f.face))? {
            let (element, side) = (element as usize, side as usize);
            for t in mesh.corner_triangles(element, side) {
                area += 0.5 * (at(t[1]) - at(t[0])).cross(at(t[2]) - at(t[0]));
            }
            let own = mesh.element(element);
            let ring = mesh.element_type(element).faces()[side];
            for (k, corner) in ring.iter().enumerate() {
                let (a, b) = (own[*corner], own[ring[(k + 1) % ring.len()]]);
                let h = at(a).dot(up);
                (low, high) = (low.min(h), high.max(h));
                *edges.entry((a.min(b), a.max(b))).or_default() += 1;
            }
        }
    }
    let rim = edges.iter().filter(|(_, n)| **n == 1);
    let outline = rim.map(|((a, b), _)| at(*a).distance(at(*b))).sum();
    Some((low, high, area, outline))
}

/// The lowest and the highest place of `faces` of one body along `way`, mm;
/// `None` when one is not on the mesh.
pub fn reach_along(meshed: &Meshed, faces: &[BodyFace], way: DVec3) -> Option<[f64; 2]> {
    let (low, high, _, _) = extent(meshed, faces, way.try_normalize()?)?;
    (low <= high).then_some([low, high])
}

/// `faces` of one body as the surfaces the fluid meets, each with its kind:
/// pieces of one plane, cylinder or ball that touch belong together. `None`
/// when a face is not on the body.
pub fn surfaces_in_still_fluid(
    solid: &Solid,
    meshed: &Meshed,
    faces: &[BodyFace],
    up: DVec3,
) -> Option<Vec<(Vec<BodyFace>, Surface)>> {
    let mut groups: Vec<Vec<BodyFace>> = Vec::new();
    for f in faces {
        let own = solid.faces.get(f.face)?;
        let near = |g: &Vec<BodyFace>| {
            g.iter().any(|o| {
                let other = &solid.faces[o.face];
                is_same(&own.surface, &other.surface) && touch(own, other)
            })
        };
        // It may join groups that did not touch so far.
        let (joined, mut apart): (Vec<_>, Vec<_>) = groups.into_iter().partition(near);
        let mut whole: Vec<BodyFace> = joined.into_iter().flatten().collect();
        whole.push(*f);
        apart.push(whole);
        groups = apart;
    }
    let kind = |g: Vec<BodyFace>| surface_in_still_fluid(solid, meshed, &g, up).map(|s| (g, s));
    groups.into_iter().map(kind).collect()
}

/// A point of flat face `face` and its direction out of the part; `None`
/// when it is not flat or not on the mesh.
pub fn flat_face(solid: &Solid, meshed: &Meshed, face: usize) -> Option<(DVec3, DVec3)> {
    let Shape::Plane(plane) = &solid.faces.get(face)?.surface else {
        return None;
    };
    let (_, _, area, _) = extent(meshed, &[BodyFace { body: 0, face }], DVec3::Z)?;
    let along = plane.x.cross(plane.y).try_normalize()?;
    // The mesh knows which side is outside, the plane is exact.
    Some((plane.origin, along * along.dot(area).signum()))
}

/// Do the faces share an edge?
fn touch(a: &Face, b: &Face) -> bool {
    let of = |f: &Face| f.loops.iter().flatten().map(|c| c.edge).collect::<Vec<_>>();
    let own = of(a);
    of(b).iter().any(|e| own.contains(e))
}

/// Do two faces lie on one plane, cylinder or ball?
fn is_same(a: &Shape, b: &Shape) -> bool {
    const NEAR: f64 = 1e-6;
    let along = |a: DVec3, b: DVec3| a.cross(b).length() < NEAR;
    match (a, b) {
        (Shape::Plane(a), Shape::Plane(b)) => {
            let out = a.x.cross(a.y);
            along(out, b.x.cross(b.y)) && (b.origin - a.origin).dot(out).abs() < NEAR
        }
        (Shape::Cylinder(a), Shape::Cylinder(b)) => {
            let apart = (b.frame.origin - a.frame.origin).cross(a.frame.z).length();
            along(a.frame.z, b.frame.z) && apart < NEAR && (a.radius - b.radius).abs() < NEAR
        }
        (Shape::Sphere(a), Shape::Sphere(b)) => {
            let apart = a.frame.origin.distance(b.frame.origin);
            apart < NEAR && (a.radius - b.radius).abs() < NEAR
        }
        _ => false,
    }
}
