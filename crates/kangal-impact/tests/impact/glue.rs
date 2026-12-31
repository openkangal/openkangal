// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layers of glue between bodies (docs/design/impact.md, "Glue").

use crate::parts::*;
use kangal_fe::coupling::Glue;
use kangal_impact::{Body, End, Layer, Settings, Study};

const SPEED: f64 = 1000.0;
const AREA: f64 = 100.0;
/// N/mm for the whole layer.
const STIFFNESS: f64 = 200.0;
const MASS: f64 = DENSITY * 1000.0;

/// The time of a swing over 2 pi, s: the blocks are back after `pi` of it.
fn swing() -> f64 {
    (0.5 * MASS / STIFFNESS).sqrt()
}

/// Two blocks of 10 glued end on end by a soft layer, the second one thrown
/// off the first.
fn glued(strength: f64, toughness: Option<f64>) -> Study {
    let body = |name, from| Body::new(name, bar(from, 10.0, 10.0, 2, 2), elastic(0.3), DENSITY);
    let mut settings = Settings::until(4.0 * swing());
    settings.samples = 400;
    settings.frames = 1;
    settings.threads = Some(1);
    let away = body("right", 10.0).moving([SPEED, 0.0, 0.0]);
    let mut study = Study::new(vec![body("left", 0.0), away], settings);
    let glue = Glue {
        stiffness: [STIFFNESS / AREA; 2],
        strength: [strength; 2],
        toughness: toughness.map(|g| [g; 2]),
        mix: None,
        friction: 0.0,
    };
    study.layers.push(Layer {
        first: (0, faces(&study.bodies[0].mesh, "x1")),
        second: (1, faces(&study.bodies[1].mesh, "x0")),
        reach: 0.1,
        glue,
    });
    study
}

/// The energy of the motion against each other, N mm.
const BROUGHT: f64 = 0.25 * MASS * SPEED * SPEED;

/// Strong enough it is a spring: the pull is greatest after a quarter of a
/// swing, `v sqrt(k m / 2)`.
#[test]
fn a_layer_that_holds_is_a_spring() {
    let mut study = glued(1.0, None);
    // Until just before the blocks hit each other again.
    study.settings.end = End::Time(3.0 * swing());
    let out = follow(&study);
    balanced(&out, 0.01);
    let layer = out.layers[0];
    let pull = SPEED * (0.5 * MASS * STIFFNESS).sqrt();
    assert_eq!((layer.left, layer.gone, layer.torn_at), (1.0, 0.0, None));
    near(layer.holds, AREA, 1e-9);
    // The first block is pulled after the second.
    near(layer.force[0], pull, 0.03);
    near(layer.used, pull / AREA, 0.05);
}

/// The blocks come back and hit each other, node on node. The springs of the
/// contact stay the same while they are pressed, whichever facet around a node
/// is the nearest. Elements half as large as the blocks leave 1.2 % of the
/// energy open; with springs that go by the facet it would be 3.3 %.
#[test]
fn glued_blocks_hit_each_other_again() {
    let out = follow(&glued(1.0, None));
    let most = |of: fn(&kangal_impact::Energies) -> f64| {
        let all = out.history.iter().map(|h| of(&h.energies));
        all.fold(0.0, f64::max)
    };
    assert!(most(|e| e.contact) > 0.05 * BROUGHT, "they hit");
    balanced(&out, 0.02);
}

/// Where it breaks, what it held at its strength is gone from the motion.
#[test]
fn a_layer_that_breaks_takes_its_energy() {
    let strength = 0.15;
    let out = follow(&glued(strength, None));
    balanced(&out, 0.01);
    let layer = out.layers[0];
    near(layer.gone, AREA, 1e-9);
    assert!(layer.used == 1.0 && layer.torn_at.is_some(), "{layer:?}");
    let torn = 0.5 * (strength * AREA).powi(2) / STIFFNESS;
    let last = out.history.last().unwrap();
    near(last.energies.broken, torn, 0.05);
    let apart = last.speed[1][0] - last.speed[0][0];
    near(apart, SPEED * (1.0 - torn / BROUGHT).sqrt(), 0.02);
}

/// A tough layer takes its toughness for every square millimetre, however
/// large the elements are.
#[test]
fn a_tough_layer_takes_its_toughness() {
    let toughness = 0.01;
    let out = follow(&glued(0.15, Some(toughness)));
    balanced(&out, 0.01);
    near(out.layers[0].gone, AREA, 1e-9);
    let last = out.history.last().unwrap();
    near(last.energies.broken, toughness * AREA, 0.05);
}
