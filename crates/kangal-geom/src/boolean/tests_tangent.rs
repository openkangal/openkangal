// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cuts and unions whose tools touch the body tangentially
//! (docs/design/booleans.md §15): along a line, a circle or at a point, for
//! plane, cylinder, cone and sphere pairs. A contact inside a face that one
//! side drops is no problem; a contact along an existing edge becomes a
//! non-manifold edge split in two; a contact inside faces that both stay would
//! make the result touch itself and is refused (`Touching`).

use super::tests::{at, bx, cyl, cyl_x, cyl_y, run, volume};
use super::*;
use crate::geom::Frame;
use crate::primitive::{make_cone, make_sphere};
use glam::DVec3;
use std::f64::consts::PI;

const S: Operation = Operation::Subtract;
const U: Operation = Operation::Unite;

fn solid(r: Result<BooleanResult, BooleanError>) -> Solid {
    r.unwrap().solid().unwrap().clone()
}

/// `op(a, b(0))` is valid and its volume is within `rel` of the volumes
/// with the tool moved by ±`d` off the contact (a tangent contact changes
/// the volume continuously): the tangent result is neither missing a
/// piece nor keeping a wrong one.
fn continuous(name: &str, op: Operation, a: &Solid, b: impl Fn(f64) -> Solid, d: f64) {
    let r = boolean(op, a, &b(0.0)).unwrap_or_else(|e| panic!("{name}: {e}"));
    let s = super::tests::valid(&r, a, &b(0.0)).unwrap_or_else(|| panic!("{name}: empty"));
    let v = volume(&s);
    for off in [d, -d] {
        let near = boolean(op, a, &b(off))
            .unwrap_or_else(|e| panic!("{name} moved by {off}: {e:?}"))
            .solid()
            .unwrap()
            .clone();
        let w = volume(&near);
        assert!(
            (v - w).abs() <= 1e-4 * v,
            "{name}: {v} at the contact, {w} moved by {off}"
        );
    }
}

/// The volume shared by cylinders of radii `r` and `big` whose axes cross
/// at a right angle (`r ≤ big`), by quadrature.
fn crossing(r: f64, big: f64) -> f64 {
    let n = 20000;
    let h = 2.0 * r / n as f64;
    (0..n)
        .map(|i| {
            let x = -r + (i as f64 + 0.5) * h;
            4.0 * (r * r - x * x).sqrt() * (big * big - x * x).sqrt() * h
        })
        .sum()
}

/// A block with a blind hole of radius `r` from the top down to z = 16.
fn blind_hole(r: f64) -> Solid {
    let block = bx([-45.0, -30.0, 0.0], [90.0, 60.0, 56.0]);
    solid(subtract(&block, &cyl([0.0, 0.0, 16.0], r, 41.0)))
}

/// A crossing drill whose wall touches the flat bottom of a blind hole along a
/// line (the hole's bottom at z = 16, the drill's axis at z = 20 with radius
/// 4). The point that tells where the drill's piece inside the hole lies must
/// be off that line, as no ray decides on the hole's bottom.
#[test]
fn a_drill_tangent_to_the_flat_bottom_of_a_crossing_hole() {
    let (big, r) = (5.125, 4.0);
    let body = blind_hole(big);
    let base = 90.0 * 60.0 * 56.0 - PI * big * big * 40.0;
    let drill = cyl_y([0.0, -31.0, 20.0], r, 41.0);
    let want = base - (PI * r * r * 40.0 - crossing(r, big));
    run(
        "drill",
        S,
        &body,
        &drill,
        Some(super::tests::exp(want, 1).curved()),
    );
    // The same along the other horizontal axis, and a drill through both
    // sides.
    let drill = cyl_x([-46.0, 0.0, 20.0], r, 92.0);
    let want = base - (PI * r * r * 90.0 - crossing(r, big));
    run(
        "along x",
        S,
        &body,
        &drill,
        Some(super::tests::exp(want, 1).curved()),
    );
    continuous(
        "through",
        S,
        &body,
        |d| cyl_y([0.0, -31.0, 20.0 + d], r, 62.0),
        1e-3,
    );
}

/// The same for a drill touching the flat ceiling of a pocket from below, a
/// drill-point cone lying on the hole's bottom along a ruling, and a ball
/// touching it at one point.
#[test]
fn tools_touching_the_flat_faces_of_a_void() {
    // The ceiling of a pocket from below at z = 24.
    let block = bx([-45.0, -30.0, 0.0], [90.0, 60.0, 56.0]);
    let pocket = solid(subtract(
        &block,
        &bx([-10.0, -10.0, -1.0], [20.0, 20.0, 25.0]),
    ));
    continuous(
        "ceiling",
        S,
        &pocket,
        |d| cyl_y([0.0, -31.0, 20.0 + d], 4.0, 41.0),
        1e-3,
    );
    // A cone narrowing along x whose lowest ruling lies on z = 16; moved
    // 0.001 into the bottom it cuts a sliver ellipse 0.2 wide and 25 long
    // (booleans.md §15).
    let body = blind_hole(10.0);
    continuous("cone on its side", S, &body, cone_on_side, 1e-3);
    // A ball touching the bottom at its centre, from inside the hole and
    // reaching into the wall.
    continuous(
        "ball",
        S,
        &body,
        |d| make_sphere(&at(8.0, 0.0, 20.0 + d), 4.0).unwrap(),
        1e-3,
    );
}

/// A ball in a bore of its own radius touches the bore along a circle:
/// cut from the bored plate it removes nothing (its pieces are in the
/// bore); added to it, the result would touch itself along the circle and
/// is refused.
#[test]
fn a_ball_in_a_bore_of_its_radius() {
    let plate = bx([-30.0, -30.0, 0.0], [60.0, 60.0, 20.0]);
    let bored = solid(subtract(&plate, &cyl([0.0, 0.0, -1.0], 5.0, 22.0)));
    let ball = make_sphere(&at(0.0, 0.0, 10.0), 5.0).unwrap();
    let base = 72000.0 - PI * 25.0 * 20.0;
    run(
        "cut",
        S,
        &bored,
        &ball,
        Some(super::tests::exp(base, 1).curved()),
    );
    let r = unite(&bored, &ball);
    assert!(
        matches!(r, Err(BooleanError::Touching { .. })),
        "{:?}",
        r.as_ref()
            .map(|r| r.solid().map(crate::check::check_solid_deep))
    );
}

/// A half-cylinder boss whose wall touches a wall of the body along that wall's
/// bottom edge. The wall and the tangent cylinder leave the edge in the same
/// direction; they are told apart by how they bend, and the edge is split in
/// two, one for each solid.
#[test]
fn a_boss_tangent_to_a_wall_along_its_edge() {
    let wall = bx([-100.0, -80.0, 0.0], [21.0, 160.0, 20.0]);
    let half = |r: f64| {
        solid(intersect(
            &cyl_y([-40.0, -63.0, 0.0], r, 126.0),
            &bx([-90.0, -64.0, 0.0], [90.0, 128.0, 50.0]),
        ))
    };
    let want = 21.0 * 160.0 * 20.0 + PI * 39.0 * 39.0 / 2.0 * 126.0;
    run(
        "boss",
        U,
        &wall,
        &half(39.0),
        Some(super::tests::exp(want, 2).curved()),
    );
    // Both orders, and the boss cut out of a block that holds the wall.
    run(
        "boss first",
        U,
        &half(39.0),
        &wall,
        Some(super::tests::exp(want, 2).curved()),
    );
    let block = bx([-100.0, -80.0, 0.0], [100.0, 160.0, 20.0]);
    let slot = solid(subtract(
        &block,
        &bx([-79.0, -81.0, -1.0], [80.0, 162.0, 22.0]),
    ));
    let groove = |r: f64| {
        solid(intersect(
            &cyl_y([-40.0, -90.0, 0.0], r, 180.0),
            &bx([-90.0, -91.0, -10.0], [90.0, 182.0, 10.0]),
        ))
    };
    // A half-cylinder below the slot's floor plane touching the wall's
    // bottom edge from outside the material: nothing is cut.
    run(
        "groove beside",
        S,
        &slot,
        &groove(39.0),
        Some(super::tests::exp(21.0 * 160.0 * 20.0, 1)),
    );
}

/// Faces that touch along a line inside both and both stay: the result
/// would touch itself (a wall of no thickness), so it is refused, never
/// returned with faces meeting in their interiors (deep check). Two
/// cylinders side by side, through or shorter, and two holes whose walls
/// touch.
#[test]
fn contacts_inside_faces_that_both_stay_are_refused() {
    let a = cyl([0.0, 0.0, 0.0], 5.0, 10.0);
    for (name, b) in [
        ("side by side", cyl([8.0, 0.0, 0.0], 3.0, 10.0)),
        ("shorter", cyl([8.0, 0.0, 2.0], 3.0, 6.0)),
    ] {
        assert!(
            matches!(unite(&a, &b), Err(BooleanError::Touching { .. })),
            "{name}"
        );
    }
    let plate = bx([-30.0, -30.0, 0.0], [60.0, 60.0, 10.0]);
    let bored = solid(subtract(&plate, &cyl([0.0, 0.0, -1.0], 5.0, 12.0)));
    assert!(matches!(
        subtract(&bored, &cyl([8.0, 0.0, -1.0], 3.0, 12.0)),
        Err(BooleanError::Touching { .. })
    ));
    // A small hole inside the bore touching it from the void: the tool's
    // piece there is dropped, nothing touches.
    let bored_v = 36000.0 - PI * 25.0 * 10.0;
    run(
        "inside the bore",
        S,
        &bored,
        &cyl([4.0, 0.0, 4.0], 1.0, 12.0),
        Some(super::tests::exp(bored_v, 1).curved()),
    );
}

/// A cone narrowing along x whose lowest ruling lies on z = 16 + `d`.
fn cone_on_side(d: f64) -> Solid {
    let (h, r0, r1): (f64, f64, f64) = (30.0, 4.0, 2.0);
    let beta = -((r0 - r1) / h).atan();
    let dir = DVec3::new(beta.cos(), 0.0, beta.sin());
    let up = DVec3::new(-beta.sin(), 0.0, beta.cos());
    let origin = DVec3::new(-25.0, 0.0, 16.0 + d) + up * r0;
    let f = Frame::new(origin, dir, DVec3::Y).unwrap();
    make_cone(&f, r0, r1, h).unwrap()
}

/// Tools lying on a floor at z = 16 moved by `d` (negative: into it): a
/// cone and cylinders on their sides (ends on the floor, across the whole
/// block, in a blind hole) and a ball.
fn floor_tools(d: f64) -> Vec<(&'static str, Solid, Solid)> {
    let block = bx([-45.0, -30.0, 0.0], [90.0, 60.0, 16.0]);
    let hole = blind_hole(10.0);
    vec![
        ("cone in the hole", hole.clone(), cone_on_side(d)),
        ("cone on the block", block.clone(), cone_on_side(d)),
        (
            "cylinder on the block",
            block.clone(),
            cyl_x([-25.0, 0.0, 20.0 + d], 4.0, 30.0),
        ),
        (
            "cylinder across the block",
            block.clone(),
            cyl_x([-50.0, 0.0, 20.0 + d], 4.0, 100.0),
        ),
        (
            "cylinder in the hole",
            hole.clone(),
            cyl_x([-5.0, 0.0, 20.0 + d], 4.0, 10.0),
        ),
        (
            "ball on the block",
            block,
            make_sphere(&at(0.0, 0.0, 20.0 + d), 4.0).unwrap(),
        ),
    ]
}

/// A tool entering a floor by a little (0.001 to 0.00005 mm) cuts it along two
/// near-tangent curves around a thin sliver (booleans.md §15). The chords of
/// the short arcs of the tool's ends that bound the sliver are the sliver's
/// other side, so the arcs need samples between their ends. Every operation
/// builds a valid solid (deep check): the cut within the mesh's accuracy of the
/// cut by the touching tool, the common part that of the touching tool plus the
/// sliver.
#[test]
fn tools_entering_a_floor_by_a_sliver() {
    slivers(&[-1e-3]);
}

/// [`tools_entering_a_floor_by_a_sliver`] down to five merge distances.
#[test]
#[cfg_attr(not(feature = "slow-tests"), ignore = "slow: --features slow-tests")]
fn tools_entering_a_floor_by_thinner_slivers() {
    slivers(&[-3e-4, -1e-4, -5e-5]);
}

fn slivers(depths: &[f64]) {
    let at_contact: Vec<(f64, f64)> = floor_tools(0.0)
        .iter()
        .map(|(_, body, touching)| {
            let v0 = volume(&solid(subtract(body, touching)));
            let w0 = super::tests::valid(&intersect(body, touching).unwrap(), body, touching)
                .map_or(0.0, |s| volume(&s));
            (v0, w0)
        })
        .collect();
    for &d in depths {
        for (k, (name, body, tool)) in floor_tools(d).into_iter().enumerate() {
            let (v0, w0) = at_contact[k];
            let cut = solid(subtract(&body, &tool));
            super::tests::valid(&subtract(&body, &tool).unwrap(), &body, &tool);
            let v = volume(&cut);
            assert!(
                (v - v0).abs() <= 1e-5 * v0,
                "{name} at {d}: cut {v}, touching {v0}"
            );
            let r = intersect(&body, &tool).unwrap();
            let common = super::tests::valid(&r, &body, &tool)
                .unwrap_or_else(|| panic!("{name} at {d}: empty intersection"));
            let w = volume(&common);
            assert!(
                w > 0.0 && (w - w0).abs() <= 0.05 + 1e-5 * w0,
                "{name} at {d}: common {w}, touching {w0}"
            );
            let r = unite(&body, &tool).unwrap();
            super::tests::valid(&r, &body, &tool);
        }
    }
}

/// A tool entering a face by less than the merge distance of the imprint
/// (`SLIVER`, ten tolerances) leaves a sliver whose sides are taken as one
/// edge: refused as touching, never a solid with an edge off its faces. Within
/// the tolerance (1e-7) the contact is tangent: the union is refused as at the
/// contact, cut and common are valid.
#[test]
fn slivers_thinner_than_the_tolerances_are_refused_as_touching() {
    let block = bx([-45.0, -30.0, 0.0], [90.0, 60.0, 16.0]);
    let hole = blind_hole(10.0);
    for d in [-2e-6, -5e-6] {
        for (name, body, tool) in [
            (
                "on the block",
                &block,
                cyl_x([-25.0, 0.0, 20.0 + d], 4.0, 30.0),
            ),
            ("across", &block, cyl_x([-50.0, 0.0, 20.0 + d], 4.0, 100.0)),
            (
                "in the hole",
                &hole,
                cyl_x([-5.0, 0.0, 20.0 + d], 4.0, 10.0),
            ),
        ] {
            for op in [S, U, Operation::Intersect] {
                let r = boolean(op, body, &tool);
                assert!(
                    matches!(r, Err(BooleanError::Touching { .. })),
                    "{name} at {d}, {op:?}: {:?}",
                    r.map(|r| r.solid().map(|s| s.faces.len()))
                );
            }
        }
    }
    for (name, body, tool) in floor_tools(-1e-7) {
        if name.starts_with("ball") {
            continue;
        }
        assert!(
            matches!(unite(&body, &tool), Err(BooleanError::Touching { .. })),
            "{name}"
        );
        for op in [S, Operation::Intersect] {
            let r = boolean(op, &body, &tool).unwrap_or_else(|e| panic!("{name} {op:?}: {e}"));
            super::tests::valid(&r, &body, &tool);
        }
    }
}

/// A flange's crown of bolt holes d 9 on circles 9 mm apart. Adjacent holes of
/// the two crowns touch along a line inside both walls; the walls would meet
/// with no material between them, so the cut is refused as touching (not as a
/// failed face). At 8.9 and 9.1 the holes overlap or stand apart and the cut is
/// made.
#[test]
fn crown_holes_on_circles_a_hole_diameter_apart() {
    let ring = bx([-70.0, -70.0, 0.0], [140.0, 140.0, 12.0]);
    let r = 4.5;
    let inner = solid(subtract(&ring, &cyl([45.0, 0.0, -1.0], r, 14.0)));
    let base = 140.0 * 140.0 * 12.0 - PI * r * r * 12.0;
    // Sequentially (the second crown cut from the first's result) and
    // batched (the two tools united first): refused as touching.
    assert!(matches!(
        subtract(&inner, &cyl([54.0, 0.0, -1.0], r, 14.0)),
        Err(BooleanError::Touching { .. })
    ));
    assert!(matches!(
        unite(
            &cyl([45.0, 0.0, -1.0], r, 14.0),
            &cyl([54.0, 0.0, -1.0], r, 14.0)
        ),
        Err(BooleanError::Touching { .. })
    ));
    let lens = |d: f64| {
        // The area two circles of radius r share at distance d.
        2.0 * r * r * (d / (2.0 * r)).acos() - 0.5 * d * (4.0 * r * r - d * d).sqrt()
    };
    for (spacing, shared) in [(8.9, lens(8.9)), (9.1, 0.0)] {
        let tool = cyl([45.0 + spacing, 0.0, -1.0], r, 14.0);
        let s = solid(subtract(&inner, &tool));
        let want = base - (PI * r * r - shared) * 12.0;
        let v = volume(&s);
        assert!((v - want).abs() < 2e-3 * want, "{spacing}: {v} vs {want}");
        let both = solid(unite(&cyl([45.0, 0.0, -1.0], r, 14.0), &tool));
        let v = volume(&both);
        let want = (2.0 * PI * r * r - shared) * 14.0;
        assert!((v - want).abs() < 2e-3 * want, "{spacing}: {v} vs {want}");
    }
}

/// A full cylinder about a vertical edge of a block, as a face turned about
/// its own edge makes it: the wall touches the block's side along the
/// block's next edge. With the cylinder's seam on that edge, the seam was
/// taken for the block's edge and the wall was not cut there ("an edge is
/// used unevenly by the selected faces").
#[test]
fn a_cylinder_about_an_edge_with_its_seam_on_the_next() {
    let block = bx([0.0, 0.0, 0.0], [20.0, 10.0, 10.0]);
    let quarter = PI * 100.0 * 10.0 / 4.0;
    for (name, x) in [
        ("on the next edge", DVec3::Y),
        ("in the block's side", -DVec3::X),
        ("outside", DVec3::X),
        ("inside", DVec3::new(-0.6, 0.8, 0.0)),
    ] {
        let frame = Frame {
            origin: DVec3::new(20.0, 0.0, 0.0),
            x,
            y: DVec3::Z.cross(x),
            z: DVec3::Z,
        };
        let disc = crate::primitive::make_cylinder(&frame, 10.0, 10.0).unwrap();
        for (order, a, b) in [
            ("block first", &block, &disc),
            ("disc first", &disc, &block),
        ] {
            let made = |op| volume(&solid(boolean(op, a, b)));
            let close = |v: f64, want: f64| {
                assert!(
                    (v - want).abs() < super::tests::CURVED * want,
                    "{name}, {order}: {v}, {want}"
                )
            };
            close(made(U), 2000.0 + 3.0 * quarter);
            close(made(Operation::Intersect), quarter);
        }
        close_cut(&block, &disc, 2000.0 - quarter, name);
        close_cut(&disc, &block, 3.0 * quarter, name);
    }
}

fn close_cut(a: &Solid, b: &Solid, want: f64, name: &str) {
    let v = volume(&solid(boolean(S, a, b)));
    assert!(
        (v - want).abs() < super::tests::CURVED * want,
        "{name}, cut: {v}, {want}"
    );
}
