// SPDX-License-Identifier: AGPL-3.0-or-later
//! Magnets and currents in small solids against closed forms, and what is
//! refused.

use super::*;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_electro::magnetic::{Law, Stack};
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

const MU_0: f64 = kangal_electro::MU_0;
const SIDE: f64 = 8.0;
const KEPT: f64 = 1.3e-6;
const RECOIL: f64 = 1.05;
const COPPER: f64 = 1.7e-5;

fn slab(from: f64, to: f64) -> Solid {
    let frame = Frame {
        origin: DVec3::new(0.0, 0.0, from),
        ..Frame::WORLD
    };
    make_box(&frame, SIDE, SIDE, to - from).unwrap()
}

/// The end that looks up or down.
fn end(solid: &Solid, up: bool) -> usize {
    let looks = |f: &kangal_geom::brep::Face| {
        let z = f.plane().map_or(0.0, |p| p.x.cross(p.y).normalize().z);
        if up {
            z > 0.9
        } else {
            z < -0.9
        }
    };
    solid.faces.iter().position(looks).expect("a flat end")
}

fn body<'a>(name: &str, solid: &'a Solid) -> MagneticBody<'a> {
    MagneticBody {
        name: name.into(),
        solid,
        mesh: MeshSpec::of_size(3.0),
        law: MagneticLaw::Straight(1.0),
        resistivity: None,
        remanence: None,
        coercivity: None,
    }
}

/// The room ends at the sides of the bodies.
fn case(bodies: Vec<MagneticBody>) -> MagneticCase {
    MagneticCase {
        bodies,
        sources: Vec::new(),
        room: SpaceRoom {
            cuts: [Cut::Both; 3],
            ..SpaceRoom::default()
        },
        around: 1.0,
        second_order: true,
        extra: MagneticExtra::default(),
    }
}

fn source(name: &str, face: usize, gives: MagneticGives) -> MagneticSource {
    MagneticSource {
        name: name.into(),
        on: vec![BodyFace { body: 0, face }],
        gives,
    }
}

fn run(case: &MagneticCase) -> Result<MagneticResult, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    compute_magnetic(case, &mut watch)
}

#[track_caller]
fn refused(case: &MagneticCase, word: &str) {
    match run(case) {
        Err(AnalysisError::Condition(why)) => assert!(why.contains(word), "{why}"),
        other => panic!("{:?}", other.map(|r| r.energy)),
    }
}

const MAGNET: MagneticGives = MagneticGives::Magnet {
    way: Magnetized::OutOfFace,
    remanence: None,
};

fn magnet(solid: &Solid) -> MagneticBody<'_> {
    MagneticBody {
        law: MagneticLaw::Straight(RECOIL),
        remanence: Some(KEPT),
        coercivity: Some(900.0),
        ..body("Magnet", solid)
    }
}

/// No flux gets out of a room whose sides the field runs along: the magnet
/// works with its whole remanence against itself.
#[test]
fn a_magnet_without_a_way_out_loses_its_strength() {
    let solids = [slab(0.0, 4.0), slab(4.0, 6.0)];
    let mut c = case(vec![magnet(&solids[0]), body("Air", &solids[1])]);
    c.sources = vec![source("Magnet.1", end(&solids[0], true), MAGNET)];
    let r = run(&c).unwrap();
    assert!(r.strongest() < 1e-6 * KEPT, "{}", r.strongest());
    // It works at its coercivity nearly: a line would go on to 985 A/mm.
    let own = r.of_bodies[0].magnet.unwrap();
    let (level, wide) = (MU_0 * RECOIL, 900.0 * MagneticExtra::BEND);
    let bent = (KEPT - (RECOIL - 1.0) * MU_0 * 900.0) * ((own.against - 900.0) / wide).exp();
    assert!(own.against < 900.0 && (KEPT - level * own.against - bent).abs() < 1e-6 * KEPT);
    let left = own.left.unwrap();
    assert!((left.mean - (1.0 - bent / KEPT)).abs() < 1e-6 && left.beyond == 1.0);
    assert!((left.mean - left.lowest).abs() < 1e-6);
    assert!((own.share.unwrap() - own.against / 900.0).abs() < 1e-9);
    assert_eq!((own.lost, r.of_bodies[1].magnet), (0.0, None));
    assert_eq!(r.left.len(), r.nodes.len());
    // Without a coercivity it is a line, and what is left is not known.
    c.bodies[0].coercivity = None;
    let r = run(&c).unwrap();
    let own = r.of_bodies[0].magnet.unwrap();
    assert!((own.against * level / KEPT - 1.0).abs() < 1e-6, "{own:?}");
    assert!(own.left.is_none() && r.left.is_empty());
    assert_eq!(r.flux.len(), r.nodes.len());
    assert!(r.current.is_empty() && r.windings.is_empty());
}

/// A magnet in a room no flux leaves: it works at `B = 0`.
fn shut_in<'a>(solids: &'a [Solid; 2], celsius: f64) -> MagneticCase<'a> {
    let warmer = celsius - 20.0;
    let mut own = magnet(&solids[0]);
    own.remanence = Some(1.25e-6 * (1.0 - 0.0011 * warmer));
    own.coercivity = Some(1000.0 * (1.0 - 0.0055 * warmer));
    let mut c = case(vec![own, body("Gap", &solids[1])]);
    c.sources = vec![source("Magnet.1", end(&solids[0], true), MAGNET)];
    c
}

/// The field at which the curve with the knee has no flux, and what is left of
/// the remanence then.
fn without_flux(kept: f64, coercivity: f64) -> [f64; 2] {
    let lost = kept - (RECOIL - 1.0) * MU_0 * coercivity;
    let wide = MagneticExtra::BEND * coercivity;
    let over = |h: f64| kept + MU_0 * RECOIL * h - lost * (-(h + coercivity) / wide).exp();
    let (mut low, mut high) = (-coercivity, 0.0);
    for _ in 0..100 {
        let h = 0.5 * (low + high);
        if over(h) > 0.0 {
            high = h;
        } else {
            low = h;
        }
    }
    [low, 1.0 - lost * (-(low + coercivity) / wide).exp() / kept]
}

/// Hot it loses strength, and cold again it does not get it back.
#[test]
fn a_magnet_that_was_hot_is_weaker_afterwards() {
    let solids = [slab(0.0, 2.0), slab(2.0, 6.0)];
    let hot = shut_in(&solids, 120.0);
    let [h, share] = without_flux(1.1125e-6, 450.0);
    let r = run(&hot).unwrap();
    let own = r.of_bodies[0].magnet.unwrap();
    assert!((own.against / -h - 1.0).abs() < 1e-5, "{own:?} for {h}");
    assert!((own.left.unwrap().mean - share).abs() < 1e-5);

    let mut cold = shut_in(&solids, 20.0);
    let fresh = run(&cold).unwrap().of_bodies[0].magnet.unwrap();
    assert!(fresh.left.unwrap().lowest > share + 0.1);
    cold.extra.before = Some(Before {
        bodies: hot.bodies.clone(),
        times: 1.0,
    });
    let after = run(&cold).unwrap().of_bodies[0].magnet.unwrap();
    assert!((after.left.unwrap().mean - share).abs() < 1e-5);
    // On the line back: `share Br + 1.05 μ0 H = 0`.
    let wanted = share * 1.25e-6 / (MU_0 * RECOIL);
    assert!((after.against / wanted - 1.0).abs() < 1e-5, "{after:?}");
}

#[test]
fn a_stack_is_picked_by_a_face_along_its_sheets() {
    let solids = [slab(0.0, 2.0), slab(2.0, 6.0)];
    let mut c = shut_in(&solids, 20.0);
    c.bodies[1].law = MagneticLaw::Straight(5000.0);
    let on = BodyFace {
        body: 1,
        face: end(&solids[1], true),
    };
    c.extra.stacks = vec![SheetStack {
        name: "Stack.1".into(),
        on: vec![on],
        filled: 0.95,
        grain: None,
    }];
    let made = super::magnets::materials(&c, &c.bodies).unwrap();
    let wanted = Stack::new(Law::Straight(5000.0), [0.0, 0.0, 1.0], 0.95).unwrap();
    assert_eq!(made[2].law, Law::Stack(wanted));
    assert!(matches!(made[1].law, Law::Magnet(_)));
    let r = run(&c).unwrap();
    assert!(r.of_bodies[1].in_steel.is_some() && r.of_bodies[0].in_steel.is_none());
    c.extra.stacks[0].grain = Some(SheetGrain {
        along: DVec3::Z,
        across: vec![None, None],
    });
    refused(&c, "B-H curve");
}

#[test]
fn a_bar_has_the_resistance_of_its_length() {
    let bar = [slab(0.0, 10.0)];
    let copper = MagneticBody {
        resistivity: Some(COPPER),
        ..body("Bar", &bar[0])
    };
    let mut c = case(vec![copper]);
    c.sources = vec![source("In", end(&bar[0], false), MagneticGives::In(50.0))];
    refused(&c, "Current Out");
    let out = source("Out", end(&bar[0], true), MagneticGives::Out);
    c.sources.push(out);
    let r = run(&c).unwrap();
    let wanted = COPPER * 10.0 / (SIDE * SIDE);
    let own = &r.windings[0];
    assert!((own.resistance.unwrap() / wanted - 1.0).abs() < 1e-8);
    assert!((own.loss().unwrap() / (2500.0 * wanted) - 1.0).abs() < 1e-8);
    for j in &r.current {
        assert!((j.z - 50.0 / (SIDE * SIDE)).abs() < 1e-6, "{j}");
    }
    c.bodies[0].resistivity = None;
    refused(&c, "does not conduct");
}

#[test]
fn what_cannot_be_is_refused_with_its_name() {
    let solids = [slab(0.0, 4.0)];
    let up = end(&solids[0], true);
    let mut c = case(vec![body("Block", &solids[0])]);
    c.sources = vec![source("Magnet.1", up, MAGNET)];
    refused(&c, "Block: its material has no remanence");
    c.bodies[0] = magnet(&solids[0]);
    c.sources[0].gives = MagneticGives::Magnet {
        way: Magnetized::FromAxis,
        remanence: None,
    };
    refused(&c, "round face");
    c.sources[0].gives = MagneticGives::Coil {
        current: 1.0,
        turns: 10.0,
        way: Way::Wound,
        filled: 0.6,
    };
    refused(&c, "Magnet.1");
    c.bodies[0].law = MagneticLaw::Straight(0.0);
    refused(&c, "permeability");
}
