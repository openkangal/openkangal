// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids whose waves are known: a box, a hollow in a block of metal, a
//! waveguide, and a line between two plates.

use super::*;
use crate::electro::{Cut, Insulator, MadeOf, SpaceRoom};
use crate::finer::Ending;
use crate::{MeshSpec, Refine, Watch};
use glam::DVec3;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_sphere};
use kangal_waves::LIGHT;

fn block(at: [f64; 3], size: [f64; 3]) -> Solid {
    let frame = Frame {
        origin: at.into(),
        ..Frame::WORLD
    };
    make_box(&frame, size[0], size[1], size[2]).unwrap()
}

/// The face that looks along `way`.
fn side(solid: &Solid, way: DVec3) -> usize {
    let looks = |f: &kangal_geom::brep::Face| {
        f.plane()
            .is_some_and(|p| p.x.cross(p.y).normalize().dot(way) > 0.9)
    };
    solid.faces.iter().position(looks).expect("a flat side")
}

fn air<'a>(solid: &'a Solid, size: f64) -> WaveBody<'a> {
    WaveBody {
        name: "Inside".into(),
        solid,
        mesh: MeshSpec::of_size(size),
        fill: Fill::Wave(Medium::EMPTY),
        density: None,
    }
}

fn case(bodies: Vec<WaveBody>) -> WaveCase {
    WaveCase {
        bodies,
        around: Medium::EMPTY,
        outside: Metal::Perfect,
        walls: Vec::new(),
        ports: Vec::new(),
        second_order: true,
    }
}

fn lowest(count: usize, joule: f64) -> Resonances {
    Resonances {
        count,
        joule,
        phase: 0.0,
    }
}

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

#[track_caller]
fn close(value: f64, wanted: f64, part: f64) {
    let off = (value - wanted).abs();
    assert!(off <= part * wanted.abs(), "{value} is not {wanted}");
}

/// `f = c/2 √((m/a)² + (n/b)² + (p/d)²)`, with the loss of a wall of copper
/// as heat that goes nowhere: no body stands for the wall.
#[test]
fn a_box_resonates_as_its_formula_says() {
    let solid = block([0.0; 3], [30.0, 15.0, 40.0]);
    let mut case = case(vec![air(&solid, 8.0)]);
    case.outside = Metal::smooth(1.7e-5);
    let found = watched(|w| compute_resonator(&case, lowest(2, 1e-9), None, w)).unwrap();
    let of = |a: f64, b: f64| 0.5 * LIGHT * (a * a + b * b).sqrt();
    close(found.modes[0].frequency, of(1.0 / 30.0, 1.0 / 40.0), 3e-3);
    let first = &found.modes[0];
    assert_eq!(first.quality, first.quality_of_metal);
    assert!(first.picture.heat.body.is_empty() && first.picture.elsewhere > 0.0);
    // 2π f W / Q is lost.
    let lost = std::f64::consts::TAU * first.frequency * 1e-9 / first.quality.unwrap();
    close(first.picture.elsewhere, lost, 1e-9);
    assert_eq!(first.picture.electric.len(), found.skin.nodes.len());
}

/// Six plates around a hollow nothing stands for.
#[test]
fn metal_around_a_hollow_makes_it_a_resonator() {
    let thick = 3.0;
    let (a, b, c) = (24.0, 12.0, 30.0);
    let (x, y) = (a + 2.0 * thick, b + 2.0 * thick);
    let plates = [
        block([0.0; 3], [x, y, thick]),
        block([0.0, 0.0, thick + c], [x, y, thick]),
        block([0.0, 0.0, thick], [thick, y, c]),
        block([thick + a, 0.0, thick], [thick, y, c]),
        block([thick, 0.0, thick], [a, thick, c]),
        block([thick, thick + b, thick], [a, thick, c]),
    ];
    let plate = |s| WaveBody {
        fill: Fill::Metal(Metal::smooth(1.7e-5)),
        density: None,
        ..air(s, 6.0)
    };
    let mut whole = case(plates.iter().map(plate).collect());
    let found = watched(|w| compute_resonator(&whole, lowest(1, 1.0), None, w)).unwrap();
    let wanted = 0.5 * LIGHT * (1.0 / (a * a) + 1.0 / (c * c)).sqrt();
    close(found.modes[0].frequency, wanted, 1e-2);
    // All is lost in the plates, and warms them.
    let p = &found.modes[0].picture;
    assert_eq!(p.elsewhere, 0.0);
    close(p.heat.total(), p.lost.iter().sum(), 1e-9);
    assert!(p.lost.iter().all(|w| *w > 0.0));
    // With a plate less it is open to the outside, and nothing is left.
    whole.bodies.pop();
    let open = watched(|w| compute_resonator(&whole, lowest(1, 1.0), None, w));
    assert!(matches!(open, Err(AnalysisError::Condition(w)) if w.contains("hollow")));
}

/// Everything goes through an even guide, with `β` of its first mode.
#[test]
fn a_wave_goes_through_an_even_guide() {
    let solid = block([0.0; 3], [20.0, 10.0, 25.0]);
    let port = |name: &str, way| WavePort {
        name: name.into(),
        on: vec![BodyFace {
            body: 0,
            face: side(&solid, way),
        }],
        kind: PortKind::Guide {
            modes: 1,
            refer: None,
        },
    };
    let mut case = case(vec![air(&solid, 8.0)]);
    case.ports = vec![port("In", DVec3::NEG_Z), port("Out", DVec3::Z)];
    let asked = PortsAsked {
        from: 9e9,
        to: 11e9,
        points: 9,
        accuracy: 1e-3,
        shown: 10e9,
        power: 1.0,
        phase: 0.0,
        together: Vec::new(),
        seen: Seen::default(),
    };
    let found = watched(|w| compute_ports(&case, &asked, None, None, w)).unwrap();
    assert_eq!(found.names, ["In", "Out"]);
    assert_eq!((found.points.len(), found.driven.len()), (9, 2));
    let first = &found.driven[0];
    assert!(first.back < 1e-3 && (first.through - 1.0).abs() < 1e-3);
    let k = std::f64::consts::TAU * 10e9 / LIGHT;
    let beta = (k * k - (std::f64::consts::PI / 20.0).powi(2)).sqrt();
    let turned = found.scattering.s.at(1, 0);
    let wanted = kangal_waves::c64::new(0.0, -beta * 25.0).exp();
    assert!((turned - wanted).norm() < 2e-2, "{turned} {wanted}");

    // Driven from both ends all of the power comes out again, and what goes
    // back at one end is what the other sends.
    let both = PortsAsked {
        together: vec![[3.0, 0.0], [1.0, 1.0]],
        points: 2,
        ..asked.clone()
    };
    let found = watched(|w| compute_ports(&case, &both, None, None, w)).unwrap();
    assert_eq!((found.driven.len(), found.driven[0].mode), (1, None));
    assert!((found.driven[0].back - 1.0).abs() < 2e-3);
    let [first, second] = [found.together[0], found.together[1]];
    assert!((first.power - 0.75).abs() < 1e-12 && (first.back - 1.0 / 3.0).abs() < 0.02);
    assert!((second.back - 3.0).abs() < 0.1, "{second:?}");

    // Seen from two planes 5 mm inside of its ends the guide is shorter.
    let moved = PortsAsked {
        points: 2,
        seen: Seen {
            moved: vec![5.0, 5.0],
            ..Seen::default()
        },
        ..asked
    };
    let found = watched(|w| compute_ports(&case, &moved, None, None, w)).unwrap();
    let turned = found.scattering.s.at(1, 0);
    let wanted = kangal_waves::c64::new(0.0, -beta * 15.0).exp();
    assert!((turned - wanted).norm() < 2e-2, "{turned} {wanted}");
    assert!(found.pairs.is_none());
}

/// A ball far smaller than the wave takes in `4π k a³ Im((ε - 1)/(ε + 2))` of
/// it (C. F. Bohren, D. R. Huffman, chapter 5) and sends hardly any back.
#[test]
fn a_small_ball_in_a_wave() {
    let radius = 5.0;
    let solid = make_sphere(&Frame::WORLD, radius).unwrap();
    let mut ball = air(&solid, 3.0);
    let (permittivity, loss) = (4.0, 0.5);
    ball.fill = Fill::Wave(Medium::insulator(permittivity, loss));
    let case = case(vec![ball]);
    let mut asked = BodyAsked {
        from: 1e9,
        to: 1e9,
        points: 1,
        wave: WaveFrom {
            theta: 0.6,
            phi: 0.3,
            field: Polarised::Straight(0.4),
            density: 1e-5,
        },
        phase: 0.0,
        distance: 0.35,
        tissue: None,
    };
    let found = watched(|w| compute_wave_body(&case, &asked, w)).unwrap();
    let [met] = &found.points[..] else {
        panic!("one frequency");
    };
    let k = std::f64::consts::TAU * 1e9 / LIGHT;
    let e = kangal_waves::c64::new(permittivity, -permittivity * loss);
    let part = -((e - 1.0) / (e + 2.0)).im;
    let wanted = 4.0 * std::f64::consts::PI * k * radius.powi(3) * part;
    close(met.taken_in, wanted, 0.08);
    assert!(met.sent_back < 0.05 * met.taken_in);
    close(met.picture.lost[0] / asked.wave.density, met.taken_in, 1e-6);
    // By mass: the ball weighs half a gram, and none of its cells much more
    // than the others.
    assert!(met.tissue.is_none());
    let mut heavy = case.clone();
    heavy.bodies[0].density = Some(1e-6);
    asked.tissue = Some(1e-4);
    let found = watched(|w| compute_wave_body(&heavy, &asked, w)).unwrap();
    let tissue = found.points[0].tissue.unwrap();
    let even = found.points[0].taken_in * asked.wave.density
        / (4.0 / 3.0 * std::f64::consts::PI * radius.powi(3) * 1e-6);
    close(tissue.mean.unwrap().0, even, 0.25);
    assert!(tissue.peak >= 0.99 * tissue.mean.unwrap().0);
    asked.points = 0;
    assert!(watched(|w| compute_wave_body(&case, &asked, w)).is_err());
}

/// Two wide plates near each other, seen as an endless line between walls
/// the field runs along: `Z = Z0 d / w`.
#[test]
fn two_plates_are_a_line() {
    let (w, d) = (10.0, 2.0);
    let plates = [
        block([0.0; 3], [w, 1.0, 5.0]),
        block([0.0, 1.0 + d, 0.0], [w, 1.0, 5.0]),
    ];
    let conductor = |(i, solid)| super::conductors::Conductor {
        name: format!("Plate.{i}"),
        solid,
        mesh: MeshSpec::of_size(1.5),
        made_of: MadeOf::Conductor,
        resistivity: Some(1.7e-5),
        permeability: 1.0,
    };
    let case = ConductorCase {
        bodies: plates.iter().enumerate().map(conductor).collect(),
        starts: Vec::new(),
        ends: Vec::new(),
        room: SpaceRoom {
            cuts: [Cut::Both, Cut::Not, Cut::Not],
            ..SpaceRoom::default()
        },
        around: Insulator::default(),
        second_order: true,
    };
    // Flat ends across X only: along Z the plates end, so the capacitance is
    // at least that of the plates.
    let found = watched(|w| conductor_matrix(&case, None, w)).unwrap();
    let line = found.line.unwrap();
    close(line.permittivity, 1.0, 1e-9);
    let plates = 8.854e-15 * w * 5.0 / d;
    assert!(line.capacitance > plates && line.capacitance < 3.0 * plates);
    close(
        line.impedance,
        (line.inductance / line.capacitance).sqrt(),
        1e-9,
    );
    assert!(found.magnetic.is_none());
}

/// Three squares as an L, twice as long as one is wide. At the inner edge the
/// field has no limit, so even elements would take very long. The wave that
/// runs across the L has `kc² = 1.4756218241` over the square of a side
/// (M. Dauge's collection of computed values), and half a wave lies along it.
#[test]
fn the_mesh_becomes_finer_at_the_inner_edge_of_an_l() {
    let one = block([0.0; 3], [10.0, 10.0, 20.0]);
    let two = block([10.0, 0.0, 0.0], [10.0, 20.0, 20.0]);
    let case = case(vec![air(&one, 6.0), air(&two, 6.0)]);
    let refine = Refine {
        passes: 6,
        settles: Some(0.2),
        ..Refine::default()
    };
    let found = watched(|w| compute_resonator(&case, lowest(1, 1.0), Some(refine), w)).unwrap();
    let half = std::f64::consts::FRAC_PI_2;
    let k = (1.4756218241 + half * half).sqrt() / 10.0;
    let wanted = LIGHT * k / std::f64::consts::TAU;
    close(found.modes[0].frequency, wanted, 4e-3);
    let rounds = found.finer.unwrap();
    assert!(matches!(rounds.ending, Ending::Reached), "{rounds:?}");
}

/// The parameters of an even guide are those of its first mesh: the loop ends
/// after two that change nothing.
#[test]
#[ignore = "known fault: docs/KNOWN-FAULTS.md, a finer mesh of waves"]
fn ports_on_finer_meshes_keep_what_was_right() {
    let solid = block([0.0; 3], [30.0, 15.0, 20.0]);
    let mut case = case(vec![air(&solid, 8.0)]);
    let port = |name: &str, way: DVec3| WavePort {
        name: name.into(),
        on: vec![BodyFace {
            body: 0,
            face: side(&solid, way),
        }],
        kind: PortKind::Guide {
            modes: 1,
            refer: None,
        },
    };
    case.ports = vec![port("In", DVec3::NEG_Z), port("Out", DVec3::Z)];
    let asked = PortsAsked {
        from: 7e9,
        to: 8e9,
        points: 3,
        accuracy: 1e-3,
        shown: 7.5e9,
        power: 1.0,
        phase: 0.0,
        together: Vec::new(),
        seen: Seen::default(),
    };
    let refine = Refine {
        passes: 5,
        settles: Some(2.0),
        ..Refine::default()
    };
    let found = watched(|w| compute_ports(&case, &asked, None, Some(refine), w)).unwrap();
    let rounds = found.finer.as_ref().unwrap();
    assert!(matches!(rounds.ending, Ending::Reached), "{rounds:?}");
    assert_eq!(found.points.len(), 3);
    assert!(found.scattering.s.at(0, 0).norm_sqr().sqrt() < 0.01);
}

/// A plate of permittivity 4, 0.2 waves thick, straight on, as one cell of
/// itself: `r = r1 (1 - p²)/(1 - r1² p²)` with `r1 = -1/3`.
#[test]
fn a_plate_is_a_pattern_of_itself() {
    let long = LIGHT / 10e9;
    let solid = block([0.0; 3], [0.3 * long, 0.25 * long, 0.2 * long]);
    let mut plate = air(&solid, 0.1 * long);
    plate.fill = Fill::Wave(Medium::insulator(4.0, 0.0));
    let case = case(vec![plate]);
    let mut asked = PatternAsked {
        over: Over::Frequency {
            from: 10e9,
            to: 10e9,
            tilt: 0.0,
        },
        points: 1,
        turn: 0.0,
        field: Field::Across,
        density: 1e-5,
        sides: [0.0; 2],
        shift: 0.0,
        behind: Behind::Empty,
        phase: 0.0,
        stuff: true,
    };
    let found = watched(|w| compute_wave_pattern(&case, &asked, w)).unwrap();
    let [p] = &found.points[..] else {
        panic!("one point");
    };
    // `sin²(kd)` with `kd = 0.8 π`: back is `F s²/(1 + F s²)`, `F = 9/16`.
    let s2 = (0.8 * std::f64::consts::PI).sin().powi(2);
    let back = 0.5625 * s2 / (1.0 + 0.5625 * s2);
    assert!((p.back - back).abs() < 5e-3, "{} is not {back}", p.back);
    assert!((p.back + p.through - 1.0).abs() < 1e-6 && p.taken.abs() < 1e-9);
    let own = p.stuff.unwrap();
    assert!((own.permittivity.re - 4.0).abs() < 0.05, "{own:?}");
    assert!((own.permeability.re - 1.0).abs() < 0.02, "{own:?}");
    // On metal all comes back; the values of a material are refused there.
    asked.behind = Behind::Metal;
    assert!(watched(|w| compute_wave_pattern(&case, &asked, w)).is_err());
    asked.stuff = false;
    let found = watched(|w| compute_wave_pattern(&case, &asked, w)).unwrap();
    assert!((found.points[0].back - 1.0).abs() < 1e-6);
    // Smaller than what stands in it no cell can be.
    asked.sides = [0.2 * long, 0.0];
    assert!(watched(|w| compute_wave_pattern(&case, &asked, w)).is_err());
}
