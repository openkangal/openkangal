// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets and chamfers on the details of a gearbox housing: a wall's root
//! cut by a spotface, a bearing seat split at the joint
//! (docs/design/fillet-corners.md §3a, docs/design/chamfer.md §3).

use super::tests::*;
use super::*;
use crate::boolean::{subtract, unite};
use crate::chamfer::{chamfer, ChamferSpec};
use crate::check::check_solid_deep;
use crate::primitive::make_cylinder;
use std::f64::consts::PI;

/// Per length, how far the centre of the fillet's section lies from the
/// edge, times its area: `∫ x h(x) dx`.
fn moment(r: f64) -> f64 {
    r.powi(3) * (0.5 - (PI / 4.0 - 1.0 / 3.0))
}

/// A flange 80 × 40 × 10 with a wall 10 thick along its back, and a
/// spotface of radius 11 that cuts into the wall's root.
fn spotfaced_flange() -> Solid {
    let s = solid_of(unite(
        &bx([0.0; 3], [80.0, 40.0, 10.0]),
        &bx([0.0, 30.0, 0.0], [80.0, 10.0, 40.0]),
    ));
    solid_of(subtract(&s, &cyl([40.0, 22.0, 8.0], 11.0, 20.0)))
}

/// The root's piece between the spotface and the side at `x`.
fn root_piece(s: &Solid, x: f64) -> EdgeId {
    (0..s.edges.len())
        .find(|&e| {
            let g = &s.edges[e];
            let (a, b) = (s.vertices[g.start], s.vertices[g.end]);
            matches!(g.curve, Curve::Line(_))
                && [a, b].iter().all(|p| p.y == 30.0 && p.z == 10.0)
                && (a.x == x || b.x == x)
        })
        .expect("the root's piece")
}

/// `∫ h(u) · (length of the root at u from the wall) du` over the section,
/// by Simpson over the arc's angle.
fn root_volume(reach: f64, h: &dyn Fn(f64) -> f64) -> f64 {
    let n = 2000;
    (0..=n)
        .map(|k| {
            let a = PI / 2.0 * k as f64 / n as f64;
            let u = reach * (1.0 - a.cos());
            let to = 40.0 - (121.0 - (8.0 - u) * (8.0 - u)).sqrt();
            let w = match k {
                0 => 1.0,
                k if k == n => 1.0,
                k if k % 2 == 1 => 4.0,
                _ => 2.0,
            };
            w * h(u) * to * reach * a.sin()
        })
        .sum::<f64>()
        * (PI / 2.0 / n as f64)
        / 3.0
}

#[test]
fn a_wall_root_runs_out_into_a_spotface() {
    let s = spotfaced_flange();
    let both = [root_piece(&s, 0.0), root_piece(&s, 80.0)];
    let r = 2.0;
    let one = root_volume(r, &|u| r - (r * r - (r - u) * (r - u)).max(0.0).sqrt());
    for picked in [&both[..1], &both[..]] {
        let f = fillet(&s, picked, r).unwrap();
        let n = picked.len();
        close(exact(&s, &f), integrated(&s) + one * n as f64, 1e-8);
        assert_eq!(fillets(&f), n);
    }
    let c = chamfer(&s, &both, &ChamferSpec::symmetric(r)).unwrap();
    assert_eq!(check_solid_deep(&c.solid), Ok(()));
    let one = root_volume(r, &|u| r - u);
    close(integrated(&c.solid), integrated(&s) + 2.0 * one, 1e-8);
}

/// Half a bearing boss, split at `z = 0`: a bore of 15, a seat of 23.5 from
/// `y = 30` to its face at 45.
fn bearing_half() -> Solid {
    let along = |y: f64| Frame::new(DVec3::new(0.0, y, 0.0), DVec3::Y, DVec3::X).unwrap();
    let s = bx([-32.0, 0.0, -32.0], [64.0, 45.0, 32.0]);
    let s = solid_of(subtract(
        &s,
        &make_cylinder(&along(-5.0), 15.0, 60.0).unwrap(),
    ));
    solid_of(subtract(
        &s,
        &make_cylinder(&along(30.0), 23.5, 30.0).unwrap(),
    ))
}

/// The seat's entry, and its two edges in the joint face.
fn seat_edges(s: &Solid) -> [EdgeId; 3] {
    let entry = (0..s.edges.len())
        .find(|&e| match &s.edges[e].curve {
            Curve::Circle(c) => (c.radius - 23.5).abs() < 1e-9 && (c.center.y - 45.0).abs() < 1e-9,
            _ => false,
        })
        .expect("the entry");
    let side = |x: f64| edge(s, [x, 30.0, 0.0], [x, 45.0, 0.0]);
    [entry, side(-23.5), side(23.5)]
}

#[test]
fn a_bearing_seat_is_broken_at_its_entry() {
    let s = bearing_half();
    let [entry, ..] = seat_edges(&s);
    let f = fillet(&s, &[entry], 1.0).unwrap();
    let removed = PI * (23.5 * corner_area(1.0) + moment(1.0));
    close(exact(&s, &f), integrated(&s) - removed, 1e-9);
    let c = chamfer(&s, &[entry], &ChamferSpec::symmetric(1.0)).unwrap();
    assert_eq!(check_solid_deep(&c.solid), Ok(()));
    let removed = PI * (23.5 + 1.0 / 3.0) * 0.5;
    close(integrated(&c.solid), integrated(&s) - removed, 1e-9);
}

#[test]
fn all_edges_of_a_bearing_seat_are_chamfered() {
    let s = bearing_half();
    let c = chamfer(&s, &seat_edges(&s), &ChamferSpec::symmetric(1.0)).unwrap();
    assert_eq!(check_solid_deep(&c.solid), Ok(()));
    let removed = integrated(&s) - integrated(&c.solid);
    // The entry and two edges 15 long, less what they share at the corners.
    let entry = PI * (23.5 + 1.0 / 3.0) * 0.5;
    assert!(
        removed < entry + 15.0 * 1.05 && removed > entry + 13.0,
        "{removed}"
    );
}

/// Where the entry's torus meets the fillet of a joint edge the two are
/// tangent at one point: the ball that makes both.
#[test]
fn all_edges_of_a_bearing_seat_are_filleted() {
    let s = bearing_half();
    let f = fillet(&s, &seat_edges(&s), 1.0).unwrap();
    assert_eq!(check_solid_deep(&f.solid), Ok(()));
}
