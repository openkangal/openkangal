// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of links between a point and a face. Design:
//! `docs/design/mesh-connections.md`.

use super::test_parts::{block, close, reaction, SOFT};
use super::vec3::{add_scaled, cross, sub, V3};
use super::*;
use crate::{Material, Problem};

/// A bar 10 x 2 x 2 along x, clamped at `x0` (unless free) with a point
/// linked to its end.
fn bar(point: Point, kind: LinkKind, material: Material, clamped: bool) -> Model {
    let mesh = block([0.0, -1.0, -1.0], [10.0, 1.0, 1.0], [10, 2, 2], true);
    let mut problem = Problem::new(material);
    if clamped {
        problem.restrain_set(&mesh, "x0", [true; 3], 0.0).unwrap();
    }
    let mut model = Model::default();
    model.body("Bar", mesh, problem);
    let point = model.point(point);
    model.links.push(Link {
        name: "Link".into(),
        point,
        face: FaceRef::new(0, "x1"),
        kind,
        zone: None,
    });
    model
}

/// A force and moment on a point away from the bar arrive exactly, with
/// both kinds of link.
#[test]
fn a_link_carries_the_exact_resultant() {
    let (force, moment) = ([10.0, -5.0, 3.0], [20.0, 0.0, -40.0]);
    let place = [15.0, 3.0, 7.0];
    for kind in [LinkKind::Spreading, LinkKind::Rigid] {
        let mut point = Point::new("Load", place);
        point.force = force;
        point.moment = moment;
        let solved = bar(point, kind, SOFT, true).solve().unwrap();
        close(solved.links[0].force, force, 1e-8);
        close(solved.links[0].moment, moment, 1e-7);
        close(solved.links[0].about, place, 0.0);
        let (r, m) = reaction(&solved.bodies[0].mesh, &solved.bodies[0].solution);
        close(r, force.map(|x| -x), 1e-8);
        let about_origin = add_scaled(moment, 1.0, cross(place, force));
        close(m, about_origin.map(|x| -x), 1e-6);
    }
}

/// At the centre of the face a spreading link is a uniform traction.
#[test]
fn a_centred_force_is_a_uniform_traction() {
    let force = [4.0, 2.0, -1.0];
    let mut point = Point::new("Load", [10.0, 0.0, 0.0]);
    point.force = force;
    let model = bar(point, LinkKind::Spreading, SOFT, true);
    let linked = model.solve().unwrap();
    let mesh = &model.bodies[0].mesh;
    let mut problem = model.bodies[0].problem.clone();
    problem.force_on_side_set(mesh, "x1", force).unwrap();
    let plain = crate::solve(mesh, &problem).unwrap();
    let most = plain
        .displacement
        .iter()
        .fold(0.0f64, |m, u| m.max(u.abs()));
    for (a, b) in linked.bodies[0]
        .solution
        .displacement
        .iter()
        .zip(&plain.displacement)
    {
        assert!((a - b).abs() < 1e-9 * most);
    }
}

/// End moment: the end turns by `M L / E I`.
#[test]
fn a_moment_turns_the_end_like_a_beam() {
    let mut point = Point::new("Load", [10.0, 0.0, 0.0]);
    point.moment = [0.0, 1.0, 0.0];
    let material = Material { e: 1000.0, nu: 0.0 };
    let model = bar(point, LinkKind::Spreading, material, true);
    let turn = model.solve().unwrap().points[0][4];
    let beam = 10.0 / (1000.0 * 16.0 / 12.0);
    assert!((turn / beam - 1.0).abs() < 0.02, "{turn} {beam}");
}

/// A bar held only by a point that is moved and turned follows it as one
/// piece, and the support of the point feels nothing.
#[test]
fn a_moved_point_takes_the_bar_along_without_strain() {
    let (shift, turn) = ([0.1, 0.2, -0.3], [0.01, 0.02, -0.03]);
    let place = [12.0, 1.0, 0.0];
    for kind in [LinkKind::Rigid, LinkKind::Spreading] {
        let mut point = Point::new("Hand", place);
        for k in 0..3 {
            point.held[k] = Some(shift[k]);
            point.held[3 + k] = Some(turn[k]);
        }
        let solved = bar(point, kind, SOFT, false).solve().unwrap();
        let body = &solved.bodies[0];
        for (p, u) in body
            .mesh
            .nodes
            .iter()
            .zip(body.solution.displacement.chunks(3))
        {
            let want = add_scaled(shift, 1.0, cross(turn, sub(*p, place)));
            close([u[0], u[1], u[2]], want, 1e-9);
        }
        assert!(solved.point_reactions[0].iter().all(|r| r.abs() < 1e-6));
    }
}

/// A support on a linked point carries the load of the bar.
#[test]
fn a_held_point_reports_its_reaction() {
    let place = [10.0, 0.0, 0.0];
    let mut point = Point::new("Wall", place);
    point.held = [Some(0.0); 6];
    let mut model = bar(point, LinkKind::Spreading, SOFT, false);
    let force = [0.0, 0.0, -2.0];
    let body = &mut model.bodies[0];
    body.problem
        .force_on_side_set(&body.mesh, "x0", force)
        .unwrap();
    let solved = model.solve().unwrap();
    let r = solved.point_reactions[0];
    let first: V3 = [r[0], r[1], r[2]];
    close(first, [0.0, 0.0, 2.0], 1e-8);
    // The load acts at the origin, ten to the left of the point.
    let moment = cross(sub([0.0; 3], place), force);
    close([r[3], r[4], r[5]], moment.map(|x| -x), 1e-7);
}

#[test]
fn a_link_to_nothing_is_named() {
    let mut model = bar(
        Point::new("Load", [10.0, 0.0, 0.0]),
        LinkKind::Rigid,
        SOFT,
        true,
    );
    model.links.clear();
    match model.solve().unwrap_err() {
        CouplingError::NoStiffness(what) => assert!(what.starts_with("Load"), "{what}"),
        other => panic!("{other:?}"),
    }
}
