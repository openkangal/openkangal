// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies whose material has directions or follows the temperature of the
//! place (docs/design/directions.md).

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Axes, Hold, Material, MaterialAxes, Meshed};
use std::sync::Arc;

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const ROUND_Z: Axes = Axes::Around {
    point: DVec3::ZERO,
    direction: DVec3::Z,
};

fn meshes(s: &Structure) -> Vec<Meshed> {
    watched(|w| mesh_structure(s, w)).unwrap()
}

fn solved(s: &Structure, on: &[Meshed], loads: &[Load]) -> StructureResult {
    let on: Vec<&Meshed> = on.iter().collect();
    watched(|w| compute_structure_on(s, &on, loads, w)).unwrap()
}

/// `m` at every temperature, growing by 12e-6 for each kelvin above 293.
fn alike(m: Material) -> StateAt {
    let stiffness = kangal_fe::Material {
        e: m.young,
        nu: m.poisson,
    }
    .d_matrix();
    Arc::new(move |t: f64| {
        Ok(MaterialState {
            stiffness,
            strain: [12e-6 * (t - 293.0); 3],
        })
    })
}

fn by(axes: MaterialAxes, state: StateAt, warmth: Warmth) -> Option<Arc<ByPlace>> {
    Some(Arc::new(ByPlace::new(axes, state, warmth)))
}

fn at(kelvin: fn(DVec3) -> f64) -> Warmth {
    Warmth::AtNodes(Arc::new(move |m: &Meshed| {
        Ok(m.places().into_iter().map(kelvin).collect())
    }))
}

fn most_apart(a: &StructureResult, b: &StructureResult) -> f64 {
    let both = a.field.stress.iter().zip(&b.field.stress);
    both.flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a - b).abs()))
        .fold(0.0, f64::max)
}

/// Constants alike everywhere give what one material gives: stresses, energy,
/// error and frequencies, also with axes that turn, evenly warm and not.
#[test]
fn constants_alike_everywhere_change_nothing() {
    let clamped = |solid| {
        let mut s = Structure {
            bodies: vec![body("Part", solid, STEEL, 5.0)],
            ..Structure::default()
        };
        let under = flat(&s, 0, [15.0, 0.0, 0.0], DOWN);
        s.restraints = vec![hold(Hold::Clamp, vec![under])];
        s
    };
    let (round_one, straight_one) = (
        ring(10.0, 20.0, 0.0, 8.0),
        cuboid([10.0, -8.0, 0.0], [20.0, 8.0, 8.0]),
    );
    let (ring, block) = (clamped(&round_one), clamped(&straight_one));
    let turned = MaterialAxes::new(ROUND_Z, 1, 30.0).unwrap();
    let pressed = |faces| Load::Faces {
        action: Action::Pressure(20.0),
        faces,
    };
    let bore = pressed(round(&ring, 0, 10.0));
    let side = pressed(vec![flat(&block, 0, [10.0, 0.0, 4.0], [-1.0, 0.0, 0.0])]);
    let [on_ring, on_block] = [&ring, &block].map(meshes);
    let warm = |p: DVec3| 293.0 + 4.0 * p.x + 10.0 * p.z;
    let slope = Load::Warmed {
        strain: Arc::new(vec![on_block[0]
            .places()
            .into_iter()
            .map(|p| 12e-6 * (warm(p) - 293.0))
            .collect()]),
    };
    let even = Load::Heat {
        rise: 80.0,
        bodies: Vec::new(),
    };
    // The slope goes on the block: in bent elements both ways take its forces
    // at other points, 27 and 64, neither of them exact. Of a slope the other
    // way adds up the energy of the strain at the nodes only.
    let cases = [
        (&ring, &on_ring, bore, even, Warmth::Even(373.0), 1e-6),
        (&block, &on_block, side, slope, at(warm), 0.03),
    ];
    for (one, on, push, load, warmth, adds_up) in cases {
        let mut own = one.clone();
        own.bodies[0].by_place = by(turned, alike(STEEL), warmth);
        let a = solved(one, on, &[push.clone(), load]);
        let b = solved(&own, on, &[push]);
        let off = most_apart(&a, &b);
        assert!(off < 1e-6 * a.field.max_von_mises.value, "error: {off} MPa");
        near("the energy", b.field.energy, a.field.energy, adds_up);
        let [ea, eb] = [&a, &b].map(|r| r.field.error.unwrap());
        near("the error", eb, ea, 1e-3);
        let on: Vec<&Meshed> = on.iter().collect();
        let modes = |s: &Structure| watched(|w| compute_structure_modes_on(s, &on, 3, w)).unwrap();
        for (a, b) in modes(one).field.modes.iter().zip(modes(&own).field.modes) {
            near("a frequency", b.frequency, a.frequency, 1e-6);
        }
    }
}

/// A bar between two sliders, hot at one end and softer there: the force is
/// that of the whole growth over the whole softness,
/// `σ = -∫α ΔT dz / ∫dz/E`.
#[test]
fn a_held_bar_that_is_softer_where_it_is_hot() {
    const LONG: f64 = 80.0;
    let solid = cuboid([0.0; 3], [8.0, 8.0, LONG]);
    let mut s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 4.0)],
        ..Structure::default()
    };
    let sides = [
        flat(&s, 0, [4.0, 4.0, 0.0], DOWN),
        flat(&s, 0, [4.0, 4.0, LONG], UP),
        flat(&s, 0, [0.0, 4.0, 40.0], [-1.0, 0.0, 0.0]),
        flat(&s, 0, [4.0, 0.0, 40.0], [0.0, -1.0, 0.0]),
    ];
    s.restraints = vec![hold(Hold::Slide, sides.to_vec())];
    // Half as stiff 400 K above the free temperature.
    let state: StateAt = Arc::new(|t: f64| {
        let e = 200_000.0 * (1.0 - (t - 293.0) / 800.0);
        Ok(MaterialState {
            stiffness: kangal_fe::Material { e, nu: 0.0 }.d_matrix(),
            strain: [12e-6 * (t - 293.0); 3],
        })
    });
    let warmth = at(|p| 293.0 + 400.0 * p.z / LONG);
    s.bodies[0].by_place = by(MaterialAxes::default(), state, warmth);
    let on = meshes(&s);
    let found = solved(&s, &on, &[]).field;
    // ∫dz/E over the length is ln 2 / 0.5 / 200000.
    let want = -12e-6 * 200.0 * 200_000.0 * 0.5 / 2f64.ln();
    let middle = found.nodes.iter().zip(&found.stress);
    let (sum, count) = middle
        .filter(|(p, _)| (p.z - 40.0).abs() < 12.0)
        .fold((0.0, 0.0), |(s, n), (_, t)| (s + t[2], n + 1.0));
    near("the stress", sum / count, want, 3e-3);

    // Warmed by a load as well it would be warm twice.
    let on: Vec<&Meshed> = on.iter().collect();
    let heat = Load::Heat {
        rise: 10.0,
        bodies: Vec::new(),
    };
    let twice = watched(|w| compute_structure_on(&s, &on, &[heat], w)).unwrap_err();
    assert!(twice.to_string().contains("no load warms it"), "{twice}");
}

/// A tube wound round its axis under pressure from inside, four times as stiff
/// round as through the wall (S. G. Lekhnitskii, Anisotropic Plates, the
/// curved bar and ring of a material with cylindrical directions):
/// `σr = A r^(k-1) + B r^(-k-1)` with `k² = Eθ/Er`.
#[test]
fn a_wound_tube_under_pressure() {
    const INNER: f64 = 10.0;
    const OUTER: f64 = 20.0;
    const PRESSURE: f64 = 50.0;
    let [round_it, along, through] = [120_000.0, 60_000.0, 30_000.0];
    let solid = ring(INNER, OUTER, 0.0, 4.0);
    let mut s = Structure {
        bodies: vec![body("Tube", &solid, STEEL, 2.0)],
        ..Structure::default()
    };
    let ends = [
        flat(&s, 0, [15.0, 0.0, 0.0], DOWN),
        flat(&s, 0, [15.0, 0.0, 4.0], UP),
    ];
    s.restraints = vec![
        hold(Hold::Slide, ends.to_vec()),
        hold(no_turning(), round(&s, 0, OUTER)),
    ];
    // Axis 1 round, 2 along, 3 through the wall; no contraction across.
    let state: StateAt = Arc::new(move |_: f64| {
        let mut stiffness = [[0.0; 6]; 6];
        let own = [round_it, along, through, 8000.0, 8000.0, 8000.0];
        (0..6).for_each(|i| stiffness[i][i] = own[i]);
        Ok(MaterialState {
            stiffness,
            strain: [0.0; 3],
        })
    });
    let axes = MaterialAxes::new(ROUND_Z, 1, 0.0).unwrap();
    s.bodies[0].by_place = by(axes, state, Warmth::Even(293.0));
    let push = Load::Faces {
        action: Action::Pressure(PRESSURE),
        faces: round(&s, 0, INNER),
    };
    let found = solved(&s, &meshes(&s), &[push]).field;

    let k = (round_it / through).sqrt();
    let a = -PRESSURE / (INNER.powf(k - 1.0) - OUTER.powf(2.0 * k) * INNER.powf(-k - 1.0));
    let b = -a * OUTER.powf(2.0 * k);
    let hoop = |r: f64| k * (a * r.powf(k - 1.0) - b * r.powf(-k - 1.0));
    let out = |p: &DVec3| p.truncate().length();
    let at_bore = |p: &DVec3| (out(p) - INNER).abs() < 1e-6;
    let nodes = found.nodes.iter();
    let moved: Vec<f64> = nodes
        .zip(&found.displacement)
        .filter(|(p, _)| at_bore(p))
        .map(|(p, d)| d.truncate().dot(p.truncate().normalize()))
        .collect();
    let mean = moved.iter().sum::<f64>() / moved.len() as f64;
    near("the bore", mean, INNER * hoop(INNER) / round_it, 0.01);
    let round_of = |(p, t): (&DVec3, &[f64; 6])| {
        let (x, y) = (p.x / out(p), p.y / out(p));
        y * y * t[0] + x * x * t[1] - 2.0 * x * y * t[5]
    };
    let there = |p: &DVec3| (out(p) - 15.0).abs() < 1.0;
    let parts: Vec<f64> = (found.nodes.iter().zip(&found.stress))
        .filter(|(p, _)| there(p))
        .map(|(p, t)| round_of((p, t)) / hoop(out(p)))
        .collect();
    let mean = parts.iter().sum::<f64>() / parts.len() as f64;
    near("the stress round it", mean, 1.0, 0.03);
}

/// A plate that is hotter outside, as a wheel of four sectors and whole.
#[test]
fn a_hot_wheel_is_that_of_its_sector() {
    let state: StateAt = Arc::new(|t: f64| {
        let e = 200_000.0 * (1.0 - (t - 293.0) / 1500.0);
        Ok(MaterialState {
            stiffness: kangal_fe::Material { e, nu: 0.3 }.d_matrix(),
            strain: [14e-6 * (t - 293.0); 3],
        })
    });
    let hot = at(|p| 293.0 + 10.0 * p.truncate().length());
    let law = by(MaterialAxes::default(), state, hot);
    let spin = 1500.0;

    let part = subtract(
        &cuboid([0.0; 3], [40.0, 40.0, 4.0]),
        &cuboid([-5.0, -5.0, -5.0], [10.0, 10.0, 9.0]),
    );
    let mut quarter = Structure {
        bodies: vec![body("Quarter", &part, STEEL, 5.0)],
        ..Structure::default()
    };
    quarter.bodies[0].by_place.clone_from(&law);
    let bore = [
        flat(&quarter, 0, [10.0, 5.0, 2.0], [-1.0, 0.0, 0.0]),
        flat(&quarter, 0, [5.0, 10.0, 2.0], [0.0, -1.0, 0.0]),
    ];
    quarter.restraints = vec![hold(Hold::Clamp, bore.to_vec())];
    let plan = WheelPlan {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        sectors: 4,
        low: vec![flat(&quarter, 0, [25.0, 0.0, 2.0], [0.0, -1.0, 0.0])],
        high: vec![flat(&quarter, 0, [0.0, 25.0, 2.0], [-1.0, 0.0, 0.0])],
        speed: spin,
        loads: Vec::new(),
    };
    let on = meshes(&quarter);
    let wheel = watched(|w| compute_wheel_on(&quarter, &on[0], &plan, w)).unwrap();

    let plate = subtract(
        &cuboid([-40.0, -40.0, 0.0], [40.0, 40.0, 4.0]),
        &cuboid([-10.0, -10.0, -5.0], [10.0, 10.0, 9.0]),
    );
    let mut whole = Structure {
        bodies: vec![body("Plate", &plate, STEEL, 5.0)],
        ..Structure::default()
    };
    whole.bodies[0].by_place = law;
    let bore = [
        ([10.0, 0.0, 2.0], [-1.0, 0.0, 0.0]),
        ([-10.0, 0.0, 2.0], [1.0, 0.0, 0.0]),
        ([0.0, 10.0, 2.0], [0.0, -1.0, 0.0]),
        ([0.0, -10.0, 2.0], [0.0, 1.0, 0.0]),
    ];
    let bore = bore.map(|(p, n)| flat(&whole, 0, p, n));
    whole.restraints = vec![hold(Hold::Clamp, bore.to_vec())];
    let turning = Load::Spin {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        speed: spin,
        spin_up: 0.0,
    };
    let all = solved(&whole, &meshes(&whole), &[turning]).field;
    let corner = DVec3::new(40.0, 40.0, 0.0);
    let moved = |nodes: &[DVec3], u: &[DVec3]| {
        let mut both = nodes.iter().zip(u);
        both.find(|(p, _)| p.distance(corner) < 1e-6)
            .unwrap()
            .1
            .length()
    };
    let own = moved(&wheel.shape.nodes, &wheel.displacement);
    near(
        "the corner",
        own,
        moved(&all.nodes, &all.displacement),
        0.01,
    );

    // Its modes stand on the same material: softer than cold, though it turns.
    let modes = |s: &Structure, state: Option<&WheelState>| {
        let still = WheelPlan {
            speed: 0.0,
            ..plan.clone()
        };
        watched(|w| compute_wheel_modes_on(s, &on[0], &still, state, &[0], 1, w)).unwrap()[0]
            .frequency
    };
    let mut cold = quarter.clone();
    cold.bodies[0].by_place = None;
    assert!(modes(&quarter, None) < 0.97 * modes(&cold, None));
}

/// A study that takes one material for all of a body says so.
#[test]
fn a_nonlinear_case_refuses_it() {
    let solid = cuboid([0.0; 3], [10.0, 10.0, 10.0]);
    let mut s = Structure {
        bodies: vec![body("Block", &solid, STEEL, 5.0)],
        ..Structure::default()
    };
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [5.0, 5.0, 0.0], DOWN)])];
    s.bodies[0].by_place = by(MaterialAxes::default(), alike(STEEL), Warmth::Even(293.0));
    let how = nonlinear::Nonlinear {
        behaviours: vec![nonlinear::Behaviour::Elastic],
        ..Default::default()
    };
    let e = nonlinear::check_nonlinear(&s, &[], &how).unwrap_err();
    assert!(e.to_string().contains("the same everywhere"), "{e}");
}

/// A bar held by nothing, pushed at one end and evenly warm: its inertia
/// balances the push alone, for the warmth makes no force as a whole. The
/// stress falls from `F/A` to nothing as in the cold bar, and the length
/// changes by `α ΔT L - F L / (2 E A)` with `E` at the temperature. Without
/// the push it grows and is free of stress.
#[test]
fn a_free_bar_that_is_warm_is_balanced_by_its_inertia() {
    const LONG: f64 = 80.0;
    const PRESSURE: f64 = 50.0;
    const WARM: f64 = 493.0;
    // The stiffness by the temperature, straight between the rows.
    let young = |t: f64| {
        const TABLE: [(f64, f64); 3] = [(293.0, 200e3), (393.0, 180e3), (593.0, 120e3)];
        let row = usize::from(t > TABLE[1].0);
        let ((a, from), (b, to)) = (TABLE[row], TABLE[row + 1]);
        from + (to - from) * (t - a) / (b - a)
    };
    let state: StateAt = Arc::new(move |t: f64| {
        let e = young(t);
        Ok(MaterialState {
            stiffness: kangal_fe::Material { e, nu: 0.3 }.d_matrix(),
            strain: [12e-6 * (t - 293.0); 3],
        })
    });
    let solid = cuboid([0.0; 3], [8.0, 8.0, LONG]);
    let mut cold = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 4.0)],
        ..Structure::default()
    };
    cold.floating = Floating::Inertia;
    let mut warm = cold.clone();
    warm.bodies[0].by_place = by(MaterialAxes::default(), state, Warmth::Even(WARM));
    let on = meshes(&warm);
    let push = Load::Faces {
        action: Action::Pressure(PRESSURE),
        faces: vec![flat(&warm, 0, [4.0, 4.0, 0.0], DOWN)],
    };
    // Between two corners over each other.
    let longer = |r: &StructureResult| {
        let along = |z: f64| {
            let corner = DVec3::new(0.0, 0.0, z);
            let mut both = r.field.nodes.iter().zip(&r.field.displacement);
            both.find(|(p, _)| p.distance(corner) < 1e-6).unwrap().1.z
        };
        along(LONG) - along(0.0)
    };
    let e = young(WARM);
    let growth = 12e-6 * (WARM - 293.0) * LONG;

    let pushed = solved(&warm, &on, std::slice::from_ref(&push));
    for (p, t) in pushed.field.nodes.iter().zip(&pushed.field.stress) {
        let want = [0.0, 0.0, PRESSURE * (p.z / LONG - 1.0), 0.0, 0.0, 0.0];
        let off = t.iter().zip(want).map(|(a, b)| (a - b).abs());
        let off = off.fold(0.0, f64::max);
        assert!(off < 1e-3 * PRESSURE, "error at {p}: {t:?} is not {want:?}");
    }
    let off = most_apart(&solved(&cold, &on, std::slice::from_ref(&push)), &pushed);
    assert!(off < 1e-3 * PRESSURE, "error: {off} MPa from the cold bar");
    let shorter = PRESSURE * LONG / (2.0 * e);
    near(
        "what the push takes",
        growth - longer(&pushed),
        shorter,
        1e-3,
    );
    let force = DVec3::Z * PRESSURE * 64.0;
    same("the push", pushed.field.applied, force, 1e-3);
    same("the inertia", pushed.field.reaction, -force, 1e-3);

    let left = solved(&warm, &on, &[]);
    near("the growth", longer(&left), growth, 1e-6);
    let most = left.field.stress.iter().flatten();
    let most = most.fold(0.0, |m: f64, s| m.max(s.abs()));
    let stopped = e * growth / LONG;
    assert!(most < 1e-6 * stopped, "error: {most} MPa in a free bar");
    same("no load", left.field.applied, DVec3::ZERO, 1e-3);
    same("no reaction", left.field.reaction, DVec3::ZERO, 1e-3);
}
