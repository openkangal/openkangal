// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bearings of the parts library as settings of a Rolling Bearing study
//! (docs/design/bearings.md, "Sizes").

use crate::forms::presets::{Preset, Presets};
use kangal_standard::catalogue::all;

/// The radius of a groove over the diameter of the ball, as the library
/// draws and rates them.
const GROOVE: f64 = 0.52;

pub(in crate::forms) static SIZES: Presets = Presets {
    key: "f_ana_bearing_library",
    typed: "ana_bearing_typed",
    all: sizes,
};

/// Every bearing with balls or straight rollers.
pub(super) fn sizes() -> Vec<Preset> {
    let mut out = Vec::new();
    for family in all() {
        for size in family.sizes() {
            let Some(row) = family.rolling_row(size) else {
                continue;
            };
            let mut set = vec![
                ("rolls", f64::from(u8::from(row.length.is_some()))),
                ("element", row.element),
                ("circle", row.circle),
                ("count", row.count as f64),
            ];
            match row.length {
                Some(length) => set.push(("length", length)),
                None => set.extend([
                    ("angle", row.angle),
                    ("inner_groove", GROOVE),
                    ("outer_groove", GROOVE),
                ]),
            }
            out.push(Preset {
                name: format!("{size}  {}", family.about().name),
                set,
            });
        }
    }
    out
}
