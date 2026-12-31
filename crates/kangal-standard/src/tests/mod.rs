// SPDX-License-Identifier: AGPL-3.0-or-later
//! The families against geometry, formulas and each other.

mod bearings;
mod every_family;
mod fasteners;
mod pins_and_rings;
mod profiles;
mod short_names;
mod strengths;
mod threads_and_springs;
mod volumes;
mod without_a_standard;

use crate::catalogue;
use crate::family::{Choice, Family};

/// A family's choices: every size, with its shortest, a middle and its
/// longest length.
fn choices(family: &dyn Family) -> Vec<Choice> {
    let id = family.about().id;
    let sizes = family.sizes();
    let named: Vec<Choice> = if sizes.is_empty() {
        vec![Choice::new(id, "")]
    } else {
        sizes.iter().map(|s| Choice::new(id, s)).collect()
    };
    named
        .into_iter()
        .flat_map(|c| match family.lengths(&c) {
            None => vec![c],
            Some(l) => [l.least, l.usual[l.usual.len() / 2], l.most]
                .map(|length| c.clone().long(length))
                .to_vec(),
        })
        .collect()
}

fn volume(choice: &Choice) -> f64 {
    let shape = catalogue::shape(choice).unwrap_or_else(|e| panic!("{choice:?}: {e}"));
    kangal_kernel::measure::solid_properties(&shape.solid)
        .expect("a solid")
        .volume
}
