// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts as they stand: held by nothing, with masses on them, loaded on their
//! edges, resting on springs (docs/design/free-parts.md,
//! docs/design/carried-masses.md), against closed forms.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold, Narrow};
use kangal_geom::brep::{EdgeId, Solid};
use std::f64::consts::TAU;

const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];
const LONG: f64 = 100.0;

/// A bar along X, 10 wide and 10 high.
fn bar() -> Solid {
    cuboid([0.0; 3], [LONG, 10.0, 10.0])
}

fn alone(solid: &Solid) -> Structure<'_> {
    Structure {
        bodies: vec![body("Bar", solid, STEEL, 5.0)],
        ..Structure::default()
    }
}

fn root(s: &Structure) -> BodyFace {
    flat(s, 0, [0.0, 5.0, 5.0], LEFT)
}

fn tip(s: &Structure) -> BodyFace {
    flat(s, 0, [LONG, 5.0, 5.0], RIGHT)
}

fn held(solid: &Solid) -> Structure<'_> {
    let mut s = alone(solid);
    s.restraints = vec![hold(Hold::Clamp, vec![root(&s)])];
    s
}

fn on(face: BodyFace, force: DVec3) -> Load {
    Load::Faces {
        action: Action::Force(force),
        faces: vec![face],
    }
}

/// kg.
fn weight() -> f64 {
    7850e-9 * LONG * 100.0
}

fn lump(faces: Vec<BodyFace>, mass: f64, place: MassPlace) -> CarriedMass {
    CarriedMass {
        name: "Motor".into(),
        faces,
        mass,
        place,
    }
}

/// The mean of the normal stress along X near the section at `x`.
fn stress_at(r: &StructureResult, x: f64) -> f64 {
    let near = r.field.nodes.iter().zip(&r.field.stress);
    let own: Vec<f64> = near
        .filter(|(p, _)| (p.x - x).abs() < 3.0)
        .map(|(_, s)| s[0])
        .collect();
    assert!(!own.is_empty());
    own.iter().sum::<f64>() / own.len() as f64
}

/// Pulled at one end and held by nothing, every section pulls the mass behind
/// it: the stress falls straight to zero at the free end.
#[test]
fn a_free_bar_pulled_at_one_end_is_balanced_by_its_inertia() {
    let solid = bar();
    let mut s = alone(&solid);
    s.floating = Floating::Inertia;
    let pull = DVec3::X * 1000.0;
    let r = run(&s, &[on(tip(&s), pull)]).unwrap();
    for x in [25.0, 50.0, 75.0] {
        let want = 1000.0 / 100.0 * x / LONG;
        let got = stress_at(&r, x);
        assert!((got - want).abs() < 0.2, "at {x}: {got} is not {want}");
    }
    same("the load", r.field.applied, pull, 1e-6);
    same("what balances it", r.field.reaction, -pull, 1e-3);
    // The displacements are told without the motion as one.
    let mean: DVec3 = r.field.displacement.iter().sum::<DVec3>();
    let mean = mean / r.field.displacement.len() as f64;
    assert!(mean.length() < r.field.max_displacement.value, "{mean}");
    let gain = (1000.0 / weight()).trunc();
    let told = r.notes.iter().any(|n| n.contains(&format!("{gain}")));
    assert!(told, "{:?}", r.notes);
}

/// A force square to a free bar at its end turns it as well. The bending
/// moment follows from the gains of both: M(x) = F x² (L − x) / L² from the
/// far end.
#[test]
fn a_free_bar_pushed_sideways_turns_and_bends() {
    let solid = bar();
    let mut s = alone(&solid);
    s.floating = Floating::Inertia;
    let r = run(&s, &[on(tip(&s), DVec3::Z * 100.0)]).unwrap();
    let x = 2.0 / 3.0 * LONG;
    let moment = 100.0 * x * x * (LONG - x) / (LONG * LONG);
    let largest = moment * 5.0 / (1e4 / 12.0);
    let on_top = r.field.nodes.iter().zip(&r.field.stress);
    let found = on_top
        .filter(|(p, _)| (p.x - x).abs() < 8.0)
        .map(|(_, s)| s[0].abs())
        .fold(0.0, f64::max);
    near("the bending stress", found, largest, 0.08);
}

/// Held along one direction only: the rest is balanced.
#[test]
fn what_the_holds_leave_free_is_balanced() {
    let solid = bar();
    let mut s = alone(&solid);
    s.restraints = vec![hold(Hold::Slide, vec![root(&s)])];
    assert!(run(&s, &[on(tip(&s), DVec3::X * 1000.0)]).is_err());
    s.floating = Floating::Inertia;
    let r = run(&s, &[on(tip(&s), DVec3::X * 1000.0)]).unwrap();
    // The sliding face carries all of it, so the bar is pulled evenly.
    near("the stress", stress_at(&r, 50.0), 10.0, 0.01);
    same(
        "the reaction",
        r.field.reactions[0].force,
        DVec3::X * -1000.0,
        1.0,
    );
}

/// Weak springs keep a part whose loads balance; others are refused.
#[test]
fn weak_springs_hold_only_balanced_loads() {
    let solid = bar();
    let mut s = alone(&solid);
    s.floating = Floating::WeakSprings;
    let pair = [
        on(tip(&s), DVec3::X * 1000.0),
        on(root(&s), DVec3::X * -1000.0),
    ];
    let r = run(&s, &pair).unwrap();
    near("the stress", stress_at(&r, 50.0), 10.0, 0.01);
    let error = run(&s, &pair[..1]).unwrap_err().to_string();
    assert!(error.contains("do not balance"), "{error}");
}

/// A mass at the end of a clamped bar hangs on it like a force.
#[test]
fn the_weight_of_a_carried_mass_hangs_on_the_part() {
    let solid = bar();
    let mut s = held(&solid);
    let at = Some(DVec3::new(LONG + 20.0, 5.0, 5.0));
    let inertia = DVec3::ZERO;
    s.masses = vec![lump(vec![tip(&s)], 2.0, MassPlace::Point { at, inertia })];
    let r = run(
        &s,
        &[Load::Gravity {
            pull: DVec3::NEG_Z * 9810.0,
        }],
    )
    .unwrap();
    let whole = DVec3::Z * 9.81 * (2.0 + weight());
    same("the force of the clamp", r.field.reaction, whole, 1e-3);
    let own = &r.field.reactions[0];
    let moment = 9.81 * (2.0 * (LONG + 20.0) + weight() * LONG / 2.0);
    near("its moment", own.moment.y.abs(), moment, 1e-3);
}

/// The lowest frequency of a clamped bar with a mass at its end: the bar
/// counts with 33/140 of its own.
#[test]
fn a_cantilever_with_an_end_mass_swings_by_the_formula() {
    let solid = cuboid([0.0; 3], [200.0, 10.0, 10.0]);
    let mut s = alone(&solid);
    let end = flat(&s, 0, [200.0, 5.0, 5.0], RIGHT);
    s.restraints = vec![hold(Hold::Clamp, vec![root(&s)])];
    let own = 7850e-9 * 200.0 * 100.0;
    let stiff = 3.0 * STEEL.young * (1e4 / 12.0) / 200f64.powi(3);
    let swing = |place| {
        let mut s = s.clone();
        s.masses = vec![lump(vec![end], 1.0, place)];
        let r = watched(|w| compute_structure_modes(&s, 3, w)).unwrap();
        near("the mass", r.field.mass, 1.0 + own, 1e-6);
        r.field.modes[0].frequency
    };
    let inertia = DVec3::ZERO;
    let want = (stiff * 1000.0 / (1.0 + 33.0 / 140.0 * own)).sqrt() / TAU;
    let at_point = swing(MassPlace::Point { at: None, inertia });
    near("a point mass", at_point, want, 0.015);
    near("a spread mass", swing(MassPlace::Spread), want, 0.02);
    // A moment of inertia about the bending axis slows it down: two freedoms.
    let turning = 5000.0;
    let inertia = DVec3::splat(turning);
    let slower = swing(MassPlace::Point { at: None, inertia });
    let bend = STEEL.young * 1e4 / 12.0;
    let (f, c, m) = (
        200f64.powi(3) / (3.0 * bend),
        200f64.powi(2) / (2.0 * bend),
        200.0 / bend,
    );
    let (mass, turn) = (1e-3 * (1.0 + 33.0 / 140.0 * own), 1e-3 * turning);
    let sum = f * mass + m * turn;
    let product = mass * turn * (f * m - c * c);
    let most = 0.5 * (sum + (sum * sum - 4.0 * product).sqrt());
    near("with its inertia", slower, (1.0 / most).sqrt() / TAU, 0.02);
}

/// A stiff block on a bed along its height swings as a mass on a spring.
#[test]
fn an_elastic_support_counts_in_a_vibration() {
    let solid = cuboid([0.0; 3], [20.0, 20.0, 20.0]);
    let mut s = Structure {
        bodies: vec![body("Block", &solid, STEEL, 8.0)],
        ..Structure::default()
    };
    let under = flat(&s, 0, [10.0, 10.0, 0.0], [0.0, 0.0, -1.0]);
    let bed = Hold::Elastic {
        across: 1.0,
        along: 10.0,
    };
    s.restraints = vec![hold(bed, vec![under])];
    let r = watched(|w| compute_structure_modes(&s, 6, w)).unwrap();
    let mass = 1e-3 * 7850e-9 * 8000.0;
    let want = f64::sqrt(400.0 / mass) / TAU;
    let nearest = (r.field.modes.iter())
        .filter(|m| m.participation[2] > 0.9)
        .map(|m| m.frequency)
        .next()
        .expect("a mode along the height");
    near("up and down", nearest, want, 0.01);
}

/// The edge of the end face at the height `z`.
fn end_edge(solid: &Solid, z: f64) -> EdgeId {
    let level = |e: &EdgeId| {
        let e = &solid.edges[*e];
        let ends = [solid.vertices[e.start], solid.vertices[e.end]];
        ends.iter()
            .all(|p| (p.x - LONG).abs() < 1e-9 && (p.z - z).abs() < 1e-9)
    };
    (0..solid.edges.len()).find(level).unwrap()
}

/// The sums of force and moment on edges are the typed ones, wherever the
/// force acts.
#[test]
fn a_load_on_edges_keeps_its_sums() {
    let solid = bar();
    let s = held(&solid);
    let edges = [0.0, 10.0].map(|z| (0, Narrow::Edge(end_edge(&solid, z))));
    let load = EdgeLoad {
        on: edges.to_vec(),
        force: DVec3::new(10.0, -20.0, 30.0),
        moment: DVec3::new(500.0, 700.0, -300.0),
        at: Some(DVec3::new(LONG + 5.0, 2.0, 9.0)),
    };
    let r = run(&s, &[Load::Edges(load.clone())]).unwrap();
    same("the force", r.field.reaction, -load.force, 1e-6 * 100.0);
    let own = &r.field.reactions[0];
    let arm = load.at.unwrap() - own.at;
    let moment = load.moment + arm.cross(load.force);
    same("the moment", own.moment, -moment, 1e-3 * moment.length());

    // One edge cannot be twisted about itself, nor a corner at all.
    let one = |on, moment| {
        Load::Edges(EdgeLoad {
            on: vec![(0, on)],
            force: DVec3::ZERO,
            moment,
            at: None,
        })
    };
    let error = run(&s, &[one(edges[0].1, DVec3::Y * 100.0)]).unwrap_err();
    assert!(error.to_string().contains("cannot carry"), "{error}");
    let corner = solid.edges[end_edge(&solid, 10.0)].start;
    assert!(run(&s, &[one(Narrow::Corner(corner), DVec3::Z)]).is_err());
}

/// A wind on the end and sides of a bar pushes only what looks against it, on
/// the area that is seen; without that it acts on every face.
#[test]
fn a_pressure_along_a_direction_counts_the_area_seen() {
    let solid = bar();
    let s = held(&solid);
    let faces = vec![
        tip(&s),
        flat(&s, 0, [50.0, 0.0, 5.0], [0.0, -1.0, 0.0]),
        flat(&s, 0, [50.0, 10.0, 5.0], [0.0, 1.0, 0.0]),
    ];
    let wind = |projected| Load::Faces {
        action: Action::Along {
            pressure: 0.5,
            along: DVec3::new(-3.0, 4.0, 0.0),
            projected,
        },
        faces: faces.clone(),
    };
    let along = DVec3::new(-0.6, 0.8, 0.0);
    let seen = 100.0 * 0.6 + 1000.0 * 0.8;
    let sum = |projected| run(&s, &[wind(projected)]).unwrap().field.applied;
    same(
        "on what is seen",
        sum(true),
        along * 0.5 * seen,
        1e-6 * seen,
    );
    same("on all", sum(false), along * 0.5 * 2100.0, 1e-3);
}

/// The modes a response is made of carry the masses too, held or free.
#[test]
fn a_response_knows_the_carried_masses() {
    let solid = bar();
    for clamped in [true, false] {
        let mut s = if clamped { held(&solid) } else { alone(&solid) };
        let place = MassPlace::Point {
            at: Some(DVec3::new(LONG + 10.0, 5.0, 5.0)),
            inertia: DVec3::new(100.0, 200.0, 300.0),
        };
        s.masses = vec![
            lump(vec![tip(&s)], 0.2, place),
            lump(vec![root(&s)], 0.1, MassPlace::Spread),
        ];
        let modes = watched(|w| compute_structure_modes(&s, 4, w)).unwrap();
        let shake = Shake::Loads(vec![on(tip(&s), DVec3::Z)]);
        let basis = watched(|w| {
            let meshed = mesh_structure(&s, w)?;
            let meshed: Vec<_> = meshed.iter().collect();
            modal_basis_on(&s, &meshed, &[shake], 4, None, w)
        })
        .unwrap();
        near("the mass", basis.mass, modes.field.mass, 1e-9);
        // A free structure has its six motions as a whole first.
        let elastic = basis.frequencies.iter().filter(|f| **f > 1.0);
        for (a, b) in elastic.zip(&modes.field.modes) {
            near("a frequency", *a, b.frequency, 1e-5);
        }
    }
}
