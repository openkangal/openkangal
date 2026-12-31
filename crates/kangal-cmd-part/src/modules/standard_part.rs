// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `standard_part`: the Standard Part of Part Design
//! (docs/design/standard-parts.md). The texts of the rows about the part
//! itself are the shared module's, `standard_parts`.

use crate::commands::StandardPartCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("standard_part")
            .on(PD)
            .create(|cx| Box::new(StandardPartCommand::new(cx)))
            .order(949),
    );
    r.item("tb_sketch_based", 97, "standard_part");
    r.feature(FeatureHooks {
        kind: "StandardPart",
        command: Some("standard_part"),
        tree_icon: "standard_part",
    });
    r.strings(TEXT);
    r.help(crate::help::standard_part::ENTRIES);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("standard_part", "Standard Part", "Standart Parça"),
    ("standard_part_title", "Standard Part Definition", "Standart Parça Tanımı"),
    ("prompt_standard_part", "Search or choose the part; a hole or a shaft places it and gives its size", "Parçayı ara ya da seç; bir delik ya da mil onu yerleştirir ve boyutunu verir"),
    ("prompt_standard_part_plane", "Select the plane or planar face the part sits on", "Parçanın oturacağı düzlemi ya da düz yüzü seç"),
    ("f_std_axis", "Axis (hole, shaft, line or point)", "Eksen (delik, mil, çizgi ya da nokta)"),
    ("f_std_plane", "Sits on (none: XY or the end of the axis)", "Oturduğu yer (boş: XY ya da eksenin ucu)"),
];
