// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `middle_sizes`: Copy with Middle Sizes (docs/design/middle-sizes.md).

use crate::commands::middle_sizes::MiddleSizes;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("middle_sizes")
            .on(PD)
            .create(|_| Box::new(MiddleSizes::default()))
            .order(876),
    );
    // In the menu of the group: its row of buttons is full.
    r.item("tb_inspect", 32, "middle_sizes");
    r.strings(TEXT);
    r.icons(&[("middle_sizes", ICON)]);
    r.help(crate::help::middle_sizes::ENTRIES);
}

/// Two limits and the size halfway between them.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.14, 0.18), (0.86, 0.18)]),
    Stroke::Line(Plain, &[(0.14, 0.82), (0.86, 0.82)]),
    Stroke::Line(Accent, &[(0.14, 0.5), (0.86, 0.5)]),
    Stroke::Arrow(Plain, (0.5, 0.18), (0.5, 0.44)),
    Stroke::Arrow(Plain, (0.5, 0.82), (0.5, 0.56)),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("middle_sizes", "Copy with Middle Sizes", ""),
    ("middle_sizes_title", "Copy with Middle Sizes", ""),
    ("prompt_middle_sizes", "OK opens a copy of the part with these sizes at the middle of their limits", ""),
    ("f_mid_sizes", "Sizes with a tolerance", ""),
    ("f_mid_stay", "Stay as typed", ""),
    ("mid_name", "Size", ""),
    ("mid_typed", "Typed", ""),
    ("mid_deviations", "Deviations", ""),
    ("mid_middle", "Middle", ""),
    ("middle_name", "{} middle sizes", ""),
    ("note_middle_made", "This is a copy; sizes at the middle of their limits: {}. The part it is made from has not changed", ""),
    ("err_middle_none", "No size of this part has a tolerance: give one to a dimension of a sketch or to a hole", ""),
];
