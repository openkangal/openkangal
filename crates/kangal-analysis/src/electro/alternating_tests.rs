// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alternating currents in small solids: the slow end of the range, what
//! heat is handed on, and what is refused.

use super::*;
use crate::{AnalysisError, Refine, Watch};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

const SIDE: f64 = 8.0;
const LONG: f64 = 10.0;
const COPPER: f64 = 1.7e-5;

fn bar() -> Solid {
    make_box(&Frame::WORLD, SIDE, SIDE, LONG).unwrap()
}

fn end(solid: &Solid, up: bool) -> BodyFace {
    let looks = |f: &kangal_geom::brep::Face| {
        let z = f.plane().map_or(0.0, |p| p.x.cross(p.y).normalize().z);
        if up {
            z > 0.9
        } else {
            z < -0.9
        }
    };
    let face = solid.faces.iter().position(looks).expect("a flat end");
    BodyFace { body: 0, face }
}

/// 50 A along a slice of a bar without end.
fn case(solid: &Solid, frequency: f64) -> AlternatingCase<'_> {
    let source = |name: &str, on, gives| MagneticSource {
        name: name.into(),
        on: vec![on],
        gives,
    };
    AlternatingCase {
        field: MagneticCase {
            bodies: vec![MagneticBody {
                name: "Bar".into(),
                solid,
                mesh: MeshSpec::of_size(3.0),
                law: MagneticLaw::Straight(1.0),
                resistivity: Some(COPPER),
                remanence: None,
                coercivity: None,
            }],
            sources: vec![
                source("In", end(solid, false), MagneticGives::In(50.0)),
                source("Out", end(solid, true), MagneticGives::Out),
            ],
            room: SpaceRoom {
                cuts: [Cut::Not, Cut::Not, Cut::Both],
                ..SpaceRoom::default()
            },
            around: 1.0,
            second_order: true,
            extra: MagneticExtra::default(),
        },
        frequency,
        ahead: vec![30.0, 0.0],
        wires: vec![None; 2],
        steady: vec![0.0; 2],
        still: Vec::new(),
        over: Vec::new(),
        extra: AlternatingExtra::default(),
    }
}

fn run(case: &AlternatingCase) -> Result<AlternatingResult, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    compute_alternating(case, &mut watch)
}

#[track_caller]
fn refused(case: &AlternatingCase, word: &str) {
    match run(case) {
        Err(AnalysisError::Condition(why)) => assert!(why.contains(word), "{why}"),
        other => panic!("{:?}", other.map(|r| r.energy)),
    }
}

#[test]
fn a_slow_current_meets_the_steady_resistance() {
    let solid = bar();
    let r = run(&case(&solid, 1.0)).unwrap();
    let own = &r.windings[0];
    let wanted = COPPER * LONG / (SIDE * SIDE);
    assert!((own.steady.unwrap() / wanted - 1.0).abs() < 1e-8);
    let resistance = own.resistance.unwrap();
    assert!(
        (resistance / wanted - 1.0).abs() < 1e-3,
        "{resistance} for {wanted}"
    );
    assert!((own.current - 50.0).abs() < 1e-9 && (own.ahead - 30.0).abs() < 1e-9);
    assert!(own.inductance > 0.0 && r.open_ended.is_empty());
    // All of the heat is handed on.
    let kept = &r.losses;
    assert!(kept.is_sound());
    let heat: f64 = (kept.tets.iter().zip(&kept.density))
        .map(|(t, d)| {
            let p = t.map(|v| glam::DVec3::from(kept.nodes[v as usize]));
            d * (p[1] - p[0]).cross(p[2] - p[0]).dot(p[3] - p[0]).abs() / 6.0
        })
        .sum();
    assert!((heat / r.loss() - 1.0).abs() < 1e-9);
    assert!((r.loss() / (2500.0 * wanted) - 1.0).abs() < 1e-3);
    // The peak is 30 degrees before the reference, so at 330 degrees.
    let z = |i: usize| r.current[i].iter().map(|j| j.z).sum::<f64>() / r.nodes.len() as f64;
    let peak = 2f64.sqrt() * 50.0 / (SIDE * SIDE);
    assert_eq!(r.angles[11], 330.0);
    assert!((z(11) / peak - 1.0).abs() < 0.02, "{}", z(11));
    assert!(z(2).abs() < 0.02 * peak);
}

#[test]
fn a_fast_current_keeps_to_the_skin() {
    let solid = bar();
    let [slow, fast] = [1.0, 2000.0].map(|f| run(&case(&solid, f)).unwrap());
    let [a, b] = [&slow, &fast].map(|r| r.windings[0].clone());
    assert!(b.resistance.unwrap() > 1.3 * a.resistance.unwrap());
    assert!(b.inductance < a.inductance);
    let skin = fast.of_bodies[0].skin.unwrap();
    assert!((skin.depth - 1.467).abs() < 0.01, "{skin:?}");
    assert!(skin.ratio > 1.0);
}

#[test]
fn what_cannot_be_is_refused() {
    let solid = bar();
    refused(&case(&solid, 0.0), "frequency");
    let mut c = case(&solid, 50.0);
    c.still = vec![Still {
        name: "Stack".into(),
        on: vec![end(&solid, true)],
        sheets: None,
        core: None,
    }];
    refused(&c, "does not conduct");
    c.still.clear();
    c.field.sources[0].gives = MagneticGives::Magnet {
        way: Magnetized::OutOfFace,
        remanence: None,
    };
    refused(&c, "does not alternate");
}

/// A frame of wire, 10 mm high and 2 thick, around a hole of 4.
fn frame() -> Solid {
    let hole = make_box(
        &Frame {
            origin: glam::DVec3::new(2.0, 2.0, -1.0),
            ..Frame::WORLD
        },
        4.0,
        4.0,
        12.0,
    );
    kangal_geom::boolean::subtract(&bar(), &hole.unwrap())
        .unwrap()
        .solid()
        .unwrap()
        .clone()
}

fn coil(solid: &Solid, frequency: f64, wire: Option<Wire>) -> AlternatingCase<'_> {
    let mut out = case(solid, frequency);
    out.field.sources = vec![MagneticSource {
        name: "Coil.1".into(),
        on: vec![end(solid, true)],
        gives: MagneticGives::Coil {
            current: 1.0,
            turns: 40.0,
            way: Way::Wound,
            filled: 0.5,
        },
    }];
    // The ends of the room cut it between its turns.
    out.field.room.flat = WallEdge::Across;
    // The field of an endless coil comes back spread over the whole room: a
    // narrow one weakens that in the winding, by a tenth at twice its size.
    out.field.room.times = 6.0;
    (out.ahead, out.wires, out.steady) = (vec![0.0], vec![wire], vec![0.0]);
    out
}

/// A long coil: the field grows evenly through its two layers of 1 mm, so
/// that round wire loses `1 + n² ...` as the closed form says.
#[test]
fn the_wire_of_a_coil_makes_more_heat_at_a_frequency() {
    let solid = frame();
    let wire = Wire {
        diameter: 0.5,
        strands: 1,
    };
    let mut c = coil(&solid, 20_000.0, Some(wire));
    c.over = vec![100.0, 20_000.0];
    let r = run(&c).unwrap();
    let own = &r.windings[0];
    let (steady, now) = (own.steady.unwrap(), own.resistance.unwrap());
    let metal = std::f64::consts::PI * 0.0625;
    // The mean way around is a square of 6 mm with corners that are cut.
    let length = steady * metal / (COPPER * 40.0);
    assert!(length > 20.0 && length < 26.0, "{length}");
    // The field falls from that in the hole to none outside, slower at the inner
    // and faster at the outer corners: over a frame of 4 and 8 mm its square sums
    // up to 5.277 mm along the wire (Laplace's equation by differences, apart from
    // this code), where a flat slab as long as the wire would have 6.8.
    let turning = std::f64::consts::TAU * 20_000.0;
    let inside = kangal_electro::MU_0 * 40.0 / LONG;
    let by_length = (turning * inside).powi(2) * metal * 0.25 / 16.0 / COPPER;
    let wanted = by_length * 5.277 * 40.0;
    assert!(
        ((now - steady) / wanted - 1.0).abs() < 0.08,
        "{} for {wanted}",
        now - steady
    );
    // Its heat is that of its resistance, and the line goes through it.
    assert!((r.loss() / now - 1.0).abs() < 1e-6);
    assert_eq!(r.over.len(), 2);
    assert!((r.over[1].windings[0].0.unwrap() / now - 1.0).abs() < 1e-9);
    assert!((r.over[0].windings[0].0.unwrap() / steady - 1.0).abs() < 1e-3);
    assert!((r.over[1].loss / r.loss() - 1.0).abs() < 1e-9);
    // Without the wire the heat is the steady one, and it is said for which
    // wire that holds.
    let plain = run(&coil(&solid, 20_000.0, None)).unwrap();
    let own = &plain.windings[0];
    assert!((own.resistance.unwrap() / own.steady.unwrap() - 1.0).abs() < 1e-9);
    let thin = own.still_thin.unwrap();
    let filled = 40.0 * metal / 20.0;
    // A tenth of the steady heat, where the told wire has a share of it.
    let share = (now - steady) / steady;
    let wanted = 0.5 * (0.1 / share).sqrt() * filled / 0.5;
    assert!((thin / wanted - 1.0).abs() < 0.25, "{thin} for {wanted}");
}

#[test]
fn a_wire_that_has_no_room_is_refused() {
    let solid = frame();
    let wire = Wire {
        diameter: 1.0,
        strands: 1,
    };
    refused(&coil(&solid, 1000.0, Some(wire)), "round wires fill");
}

fn circuit(solid: &Solid, voltage: f64, resistance: f64) -> CircuitCase {
    CircuitCase {
        name: "Circuit.1".into(),
        on: vec![end(solid, true)],
        voltage,
        ahead: 0.0,
        resistance,
        inductance: 0.0,
        capacitance: None,
        beside: false,
    }
}

#[test]
fn a_coil_at_a_voltage_takes_what_its_impedance_lets_through() {
    let solid = frame();
    let mut c = coil(&solid, 20_000.0, None);
    let free = run(&c).unwrap();
    let own = &free.windings[0];
    let turning = std::f64::consts::TAU * 20_000.0;
    let (r, x) = (own.resistance.unwrap(), turning * own.inductance);
    c.field.extra.circuits = vec![circuit(&solid, 10.0, 0.5)];
    let found = run(&c).unwrap();
    let size = ((r + 0.5).powi(2) + x * x).sqrt();
    let at = &found.circuits[0];
    assert!((at.current * size / 10.0 - 1.0).abs() < 1e-6, "{at:?}");
    assert!((at.ahead + x.atan2(r + 0.5).to_degrees()).abs() < 1e-4);
    assert!((at.power / (at.current.powi(2) * (r + 0.5)) - 1.0).abs() < 1e-6);
    assert!((found.windings[0].current - at.current).abs() < 1e-9 * at.current);
    assert!((found.loss() / (at.current.powi(2) * r) - 1.0).abs() < 1e-6);
    // A capacitor that takes the voltage of the coil: only resistances left.
    c.field.extra.circuits[0].capacitance = Some(1.0 / (turning * x));
    let tuned = run(&c).unwrap();
    let at = &tuned.circuits[0];
    assert!((at.resonance.unwrap() / 20_000.0 - 1.0).abs() < 1e-6);
    assert!((at.current * (r + 0.5) / 10.0 - 1.0).abs() < 1e-3);

    // Steady: the resistances alone, and the coil turned round.
    c.field.extra.circuits = vec![circuit(&solid, 10.0, 0.5)];
    c.field.extra.turned = vec![0];
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let steady = compute_magnetic(&c.field, &mut watch).unwrap();
    let wanted = -10.0 / (own.steady.unwrap() + 0.5);
    assert!((steady.windings[0].current / wanted - 1.0).abs() < 1e-9);
    c.field.extra.circuits.push(circuit(&solid, 1.0, 1.0));
    refused(&c, "another circuit");
}

/// A square of 50 A whose edges take 0.1 of the period each has 1 - 0.4 / 3
/// of the heat of a steady one, where every wave spreads evenly.
#[test]
fn a_slow_square_current_heats_by_its_effective_value() {
    let solid = bar();
    let mut c = case(&solid, 0.01);
    c.extra.square = Some(0.1);
    let r = run(&c).unwrap();
    let steady = 2500.0 * COPPER * LONG / (SIDE * SIDE);
    let wanted = steady * (1.0 - 0.4 / 3.0);
    assert!((r.loss() / wanted - 1.0).abs() < 2e-3, "{}", r.loss());
    assert!((r.waves[0].to - 0.01).abs() < 1e-12 && r.waves.len() > 3);
    let sum: f64 = r.waves.iter().map(|w| w.heat).sum();
    assert!((sum / r.loss() - 1.0).abs() < 1e-9);
    c.over = vec![1.0];
    refused(&c, "sines");
}

/// In the end the field no longer enters the metal, and only the resistance
/// of the skin changes: ten times for a hundred times the frequency.
#[test]
fn a_bar_by_its_skin_grows_with_the_root_of_the_frequency() {
    let solid = bar();
    let of = |frequency: f64| {
        let mut c = case(&solid, frequency);
        c.extra.by_skin = vec![SkinRule {
            name: "Skin".into(),
            on: vec![end(&solid, true)],
        }];
        run(&c).unwrap()
    };
    let [slow, fast] = [1e7, 1e9].map(of);
    let ratio = fast.loss() / slow.loss();
    assert!((ratio / 10.0 - 1.0).abs() < 0.03, "{ratio}");
    let own = slow.of_bodies[0].by_skin.unwrap();
    // 0.0208 mm deep. Between flat ends only the four sides count.
    assert!((own.depth - 0.020_75).abs() < 1e-4, "{own:?}");
    assert!((own.thickness - 0.5 * SIDE).abs() < 1e-9);
    // Not less than were it spread evenly round the bar.
    let even = 2500.0 * COPPER * LONG / (4.0 * SIDE * own.depth);
    assert!(slow.loss() > even && slow.loss() < 2.0 * even);
}

#[test]
fn a_current_that_ends_in_the_room_is_refused_beside_a_skin() {
    let solid = bar();
    let mut c = case(&solid, 1e7);
    c.field.room.cuts = [Cut::Not; 3];
    c.extra.by_skin = vec![SkinRule {
        name: "Skin".into(),
        on: vec![end(&solid, true)],
    }];
    refused(&c, "ends inside the room");
}

/// With a thin skin the first mesh is far too coarse. All of the curve comes
/// on the last mesh.
#[test]
fn the_mesh_becomes_finer_in_the_skin() {
    let solid = bar();
    // The skin is 0.66 mm deep at 10 kHz.
    let mut case = case(&solid, 1e3);
    case.over = vec![1e3, 1e4];
    let refine = Refine {
        passes: 4,
        settles: Some(2.0),
        ..Refine::default()
    };
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let found = compute_alternating_finer(&case, refine, &mut watch).unwrap();
    let first = run(&case).unwrap();
    assert_eq!((found.frequency, found.over.len()), (1e3, 2));
    assert!(found.elements > first.elements);
    let ratio = |r: &AlternatingResult| r.of_bodies[0].skin.unwrap().ratio;
    assert!(ratio(&found) < ratio(&first));
    let rounds = found.finer.unwrap().rounds;
    assert!(rounds.len() >= 2 && rounds[1].change.is_some());
}
