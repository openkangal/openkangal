// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh around a crack.

use super::{block, block_of, cracked};
use glam::{DVec2, DVec3};
use kangal_crack::front::lines;
use kangal_crack::{Contour, CrackError};
use kangal_field::generate::Cell;
use kangal_field::{Mesh, TET_FACES};
use std::f64::consts::PI;

fn area(mesh: &Mesh, sides: impl IntoIterator<Item = (usize, usize)>) -> f64 {
    let of = |(e, side): (usize, usize)| {
        let conn = mesh.blocks[0].element(e);
        let corner = |i: usize| DVec3::from(mesh.nodes[conn[TET_FACES[side][i]] as usize]);
        let [a, b, c] = [0, 1, 2].map(corner);
        0.5 * (b - a).cross(c - a).length()
    };
    sides.into_iter().map(of).sum()
}

fn volume(mesh: &Mesh) -> f64 {
    let block = &mesh.blocks[0];
    let of = |e: usize| {
        let c = block.element(e);
        mesh.tet_volume([c[0], c[1], c[2], c[3]])
    };
    (0..block.len()).map(of).sum()
}

fn close(got: f64, want: f64, part: f64) {
    assert!((got / want - 1.0).abs() < part, "{got} is not {want}");
}

/// A round crack inside: nothing is lost, both faces are open, the front is
/// one closed line, and the far side of the box keeps its elements.
#[test]
fn a_round_crack_inside_opens_the_mesh_and_nothing_else() {
    let mesh = block(DVec3::splat(-10.0), DVec3::splat(10.0), 4.0);
    let middle = DVec3::new(0.1, 0.2, 0.3);
    let half = DVec2::splat(2.0);
    let contour = Contour::ellipse(middle, DVec3::X, DVec3::Y, half).unwrap();
    let c = cracked(&mesh, &contour, 0.6).unwrap();
    close(volume(&c.mesh), 8000.0, 1e-9);
    close(c.area, 4.0 * PI, 0.04);
    assert!(c.worst > 0.02, "{}", c.worst);
    let outside = area(&c.mesh, c.mesh.boundary_faces(0));
    close(outside, 2400.0 + 2.0 * c.area, 1e-9);
    close(area(&c.mesh, sides(&c.mesh)), 400.0, 1e-9);
    let found = lines(&c.front);
    assert_eq!(found.len(), 1);
    assert!(found[0].closed);
    let long: f64 = c.front.iter().map(|p| p.ends[0].distance(p.ends[1])).sum();
    close(long, 4.0 * PI, 0.03);
    // The front lies on the circle.
    for p in found[0].points.iter().map(|p| p.place - middle) {
        assert!((p.length() - 2.0).abs() < 1e-3 && p.z.abs() < 1e-9, "{p}");
    }
}

/// Bricks and wedges are cut into tetrahedra for it, and nothing is lost.
#[test]
fn a_body_of_bricks_takes_a_crack_too() {
    for cell in [Cell::Brick, Cell::Wedges] {
        for parabolic in [false, true] {
            let mut mesh = block_of(cell, DVec3::splat(-10.0), DVec3::splat(10.0), 4.0);
            if parabolic {
                mesh = mesh.to_parabolic();
            }
            let middle = DVec3::new(0.1, 0.2, 0.3);
            let contour = Contour::ellipse(middle, DVec3::X, DVec3::Y, DVec2::splat(2.0)).unwrap();
            let c = cracked(&mesh, &contour, 0.6).unwrap();
            close(volume(&c.mesh), 8000.0, 1e-9);
            close(c.area, 4.0 * PI, 0.04);
            assert!(c.worst > 0.02, "{}", c.worst);
            close(area(&c.mesh, sides(&c.mesh)), 400.0, 1e-9);
        }
    }
}

fn sides(mesh: &Mesh) -> Vec<(usize, usize)> {
    let own = mesh.side_sets["bottom"].iter();
    own.map(|(e, s)| (*e as usize, *s as usize)).collect()
}

/// The same outline at a face is half of it, and at an edge a quarter: the
/// front ends on the skin, and the set of the face goes around the opening.
#[test]
fn at_a_face_and_at_an_edge_the_rest_of_the_ellipse_is_the_crack() {
    let mesh = block(DVec3::ZERO, DVec3::new(20.0, 20.0, 10.0), 4.0);
    for (at, part) in [
        (DVec3::new(10.1, 9.8, 0.0), 0.5),
        (DVec3::new(10.1, 0.0, 0.0), 0.25),
    ] {
        let half = DVec2::new(2.0, 1.5);
        let contour = Contour::ellipse(at, DVec3::Y, DVec3::Z, half).unwrap();
        let c = cracked(&mesh, &contour, 0.4).unwrap();
        close(c.area, part * 3.0 * PI, 0.04);
        close(volume(&c.mesh), 4000.0, 1e-9);
        close(area(&c.mesh, sides(&c.mesh)), 400.0, 1e-9);
        let found = lines(&c.front);
        assert_eq!(found.len(), 1);
        assert!(!found[0].closed);
        let points = &found[0].points;
        for end in [points[0].place, points[points.len() - 1].place] {
            assert!(end.z.abs().min(end.y.abs()) < 1e-9, "{end}");
        }
        // The nodes of the face are again all those on it.
        let on = |n: &u32| c.mesh.nodes[*n as usize][2].abs() < 1e-9;
        let set = &c.mesh.node_sets["bottom"];
        assert!(set.iter().all(on));
        let all = (0..c.mesh.nodes.len() as u32).filter(on).count();
        assert_eq!(set.len(), all);
    }
}

/// A crack right through a wall has two fronts.
#[test]
fn a_crack_through_a_wall_has_two_fronts() {
    let mesh = block(DVec3::ZERO, DVec3::new(20.0, 20.0, 4.0), 4.0);
    let ends = [DVec2::new(-3.0, -2.0), DVec2::new(3.0, 6.0)];
    let at = DVec3::new(10.0, 10.3, 0.0);
    let contour = Contour::rectangle(at, DVec3::X, DVec3::Z, ends).unwrap();
    let c = cracked(&mesh, &contour, 0.8).unwrap();
    close(c.area, 24.0, 1e-6);
    // Its two faces look at each other: up and down cancel, and each is the
    // area of the crack.
    let (mut sum, mut all) = (DVec3::ZERO, 0.0);
    for &(e, side) in &c.sides {
        let conn = c.mesh.blocks[0].element(e as usize);
        let corners = kangal_field::TET_FACES[side as usize];
        let [a, b, d] = corners.map(|i| DVec3::from(c.mesh.nodes[conn[i] as usize]));
        let area = 0.5 * (b - a).cross(d - a);
        sum += area;
        all += area.length();
    }
    close(all, 48.0, 1e-6);
    assert!(sum.length() < 1e-6, "{sum}");
    let found = lines(&c.front);
    assert_eq!(found.len(), 2);
    for line in found {
        let last = line.points[line.points.len() - 1];
        assert!((last.way - 4.0).abs() < 1e-6 && !line.closed);
    }
}

#[test]
fn a_crack_smaller_than_the_elements_or_outside_is_refused() {
    let mesh = block(DVec3::ZERO, DVec3::splat(20.0), 4.0);
    let round = |at: DVec3, radius: f64| {
        Contour::ellipse(at, DVec3::X, DVec3::Y, DVec2::splat(radius)).unwrap()
    };
    for (contour, size) in [
        (round(DVec3::splat(10.3), 0.1), 2.0),
        (round(DVec3::splat(100.0), 2.0), 0.5),
    ] {
        let e = cracked(&mesh, &contour, size).unwrap_err();
        assert!(matches!(e, CrackError::Mesh(_)), "{e}");
    }
}
