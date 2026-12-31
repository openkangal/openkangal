// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies computed on their slice against closed formulas: a tube under
//! pressure (Lamé), a bar that is pulled, heat through a round wall, and what
//! a slice refuses (docs/design/slices.md).

use glam::DVec3;
use kangal_analysis::heat::{
    Ends, FaceAction, HeatCondition, HeatMaterial, HeatPart, HeatStructure, Keep, Start, StepSize,
    TimeSpan,
};
use kangal_analysis::slice::{
    compute_heat_slice, compute_heat_slice_steps, compute_slice, section, SliceSpec, SliceWay,
};
use kangal_analysis::structure::{Body, BodyFace, Load, Restraint, Structure, StructureResult};
use kangal_analysis::{
    Action, AnalysisError, Axes, Hold, Material, MeshSpec, Watch, TONNE_PER_MM3,
};
use kangal_geom::boolean::{subtract, BooleanResult};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use kangal_geom::surface::Surface;
use std::f64::consts::{LN_2, TAU};

const E: f64 = 210_000.0;
const NU: f64 = 0.3;
/// Of the tube: inner and outer radius and length, mm; pressure within, MPa.
const A: f64 = 10.0;
const B: f64 = 20.0;
const LONG: f64 = 40.0;
const P: f64 = 100.0;

fn cylinder(r: f64, from: f64, long: f64) -> Solid {
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, from),
        ..Frame::WORLD
    };
    make_cylinder(&frame, r, long).unwrap()
}

fn tube() -> Solid {
    match subtract(&cylinder(B, 0.0, LONG), &cylinder(A, -5.0, LONG + 10.0)).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("no tube"),
    }
}

/// The faces of `solid` for which `is` holds.
fn faces(solid: &Solid, is: impl Fn(&Surface) -> bool) -> Vec<BodyFace> {
    let all = solid.faces.iter().enumerate();
    let own = all.filter(|(_, f)| is(&f.surface));
    own.map(|(face, _)| BodyFace { body: 0, face }).collect()
}

fn round_face(solid: &Solid, r: f64) -> Vec<BodyFace> {
    faces(
        solid,
        |s| matches!(s, Surface::Cylinder(c) if (c.radius - r).abs() < 1e-9),
    )
}

/// The flat face through `at` square to `n`.
fn flat_face(solid: &Solid, n: DVec3, at: f64) -> Vec<BodyFace> {
    faces(solid, |s| {
        matches!(s, Surface::Plane(p)
            if p.normal().dot(n).abs() > 0.999 && (p.origin.dot(n) - at).abs() < 1e-9)
    })
}

fn structure(solid: &Solid, held: Vec<(Hold, Vec<BodyFace>)>) -> Structure<'_> {
    Structure {
        bodies: vec![Body {
            name: "part".into(),
            solid,
            material: Material {
                young: E,
                poisson: NU,
            },
            by_place: None,
            density: Some(7850.0),
            expansion: Some(1.2e-5),
            mesh: MeshSpec::of_size(2.0),
        }],
        restraints: (held.into_iter())
            .map(|(hold, faces)| Restraint {
                hold,
                faces,
                narrow: Vec::new(),
            })
            .collect(),
        ..Structure::default()
    }
}

fn spec(way: SliceWay) -> SliceSpec {
    SliceSpec {
        way,
        toward: DVec3::Z,
        point: DVec3::ZERO,
        off_middle: 0.0,
        depth: None,
        sizes: vec![MeshSpec::of_size(2.0)],
    }
}

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

fn run(s: &Structure, loads: &[Load], way: SliceWay) -> Result<StructureResult, AnalysisError> {
    let cut = section(&[("part", s.bodies[0].solid)], &spec(way))?;
    watched(|w| compute_slice(s, loads, way, &cut, None, w))
}

fn on(action: Action, faces: Vec<BodyFace>) -> Load {
    Load::Faces { action, faces }
}

fn near(got: f64, want: f64, part: f64) {
    let good = (got - want).abs() <= part * want.abs();
    assert!(good, "{got} instead of {want}");
}

/// The tube of Lamé as a round slice, with free ends and with held ones: the
/// motion of its inner wall and the stress round it, wherever it is drawn.
#[test]
fn a_tube_under_pressure_is_the_one_of_lame() {
    let solid = tube();
    let ends = [0.0, LONG].map(|z| flat_face(&solid, DVec3::Z, z));
    for (held, moved) in [(1, 0.009_365_079), (2, 0.009_079_365)] {
        let held = (ends.iter().take(held))
            .map(|f| (Hold::Slide, f.clone()))
            .collect();
        let s = structure(&solid, held);
        let load = on(Action::Pressure(P), round_face(&solid, A));
        let r = run(&s, &[load], SliceWay::Round).unwrap();
        assert!(r.notes.is_empty(), "{:?}", r.notes);
        let hoop = P * (B * B + A * A) / (B * B - A * A);
        let mut seen = 0;
        for (i, p) in r.field.nodes.iter().enumerate() {
            let out = DVec3::new(p.x, p.y, 0.0);
            if (out.length() - A).abs() > 1e-6 {
                continue;
            }
            seen += 1;
            let out = out.normalize();
            near(r.field.displacement[i].dot(out), moved, 2e-3);
            let round = DVec3::Z.cross(out);
            let [xx, yy, _, _, _, xy] = r.field.stress[i];
            let own =
                xx * round.x * round.x + yy * round.y * round.y + 2.0 * xy * round.x * round.y;
            near(own, hoop, 0.02);
        }
        assert!(seen > 100);
        // The pressure has no sum, and three quarters of the tube are drawn.
        assert!(r.field.applied.length() < 1e-6 * P * TAU * A * LONG);
        let quarter = (r.field.nodes.iter()).any(|p| p.x > 5.0 && p.y > 5.0);
        let others = (r.field.nodes.iter()).any(|p| p.x < -5.0 && p.y > 5.0);
        assert!(quarter || others);
    }
}

/// The same tube with closed ends, whose lids pull at it: the third motion of
/// its wall. The force on the lid is that of the pressure on the hole.
#[test]
fn closed_ends_pull_the_tube_longer_and_narrower() {
    let solid = tube();
    let bottom = flat_face(&solid, DVec3::Z, 0.0);
    let s = structure(&solid, vec![(Hold::Slide, bottom)]);
    let lid = P * TAU / 2.0 * A * A;
    let loads = [
        on(Action::Pressure(P), round_face(&solid, A)),
        on(
            Action::Force(DVec3::Z * lid),
            flat_face(&solid, DVec3::Z, LONG),
        ),
    ];
    let r = run(&s, &loads, SliceWay::Round).unwrap();
    let wall = r.field.nodes.iter().zip(&r.field.displacement);
    let wall = wall.filter(|(p, _)| (p.x.hypot(p.y) - A).abs() < 1e-6);
    for (p, u) in wall {
        near((u.x * p.x + u.y * p.y) / A, 0.008_888_889, 2e-3);
    }
    near(r.field.reactions[0].force.z, -lid, 1e-6);
    near(r.field.applied.z, lid, 1e-6);
}

fn bar() -> Solid {
    make_box(&Frame::WORLD, 40.0, 20.0, 5.0).unwrap()
}

/// A bar pulled by 1000 N on 100 mm²: 10 MPa; between ends that do not give
/// 3 MPa come across it, and with free ones none.
#[test]
fn a_pulled_bar_in_three_flat_ways() {
    let solid = bar();
    let held = vec![
        (Hold::Slide, flat_face(&solid, DVec3::X, 0.0)),
        (Hold::Slide, flat_face(&solid, DVec3::Y, 0.0)),
    ];
    let s = structure(&solid, held);
    let end = flat_face(&solid, DVec3::X, 40.0);
    let load = on(Action::Force(DVec3::X * 1000.0), end);
    for (way, across, stretch) in [
        (SliceWay::FlatStress, 0.0, 10.0 / E),
        (SliceWay::FlatEnds, 0.0, 10.0 / E),
        (SliceWay::FlatStrain, 3.0, 10.0 * (1.0 - NU * NU) / E),
    ] {
        let r = run(&s, std::slice::from_ref(&load), way).unwrap();
        for s in &r.field.stress {
            assert!((s[0] - 10.0).abs() < 1e-6 && (s[2] - across).abs() < 1e-6);
            assert!(s[1].abs() < 1e-6 && s[3].abs() < 1e-6 && s[5].abs() < 1e-6);
        }
        near(
            r.field.displacement.iter().map(|u| u.x).fold(0.0, f64::max),
            40.0 * stretch,
            1e-6,
        );
        near(r.field.reactions[0].force.x, -1000.0, 1e-9);
        // The corner is on both lines; the lower one holds nothing along the bar.
        assert!(r.field.reactions[1].force.length() < 1e-6);
        let mut turned = s.clone();
        turned.restraints.reverse();
        let r = run(&turned, std::slice::from_ref(&load), way).unwrap();
        near(r.field.reactions[1].force.x, -1000.0, 1e-9);
        assert!(r.field.reactions[0].force.length() < 1e-6);
        near(r.field.energy, 0.5 * 1000.0 * 40.0 * stretch, 1e-6);
        // Drawn over its thickness.
        let high = r.field.nodes.iter().map(|p| p.z);
        assert!(high
            .clone()
            .all(|z| z.abs() < 1e-9 || (z - 5.0).abs() < 1e-9));
        assert_eq!(high.clone().filter(|z| *z < 1.0).count() * 2, high.count());
    }
    // The ends carry the 3 MPa on 800 mm².
    let r = run(&s, &[load], SliceWay::FlatStrain).unwrap();
    assert!(
        r.notes.iter().any(|n| n.contains("2.4000e3 N")),
        "{:?}",
        r.notes
    );
}

/// A warm bar that is free grows without a stress; with its ends held it is
/// pressed by `E α ΔT`.
#[test]
fn warmth_goes_through_a_slice() {
    let solid = bar();
    let held = vec![
        (Hold::Slide, flat_face(&solid, DVec3::X, 0.0)),
        (Hold::Slide, flat_face(&solid, DVec3::Y, 0.0)),
    ];
    let s = structure(&solid, held);
    let warm = Load::Heat {
        rise: 100.0,
        bodies: Vec::new(),
    };
    for (way, across) in [
        (SliceWay::FlatStress, 0.0),
        (SliceWay::FlatEnds, 0.0),
        (SliceWay::FlatStrain, -E * 1.2e-3),
    ] {
        let r = run(&s, std::slice::from_ref(&warm), way).unwrap();
        for s in &r.field.stress {
            assert!(s[0].abs() < 1e-6 && (s[2] - across).abs() < 1e-6, "{s:?}");
        }
    }
}

/// A disc that turns: `ρ ω² (3 + ν)/4 (b² + (1 - ν)/(3 + ν) a²)` round its hole.
#[test]
fn a_turning_ring_pulls_at_its_hole() {
    let solid = tube();
    let held = vec![(Hold::Slide, flat_face(&solid, DVec3::Z, 0.0))];
    let s = structure(&solid, held);
    let speed = 5000.0;
    let spin = Load::Spin {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        speed,
        spin_up: 0.0,
    };
    // A long tube with free ends lies between a thin and a long one.
    let r = run(&s, &[spin], SliceWay::Round).unwrap();
    let pull = 7850.0 * TONNE_PER_MM3 * speed * speed;
    let round = |nu: f64| pull * (3.0 + nu) / 4.0 * (B * B + (1.0 - nu) / (3.0 + nu) * A * A);
    let (thin, long) = (round(NU), round(NU / (1.0 - NU)));
    let most = r.field.max_von_mises.value;
    assert!(
        most > 0.97 * thin && most < 1.03 * long,
        "{thin} {most} {long}"
    );
}

fn heat(solid: &Solid) -> HeatStructure<'_> {
    let condition = |name: &str, r, kelvin: f64| HeatCondition {
        name: name.into(),
        faces: round_face(solid, r),
        action: FaceAction::Temperature(kelvin.into()),
    };
    HeatStructure {
        bodies: vec![HeatPart {
            name: "part".into(),
            solid,
            material: HeatMaterial::new(50.0).with_capacity(3.6),
        }],
        conditions: vec![condition("warm", A, 373.15), condition("cold", B, 293.15)],
        ..HeatStructure::default()
    }
}

/// Heat through a round wall: `2 π k L ΔT / ln(b/a)`, on a round slice and on a
/// flat one across the tube, and the same at the end of a computation over
/// time.
#[test]
fn heat_through_a_round_wall() {
    let solid = tube();
    let whole = TAU * 50.0 * LONG * 80.0 / LN_2;
    let own = heat(&solid);
    for way in [SliceWay::Round, SliceWay::FlatStress] {
        let cut = section(&[("part", &solid)], &spec(way)).unwrap();
        let r = watched(|w| compute_heat_slice(&own, &cut, w)).unwrap();
        near(r.flows.conditions[0], whole, 3e-3);
        near(r.flows.conditions[1], -whole, 3e-3);
        near(r.max_flux.value, whole / (TAU * A * LONG), 0.02);
        near(r.highest.value, 373.15, 1e-9);
        assert!(r.quality.flux_error < 0.05, "{}", r.quality.flux_error);
        let span = TimeSpan {
            end: 60.0,
            start: Start::Even(293.15),
            size: StepSize::default(),
            keep: Keep::Even(4),
            ends: Ends::default(),
        };
        let over = watched(|w| compute_heat_slice_steps(&own, &cut, &span, w)).unwrap();
        assert_eq!(over.temperature.len(), 5);
        let last = over.temperature.values(4);
        let most = last.iter().zip(&r.temperature);
        assert!(most.map(|(a, b)| (a - b).abs()).fold(0.0, f64::max) < 0.5);
        // The heat of the walls went into the tube.
        near(over.conditions.iter().sum(), over.stored, 1e-3);
    }
}

fn refused(r: Result<StructureResult, AnalysisError>, word: &str) {
    match r {
        Err(AnalysisError::Condition(why)) => assert!(why.contains(word), "{why}"),
        other => panic!("{other:?}"),
    }
}

/// What a slice cannot say is refused with its reason.
#[test]
fn a_slice_refuses_what_it_cannot_say() {
    let solid = tube();
    let bottom = flat_face(&solid, DVec3::Z, 0.0);
    let s = structure(&solid, vec![(Hold::Slide, bottom.clone())]);
    let top = || flat_face(&solid, DVec3::Z, LONG);
    let sideways = on(Action::Force(DVec3::X), top());
    refused(run(&s, &[sideways], SliceWay::Round), "across the axis");
    let turned = Load::Spin {
        point: DVec3::ZERO,
        direction: DVec3::X,
        speed: 1.0,
        spin_up: 0.0,
    };
    refused(run(&s, &[turned], SliceWay::Round), "axis");
    // The end of a tube is no line of a cut across it.
    let load = on(Action::Pressure(1.0), top());
    refused(run(&s, &[load], SliceWay::FlatStrain), "does not meet");
    refused(run(&s, &[], SliceWay::FlatStress), "does not meet");
    let one_way = Hold::Directions {
        axes: Axes::Part,
        values: [Some(0.0), None, None],
    };
    let s = structure(&solid, vec![(one_way, bottom)]);
    refused(run(&s, &[], SliceWay::Round), "not round");
    // Beside the tube there is nothing to cut.
    let mut beside = spec(SliceWay::FlatStress);
    beside.off_middle = 50.0;
    assert!(section(&[("part", &solid)], &beside).is_err());
}

/// A tube with a keyway is told to be less than its slice.
#[test]
fn a_part_that_is_not_round_is_said() {
    let solid = tube();
    let frame = Frame {
        origin: DVec3::new(-3.0, 9.0, -1.0),
        ..Frame::WORLD
    };
    let key = make_box(&frame, 6.0, 5.0, LONG + 2.0).unwrap();
    let Ok(BooleanResult::Solid { solid, .. }) = subtract(&solid, &key) else {
        panic!("no keyway");
    };
    let mut toward_x = spec(SliceWay::Round);
    toward_x.sizes = vec![MeshSpec::of_size(3.0)];
    let cut = section(&[("part", &solid)], &toward_x).unwrap();
    assert!(
        cut.notes.iter().any(|n| n.contains("volume")),
        "{:?}",
        cut.notes
    );
}
