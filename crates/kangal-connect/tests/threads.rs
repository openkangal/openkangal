// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bolts whose threads are cut into the solids (docs/design/connections.md,
//! "Bolts"): found by their shape alone, as those drawn plain.

mod common;

use common::*;
use glam::DVec3;
use kangal_connect::{find, BoltEnd, Findings, Options, Placed};
use kangal_geom::brep::Solid;
use kangal_geom::transform::Transform;
use kangal_standard::{shape, Choice, ThreadLook};

/// Two plates of 1.5 mm, an M4 x 8 screw through both and its nut below.
fn joint(look: ThreadLook) -> Findings {
    let part = |family: &str, length: Option<f64>| {
        let choice = Choice {
            thread: look,
            length,
            ..Choice::new(family, "M4")
        };
        shape(&choice).unwrap().solid.clone()
    };
    let screw = part("hexagon_screw", Some(8.0));
    let nut = part("hexagon_nut", None);
    let plate = drilled(
        &block(v(-10.0, -10.0, -1.5), v(20.0, 20.0, 1.5)),
        0.0,
        0.0,
        2.25,
    );
    let down = |z: f64| Transform::translation(v(0.0, 0.0, z));
    let over = Transform::rotation(DVec3::ZERO, DVec3::X, std::f64::consts::PI).unwrap();
    let parts: [(&str, &Solid, Transform); 4] = [
        ("Upper", &plate, down(0.0)),
        ("Lower", &plate, down(-1.5)),
        ("Screw", &screw, down(0.0)),
        ("Nut", &nut, over.then(&down(-3.0))),
    ];
    let placed: Vec<Placed> = (parts.iter().enumerate())
        .map(|(k, (name, solid, at))| Placed {
            id: 100 + k as u64,
            name: name.to_string(),
            solid,
            transform: at.then(&askew()),
            is_bolt: None,
        })
        .collect();
    find(&placed, &Options::default()).unwrap()
}

#[test]
fn a_cut_thread_is_found_like_a_plain_one() {
    let [plain, cut] = [ThreadLook::Cosmetic, ThreadLook::Modelled].map(joint);
    for found in [&plain, &cut] {
        assert_eq!(found.bolts.len(), 1, "{:?}", found.warnings);
        assert!(found.warnings.is_empty(), "{:?}", found.warnings);
        let b = &found.bolts[0];
        println!(
            "{} mm shank, {} mm clamped, rings {:?}",
            b.diameter, b.clamped_length, b.bearing
        );
        assert_eq!((b.body, b.end), (2, BoltEnd::Nut));
        assert_eq!((&b.nuts[..], &b.clamped[..]), (&[3][..], &[0, 1][..]));
        assert!(b.sure);
        near(b.diameter, 4.0, 1e-9);
        near(b.clamped_length, 3.0, 1e-9);
    }
    let [a, b] = [&plain.bolts[0], &cut.bolts[0]].map(|b| b.bearing);
    near(b[0], a[0], 1e-6);
    near(b[1], a[1], 1e-6);
    // The turns in each other make no connection of their own.
    assert_eq!(plain.proposals.len(), cut.proposals.len());
}

/// The crests of a splined shaft leave gaps along it: no thread, no pin.
#[test]
fn crests_on_some_sides_only_are_no_pin() {
    // Four crests of 10 mm, each a tenth of the turn.
    let mut splined = rod(v(0.0, 0.0, 0.0), 4.0, 20.0);
    let crest = {
        let bar = block(v(0.0, -1.5, 0.0), v(8.0, 3.0, 20.0));
        let whole = rod(v(0.0, 0.0, 0.0), 5.0, 20.0);
        kangal_geom::boolean::intersect(&bar, &whole)
            .unwrap()
            .solid()
            .unwrap()
            .clone()
    };
    for k in 0..4 {
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, k as f64 * 90f64.to_radians());
        splined = joined(&splined, &crest.transformed(&turn.unwrap()));
    }
    let hole = ring(5.0, 12.0, 0.0, 20.0);
    let found = found(
        &[
            ("Shaft", &splined, DVec3::ZERO),
            ("Hub", &hole, DVec3::ZERO),
        ],
        0.1,
    );
    assert!(found.bolts.is_empty(), "{:?}", found.bolts);
}
