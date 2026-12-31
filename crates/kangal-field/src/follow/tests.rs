// SPDX-License-Identifier: AGPL-3.0-or-later
//! A block of 40 x 10 x 10 in 16 x 4 x 4 bricks, its outside moved: 425 nodes, 290 of them
//! outside. The numbers are from a program of its own.

use super::*;
use crate::generate::{box_mixed, box_tet4, linspace, Cell};
use crate::solid::Solid;
use crate::{check_shapes, ElementType};

const GOING_ON: &dyn Fn() -> bool = &|| false;

fn block() -> Mesh {
    let across = linspace(-5.0, 5.0, 4);
    box_mixed(&linspace(0.0, 40.0, 16), &across, &across, |_| Cell::Brick)
}

fn is_outside(p: &V3) -> bool {
    p[0] < 1e-9 || p[0] > 40.0 - 1e-9 || p[1].abs() > 5.0 - 1e-9 || p[2].abs() > 5.0 - 1e-9
}

fn outside(mesh: &Mesh, to: &dyn Fn(V3) -> V3) -> Vec<Option<V3>> {
    let of = |p: &V3| is_outside(p).then(|| to(*p));
    mesh.nodes.iter().map(of).collect()
}

/// Bent to an arc of `angle` over its length.
fn bent(angle: f64) -> impl Fn(V3) -> V3 {
    let r = 40.0 / angle;
    move |[x, y, z]| {
        let (s, c) = (x / r).sin_cos();
        [(r - y) * s, r - (r - y) * c, z]
    }
}

fn by_radial(mesh: &Mesh, to: &dyn Fn(V3) -> V3) -> Mesh {
    let mut out = mesh.clone();
    out.nodes = carried(mesh, &outside(mesh, to), GOING_ON).unwrap();
    out
}

fn by_laplace(mesh: &Mesh, to: &dyn Fn(V3) -> V3) -> Mesh {
    let given = outside(mesh, to);
    let inside: Vec<usize> = (0..given.len()).filter(|n| given[*n].is_none()).collect();
    let way = harmonic::moves(mesh, &given, &inside, GOING_ON).unwrap();
    let mut out = mesh.clone();
    for (x, new) in out.nodes.iter_mut().zip(&given) {
        *x = new.unwrap_or(*x);
    }
    for (n, way) in inside.iter().zip(way) {
        add(&mut out.nodes[*n], 1.0, way);
    }
    out
}

/// How far the farthest node is from where `to` brings it.
fn off(before: &Mesh, after: &Mesh, to: &dyn Fn(V3) -> V3) -> f64 {
    let all = before.nodes.iter().zip(&after.nodes);
    crate::largest(all.map(|(x, y)| norm(sub(to(*x), *y))))
}

fn volume(mesh: &Mesh) -> f64 {
    let own = |(_, ty, own): (usize, ElementType, &[u32])| Solid::of(mesh, ty, own).volume();
    mesh.elements().map(own).sum()
}

#[test]
fn a_block_bent_far_keeps_its_bricks() {
    let mesh = block();
    assert_eq!((mesh.nodes.len(), mesh.element_count()), (425, 256));
    assert_eq!(mesh.nodes.iter().filter(|p| is_outside(p)).count(), 290);
    let told = [
        (30f64, None, 0.0064, 0.1016),
        (90.0, Some(3993.577572142), 0.0177, 0.3028),
        (180.0, Some(3974.347404577), 0.0289, 0.5927),
    ];
    for (degrees, holds, radial, laplace) in told {
        let to = bent(degrees.to_radians());
        let own = by_radial(&mesh, &to);
        let other = by_laplace(&mesh, &to);
        for (after, most) in [(&own, radial), (&other, laplace)] {
            check_shapes(after).unwrap();
            let far = off(&mesh, after, &to);
            assert!((far / most - 1.0).abs() < 0.02, "{degrees}: {far}, {most}");
            if let Some(holds) = holds {
                assert!((volume(after) - holds).abs() < 1e-6, "{degrees}");
            }
        }
    }
}

#[test]
fn a_linear_change_is_followed_to_the_last_digit() {
    let mesh = block();
    let stretch = |[x, y, z]: V3| [x * 39.0 / 40.0, y * 1.1, z];
    let turn = |[x, y, z]: V3| {
        [
            3.0 + 0.6 * x - 0.8 * y,
            0.8 * x + 0.6 * y + 0.1 * z,
            z - 7.0,
        ]
    };
    for to in [&stretch as &dyn Fn(V3) -> V3, &turn] {
        assert!(off(&mesh, &by_radial(&mesh, to), to) < 1e-12);
        assert!(off(&mesh, &by_laplace(&mesh, to), to) < 1e-7);
    }
}

/// The top pressed in, the sides beside it going along: how deep before a brick turns
/// over.
#[test]
fn a_dent_goes_as_deep_as_is_known() {
    let mesh = block();
    let dent = |v: f64| {
        move |[x, y, z]: V3| {
            let own = v * (-((x - 20.0) / 6.0).powi(2)).exp();
            [x, y, z - own * (z + 5.0) / 10.0]
        }
    };
    let good = |after: Mesh| check_shapes(&after).is_ok();
    for (deep, holds) in [(9.3, true), (9.6, false)] {
        assert_eq!(good(by_radial(&mesh, &dent(deep))), holds, "{deep}");
    }
    for (deep, holds) in [(6.2, true), (6.6, false)] {
        assert_eq!(good(by_laplace(&mesh, &dent(deep))), holds, "{deep}");
    }
}

/// Of the 290 points a part is enough: 65 leave 0.032 mm of 31.9 mm.
#[test]
fn of_many_points_only_those_that_count_are_taken() {
    let mesh = block();
    let to = bent(std::f64::consts::FRAC_PI_2);
    let at: Vec<V3> = mesh.nodes.iter().copied().filter(is_outside).collect();
    let moves: Vec<V3> = at.iter().map(|p| sub(to(*p), *p)).collect();
    let own = Radial::from_the_first(&at, &moves, 100.0, 0.032, 0, GOING_ON).unwrap();
    assert!(own.count() < 130, "{}", own.count());
    for (p, d) in at.iter().zip(&moves) {
        assert!(norm(sub(own.at(*p), *d)) <= 0.0321);
    }
    let all = Radial::through(&at, &moves, 100.0, 0.032, GOING_ON).unwrap();
    assert_eq!(all.count(), 290);
    for (p, d) in at.iter().zip(&moves) {
        assert!(norm(sub(all.at(*p), *d)) < 1e-7);
    }
}

/// Points in a plane or on a line say nothing of what lies across, and nothing breaks.
#[test]
fn points_in_a_plane_or_on_a_line_will_do() {
    let turn = |[x, y, _]: V3| [0.8 * x - x, 0.6 * x, 0.1 * y];
    let square: Vec<V3> = (0..16)
        .map(|i| [f64::from(i % 4), f64::from(i / 4), 2.0])
        .collect();
    let line: Vec<V3> = square[..4].to_vec();
    for at in [&square, &line, &square[..1].to_vec()] {
        let moves: Vec<V3> = at.iter().map(|p| turn(*p)).collect();
        let own = Radial::through(at, &moves, support_of(at), 0.0, GOING_ON).unwrap();
        for (p, d) in at.iter().zip(&moves) {
            assert!(norm(sub(own.at(*p), *d)) < 1e-12);
        }
    }
}

#[test]
fn a_mesh_without_a_moved_node_or_with_wrong_places_is_refused() {
    let mesh = box_tet4(
        &linspace(0.0, 1.0, 2),
        &linspace(0.0, 1.0, 2),
        &linspace(0.0, 1.0, 2),
    );
    let none = vec![None; mesh.nodes.len()];
    let fault = |given: &[Option<V3>], stopped: &dyn Fn() -> bool| {
        carried(&mesh, given, stopped).unwrap_err()
    };
    assert_eq!(fault(&none, GOING_ON), FollowFault::NoneGiven);
    assert_eq!(fault(&none[1..], GOING_ON), FollowFault::Places);
    let mut wrong = none.clone();
    wrong[0] = Some([f64::NAN; 3]);
    assert_eq!(fault(&wrong, GOING_ON), FollowFault::Places);
    let half = |p: &V3| (p[0] < 0.5 || p[0] > 0.6).then(|| [p[0] * p[0] + p[1], p[1], p[2]]);
    let all: Vec<_> = mesh.nodes.iter().map(half).collect();
    assert_eq!(fault(&all, &|| true), FollowFault::Stopped);
}
