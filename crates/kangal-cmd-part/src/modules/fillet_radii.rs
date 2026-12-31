// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `part_fillets` that lists the fillets by radius
//! (docs/design/small-detail.md, "Radii").

use crate::commands::fillet_radii::FilletRadiiCommand;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("fillet_radii")
            .on(PD)
            .create(|cx| Box::new(FilletRadiiCommand::new(cx)))
            .order(934),
    );
    // In the menu of the group: its row of small buttons is full.
    r.item("tb_dress_up", 98, "fillet_radii");
    r.strings(TEXT);
    r.icons(&[("fillet_radii", ICON)]);
    r.help(crate::help::fillet_radii::ENTRIES);
}

/// A rounded corner and the lines that tell of it.
const ICON: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.08, 0.92), (0.08, 0.5)]),
    Stroke::Line(
        Accent,
        &[
            (0.08, 0.5),
            (0.1, 0.36),
            (0.17, 0.24),
            (0.27, 0.15),
            (0.4, 0.1),
            (0.5, 0.08),
        ],
    ),
    Stroke::Line(Plain, &[(0.5, 0.08), (0.92, 0.08)]),
    Stroke::Line(Plain, &[(0.46, 0.44), (0.92, 0.44)]),
    Stroke::Line(Plain, &[(0.46, 0.66), (0.92, 0.66)]),
    Stroke::Line(Plain, &[(0.46, 0.88), (0.92, 0.88)]),
];

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("fillet_radii", "Fillet Radii", ""),
    ("fillet_radii_title", "Fillet Radii", ""),
    ("prompt_fillet_radii", "Click a row to select its fillets; click it again to let them go", ""),
    ("prompt_fillet_radii_none", "No fillets in this part", ""),
    ("f_fr_list", "Fillets by Radius", ""),
    ("f_fr_count", "Fillets in All", ""),
    ("fr_col_radius", "Radius", ""),
    ("fr_col_count", "Count", ""),
];
