// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round cup against measurements: AA5754-O, blank of 60 mm by 1 mm, punch
//! of 33 mm, die of 35.3 mm, both edges of 5 mm, holder with 6 kN, lubricated
//! (arXiv 1703.10126). Read off its figures: 17.5 kN at most, at 11 to 12 mm;
//! the bottom nearly as thick as the blank, 0.92 to 0.93 at the punch edge;
//! ears at 45° to the rolling direction. Its text gives 1.3 mm for the thickest
//! place at a depth of 20 mm, before the rim is squeezed through the gap.

use crate::shapes::{aluminium, cup_tools, near, quarter};
use crate::{form, Directions, FormingError, Plan, YieldLaw};

const RINGS: u32 = 12;

fn plan() -> Plan {
    Plan {
        stroke: 20.0,
        // On a quarter.
        holder_force: 6000.0 / 4.0,
        friction: 0.06,
        speed: 20_000.0,
        layers: 5,
        shapes: 4,
        release: true,
        trim: None,
        threads: None,
    }
}

#[test]
fn a_cup_is_drawn_as_measured() {
    let blank = quarter(30.0, RINGS, 1.0);
    let law = YieldLaw::hill(&Directions {
        r: [0.663, 0.860, 0.717],
        ..Directions::default()
    });
    let metal = aluminium(law.unwrap());
    let tools = cup_tools([16.5, 5.0], [17.65, 5.0], [16.8, 40.0]);
    let done = form(&blank, &metal, &tools, &plan(), &mut |_| true).unwrap();
    // Flat, and four on the way to the bottom.
    assert_eq!(done.shapes.len(), 5);
    let last = done.last();
    let [at, force] = done.hardest();
    // The points of the rim from along to across the rolling direction.
    let rim = blank.points.len() - (2 * RINGS as usize + 1);
    let out = |n: usize| last.points[n][0].hypot(last.points[n][1]);
    let edge = [0, RINGS as usize, 2 * RINGS as usize].map(|k| out(rim + k));
    let thinnest = last.thickness.iter().copied().fold(f64::MAX, f64::min);
    let thickest = last.thickness[rim..]
        .iter()
        .copied()
        .fold(0.0, kangal_field::larger);
    let released = done.released.as_ref().unwrap();
    println!(
        "force {} at {at}, kinetic {}, thickness {} {thinnest} {thickest}, rim {edge:?}, \
         sprung {} rested {}",
        4.0 * force,
        done.kinetic,
        last.thickness[0],
        released.most,
        released.rested
    );
    near(4.0 * force, 17_500.0, 0.15);
    assert!((9.0..15.0).contains(&at), "{at}");
    assert!(done.kinetic < 0.1);
    // The bottom stretches too much in this method (to 0.955).
    near(last.thickness[0], 0.985, 0.035);
    near(thinnest, 0.925, 0.04);
    near(thickest, 1.3, 0.05);
    // The metal at 45° comes in least.
    assert!(edge[1] > edge[0] && edge[1] > edge[2], "{edge:?}");
    assert!(released.rested && released.most < 1.0);
}

#[test]
fn it_stops_when_told_and_says_what_is_missing() {
    let blank = quarter(30.0, 6, 1.0);
    let metal = aluminium(YieldLaw::even());
    let tools = cup_tools([16.5, 5.0], [17.65, 5.0], [16.8, 40.0]);
    let got = form(&blank, &metal, &tools, &plan(), &mut |_| false);
    assert_eq!(got.unwrap_err(), FormingError::Stopped);
    let got = form(&blank, &metal, &tools[..1], &plan(), &mut |_| true);
    assert!(matches!(got, Err(FormingError::Input(_))));
}
