// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a need of a catalogue says when it is wrong (`kangal_core::item::need`;
//! it takes the texts of the units).

use crate::item::choose::{choose, Order};
use crate::item::need::{Need, Question};
use crate::item::read::from_text;
use crate::item::Angles;

#[test]
fn a_mass_is_not_compared_with_a_length() {
    let c = from_text("Name;Mass (g)\nG20;31\nG25;52\n").unwrap();
    let need = Need::parse("mass <= 60 mm", &c).unwrap();
    let question = Question {
        need: &need,
        catalogue: &c,
        given: &[],
        angles: Angles::Radians,
    };
    let why = choose(&question, Order::First, None).unwrap_err();
    assert!(why.contains("compares"), "{why}");
}
