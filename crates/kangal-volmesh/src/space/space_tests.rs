// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of bodies and the room around them: volumes, shared nodes, and
//! surfaces made of element faces.

use super::*;
use glam::DVec2;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::{make_box, make_cylinder, make_sphere};
use kangal_geom::prism::prism;
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_geom::surface::Surface;
use std::collections::BTreeMap;
use std::f64::consts::PI;

fn tube(inner: f64, outer: f64, height: f64) -> Solid {
    let circle = |radius| Curve2::Circle {
        center: DVec2::ZERO,
        radius,
    };
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let all = regions(&find_loops(&[circle(outer), circle(inner)], 1e-9));
    let ring: Vec<_> = all.into_iter().filter(|r| !r.holes.is_empty()).collect();
    prism(&plane, &ring, 0.0, height).0
}

fn body(solid: &Solid, size: f64) -> SpaceBody<'_> {
    SpaceBody {
        name: "body",
        solid,
        options: MeshOptions::new(size),
    }
}

fn options(largest: f64) -> SpaceOptions {
    SpaceOptions {
        growth: 0.5,
        largest,
        touch: 1e-5,
        points: Vec::new(),
        max_nodes: 200_000,
        stop: None,
    }
}

/// The volume of each region.
fn volumes(m: &SpaceMesh, regions: usize) -> Vec<f64> {
    let mut out = vec![0.0; regions];
    for (t, r) in m.tets.iter().zip(&m.region) {
        let p = t.map(|v| m.nodes[v as usize]);
        let v = (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]) / 6.0;
        assert!(v > 0.0, "an element is turned inside out");
        out[*r as usize] += v;
    }
    out
}

/// Every element face is shared by two elements or lies on the outside.
fn check_closed(m: &SpaceMesh) {
    let mut faces: BTreeMap<[u32; 3], usize> = BTreeMap::new();
    for t in &m.tets {
        for k in 0..4 {
            let mut f = [t[(k + 1) % 4], t[(k + 2) % 4], t[(k + 3) % 4]];
            f.sort_unstable();
            *faces.entry(f).or_default() += 1;
        }
    }
    let alone = faces.values().filter(|n| **n == 1).count();
    assert_eq!(alone, m.outer.len());
    assert!(faces.values().all(|n| *n <= 2));
}

fn close(value: f64, wanted: f64, part: f64) {
    assert!(
        (value - wanted).abs() <= part * wanted,
        "{value} is not {wanted}"
    );
}

#[test]
fn a_ball_in_a_ball_has_both_volumes() {
    let solid = make_sphere(&Frame::WORLD, 10.0).unwrap();
    let room = Room {
        centre: DVec3::ZERO,
        radius: 25.0,
        walls: [None; 6],
    };
    let m = mesh_space(&[body(&solid, 3.0)], &room, &options(8.0)).unwrap();
    check_closed(&m);
    let v = volumes(&m, 2);
    let ball = |r: f64| 4.0 / 3.0 * PI * r * r * r;
    close(v[1], ball(10.0), 0.06);
    close(v[0] + v[1], ball(25.0), 0.06);
    assert!(m.outer.iter().all(|t| t.side == OuterSide::Round));
    for t in &m.skins[0] {
        for v in t.nodes {
            close(m.nodes[v as usize].length(), 10.0, 1e-6);
        }
    }
}

#[test]
fn bodies_that_touch_share_their_nodes() {
    // A wire, its insulation and its screen between two flat walls.
    let wire = make_cylinder(&Frame::WORLD, 1.0, 2.0).unwrap();
    let (cover, screen) = (tube(1.0, 3.0, 2.0), tube(3.0, 3.6, 2.0));
    let bodies = [body(&wire, 0.5), body(&cover, 0.7), body(&screen, 0.6)];
    let room = Room {
        centre: DVec3::Z,
        radius: 5.0,
        walls: [None, None, None, None, Some(0.0), Some(2.0)],
    };
    let m = mesh_space(&bodies, &room, &options(1.5)).unwrap();
    check_closed(&m);
    let v = volumes(&m, 4);
    close(v[1], 2.0 * PI, 0.05);
    close(v[2], 16.0 * PI, 0.03);
    close(v[3], 2.0 * PI * (3.6 * 3.6 - 9.0), 0.06);
    close(v.iter().sum(), 50.0 * PI, 0.05);
    // The outside of the wire is the inside of its cover, triangle for
    // triangle.
    let round = |body: usize| {
        let on = |t: &&SkinTriangle| {
            t.nodes.iter().all(|v| {
                let p = m.nodes[*v as usize];
                (p.x.hypot(p.y) - 1.0).abs() < 1e-6
            })
        };
        let mut all: Vec<[u32; 3]> = (m.skins[body].iter().filter(on))
            .map(|t| {
                let mut n = t.nodes;
                n.sort_unstable();
                n
            })
            .collect();
        all.sort_unstable();
        all
    };
    assert!(!round(0).is_empty());
    assert_eq!(round(0), round(1));
}

#[test]
fn edges_on_each_other_do_not_part_each_other_without_end() {
    // Rods of three sizes in tubes of three others: the rims of both lie on
    // each other and on the walls, with points in different places.
    for (rod_size, tube_size) in [(0.3, 0.8), (0.55, 0.5), (0.9, 0.35)] {
        let rod = make_cylinder(&Frame::WORLD, 1.5, 1.0).unwrap();
        let cover = tube(1.5, 2.5, 1.0);
        let room = Room {
            centre: DVec3::Z * 0.5,
            radius: 4.0,
            walls: [None, None, None, None, Some(0.0), Some(1.0)],
        };
        let bodies = [body(&rod, rod_size), body(&cover, tube_size)];
        let m = mesh_space(&bodies, &room, &options(1.2)).unwrap();
        check_closed(&m);
        let v = volumes(&m, 3);
        close(v[1], 2.25 * PI, 0.08);
        close(v[2], 4.0 * PI, 0.08);
        // Together they need no more points than each by itself.
        let alone = |b: SpaceBody| {
            let m = mesh_space(&[b], &room, &options(1.2)).unwrap();
            m.nodes.len()
        };
        let apart = alone(body(&rod, rod_size)) + alone(body(&cover, tube_size));
        assert!(m.nodes.len() < apart, "{} and {apart}", m.nodes.len());
    }
}

#[test]
fn a_plate_thinner_than_its_elements_keeps_its_faces() {
    // No point is inside it: edges go from one face through it and out of
    // the other.
    for (thick, size) in [(4.0, 8.0), (5.0, 8.0), (4.0, 10.0), (2.0, 8.0)] {
        let solid = make_box(&Frame::WORLD, 40.0, 40.0, thick).unwrap();
        let room = Room {
            centre: DVec3::new(20.0, 20.0, 0.5 * thick),
            radius: 57.0,
            walls: [None; 6],
        };
        let m = mesh_space(&[body(&solid, size)], &room, &options(14.0)).unwrap();
        check_closed(&m);
        close(volumes(&m, 2)[1], 1600.0 * thick, 1e-6);
        // Each triangle lies in the face it is said to be on.
        for t in &m.skins[0] {
            let Surface::Plane(plane) = &solid.faces[t.face].surface else {
                panic!("a box has flat faces");
            };
            for v in t.nodes {
                let off = (m.nodes[v as usize] - plane.origin).dot(plane.normal());
                assert!(off.abs() < 1e-6, "{thick} {size}: {off}");
            }
        }
    }
}

#[test]
fn a_flat_side_of_the_room_is_flat() {
    // Half a box: its cut face lies on the wall.
    let solid = make_box(&Frame::WORLD, 4.0, 6.0, 2.0).unwrap();
    let room = Room {
        centre: DVec3::new(0.0, 3.0, 1.0),
        radius: 14.0,
        walls: [Some(0.0), None, None, None, None, None],
    };
    let m = mesh_space(&[body(&solid, 1.0)], &room, &options(5.0)).unwrap();
    check_closed(&m);
    let v = volumes(&m, 2);
    close(v[1], 48.0, 1e-6);
    let wall: f64 = (m.outer.iter())
        .filter(|t| t.side == OuterSide::Wall(0))
        .map(|t| {
            let p = t.nodes.map(|v| m.nodes[v as usize]);
            assert!(p.iter().all(|p| p.x.abs() < 1e-9));
            0.5 * (p[1] - p[0]).cross(p[2] - p[0]).length()
        })
        .sum();
    close(wall, PI * 14.0 * 14.0, 0.05);
}

#[test]
fn points_ask_for_small_elements_around_them_only() {
    let solid = make_box(&Frame::WORLD, 4.0, 4.0, 4.0).unwrap();
    let room = Room {
        centre: DVec3::splat(2.0),
        radius: 10.0,
        walls: [None; 6],
    };
    let plain = mesh_space(&[body(&solid, 2.0)], &room, &options(4.0)).unwrap();
    // On an edge of the body, so that its skin follows too.
    let at = DVec3::new(4.0, 4.0, 2.0);
    let mut asked = options(4.0);
    asked.points = vec![SizePoint {
        at,
        radius: 0.5,
        size: 0.3,
    }];
    let finer = mesh_space(&[body(&solid, 2.0)], &room, &asked).unwrap();
    check_closed(&finer);
    let mean = |m: &SpaceMesh, near: bool| {
        let middle = |t: &[u32; 4]| t.iter().map(|v| m.nodes[*v as usize]).sum::<DVec3>() / 4.0;
        let own = m.tets.iter().filter(|t| match near {
            true => middle(t).distance(at) < 0.5,
            false => middle(t).distance(at) > 7.0,
        });
        let long: Vec<f64> = own
            .map(|t| m.nodes[t[0] as usize].distance(m.nodes[t[1] as usize]))
            .collect();
        long.iter().sum::<f64>() / long.len() as f64
    };
    assert!(mean(&finer, true) < 0.7, "{}", mean(&finer, true));
    assert!(mean(&finer, false) > 0.6 * mean(&plain, false));
}

#[test]
fn a_body_that_leaves_the_room_is_refused() {
    let solid = make_box(&Frame::WORLD, 4.0, 4.0, 4.0).unwrap();
    let room = Room {
        centre: DVec3::ZERO,
        radius: 3.0,
        walls: [None; 6],
    };
    let e = mesh_space(&[body(&solid, 1.0)], &room, &options(2.0));
    assert!(matches!(e, Err(MeshError::BadInput(_))));
}
