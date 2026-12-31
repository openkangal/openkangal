// SPDX-License-Identifier: AGPL-3.0-or-later
//! Glue between the faces of two blocks while the load goes to and fro. The
//! blocks are of one material and free to the sides, so the stress is even
//! and known by hand.

use super::joint_tests::{stack, AREA};
use super::test_parts::*;
use super::{Ending, KeptStep, Outcome, Stage, Study};
use crate::coupling::{ContactLaw, Glue, Model, Standing};

const GLUE: Glue = Glue {
    stiffness: [200.0, 80.0],
    strength: [4.0, 6.0],
    toughness: None,
    mix: None,
    friction: 0.0,
};
/// Both blocks together.
const HIGH: f64 = 30.0;

/// The upper block drawn up by `rise` at its top.
fn glued(glue: Glue, rise: f64) -> Model {
    stack(ContactLaw::Glued(glue), |p, m| hold(p, m, "z1", 2, rise))
}

/// Goes to these parts of the rise, one after the other.
fn led(model: &Model, ways: &[f64]) -> Outcome {
    let mut study = Study::new(model, vec![steel(), steel()]);
    study.stages = (ways.iter()).map(|w| Stage::all("Way", 1, *w)).collect();
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    for kept in &out.kept {
        let c = &kept.contacts[0];
        println!("{:.2} N, {:?}, {:?}", c.force[2], c.bonding, c.standing);
    }
    out
}

fn pull(kept: &KeptStep) -> f64 {
    kept.contacts[0].force[2]
}

/// The stress when a layer of this stiffness and both blocks share `rise`.
fn even(rise: f64, stiffness: f64) -> f64 {
    rise / (HIGH / YOUNG + 1.0 / stiffness)
}

#[test]
fn glue_holds_and_springs_back() {
    let model = glued(GLUE, 0.01);
    let out = led(&model, &[1.0, 0.0]);
    let stress = even(0.01, GLUE.stiffness[0]);
    close(pull(&out.kept[0]), stress * AREA, 1e-3, "pull");
    let bond = out.kept[0].contacts[0].bonding.unwrap();
    close(bond.holds, AREA, 1e-9, "all holds");
    close(bond.used, stress / GLUE.strength[0], 1e-3, "used");
    assert!(pull(&out.kept[1]).abs() < 1e-3 * stress * AREA);
}

/// Torn off it carries nothing, also when it is drawn less again; pressed
/// together the faces push like others.
#[test]
fn torn_glue_stays_torn() {
    let model = glued(GLUE, 0.05);
    let out = led(&model, &[1.0, 0.1, -0.2]);
    for kept in &out.kept[..2] {
        let c = &kept.contacts[0];
        assert_eq!((c.standing, c.force[2]), (Standing::Open, 0.0));
        let bond = c.bonding.unwrap();
        assert_eq!(bond.holds, 0.0);
        close(bond.gone, AREA, 1e-9, "gone");
    }
    let pressed = 0.2 * 0.05 * YOUNG / HIGH;
    close(pull(&out.kept[2]), -pressed * AREA, 1e-2, "pressed");
}

/// A tough layer past its strength carries what the falling line says, and
/// goes back along the straight line to nothing.
#[test]
fn a_tough_layer_remembers_how_far_it_was_led() {
    let work = 0.5;
    let tough = Glue {
        toughness: Some([work, work]),
        ..GLUE
    };
    let rise = 0.1;
    let model = glued(tough, rise);
    let out = led(&model, &[1.0, 0.5, 1.0]);
    // The stress falls from the strength at `start` to nothing at `end`, and
    // the blocks take their part of the rise.
    let most = tough.strength[0];
    let (start, end) = (most / tough.stiffness[0], 2.0 * work / most);
    let fall = most / (end - start);
    let stress = fall * (end - rise) / (1.0 - fall * HIGH / YOUNG);
    close(pull(&out.kept[0]), stress * AREA, 1e-2, "past the strength");
    close(pull(&out.kept[1]), 0.5 * stress * AREA, 1e-2, "half back");
    close(pull(&out.kept[2]), stress * AREA, 1e-2, "there again");
    assert!(out.kept[2].contacts[0].bonding.unwrap().holds > 0.0);
}
