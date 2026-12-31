// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a Standard Part; its length and free values are among
//! the feature's parameters.

use super::*;
use kangal_core::standard_part::{library, StandardPart};

pub(super) fn standard_part(s: &Session, row: &mut Value, x: &StandardPart) {
    let choice = &x.choice;
    row["family"] = json!(choice.family);
    row["size"] = json!(choice.size);
    row["class"] = json!(choice.class);
    row["reversed"] = json!(x.reversed);
    row["turn"] = json!(x.turn);
    if let Ok(data) = library::data(choice) {
        row["designation"] = json!(data.designation);
    }
    for (key, r) in [("plane", &x.plane), ("axis", &x.axis)] {
        if let Some(r) = r {
            row[key] = json!(reference_text(s, r));
        }
    }
}
