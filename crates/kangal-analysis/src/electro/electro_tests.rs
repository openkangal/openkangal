// SPDX-License-Identifier: AGPL-3.0-or-later
//! The electric field of small solids against closed forms: what is one
//! conductor, what hangs free, what is refused.

use super::*;
use crate::finer::Ending;
use crate::{AnalysisError, Refine, Watch};
use glam::DVec3;
use kangal_electro::EPSILON_0;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder, make_sphere};

const SIDE: f64 = 8.0;

/// A square slab between two heights.
fn slab(from: f64, to: f64) -> Solid {
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, from),
        ..Frame::WORLD
    };
    make_box(&frame, SIDE, SIDE, to - from).unwrap()
}

/// The face that looks up or down.
fn face(solid: &Solid, up: bool) -> usize {
    let found = solid.faces.iter().position(|f| {
        f.plane().is_some_and(|p| {
            let n = p.x.cross(p.y).normalize().z;
            if up {
                n > 0.9
            } else {
                n < -0.9
            }
        })
    });
    found.expect("a flat face")
}

fn on(body: usize, face: usize) -> Vec<BodyFace> {
    vec![BodyFace { body, face }]
}

const PLASTIC: MadeOf = MadeOf::Insulator(Insulator {
    permittivity: 2.0,
    strength: Some(20_000.0),
    along: None,
    resistivity: None,
    loss: 0.0,
});

/// Slabs in a room that ends at their sides: a field without edges.
fn stack<'a>(solids: &'a [Solid], made_of: &[MadeOf]) -> ElectricCase<'a> {
    let body = |(i, (solid, made_of)): (usize, (&'a Solid, &MadeOf))| ElectricBody {
        name: format!("Body.{}", i + 1),
        solid,
        mesh: MeshSpec::of_size(3.0),
        made_of: *made_of,
    };
    ElectricCase {
        bodies: solids.iter().zip(made_of).enumerate().map(body).collect(),
        sources: Vec::new(),
        room: SpaceRoom {
            cuts: [Cut::Both; 3],
            ..SpaceRoom::default()
        },
        around: Insulator {
            permittivity: 1.0,
            strength: Some(3000.0),
            ..Insulator::default()
        },
        gas: None,
        second_order: true,
        stands: Stands::AtOnce,
    }
}

fn source(name: &str, on: Vec<BodyFace>, gives: Gives) -> ElectricSource {
    ElectricSource {
        name: name.into(),
        on,
        gives,
        ahead: 0.0,
    }
}

fn run(case: &ElectricCase) -> Result<ElectricResult, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    compute_electric(case, &mut watch)
}

#[track_caller]
fn close(value: f64, wanted: f64, part: f64) {
    assert!(
        (value - wanted).abs() <= part * wanted.abs(),
        "{value} is not {wanted}"
    );
}

/// Metal, 2 mm of plastic on it, 2 mm of air, metal.
#[test]
fn a_layer_of_plastic_and_one_of_air_share_the_voltage() {
    let solids = [slab(0.0, 1.0), slab(1.0, 3.0), slab(5.0, 6.0)];
    let metal = MadeOf::Conductor;
    let mut case = stack(&solids, &[metal, PLASTIC, metal]);
    case.sources = vec![
        source("low", on(0, face(&solids[0], false)), Gives::Voltage(0.0)),
        source(
            "high",
            on(2, face(&solids[2], true)),
            Gives::Voltage(3000.0),
        ),
    ];
    let r = run(&case).unwrap();
    let area = SIDE * SIDE;
    // As near as the solver is asked for.
    close(r.between(0, 1), EPSILON_0 * area / 3.0, 1e-5);
    // 1000 V over the plastic, 2000 V over the air.
    close(r.of_bodies[1].strongest.unwrap(), 500.0, 1e-6);
    close(r.around, 1000.0, 1e-6);
    close(r.most_used().unwrap(), 1.0 / 3.0, 1e-6);
    assert_eq!(r.of_bodies[0].strongest, None);
    let pull = 1000.0 * 0.5 * EPSILON_0 * 1e6 * area;
    close(r.of_bodies[2].force.z, -pull, 1e-6);
    // The skins: nodes of their own, faces together, values beside them.
    assert_eq!(r.bodies.len(), 3);
    assert_eq!(r.bodies[2].nodes.end, r.nodes.len());
    assert_eq!(r.potential.len(), r.nodes.len());
    for b in &r.bodies {
        assert!(r.faces[b.skin.clone()].windows(2).all(|w| w[0] <= w[1]));
        let own = r.triangles[b.skin.clone()].iter().flatten();
        assert!(own.copied().all(|v| b.nodes.contains(&(v as usize))));
    }
}

#[test]
fn metal_that_touches_an_electrode_belongs_to_it_and_other_metal_hangs_free() {
    let solids = [
        slab(0.0, 1.0),
        slab(1.0, 2.0),
        slab(4.0, 5.0),
        slab(8.0, 9.0),
    ];
    let mut case = stack(&solids, &[MadeOf::Conductor; 4]);
    case.sources = vec![
        source("low", on(0, face(&solids[0], false)), Gives::Voltage(0.0)),
        source("high", on(3, face(&solids[3], true)), Gives::Voltage(100.0)),
    ];
    let r = run(&case).unwrap();
    assert_eq!(r.electrodes.len(), 3);
    assert_eq!(r.floating, ["Body.3"]);
    // 2 mm below it, 3 mm above it.
    close(r.electrodes[2].voltage, 40.0, 1e-6);
    // Two voltages on one piece of metal contradict each other.
    case.sources[1].on = on(1, face(&solids[1], true));
    assert!(matches!(run(&case), Err(AnalysisError::Condition(_))));
}

#[test]
fn what_cannot_be_charged_says_so() {
    let solids = [slab(0.0, 1.0), slab(2.0, 4.0)];
    let mut case = stack(&solids, &[MadeOf::Conductor, PLASTIC]);
    let refused = |case: &ElectricCase| match run(case) {
        Err(AnalysisError::Condition(why)) => why,
        other => panic!("{:?}", other.map(|r| r.electrodes)),
    };
    let mut both = on(0, face(&solids[0], false));
    both.extend(on(1, face(&solids[1], true)));
    case.sources = vec![source("Charge.1", both, Gives::Charge(1e-9))];
    assert!(refused(&case).contains("Charge.1"));
    case.sources[0].on.clear();
    assert!(refused(&case).contains("no face"));
    case.bodies[1].made_of = MadeOf::Insulator(Insulator {
        permittivity: 0.0,
        ..Insulator::default()
    });
    assert!(refused(&case).contains("Body.2: the permittivity"));
}

/// Two plastics between plates of metal: at once they part the voltage by
/// their permittivities, settled by their leaks.
#[test]
fn what_leaks_least_ends_up_with_the_voltage() {
    let solids = [
        slab(0.0, 1.0),
        slab(1.0, 3.0),
        slab(3.0, 5.0),
        slab(5.0, 6.0),
    ];
    let plastic = |permittivity, resistivity: f64| {
        MadeOf::Insulator(Insulator {
            permittivity,
            resistivity: Some([resistivity; 3]),
            loss: 0.01,
            ..Insulator::default()
        })
    };
    let metal = MadeOf::Conductor;
    let mut case = stack(
        &solids,
        &[metal, plastic(4.0, 1e15), plastic(2.0, 9e15), metal],
    );
    case.sources = vec![
        source("low", on(0, face(&solids[0], false)), Gives::Voltage(0.0)),
        source(
            "high",
            on(3, face(&solids[3], true)),
            Gives::Voltage(3000.0),
        ),
    ];
    let at = |r: &ElectricResult, b: usize| r.of_bodies[b].strongest.unwrap();
    let once = run(&case).unwrap();
    close(at(&once, 1), 500.0, 1e-6);
    close(at(&once, 2), 1000.0, 1e-6);
    assert!(once.leak.is_none());

    case.stands = Stands::Settled;
    let r = run(&case).unwrap();
    close(at(&r, 1), 150.0, 1e-5);
    close(at(&r, 2), 1350.0, 1e-5);
    let leak = r.leak.as_ref().unwrap();
    let area = SIDE * SIDE;
    let resistance = (2.0 * 1e15 + 2.0 * 9e15) / area;
    close(leak.currents[1].0, 3000.0 / resistance, 1e-5);
    close(leak.loss, 9e6 / resistance, 1e-5);
    close(leak.slowest.unwrap(), 2.0 * EPSILON_0 * 9e15, 1e-9);
    assert!(leak.kept.is_sound() && r.capacitance.is_empty());

    // Fast, they are the capacitors they are at once, and lose by their
    // angle; the field told is that at the peak.
    case.stands = Stands::Alternating(1e4);
    let r = run(&case).unwrap();
    close(at(&r, 2), 1000.0 * 2f64.sqrt(), 1e-3);
    close(r.between(0, 1), once.between(0, 1), 1e-3);
    let leak = r.leak.as_ref().unwrap();
    let power = std::f64::consts::TAU * 1e4 * once.between(0, 1) * 9e6 * 0.01;
    close(leak.loss, power, 1e-3);
    close(leak.currents[1].1, 0.01, 1e-3);
}

#[test]
fn a_leak_needs_voltages_and_what_leaks() {
    let solids = [slab(0.0, 1.0), slab(1.0, 3.0), slab(3.0, 4.0)];
    let metal = MadeOf::Conductor;
    let mut case = stack(&solids, &[metal, PLASTIC, metal]);
    case.sources = vec![
        source("low", on(0, face(&solids[0], false)), Gives::Voltage(0.0)),
        source("high", on(2, face(&solids[2], true)), Gives::Voltage(10.0)),
    ];
    let refused = |case: &ElectricCase| match run(case) {
        Err(AnalysisError::Condition(why)) => why,
        other => panic!("{:?}", other.map(|r| r.electrodes)),
    };
    case.sources[1].ahead = 90.0;
    assert!(refused(&case).contains("runs ahead"));
    case.sources[1].ahead = 0.0;
    case.stands = Stands::Settled;
    assert!(refused(&case).contains("Body.2: a direct voltage"));
    case.sources[1].gives = Gives::Charge(1e-9);
    assert!(refused(&case).contains("high: a charge"));
}

const AIR: Filling = Filling {
    gas: Gas::Air,
    pressure: 1.0,
    temperature: 293.15,
};

#[test]
fn an_even_gap_of_air_starts_all_over() {
    let solids = [slab(0.0, 1.0), slab(4.0, 5.0)];
    let mut case = stack(&solids, &[MadeOf::Conductor; 2]);
    case.sources = vec![
        source("low", on(0, face(&solids[0], false)), Gives::Voltage(0.0)),
        source(
            "high",
            on(1, face(&solids[1], true)),
            Gives::Voltage(3000.0),
        ),
    ];
    assert!(run(&case).unwrap().start.is_none());
    case.gas = Some(AIR);
    let s = run(&case).unwrap().start.unwrap().unwrap();
    let wanted = kangal_electro::gas::even_gap(3.0, &AIR).unwrap();
    close(s.voltage.unwrap(), wanted, 5e-3);
    close(s.times, wanted / 3000.0, 5e-3);
    close(s.reach, 3.0, 5e-3);
    close(s.gap, 3.0, 5e-3);
    assert!(!s.on_insulator && s.sharp.is_none());
    case.around.permittivity = 2.2;
    let why = run(&case).unwrap().start.unwrap().unwrap_err();
    assert!(why.contains("no gas"), "{why}");
}

/// A wire of 5 mm radius in a grounded tube of 50 mm: 50.748 kV, 4.408 kV/mm
/// at the wire, over 3.75 mm.
#[test]
fn a_wire_in_a_tube_starts_near_the_wire() {
    let wire = [make_cylinder(&Frame::WORLD, 5.0, 4.0).unwrap()];
    let mut case = stack(&wire, &[MadeOf::Conductor]);
    case.bodies[0].mesh = MeshSpec::of_size(1.0);
    case.room = SpaceRoom {
        times: 50.0 / 50f64.sqrt(),
        cuts: [Cut::Not, Cut::Not, Cut::Both],
        round: RoundEdge::Across,
        ..SpaceRoom::default()
    };
    case.sources = vec![source(
        "wire",
        on(0, face(&wire[0], true)),
        Gives::Voltage(1000.0),
    )];
    case.gas = Some(AIR);
    let s = run(&case).unwrap().start.unwrap().unwrap();
    close(s.voltage.unwrap(), 50_748.0, 0.02);
    close(s.field, 4408.0, 0.02);
    close(s.reach, 3.746, 0.06);
    assert!(s.elements >= 3, "{}", s.elements);
    close(s.place.truncate().length(), 5.0, 1e-3);
}

/// `4 π ε0 r` to what is far away, from a mesh that is much too coarse.
#[test]
fn the_mesh_around_a_ball_becomes_finer_until_its_capacitance_stands() {
    let ball = make_sphere(&Frame::WORLD, 10.0).unwrap();
    let case = ElectricCase {
        bodies: vec![ElectricBody {
            name: "Ball".into(),
            solid: &ball,
            mesh: MeshSpec::of_size(8.0),
            made_of: MadeOf::Conductor,
        }],
        sources: vec![source("high", on(0, 0), Gives::Voltage(1.0))],
        room: SpaceRoom::default(),
        around: Insulator::default(),
        gas: None,
        second_order: true,
        stands: Stands::AtOnce,
    };
    let wanted = 4.0 * std::f64::consts::PI * EPSILON_0 * 10.0;
    let off = |r: &ElectricResult| (r.capacitance[0][0] / wanted - 1.0).abs();
    let first = run(&case).unwrap();
    assert!(first.finer.is_none());
    let refine = Refine {
        passes: 6,
        settles: Some(1.0),
        ..Refine::default()
    };
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let last = compute_electric_finer(&case, refine, &mut watch).unwrap();
    let found = last.finer.as_ref().unwrap();
    assert!(matches!(found.ending, Ending::Reached), "{found:?}");
    let sizes = found.rounds.windows(2);
    assert!(sizes.into_iter().all(|w| w[1].elements > w[0].elements));
    assert_eq!(found.rounds.last().unwrap().elements, last.elements);
    assert!(
        off(&last) < 0.015 && off(&last) < off(&first),
        "{}",
        off(&last)
    );
}
