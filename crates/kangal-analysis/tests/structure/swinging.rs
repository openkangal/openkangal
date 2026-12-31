// SPDX-License-Identifier: AGPL-3.0-or-later
//! Motions through large turns, over a snap and over many swings against known
//! answers (docs/design/nonlinear-motion-case.md, "Tests").

use crate::common::polyline;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::nonlinear::motion::{compute_motion_on, Course, MotionResult};
use kangal_analysis::structure::nonlinear::{compute_nonlinear_on, Behaviour, Ending, Nonlinear};
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Axes, Hold, Meshed, Narrow};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use kangal_geom::profile::{find_loops, regions};

fn edge(solid: &Solid, at: impl Fn(DVec3) -> bool) -> (usize, Narrow) {
    let own = |e: &usize| {
        let e = &solid.edges[*e];
        at(solid.vertices[e.start]) && at(solid.vertices[e.end])
    };
    (0, Narrow::Edge((0..solid.edges.len()).find(own).unwrap()))
}

/// A bar of a profile in x and z, `wide` along y.
fn bar_of_profile(points: &[[f64; 2]], wide: f64) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let loops = find_loops(&polyline(points), 1e-9);
    kangal_geom::prism::prism(&plane, &regions(&loops), 0.0, wide).0
}

fn on_edge(hold: Hold, edge: (usize, Narrow)) -> Restraint {
    Restraint {
        hold,
        faces: Vec::new(),
        narrow: vec![edge],
    }
}

fn moved(
    s: &Structure,
    own: &[Meshed],
    loads: &[Load],
    how: &Nonlinear,
    c: &Course,
) -> MotionResult {
    let own: Vec<&Meshed> = own.iter().collect();
    watched(|w| compute_motion_on(s, &own, loads, how, c, w, &mut |_| true)).unwrap()
}

/// A rod hinged at an edge and let go level hangs after a quarter of a swing:
/// `K(sin 45 deg) sqrt(I / m g d)`.
#[test]
fn a_rod_let_go_level_hangs_after_a_quarter_swing() {
    let solid = cuboid([0.0; 3], [100.0, 5.0, 5.0]);
    let hinge = edge(&solid, |p| p.x.abs() < 1e-9 && p.z.abs() < 1e-9);
    let s = Structure {
        bodies: vec![body("Rod", &solid, STEEL, 20.0)],
        restraints: vec![on_edge(Hold::Clamp, hinge)],
        ..Structure::default()
    };
    let own = watched(|w| mesh_structure(&s, w)).unwrap();
    let across = DVec3::new(100.0, 0.0, 5.0);
    // Square to the way from the hinge to the middle; 1000 times that on earth,
    // so that few vibrations of the rod go by.
    let (g, reach) = (9.81e6, across.length());
    let pull = DVec3::new(across.z, 0.0, -across.x) * (g / reach);
    let quarter = 1.854_074_677 * (2.0 * reach / (3.0 * g)).sqrt();
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic],
        large: true,
        watched: vec![(0, DVec3::new(100.0, 0.0, 0.0))],
        ..Nonlinear::default()
    };
    let course = Course {
        loaded_start: false,
        loads: vec![vec![[0.0, 1.0]]],
        error: 1e-4,
        ..Course::until(1.3 * quarter)
    };
    let r = moved(&s, &own, &[Load::Gravity { pull }], &how, &course);
    assert_eq!(r.result.ending, Ending::Complete);
    let aside = |i: usize| r.result.history[r.points[i].history].watched[0][0] + 100.0;
    let after = (1..r.points.len()).find(|i| aside(*i) < 0.0).unwrap();
    let (a, b) = (aside(after - 1), aside(after));
    let time = r.points[after - 1].time + r.points[after].step * a / (a - b);
    near("the quarter swing", time, quarter, 0.015);
    assert!(r.doubt().is_none(), "error: {}", r.balance);
}

/// Half of a shallow truss of two bars with pointed ends, pushed down at its
/// top. At rest it bears `2 / (3 sqrt 3)` of `E A h^3 / a^3`; a load that comes
/// at once throws it over from 8/27 on.
#[test]
fn a_shallow_truss_snaps_under_a_sudden_load() {
    const LONG: f64 = 100.0;
    const HIGH: f64 = 4.0;
    let half = 3.0;
    let profile = [
        [0.0, 0.0],
        [half, -half],
        [LONG - half, -half],
        [LONG, 0.0],
        [LONG - half, half],
        [half, half],
    ];
    let solid = bar_of_profile(&profile, 4.0);
    let beta = (HIGH / LONG).asin();
    let level = DVec3::new(beta.cos(), 0.0, -beta.sin());
    let up = DVec3::new(beta.sin(), 0.0, beta.cos());
    let foot = edge(&solid, |p| p.x.abs() < 1e-9);
    let top = edge(&solid, |p| (p.x - LONG).abs() < 1e-9);
    let guide = Hold::Directions {
        axes: Axes::Turned([level, DVec3::Y, up]),
        values: [Some(0.0), Some(0.0), None],
    };
    let s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 12.0)],
        restraints: vec![on_edge(Hold::Clamp, foot), on_edge(guide, top)],
        ..Structure::default()
    };
    let own = watched(|w| mesh_structure(&s, w)).unwrap();
    let on: Vec<&Meshed> = own.iter().collect();
    let push = |force: f64| {
        Load::Edges(EdgeLoad {
            on: vec![top],
            force: up * -force,
            moment: DVec3::ZERO,
            at: None,
        })
    };
    // Its stiffness at the start is `2 h^2 E A / a^3`.
    let still = watched(|w| compute_structure_on(&s, &on, &[push(1.0)], w)).unwrap();
    let place = |p: &DVec3| (p.x - LONG).abs() < 1e-6;
    let node = still.field.nodes.iter().position(place).unwrap();
    let first = -still.field.displacement[node].dot(up);
    let hill = HIGH / (2.0 * first);
    let sudden = 8.0 / 27.0 * hill;
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic],
        large: true,
        watched: vec![(0, still.field.nodes[node])],
        ..Nonlinear::default()
    };
    let farthest = |part: f64| {
        let course = Course {
            loaded_start: false,
            loads: vec![vec![[0.0, 1.0]]],
            longest: Some(2e-5),
            error: 1e-2,
            ..Course::until(3e-3)
        };
        let r = moved(&s, &own, &[push(part * sudden)], &how, &course);
        assert_eq!(r.result.ending, Ending::Complete);
        assert!(r.doubt().is_none(), "error: {}", r.balance);
        let way = |i: usize| -DVec3::from(r.result.history[i].watched[0]).dot(up);
        r.points.iter().map(|p| way(p.history)).fold(0.0, f64::max)
    };
    let (below, above) = (farthest(0.92), farthest(1.08));
    println!("on the way down: {below} and {above} of {HIGH}");
    assert!(below < 2.0 / 3.0 * HIGH, "error: it snapped, {below}");
    assert!(above > 1.5 * HIGH, "error: it did not snap, {above}");
    // The same load that comes slowly leaves it standing.
    let slow =
        watched(|w| compute_nonlinear_on(&s, &on, &[push(1.08 * sudden)], &how, w, &mut |_| true));
    let slow = slow.unwrap();
    assert_eq!(slow.ending, Ending::Complete);
    let last = &slow.history[slow.history.len() - 1];
    assert!(-DVec3::from(last.watched[0]).dot(up) < 0.45 * HIGH);
}

/// A pulled bar let go swings a hundred times and keeps its energy: with 30
/// steps in a swing and no calming. The usual one, 0.05, would take 6 % of
/// the first mode by then and more of the others.
#[test]
fn a_hundred_swings_keep_their_energy() {
    let solid = cuboid([0.0; 3], [100.0, 10.0, 10.0]);
    let mut s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 12.0)],
        ..Structure::default()
    };
    let end = flat(&s, 0, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    s.restraints = vec![hold(Hold::Clamp, vec![end])];
    let pull = Load::Faces {
        action: Action::Force(DVec3::X * 1000.0),
        faces: vec![flat(&s, 0, [100.0, 5.0, 5.0], [1.0, 0.0, 0.0])],
    };
    let own = watched(|w| mesh_structure(&s, w)).unwrap();
    let period = 400.0 / (STEEL.young / 7.85e-9).sqrt();
    let how = Nonlinear {
        behaviours: vec![Behaviour::Elastic],
        ..Nonlinear::default()
    };
    let course = Course {
        loads: vec![vec![[0.0, 1.0], [0.0, 0.0]]],
        longest: Some(period / 30.0),
        error: 1e-2,
        calming: 0.0,
        frames: 2,
        ..Course::until(100.0 * period)
    };
    let r = moved(&s, &own, &[pull], &how, &course);
    assert_eq!(r.result.ending, Ending::Complete);
    let energy = |i: usize| r.points[i].work.kinetic + r.points[i].work.elastic;
    let last = r.points.len() - 1;
    println!("on {last} steps: {}", r.balance);
    near("the energy after them", energy(last), energy(0), 0.01);
    assert!(r.doubt().is_none(), "error: {}", r.balance);
}
