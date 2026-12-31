// SPDX-License-Identifier: AGPL-3.0-or-later
//! Buckling, turning structures, responses by modes and rotors from solids
//! (docs/design/loaded-states.md, response-by-modes.md, rotor-dynamics.md).

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold, Meshed};
use kangal_geom::brep::Solid;
use kangal_response::{hand, harmonic, never, Curve, Damping, Frame, Quantity, Verdict};
use kangal_rotor::{BearingPoint, UnevenRotor};

const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];

/// A bar 100 by 10 by 6 of two pieces, clamped at x = 0.
struct Bar {
    solids: [Solid; 2],
}

impl Bar {
    fn new() -> Bar {
        let part = |a: f64, b: f64| cuboid([a, 0.0, 0.0], [b, 10.0, 6.0]);
        Bar {
            solids: [part(0.0, 45.0), part(45.0, 100.0)],
        }
    }

    fn structure(&self, how: FaceJoint) -> Structure<'_> {
        let mut s = Structure {
            bodies: vec![
                body("Root", &self.solids[0], STEEL, 4.0),
                body("Tip", &self.solids[1], STEEL, 3.5),
            ],
            ..Structure::default()
        };
        let seam = [
            flat(&s, 0, [45.0, 5.0, 3.0], RIGHT),
            flat(&s, 1, [45.0, 5.0, 3.0], LEFT),
        ];
        s.joints
            .push(joint("Weld", vec![seam[0]], vec![seam[1]], how));
        s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 5.0, 3.0], LEFT)])];
        s
    }
}

fn pushed(s: &Structure, force: DVec3) -> Load {
    Load::Faces {
        action: Action::Force(force),
        faces: vec![flat(s, 1, [100.0, 5.0, 3.0], RIGHT)],
    }
}

fn meshes(s: &Structure) -> Vec<Meshed> {
    watched(|w| mesh_structure(s, w)).unwrap()
}

#[test]
fn a_welded_column_buckles_at_eulers_load() {
    let bar = Bar::new();
    // Faces that only touch are pressed together and hold.
    for how in [FaceJoint::Bonded, FaceJoint::Rough] {
        let s = bar.structure(how);
        let own = meshes(&s);
        let own: Vec<&Meshed> = own.iter().collect();
        let run = |growing: f64, standing: f64| {
            let case = BucklingCase {
                growing: vec![pushed(&s, DVec3::X * growing)],
                standing: vec![pushed(&s, DVec3::X * standing)],
                positive: 2,
                ..BucklingCase::default()
            };
            watched(|w| compute_buckling_on(&s, &own, &case, w))
        };
        let weak = hand::euler_column(
            STEEL.young,
            10.0 * 216.0 / 12.0,
            100.0,
            hand::Ends::ClampedFree,
        );
        let r = run(-1000.0, 0.0).unwrap();
        println!("on {:?}", r.notes);
        near("the first factor", r.first().unwrap(), weak / 1000.0, 0.01);
        near(
            "across the wide side",
            r.factors[1].factor,
            weak / 1000.0 * 100.0 / 36.0,
            0.03,
        );
        assert!(r.factors.iter().all(|f| f.remainder < 1e-4));
        assert!(
            r.stress > 1000.0 / 60.0 && r.stress < 40.0,
            "error: {}",
            r.stress
        );
        if how == FaceJoint::Bonded {
            // Half of it stands already.
            let half = run(-1000.0, -0.5 * weak).unwrap().first().unwrap();
            near(
                "with a load that stays",
                half,
                r.first().unwrap() - 0.5 * weak / 1000.0,
                1e-3,
            );
            let none = run(1000.0, 0.0).unwrap();
            assert_eq!(none.first(), None);
            assert!(none
                .notes
                .iter()
                .any(|n| n.contains("do not make it buckle")));
            let e = run(-1000.0, -1.2 * weak).unwrap_err().to_string();
            assert!(e.contains("buckles already"), "error: {e}");
        } else {
            assert!(r.notes.iter().any(|n| n.contains("stay together")));
        }
    }
}

#[test]
fn turning_stiffens_a_blade() {
    let bar = Bar::new();
    let s = bar.structure(FaceJoint::Bonded);
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let still = watched(|w| compute_structure_modes_on(&s, &own, 2, w)).unwrap();
    let run = |speed: f64| {
        let case = TurningCase {
            point: DVec3::new(0.0, 5.0, 3.0),
            direction: DVec3::Z,
            speed,
            loads: Vec::new(),
            modes: 2,
        };
        watched(|w| compute_turning_modes_on(&s, &own, &case, w)).unwrap()
    };
    let slow = run(1.0);
    for (a, b) in slow.modes.iter().zip(&still.field.modes) {
        near("slowly turning", a.frequency, b.frequency, 1e-5);
    }
    // Out of the plane of the turning: Southwell, f² = f0² + 1.19 n² for a
    // blade fixed at the axis (4.1373 / 3.5160 at a speed of 2).
    let first = still.field.modes[0].frequency;
    let speed = first * std::f64::consts::TAU / 3.5160 * 2.0;
    let fast = run(speed);
    near(
        "fast",
        fast.modes[0].frequency / first,
        4.1373 / 3.5160,
        5e-3,
    );
    assert!(fast.stress > 1.0 && fast.remainder < 1e-4);
}

/// Far below the first frequency the response is the static result, whatever
/// the number of modes: what they leave out comes with the rest.
#[test]
fn a_slow_load_gives_the_static_result() {
    let bar = Bar::new();
    let s = bar.structure(FaceJoint::Bonded);
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let load = pushed(&s, DVec3::new(300.0, 0.0, 50.0));
    let still =
        watched(|w| compute_structure_on(&s, &own, std::slice::from_ref(&load), w)).unwrap();
    let shakes = [Shake::Loads(vec![load]), Shake::Base(DVec3::Z * 3.0)];
    let basis = watched(|w| modal_basis_on(&s, &own, &shakes, 3, None, w)).unwrap();
    near("the mass", basis.mass, 6000.0 * 7850e-9, 1e-6);
    let modes = basis.modes(&Damping::of_ratio(0.02)).unwrap();
    let push = basis.excitation(0, Curve::constant(1.0), Quantity::Displacement, 0.0);
    let slow = 1e-4 * basis.frequencies[0];
    let run = harmonic(&modes, &[push], &[slow, basis.frequencies[0]], &never).unwrap();
    let mut weights = run.weights(0, Quantity::Displacement, Frame::Absolute);
    // This run has only the first shake: rest and carried of the second are
    // none.
    let layout = basis.layout();
    weights.resize(layout.count(), kangal_response::Complex::ZERO);
    let kept: Vec<f64> = weights.iter().map(|w| w.re).collect();
    let mut all = vec![0.0; layout.count()];
    all[..3].copy_from_slice(&kept[..3]);
    all[layout.rest(0)] = kept[3];
    let u = kangal_response::patterns::sum(&basis.displacement(), &all).unwrap();
    let largest = still.field.max_displacement.value;
    for (a, b) in u.chunks_exact(3).zip(&still.field.displacement) {
        assert!(
            (DVec3::from_slice(a) - *b).length() < 1e-5 * largest,
            "error: {a:?} {b}"
        );
    }
    let stress = watched(|w| basis.stress(w)).unwrap();
    let refs: Vec<&[f64]> = stress.iter().map(Vec::as_slice).collect();
    let stress = kangal_response::patterns::sum(&refs, &all).unwrap();
    let most = still.field.max_von_mises.value;
    for (a, b) in stress.chunks_exact(6).zip(&still.field.stress) {
        assert!(
            a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4 * most),
            "error: {a:?} {b:?}"
        );
    }
    // Shaken across, three modes of a cantilever take over 60 % of its mass;
    // with the rest that is enough up to far below the highest of them.
    let cover = basis.coverage(1, &modes, 0.2 * modes.highest());
    println!("on the coverage: {:?}", cover.taken);
    assert_eq!(cover.verdict(true), Verdict::Enough);
    assert_eq!(cover.verdict(false), Verdict::TooLittleTaken);
}

/// A shaft of 10 with a wheel of 60 by 12 in its middle on two bearings.
#[test]
fn a_rotor_made_of_solids_has_its_critical_speed() {
    let shaft = round_bar(5.0, 0.0, 200.0);
    let wheel = ring(5.0, 30.0, 94.0, 106.0);
    let s = Structure {
        bodies: vec![
            body("Shaft", &shaft, STEEL, 3.0),
            body("Wheel", &wheel, STEEL, 6.0),
        ],
        ..Structure::default()
    };
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let bearing = |at: f64| BearingPlace {
        at,
        points: vec![BearingPoint {
            stiffness: [[20_000.0, 0.0], [0.0, 20_000.0]],
            ..BearingPoint::default()
        }],
    };
    let mut plan = RotorPlan {
        point: DVec3::new(0.0, 0.0, 10.0),
        direction: DVec3::Z,
        wheels: vec![1],
        bearings: vec![bearing(-10.0), bearing(190.0)],
        pieces: 20,
        loss_time: 0.0,
    };
    let made = rotor_of(&s, &own, &plan).unwrap();
    assert_eq!(made.rotor.stations.len(), 21);
    assert_eq!(made.wheels, [10]);
    for p in &made.rotor.shaft {
        near("the outer diameter", p.outer, 10.0, 0.01);
        assert!(p.inner < 1.5, "error: {}", p.inner);
    }
    let pi = std::f64::consts::PI;
    let disc = made.rotor.discs[0];
    let mass = 7.85e-9 * pi * (900.0 - 25.0) * 12.0;
    near("the wheel", disc.mass, mass, 1e-9);
    near(
        "its polar inertia",
        disc.polar,
        mass * (900.0 + 25.0) / 2.0,
        1e-9,
    );
    near(
        "about a line across",
        disc.diametral,
        mass * (925.0 / 4.0 + 12.0),
        1e-9,
    );
    // The shaft counts with 17/35 of its mass at the middle.
    let shaft_mass = 7.85e-9 * pi * 25.0 * 200.0;
    let bending = STEEL.young * pi * 625.0 / 4.0;
    let want = hand::simple_rotor(
        bending,
        200.0,
        100.0,
        mass + shaft_mass * 17.0 / 35.0,
        20_000.0,
    );
    let speeds: Vec<f64> = (0..=10).map(|i| 0.2 * want * f64::from(i)).collect();
    let found = made.rotor.campbell(&speeds, 2, &[1.0], &never).unwrap();
    near("the critical speed", found.criticals[0].speed, want, 0.01);
    plan.bearings[1].at = 400.0;
    let e = rotor_of(&s, &own, &plan).unwrap_err().to_string();
    assert!(e.contains("not on the shaft"), "error: {e}");
}

/// A shaft of 30 with seats of 12, its shoulders between the even places of the
/// stations: the beams have the mass and the inertia of the solid.
#[test]
fn a_stepped_shaft_keeps_its_mass() {
    let bar = round_bar(15.0, 0.0, 140.0);
    let left = subtract(&bar, &ring(6.0, 20.0, -5.0, 20.0));
    let shaft = subtract(&left, &ring(6.0, 20.0, 120.0, 145.0));
    let s = Structure {
        bodies: vec![body("Shaft", &shaft, STEEL, 3.0)],
        ..Structure::default()
    };
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let bearing = |at: f64| BearingPlace {
        at,
        points: vec![BearingPoint::default()],
    };
    let plan = RotorPlan {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        wheels: Vec::new(),
        bearings: vec![bearing(10.0), bearing(130.0)],
        pieces: 60,
        loss_time: 0.0,
    };
    let rotor = rotor_of(&s, &own, &plan).unwrap().rotor;
    let pi = std::f64::consts::PI;
    let (mut volume, mut across) = (0.0, 0.0);
    for p in &rotor.shaft {
        let (from, to) = (rotor.stations[p.gap], rotor.stations[p.gap + 1]);
        let part = 0.25 * pi * (p.outer.powi(2) - p.inner.powi(2)) * (to - from);
        volume += part;
        across += part * (0.5 * (from + to) - 70.0).powi(2);
    }
    let middle = pi * 225.0 * 100.0;
    let seats = pi * 36.0 * 40.0;
    near("the volume", volume, middle + seats, 1e-6);
    let want = middle * 1e4 / 12.0 + seats * (400.0 / 12.0 + 3600.0);
    near("its second moment along the axis", across, want, 0.005);
}

/// A flat bar turned on two stiff bearings has two critical speeds, as its two
/// ways to bend, and swings up by itself between them.
#[test]
fn a_flat_bar_swings_up_between_its_critical_speeds() {
    let (wide, thick, long) = (10.0, 6.0, 300.0);
    let bar = cuboid(
        [-0.5 * wide, -0.5 * thick, 0.0],
        [0.5 * wide, 0.5 * thick, long],
    );
    let s = Structure {
        bodies: vec![body("Bar", &bar, STEEL, 5.0)],
        ..Structure::default()
    };
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let bearing = |at: f64| BearingPlace {
        at,
        points: vec![BearingPoint {
            stiffness: [[1e8, 0.0], [0.0, 1e8]],
            ..BearingPoint::default()
        }],
    };
    let plan = RotorPlan {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        wheels: Vec::new(),
        bearings: vec![bearing(0.0), bearing(long)],
        pieces: 12,
        loss_time: 0.0,
    };
    let made = rotor_of(&s, &own, &plan).unwrap();
    let part = (wide * wide - thick * thick) / (wide * wide + thick * thick);
    for p in &made.out_of_round {
        near("how far it is from round", p.part, part, 1e-6);
    }
    let rotor = UnevenRotor {
        rotor: made.rotor,
        shaft: made.out_of_round,
    };
    let pi = std::f64::consts::PI;
    let speed = |h: f64| (pi / long).powi(2) * h * (STEEL.young / 12.0 / 7.85e-9).sqrt();
    let bands = rotor.bands(1.5 * speed(wide), 10, &never).unwrap();
    assert_eq!(bands.len(), 1, "{bands:?}");
    near("its beginning", bands[0].from, speed(thick), 0.01);
    near("its end", bands[0].to, speed(wide), 0.01);
}

/// At its first frequency one mode and the rest are enough: more modes change
/// nothing that could be seen.
#[test]
fn one_mode_is_enough_at_the_first_frequency() {
    let bar = Bar::new();
    let s = bar.structure(FaceJoint::Bonded);
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let shakes = [Shake::Loads(vec![pushed(&s, DVec3::Z * 50.0)])];
    let tip = |count: usize| {
        let basis = watched(|w| modal_basis_on(&s, &own, &shakes, count, None, w)).unwrap();
        let modes = basis.modes(&Damping::of_ratio(0.02)).unwrap();
        let push = basis.excitation(0, Curve::constant(1.0), Quantity::Displacement, 0.0);
        let first = basis.frequencies[0];
        let run = harmonic(&modes, &[push], &[first], &never).unwrap();
        let end = |p: &DVec3| (p.x - 100.0).abs() < 1e-6;
        let node = basis.shape.nodes.iter().position(end).unwrap();
        let patterns = basis.at_node(node, 2);
        let curve = run.curve(&patterns, Quantity::Displacement, Frame::Absolute);
        println!(
            "on {count} modes, the part of the work at rest: {:.4?}",
            basis.coverage(0, &modes, first).taken
        );
        curve.unwrap()[0].amplitude()
    };
    near("the end with one mode", tip(1), tip(6), 1e-3);
}

/// The amplitude of every node along each axis under `pushes` (shakes of
/// `basis`, all with the same course) at `f`, Hz.
fn swung(basis: &ModalBasis, pushes: &[usize], f: f64, quantity: Quantity) -> Vec<f64> {
    let modes = basis.modes(&Damping::of_ratio(0.02)).unwrap();
    let one = Curve::constant(1.0);
    let given = pushes
        .iter()
        .map(|i| basis.excitation(*i, one.clone(), Quantity::Acceleration, 0.0));
    let given: Vec<_> = given.collect();
    let run = harmonic(&modes, &given, &[f], &never).unwrap();
    let weights = run.weights(0, quantity, Frame::Absolute);
    let all = basis.displacement();
    let layout = basis.layout();
    let own = (0..layout.modes)
        .chain(pushes.iter().map(|i| layout.rest(*i)))
        .chain(pushes.iter().map(|i| layout.carried(*i)));
    let patterns: Vec<&[f64]> = own.map(|i| all[i]).collect();
    let swing = kangal_response::patterns::Swing::of(&patterns, &weights).unwrap();
    swing
        .re
        .iter()
        .zip(&swing.im)
        .map(|(a, b)| a.hypot(*b))
        .collect()
}

/// A bar clamped at both ends. When one end moves slowly the middle goes half
/// as far along; when both do, each by itself, it is the whole base that
/// moves, at any frequency.
#[test]
fn supports_that_move_by_themselves() {
    let bar = Bar::new();
    let mut s = bar.structure(FaceJoint::Bonded);
    let end = flat(&s, 1, [100.0, 5.0, 3.0], RIGHT);
    s.restraints.push(hold(Hold::Clamp, vec![end]));
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let one = |i: usize, along| Shake::Supports {
        which: vec![i],
        along,
    };
    for along in [DVec3::X, DVec3::Z] {
        let shakes = [one(0, along), one(1, along), Shake::Base(along)];
        let basis = watched(|w| modal_basis_on(&s, &own, &shakes, 6, None, w)).unwrap();
        assert!(basis.strains(0) && !basis.strains(2));
        let first = basis.frequencies[0];
        let axis = if along == DVec3::X { 0 } else { 2 };
        let at = |x: f64| {
            let near = |p: &DVec3| (p.x - x).abs() * 1e3 + (p.y - 5.0).abs() + (p.z - 3.0).abs();
            let nodes = basis.shape.nodes.iter().enumerate();
            let best = nodes.min_by(|a, b| near(a.1).total_cmp(&near(b.1)));
            best.unwrap().0
        };
        // Beside the base that moves by a / w².
        let slow = 1e-3 * first;
        let base = (std::f64::consts::TAU * slow).powi(-2);
        let far = swung(&basis, &[1], slow, Quantity::Displacement);
        near(
            "the end that moves",
            far[3 * at(100.0) + axis] / base,
            1.0,
            1e-4,
        );
        let middle = far[3 * at(50.0) + axis] / base;
        // The nearest node need not be in the middle itself.
        let x = basis.shape.nodes[at(50.0)].x / 100.0;
        let want = match axis {
            0 => x,
            // Clamped at both ends.
            _ => x * x * (3.0 - 2.0 * x),
        };
        near("the middle", middle, want, 0.02);
        for f in [0.5 * first, first, 1.7 * first] {
            let both = swung(&basis, &[0, 1], f, Quantity::Acceleration);
            let whole = swung(&basis, &[2], f, Quantity::Acceleration);
            let most = whole.iter().copied().fold(0.0, f64::max);
            assert!(
                both.iter()
                    .zip(&whole)
                    .all(|(a, b)| (a - b).abs() < 1e-4 * most),
                "error at {f} Hz"
            );
        }
    }
    // It has to hold what it moves.
    s.restraints[1].hold = Hold::Directions {
        axes: kangal_analysis::Axes::Part,
        values: [None, Some(0.0), Some(0.0)],
    };
    let shakes = [one(1, DVec3::X)];
    assert!(watched(|w| modal_basis_on(&s, &own, &shakes, 3, None, w)).is_err());
}

/// The bar without any support, pulled at its end: below its first frequency
/// it goes as one mass, above it that mass no longer follows as one.
#[test]
fn a_free_bar_goes_as_one_mass() {
    let bar = Bar::new();
    let mut s = bar.structure(FaceJoint::Bonded);
    s.restraints.clear();
    let own = meshes(&s);
    let own: Vec<&Meshed> = own.iter().collect();
    let shakes = [Shake::Loads(vec![pushed(&s, DVec3::X * 100.0)])];
    let basis = watched(|w| modal_basis_on(&s, &own, &shakes, 6, None, w)).unwrap();
    assert!(basis.floats() && basis.frequencies.len() == 12);
    assert!(basis.frequencies[..6].iter().all(|f| *f == 0.0));
    assert!(basis.frequencies[6] > 1000.0, "{:?}", basis.frequencies);
    let slow = swung(&basis, &[0], 1.0, Quantity::Acceleration);
    // N over t.
    let want = 100.0 / (1e-3 * basis.mass);
    for own in slow.chunks_exact(3) {
        assert!(
            (own[0] / want - 1.0).abs() < 1e-3,
            "error: {own:?}, not {want}"
        );
    }
    // The base of nothing cannot shake it.
    let shakes = [Shake::Base(DVec3::X)];
    assert!(watched(|w| modal_basis_on(&s, &own, &shakes, 6, None, w)).is_err());
}
