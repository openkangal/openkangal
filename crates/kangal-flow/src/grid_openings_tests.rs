// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flat openings side by side round a ring: the fluid between two plates, closed
//! inside and outside by faces that are walls or openings.

use super::build;
use crate::{Fineness, FlowError, Mesh, Opening, Place, Region, Room, Triangles};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// Height of the ring.
const HIGH: f64 = 8.56;

/// The room between an inner and an outer polygon with as many points, both
/// anticlockwise. `open`: whether a side of the inner or of the outer one is an
/// opening.
fn ring(
    inner: &[DVec2],
    outer: &[DVec2],
    open: impl Fn(bool, usize) -> bool,
) -> (Triangles, Vec<Opening>) {
    let n = inner.len();
    let mut points = Vec::new();
    let mut triangles: Vec<[u32; 3]> = Vec::new();
    let mut quad = |corners: [DVec3; 4]| {
        let k = points.len() as u32;
        points.extend(corners);
        triangles.extend([[k, k + 1, k + 2], [k, k + 2, k + 3]]);
    };
    let mut openings: Vec<Opening> = Vec::new();
    let at = |p: DVec2, z: f64| p.extend(z);
    for i in 0..n {
        let j = (i + 1) % n;
        let (a, b, c, d) = (inner[i], outer[i], outer[j], inner[j]);
        quad([at(a, 0.0), at(b, 0.0), at(c, 0.0), at(d, 0.0)]);
        quad([at(d, HIGH), at(c, HIGH), at(b, HIGH), at(a, HIGH)]);
        for (outside, from, to) in [(false, a, d), (true, c, b)] {
            // The fluid is on the right.
            let side = [at(from, 0.0), at(to, 0.0), at(to, HIGH), at(from, HIGH)];
            if open(outside, i) {
                openings.push(Opening {
                    id: openings.len() as u32,
                    through: (side[0] + side[2]) * 0.5,
                    outward: -(to - from).extend(0.0).cross(DVec3::Z).normalize(),
                    rim: vec![side.to_vec()],
                });
            } else {
                quad(side);
            }
        }
    }
    let faces: Vec<u32> = (0..triangles.len() as u32 / 2)
        .flat_map(|i| [i, i])
        .collect();
    let walls = Triangles::new(&points, &triangles, &faces, false).unwrap();
    (walls, openings)
}

fn circle(n: usize, radius: f64, turned: f64) -> Vec<DVec2> {
    (0..n)
        .map(|i| DVec2::from_angle(TAU * i as f64 / n as f64 + turned) * radius)
        .collect()
}

/// Teeth: a face square to a stream that is slanted by `slant`, then a wall along it.
fn teeth(n: usize, radius: f64, slant: f64) -> Vec<DVec2> {
    let step = TAU / n as f64;
    let wide = radius * step.sin() * slant.cos();
    (0..n)
        .flat_map(|k| {
            let turn = DVec2::from_angle(k as f64 * step);
            let near = DVec2::X * radius;
            let far = near + DVec2::new(slant.sin(), -slant.cos()) * wide;
            [turn.rotate(far), turn.rotate(near)]
        })
        .collect()
}

fn made(walls: &Triangles, openings: Vec<Opening>, fine: &Fineness) -> Region {
    let r = build(walls, &Room::Inside(openings), fine, &|| false);
    let r = r.unwrap_or_else(|e| panic!("{:?}: {e:?}", fine.size.x));
    assert!(r.mesh.is_sound() && r.mesh.worst_gap() < 1e-7);
    r
}

fn area(m: &Mesh) -> f64 {
    let open = |b: &&crate::Bound| matches!(b.place, Place::Opening(_));
    m.bounds.iter().filter(open).map(|b| b.area.length()).sum()
}

fn shoelace(p: &[DVec2]) -> f64 {
    let n = p.len();
    0.5 * (0..n).map(|i| p[i].perp_dot(p[(i + 1) % n])).sum::<f64>()
}

/// Every tooth has its plane; carried on beyond its edge it runs through the stream
/// of the next tooth, where nothing may be closed.
#[test]
fn inlets_like_the_teeth_of_a_saw_are_closed() {
    let inner = teeth(24, 30.0, 1.1);
    let outer: Vec<DVec2> = inner.iter().map(|p| p.normalize() * 50.0).collect();
    let volume = HIGH * (shoelace(&outer) - shoelace(&inner));
    for (size, at_walls) in [(1.9, 0), (1.6, 0), (2.2, 1)] {
        let (walls, openings) = ring(&inner, &outer, |outside, i| outside || i % 2 == 0);
        let whole: f64 = openings.iter().map(rim_area).sum();
        let fine = Fineness {
            at_walls,
            ..Fineness::even(size)
        };
        let r = made(&walls, openings, &fine);
        let own: f64 = r.mesh.volume.iter().sum();
        let (v, a) = (own / volume - 1.0, area(&r.mesh) / whole - 1.0);
        println!(
            "{size}: volume {v:.4}, openings {a:.4}, shut {}, off {} {:.4}",
            r.shut.len(),
            r.off.len(),
            worst(&r)
        );
        assert!(v.abs() < 0.02 && a.abs() < 0.03, "{size}: {v} {a}");
        // Each by itself too: two cells across an inlet, and yet its area.
        assert!(worst(&r) < 0.04, "{size}: {:?}", r.off);
    }
}

/// How much the cells miss the area of an opening at most.
fn worst(r: &Region) -> f64 {
    let off = r.off.iter().map(|o| (o.2 / o.1 - 1.0).abs());
    off.fold(0.0, f64::max)
}

fn rim_area(o: &Opening) -> f64 {
    let r = &o.rim[0];
    (r[1] - r[0]).cross(r[3] - r[0]).length()
}

/// Outlets side by side all round: at the corner between two of them nothing runs out.
#[test]
fn outlets_that_share_an_edge_are_closed() {
    for (n, size) in [(12, 1.9), (12, 1.3), (60, 1.8), (60, 1.7)] {
        let (inner, outer) = (circle(n, 20.0, 0.05), circle(n, 40.0, 0.05));
        let (walls, openings) = ring(&inner, &outer, |outside, _| outside);
        let whole: f64 = openings.iter().map(rim_area).sum();
        let r = made(&walls, openings, &Fineness::even(size));
        let own = area(&r.mesh) / whole - 1.0;
        println!("{n} of {size}: openings {own:.4}, shut {}", r.shut.len());
        assert!(own.abs() < 0.03, "{n} {size}: {own}");
    }
}

/// A true hole is still refused, with its place: one outlet is missing.
#[test]
fn a_side_left_open_is_found() {
    let (inner, outer) = (circle(12, 20.0, 0.05), circle(12, 40.0, 0.05));
    let (walls, mut openings) = ring(&inner, &outer, |outside, _| outside);
    let hole = openings.remove(5).through;
    match build(
        &walls,
        &Room::Inside(openings),
        &Fineness::even(1.9),
        &|| false,
    ) {
        Err(FlowError::Leak { at, .. }) => {
            println!("{at} for {hole}");
            assert!((at - hole).length() < 14.0, "{at} {hole}");
        }
        other => panic!("{:?}", other.map(|r| r.pockets)),
    }
}

/// The skin of a ball through a step in the size of the cells: the small ones that lie
/// in the material must not close what the large one beside them has closed.
#[test]
fn a_wall_through_a_step_of_the_cells_is_closed() {
    let ball = crate::Ball {
        centre: DVec3::new(0.03, -0.05, 0.02),
        radius: 0.6,
        face: 4,
    };
    let room = Room::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::splat(1.0),
        openings: Vec::new(),
        repeats: [false; 3],
    };
    for solid in [false, true] {
        let fine = Fineness {
            finer: vec![(DVec3::splat(-1.0), DVec3::new(0.1, 0.3, 1.0), 2)],
            solid,
            ..Fineness::even(0.2)
        };
        let r = build(&ball, &room, &fine, &|| false);
        let m = r.unwrap_or_else(|e| panic!("{solid}: {e:?}")).mesh;
        assert!(m.is_sound() && m.worst_gap() < 1e-7);
    }
}

/// One tooth with an inlet between plain ones: nothing is closed behind it, where the
/// fluid goes on at the other side of the tooth.
#[test]
fn the_fluid_behind_a_tooth_stays() {
    let inner = teeth(24, 30.0, 1.1);
    let outer: Vec<DVec2> = inner.iter().map(|p| p.normalize() * 50.0).collect();
    let volume = HIGH * (shoelace(&outer) - shoelace(&inner));
    let (walls, openings) = ring(&inner, &outer, |outside, i| !outside && i == 0);
    let r = made(&walls, openings, &Fineness::even(0.95));
    let own: f64 = r.mesh.volume.iter().sum();
    let v = own / volume - 1.0;
    println!("volume {v:.4}, shut {}, off {:?}", r.shut.len(), r.off);
    assert!(v.abs() < 0.01 && r.shut.is_empty() && r.off.is_empty());
}
