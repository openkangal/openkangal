// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat on solids and the stresses it makes (docs/design/heat.md).

use crate::flange::{bolted, flange, places, BEARING};
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::heat::*;
use kangal_analysis::structure::*;
use kangal_analysis::{FreeStrain, Hold, Meshed, Refine};
use kangal_field::generate::{box_tet4, linspace};
use kangal_field::{WallPiece, WallState};
use kangal_geom::brep::Solid;
use std::sync::Arc;

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

fn part<'a>(name: &str, solid: &'a Solid, conductivity: f64) -> HeatPart<'a> {
    HeatPart {
        name: name.into(),
        solid,
        material: HeatMaterial::new(conductivity).with_capacity(3.6),
    }
}

fn held(name: &str, face: BodyFace, t: f64) -> HeatCondition {
    HeatCondition {
        name: name.into(),
        faces: vec![face],
        action: FaceAction::Temperature(t.into()),
    }
}

fn meshes(s: &Structure) -> Vec<Meshed> {
    watched(|w| mesh_structure(s, w)).unwrap()
}

fn solved(s: &Structure, on: &[Meshed], load: Load) -> StructureResult {
    let on: Vec<&Meshed> = on.iter().collect();
    watched(|w| compute_structure_on(s, &on, &[load], w)).unwrap()
}

/// Two flanges with a poor joint: the bolts carry part of the heat past it.
#[test]
fn heat_crosses_a_bolted_joint() {
    let solids = [flange(0.0, 15.0), flange(15.0, 27.0)];
    let s = bolted(&solids, FaceJoint::Bonded, 6.0);
    let on = meshes(&s);
    let on: Vec<&Meshed> = on.iter().collect();
    let [below, above] = [
        flat(&s, 0, [45.0, 0.0, 0.0], DOWN),
        flat(&s, 1, [45.0, 0.0, 27.0], UP),
    ];
    let seat = [
        flat(&s, 0, [45.0, 0.0, 15.0], UP),
        flat(&s, 1, [45.0, 0.0, 15.0], DOWN),
    ];
    let air = |film: f64| FaceAction::Convection {
        film: film.into(),
        around: 293.0.into(),
    };
    let mut h = HeatStructure {
        bodies: vec![
            part("Lower", &solids[0], 50.0),
            part("Upper", &solids[1], 50.0),
        ],
        conditions: vec![
            held("Hot", below, 423.0),
            HeatCondition {
                name: "Air".into(),
                faces: vec![above],
                action: air(0.5),
            },
        ],
        contacts: vec![HeatContact {
            name: "Seat".into(),
            first: vec![seat[0]],
            second: vec![seat[1]],
            pass: Pass::Conductance(1e-3),
            reach: None,
        }],
        ..HeatStructure::default()
    };
    let solve = |h: &HeatStructure| watched(|w| compute_heat_on(h, &on, w)).unwrap();
    let alone = solve(&h);
    for (k, at) in places().into_iter().enumerate() {
        h.bolts.push(HeatBolt {
            name: format!("Bolt {k}"),
            ends: [vec![above], vec![below]],
            axis: [at + DVec3::Z * 27.0, at],
            diameter: 10.0,
            bearing: [BEARING; 2],
            conductivity: 45.0,
            capacity: 0.0,
        });
    }
    let with = solve(&h);
    for r in [&alone, &with] {
        assert!(r.quality.balance.error < 1e-8, "{:?}", r.quality.balance);
        // What leaves through the air came through the joint or a bolt.
        let across = r.flows.contacts[0].heat - r.flows.rods.iter().sum::<f64>();
        near(
            "the heat into the air",
            -r.flows.conditions[1],
            across,
            1e-8,
        );
    }
    let bolts: Vec<f64> = with.flows.rods.iter().map(|q| -q).collect();
    println!(
        "on {:.0} mW without bolts, {:.0} with, of which each bolt {bolts:.0?}",
        alone.flows.conditions[0], with.flows.conditions[0]
    );
    for q in &bolts {
        near("a bolt against the first", *q, bolts[0], 0.02);
        // Never more than the shank alone would let through.
        assert!(*q > 0.0 && *q < 45.0 * 78.6 / 27.0 * 130.0, "error: {q}");
    }
    assert!(with.flows.conditions[0] > alone.flows.conditions[0]);
}

/// A strain that is the same everywhere is a rise of the temperature: the
/// same stresses, energy and estimated error, for one body and for two.
#[test]
fn an_even_strain_is_an_even_warming() {
    let blocks = [
        cuboid([0.0; 3], [40.0, 10.0, 6.0]),
        cuboid([0.0, 0.0, 6.0], [40.0, 10.0, 12.0]),
    ];
    let mut one = Structure {
        bodies: vec![body("Low", &blocks[0], STEEL, 4.0)],
        ..Structure::default()
    };
    let end =
        |s: &Structure, b: usize| flat(s, b, [0.0, 5.0, 3.0 + 6.0 * b as f64], [-1.0, 0.0, 0.0]);
    one.restraints = vec![hold(Hold::Clamp, vec![end(&one, 0)])];
    let mut two = one.clone();
    two.bodies.push(body("High", &blocks[1], ALLOY, 3.0));
    two.bodies[1].expansion = Some(24e-6);
    two.restraints = vec![hold(Hold::Clamp, vec![end(&two, 0), end(&two, 1)])];
    let seat = [
        flat(&two, 0, [5.0, 5.0, 6.0], UP),
        flat(&two, 1, [5.0, 5.0, 6.0], DOWN),
    ];
    let glue = joint("Glue", vec![seat[0]], vec![seat[1]], FaceJoint::Bonded);
    two.joints = vec![glue];
    for s in [one, two] {
        let on = meshes(&s);
        let rise = Load::Heat {
            rise: 80.0,
            bodies: Vec::new(),
        };
        let strain = (s.bodies.iter().zip(&on)).map(|(b, m)| {
            let e = 80.0 * b.expansion.unwrap();
            vec![e; m.nodes()]
        });
        let warmed = Load::Warmed {
            strain: Arc::new(strain.collect()),
        };
        let (a, b) = (solved(&s, &on, rise).field, solved(&s, &on, warmed).field);
        near("the energy", b.energy, a.energy, 1e-6);
        near("the error", b.error.unwrap(), a.error.unwrap(), 1e-6);
        let off = (a.stress.iter().zip(&b.stress))
            .flat_map(|(a, b)| a.iter().zip(b).map(|(a, b)| (a - b).abs()))
            .fold(0.0, f64::max);
        assert!(off < 1e-6 * a.max_von_mises.value, "error: {off} MPa");
    }
}

/// Two joined plates that grow by different amounts bend: the finer meshes
/// are made for both, with the strain on them, and the error falls.
#[test]
fn two_warm_plates_are_refined_together() {
    let plates = [
        cuboid([0.0; 3], [40.0, 10.0, 4.0]),
        cuboid([0.0, 0.0, 4.0], [40.0, 10.0, 8.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Low", &plates[0], STEEL, 8.0),
            body("High", &plates[1], ALLOY, 8.0),
        ],
        ..Structure::default()
    };
    s.restraints = vec![hold(
        Hold::Clamp,
        vec![flat(&s, 0, [0.0, 5.0, 2.0], [-1.0, 0.0, 0.0])],
    )];
    let seat = [
        flat(&s, 0, [5.0, 5.0, 4.0], UP),
        flat(&s, 1, [5.0, 5.0, 4.0], DOWN),
    ];
    s.joints = vec![joint(
        "Glue",
        vec![seat[0]],
        vec![seat[1]],
        FaceJoint::Bonded,
    )];
    let first = meshes(&s);
    let first: Vec<&Meshed> = first.iter().collect();
    let loads = |on: &[&Meshed]| {
        let even = |(m, e): (&&Meshed, f64)| vec![e; m.nodes()];
        let strain = on.iter().zip([1e-3, 2e-3]).map(even).collect();
        Ok(vec![Load::Warmed {
            strain: Arc::new(strain),
        }])
    };
    let refine = Refine {
        target: 1.0,
        passes: 2,
        ..Refine::default()
    };
    let r = watched(|w| compute_refined_structure(&s, &first, &loads, refine, w)).unwrap();
    println!("on {:?}", r.passes);
    let [a, b] = r.passes[..] else {
        panic!("error: two meshes were wanted");
    };
    assert!(b.error < a.error && b.elements > a.elements);
    assert_eq!(r.meshes.len(), 2);
    let nodes: usize = r.meshes.iter().map(Meshed::nodes).sum();
    assert_eq!(nodes, r.result.field.nodes.len());
    // Good enough at once: the first meshes stay.
    let easy = Refine {
        target: 99.0,
        ..refine
    };
    let r = watched(|w| compute_refined_structure(&s, &first, &loads, easy, w)).unwrap();
    assert!(r.meshes.is_empty() && r.passes.len() == 1);
}

/// A bar evenly warmed by a field of temperatures, judged again from its
/// displacements and the strain at its nodes: held at both ends every element
/// carries `-E α ΔT`, free at one end none carries anything.
#[test]
fn the_elements_of_a_warm_bar_have_its_stress() {
    const GROWS: f64 = 12e-6 * 80.0;
    let solid = cuboid([0.0; 3], [8.0, 8.0, 40.0]);
    for is_held in [true, false] {
        let mut s = Structure {
            bodies: vec![body("Bar", &solid, STEEL, 4.0)],
            ..Structure::default()
        };
        let mut slides = vec![
            flat(&s, 0, [4.0, 4.0, 0.0], DOWN),
            flat(&s, 0, [0.0, 4.0, 20.0], [-1.0, 0.0, 0.0]),
            flat(&s, 0, [4.0, 0.0, 20.0], [0.0, -1.0, 0.0]),
        ];
        slides.extend(is_held.then(|| flat(&s, 0, [4.0, 4.0, 40.0], UP)));
        s.restraints = vec![hold(Hold::Slide, slides)];
        let on = meshes(&s);
        let strain = vec![GROWS; on[0].nodes()];
        let warm = Load::Warmed {
            strain: Arc::new(vec![strain.clone()]),
        };
        let found = solved(&s, &on, warm).field;
        let want = if is_held { -STEEL.young * GROWS } else { 0.0 };
        let near_it = 1e-6 * STEEL.young * GROWS;

        let free = FreeStrain::AtNodes(&strain);
        let corners = on[0].skin_stress(&found.displacement, STEEL, free).unwrap();
        for stress in corners.iter().flatten() {
            for (i, v) in stress.iter().enumerate() {
                let want = if i == 2 { want } else { 0.0 };
                assert!((v - want).abs() < near_it, "{stress:?} for {want}");
            }
        }
        let judged = on[0].judge(&found.displacement, STEEL, free).unwrap();
        for (v, jump) in judged.stress.iter().zip(&judged.jump) {
            assert!((v - want.abs()).abs() < near_it, "{v} for {want}");
            assert!(*jump < near_it, "{jump}");
        }
        if is_held {
            assert!(judged.error < 1e-3, "{} %", judged.error);
            near("the energy", judged.energy, found.energy, 1e-6);
        }
        // One number for the whole body says the same.
        let even = on[0].judge(&found.displacement, STEEL, FreeStrain::Even(GROWS));
        let even = even.unwrap();
        let apart = even.stress.iter().zip(&judged.stress);
        assert!(apart.map(|(a, b)| (a - b).abs()).all(|d| d < near_it));
    }
}

/// A bar between two sliders, hot at one end: heat on one mesh, stress on
/// another, `-E α` times the mean rise.
#[test]
fn a_held_bar_with_a_slope_of_temperature() {
    let solid = cuboid([0.0; 3], [8.0, 8.0, 80.0]);
    let mut s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 4.0)],
        ..Structure::default()
    };
    let ends = [
        flat(&s, 0, [4.0, 4.0, 0.0], DOWN),
        flat(&s, 0, [4.0, 4.0, 80.0], UP),
    ];
    let sides = [
        flat(&s, 0, [0.0, 4.0, 40.0], [-1.0, 0.0, 0.0]),
        flat(&s, 0, [4.0, 0.0, 40.0], [0.0, -1.0, 0.0]),
    ];
    let all = ends.into_iter().chain(sides).collect();
    s.restraints = vec![hold(Hold::Slide, all)];
    let mut coarse = s.clone();
    coarse.bodies[0].mesh = kangal_analysis::MeshSpec::of_size(7.0);
    let (hot, on) = (meshes(&coarse), meshes(&s));
    let h = HeatStructure {
        bodies: vec![part("Bar", &solid, 50.0)],
        conditions: vec![held("Hot", ends[0], 453.0), held("Cold", ends[1], 293.0)],
        ..HeatStructure::default()
    };
    let r = watched(|w| compute_heat_on(&h, &[&hot[0]], w)).unwrap();
    assert_eq!(r.quality.verdict(), Verdict::Good);
    let strain = |_: usize, t: f64| Ok(12e-6 * (t - 293.0));
    let strain = warming(
        &[&hot[0]],
        &r.temperature,
        &[&on[0]],
        &strain,
        kangal_analysis::Between::Elements,
    )
    .unwrap();
    for (e, p) in strain[0].iter().zip(on[0].places()) {
        assert!((e - 12e-6 * 160.0 * (1.0 - p.z / 80.0)).abs() < 1e-9);
    }
    let load = Load::Warmed {
        strain: Arc::new(strain),
    };
    let found = solved(&s, &on, load).field;
    let middle = found.nodes.iter().zip(&found.stress);
    let (sum, count) = middle
        .filter(|(p, _)| (p.z - 40.0).abs() < 12.0)
        .fold((0.0, 0.0), |(s, n), (_, t)| (s + t[2], n + 1.0));
    near("the stress", sum / count, -210_000.0 * 12e-6 * 80.0, 2e-3);

    // A strain made for another mesh is refused in words.
    let wrong = Load::Warmed {
        strain: Arc::new(vec![vec![0.0; 3]]),
    };
    let e = watched(|w| compute_structure_on(&s, &[&on[0]], &[wrong], w)).unwrap_err();
    assert_eq!(
        e.to_string(),
        "Bar: its temperatures belong to another mesh"
    );
}

/// The steps of a history start another one, and give their flux.
#[test]
fn a_history_goes_on_from_one_of_its_steps() {
    let solid = cuboid([0.0; 3], [8.0, 8.0, 40.0]);
    let s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 5.0)],
        ..Structure::default()
    };
    let on = meshes(&s);
    let h = HeatStructure {
        bodies: vec![part("Bar", &solid, 50.0)],
        conditions: vec![held("Hot", flat(&s, 0, [4.0, 4.0, 0.0], DOWN), 453.0)],
        ..HeatStructure::default()
    };
    let go = |end: f64, start: Start| {
        let span = TimeSpan {
            end,
            start,
            size: StepSize::default(),
            keep: Keep::Even(2),
            ends: Ends::default(),
        };
        watched(|w| compute_heat_steps_on(&h, &[&on[0]], &span, w, &mut |_| true)).unwrap()
    };
    let whole = go(40.0, Start::Even(293.0));
    let after = go(20.0, whole.start_from(1).unwrap());
    let (a, b) = (whole.temperature.values(2), after.temperature.values(2));
    let off = a.iter().zip(b.iter()).map(|(a, b)| (a - b).abs());
    let off = off.fold(0.0, f64::max);
    assert!(off < 1.0, "error: {off} K");
    let flux = whole.flux(&h, &[&on[0]], 1).unwrap();
    assert!(flux.iter().map(|q| q.z).sum::<f64>() > 0.0);
    assert!(whole.start_from(9).is_none());
}

/// A plate cooled by a stream that grows warmer along it: the film as a flow
/// hands it over, on pieces that are not those of the mesh, and the wall
/// temperature on its way back.
#[test]
fn a_stream_cools_a_plate() {
    let (long, wide, thick, k) = (100.0, 20.0, 2.0, 400.0);
    let solid = cuboid([0.0; 3], [long, wide, thick]);
    let s = Structure {
        bodies: vec![body("Plate", &solid, STEEL, 5.0)],
        ..Structure::default()
    };
    let top = flat(&s, 0, [50.0, 10.0, thick], UP);
    let below = flat(&s, 0, [50.0, 10.0, 0.0], DOWN);
    let (film, warm) = (0.02, |x: f64| 300.0 + 0.4 * x);
    let mut stream = WallState::default();
    for i in 0..60 * 12 {
        let at = |n: usize, d: f64| (n as f64 + 0.5) * d;
        let x = at(i % 60, long / 60.0);
        stream.pieces.push(WallPiece {
            body: 0,
            face: top.face as u32,
            centre: [x, at(i / 60, wide / 12.0), thick],
            area: [0.0, 0.0, long * wide / 720.0],
        });
        stream.film.push(film);
        stream.around.push(warm(x));
    }
    let on = meshes(&s);
    let on: Vec<&Meshed> = on.iter().collect();
    let heat = 2000.0;
    let mut h = HeatStructure {
        bodies: vec![part("Plate", &solid, k)],
        conditions: vec![
            HeatCondition {
                name: "Heater".into(),
                faces: vec![below],
                action: FaceAction::Flow(heat.into()),
            },
            HeatCondition {
                name: "Stream".into(),
                faces: vec![top],
                action: film_by_place(&stream, &[top]).unwrap(),
            },
        ],
        ..HeatStructure::default()
    };
    let r = watched(|w| compute_heat_on(&h, &on, w)).unwrap();
    assert!((r.flows.conditions[1] + heat).abs() < 1e-6 * heat);
    // Along a thin plate k d T'' = h (T - around) - q with no heat through
    // the ends: T = around + q/h - 0.4/m · sinh(m (x - L/2)) / cosh(m L/2).
    let m = (film / (k * thick)).sqrt();
    let by_hand = |x: f64| {
        let bend = (m * (x - 0.5 * long)).sinh() / (0.5 * m * long).cosh();
        warm(x) + heat / (long * wide * film) - 0.4 / m * bend
    };
    let back = wall_state(&on, &r.temperature, &r.flux, &[top]).unwrap();
    assert!(back.is_sound());
    let off = (back.pieces.iter().zip(&back.temperature))
        .map(|(p, t)| (t - by_hand(p.centre[0])).abs())
        .fold(0.0, f64::max);
    println!("on a plate in a stream: off by {off:.3} K");
    assert!(off < 0.1, "{off}");
    let area: f64 = back.pieces.iter().map(|p| p.area[2]).sum();
    assert!((area - long * wide).abs() < 1e-6);
    assert!((back.heat() + heat).abs() < 0.02 * heat, "{}", back.heat());

    // A face the flow did not see has no film.
    h.conditions[1]
        .faces
        .push(flat(&s, 0, [0.0, 10.0, 1.0], [-1.0, 0.0, 0.0]));
    h.conditions[1].action = film_by_place(&stream, &h.conditions[1].faces).unwrap();
    let e = watched(|w| compute_heat_on(&h, &on, w)).unwrap_err();
    assert!(e.to_string().contains("no film coefficient"), "{e}");
}

/// Losses of another mesh, which also has air around the bar, come in whole
/// and leave at the cold end.
#[test]
fn losses_of_another_mesh_warm_the_bar() {
    let solid = cuboid([0.0; 3], [8.0, 8.0, 40.0]);
    let s = Structure {
        bodies: vec![body("Bar", &solid, STEEL, 5.0)],
        ..Structure::default()
    };
    let on = meshes(&s);
    let steps = |n| linspace(0.0, 8.0, n);
    let other = box_tet4(&steps(4), &steps(4), &linspace(0.0, 48.0, 12));
    let block = &other.blocks[0];
    let middle = |e: usize| {
        let conn = block.element(e);
        conn.iter()
            .map(|n| other.nodes[*n as usize][2])
            .sum::<f64>()
            / 4.0
    };
    let inside: Vec<Option<usize>> = (0..other.element_count())
        .map(|e| (middle(e) < 40.0).then_some(0))
        .collect();
    // 0.01 W/mm³ in the last 8 mm of the bar, and as much in the air.
    let density: Vec<f64> = (0..other.element_count())
        .map(|e| if middle(e) > 32.0 { 0.01 } else { 0.0 })
        .collect();
    let losses = Losses {
        mesh: &other,
        density: &density,
        body: &inside,
    };
    let source = heat_from_losses("Losses", &losses, &[&on[0]]).unwrap();
    let h = HeatStructure {
        bodies: vec![part("Bar", &solid, 50.0)],
        conditions: vec![held("Cold", flat(&s, 0, [4.0, 4.0, 0.0], DOWN), 293.0)],
        sources: vec![source],
        ..HeatStructure::default()
    };
    let r = watched(|w| compute_heat_on(&h, &[&on[0]], w)).unwrap();
    let all = 0.01 * 8.0 * 8.0 * 8.0 * 1e3;
    near("the heat", r.flows.sources[0], all, 1e-9);
    near("what leaves", r.flows.conditions[0], -all, 1e-6);
    // 32 mm without heat, then 8 mm in which it falls to nothing.
    let rise = all / (50.0 * 64.0) * (32.0 + 4.0);
    near("the warm end", r.highest.value - 293.0, rise, 0.01);

    let wrong = Losses {
        density: &density[1..],
        ..losses
    };
    assert!(heat_from_losses("Losses", &wrong, &[&on[0]]).is_err());
}

/// A column that cannot grow buckles when it wants to by `4 pi² I / (A L²)`.
/// That the warmth is given at the nodes changes nothing, and a fall across
/// the thickness only bends it.
#[test]
fn a_warm_column_between_walls_buckles() {
    let solid = cuboid([0.0; 3], [100.0, 10.0, 6.0]);
    let mut s = Structure {
        bodies: vec![body("Column", &solid, STEEL, 3.5)],
        ..Structure::default()
    };
    let ends = vec![
        flat(&s, 0, [0.0, 5.0, 3.0], [-1.0, 0.0, 0.0]),
        flat(&s, 0, [100.0, 5.0, 3.0], [1.0, 0.0, 0.0]),
    ];
    s.restraints = vec![hold(Hold::Clamp, ends)];
    let on = meshes(&s);
    let on: Vec<&Meshed> = on.iter().collect();
    // 0.001 at the mean, more above and less below.
    let strain = |fall: f64| {
        let at = on[0].places().into_iter();
        let own = at
            .map(|p| 1e-3 * (1.0 + fall * (p.z - 3.0) / 3.0))
            .collect();
        Load::Warmed {
            strain: Arc::new(vec![own]),
        }
    };
    let first = |load: Load| {
        let case = BucklingCase {
            growing: vec![load],
            positive: 1,
            ..BucklingCase::default()
        };
        let r = watched(|w| compute_buckling_on(&s, &on, &case, w)).unwrap();
        r.first().unwrap()
    };
    let even = first(Load::Heat {
        rise: 1e-3 / 12e-6,
        bodies: Vec::new(),
    });
    let euler = 4.0 * std::f64::consts::PI.powi(2) * 216.0 * 10.0 / 12.0 / (60.0 * 1e4);
    // The shear of so short a column takes 4 % (`E / (k G)`, k = 5/6); the
    // clamps hold the ends sideways as well, which adds 2 % to the push.
    let euler = euler / (1.0 + euler * 2.0 * 1.3 * 6.0 / 5.0);
    near("against Euler", even * 1e-3, euler, 0.03);
    near("at the nodes", first(strain(0.0)), even, 1e-6);
    near("with a fall across", first(strain(0.5)), even, 0.01);
}
