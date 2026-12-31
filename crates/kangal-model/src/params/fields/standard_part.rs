// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a Standard Part (docs/design/standard-parts.md section
//! 4): its size as a number, its length, and the values a family leaves free.

use super::{d, FieldDesc, Slot};
use crate::params::ParamKind::{Angle, Length, Real};
use crate::standard_part::{library, StandardPart};
use kangal_base::intern;
use library::{size_number, Input};

/// The size as a number.
pub(super) const SIZE: &str = "Size";

/// Takes the size for `number`: the next one of the family. The free values
/// that were the usual ones follow it. False: the part has no sizes.
pub(super) fn resize(choice: &mut library::Choice, number: f64) -> bool {
    let Some(family) = library::catalogue::family(&choice.family) else {
        return false;
    };
    let next = size_number::at_least(family, &choice.size, number);
    if let Some(next) = next {
        *choice = library::catalogue::resized(choice, next);
    }
    next.is_some()
}

/// The dialog's row of a free value.
pub fn input_key(input: &Input) -> &'static str {
    intern::text(&format!("f_std_{}", input.key))
}

pub(super) fn rows(x: &mut StandardPart) -> Vec<(FieldDesc, Slot<'_>)> {
    let choice = &mut x.choice;
    let family = library::catalogue::family(&choice.family);
    let inputs = family.map_or(Vec::new(), |f| f.inputs(&choice.size));
    // A spring has a shaft it goes over but no sizes to choose from.
    let sized = family.filter(|f| !f.sizes().is_empty());
    let known = sized.and_then(|f| size_number::of(f, &choice.size));
    let size = known.map(|number| (d(SIZE, Length, "f_std_size"), Slot::Size(number)));
    let length = choice.length.as_mut();
    let length = length.map(|l| (d("Length", Length, "f_std_length"), Slot::Real(l)));
    let mut rows: Vec<_> = size.into_iter().chain(length).collect();
    for (key, value) in &mut choice.values {
        if let Some(input) = inputs.iter().find(|i| i.key == key) {
            let kind = if input.length { Length } else { Real };
            let row = d(path(input.key), kind, input_key(input));
            rows.push((row, Slot::Real(value)));
        }
    }
    rows.push((d("Turn", Angle, "f_std_turn"), Slot::Real(&mut x.turn)));
    rows
}

/// "wire" is the parameter `Wire`.
fn path(key: &str) -> &'static str {
    let mut letters = key.chars();
    let first = letters.next().map(|c| c.to_ascii_uppercase());
    intern::text(&first.into_iter().chain(letters).collect::<String>())
}
