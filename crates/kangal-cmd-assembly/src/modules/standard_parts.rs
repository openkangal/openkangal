// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `asm_standard_parts`: Standard Parts of Assembly Design
//! (docs/design/standard-parts.md section 6). The texts of the rows about the
//! part itself are the shared module's, `standard_parts`.

use crate::commands::standard_parts::StandardParts;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Assembly as ASM;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("asm_standard_parts")
            .on(ASM)
            .create(|cx| Box::new(StandardParts::new(cx))),
    );
    r.item("tb_product_structure", 47, "asm_standard_parts");
    r.strings(TEXT);
    r.help(crate::help::standard_parts::ENTRIES);
}

#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("asm_standard_parts", "Standard Parts", "Standart Parçalar"),
    ("asm_standard_parts_title", "Standard Parts", "Standart Parçalar"),
    ("prompt_asm_standard_parts", "Search or choose the part, then pick holes or shafts: they give its size and place", "Parçayı ara ya da seç, sonra delikleri ya da milleri seç: boyutunu ve yerini onlar verir"),
    ("prompt_asm_standard_parts_face", "Select the flat face the parts stand on", "Parçaların duracağı düz yüzü seç"),
    ("f_stdp_on", "Holes or shafts", "Delikler ya da miller"),
    ("f_stdp_alike", "And all like them in the part", "Parçada benzerlerinin hepsi"),
    ("f_stdp_other_end", "Other end", "Öbür uç"),
    ("f_stdp_washer", "With washer", "Pullu"),
    ("f_stdp_nut", "With nut", "Somunlu"),
    ("f_stdp_note", "Note", "Not"),
    ("f_stdp_face", "Stands on face (none: the end)", "Durduğu yüz (boş: uç)"),
    ("f_stdp_offset", "Away from it", "Ondan uzaklık"),
    ("f_stdp_hold", "Hold with constraints", "Kısıtlarla tut"),
    ("f_stdp_drill", "Make the holes fit", "Delikleri uydur"),
    ("f_stdp_empty", "Take all empty holes of this size", ""),
    ("f_stdp_below_head", "Below the head", ""),
    ("f_stdp_below_nut", "Below the nut", ""),
    ("f_stdp_second_nut", "Second, thin nut", ""),
    ("f_stdp_turns", "Turns of thread out of the nut, at least", ""),
    ("f_stdp_clearance", "Clearance", ""),
    ("stdp_washer_plain", "Plain washer", ""),
    ("stdp_washer_large", "Large washer", ""),
    ("stdp_washer_spring", "Spring washer", ""),
    ("stdp_washer_both", "Plain and spring washer", ""),
    ("stdp_washer_none", "None", ""),
    ("stdp_fine", "Fine", ""),
    ("stdp_medium", "Medium", ""),
    ("stdp_coarse", "Coarse", ""),
    ("err_stdp_no_empty", "No empty hole of this size is left", ""),
    ("note_stdp_no_nut", "No nut where the hole does not come out at a flat face", "Deliğin düz bir yüze çıkmadığı yerde somun olmaz"),
    ("note_stdp_no_gap", "No other hole in line on this side: set the length, or take the other end", ""),
    ("note_stdp_gap_range", "The gap is shorter or longer than this part is made", ""),
    ("note_stdp_gap_odd", "The gap is no length in stock: the part would be made to it", ""),
    ("note_stdp_gaps", "The gaps differ: the length is that of the first", ""),
    ("note_stdp_no_grip", "No length in stock holds sheets of this thickness", ""),
    ("note_stdp_short_hole", "The hole is not deep enough for the shortest one", ""),
    ("note_stdp_panel", "The part is too low for this panel: set its height", ""),
    ("err_stdp_round", "Pick a hole or a shaft: its round face, or the edge at its end", "Bir delik ya da mil seç: yuvarlak yüzünü ya da ucundaki kenarı"),
    ("note_stdp_placed", "Placed {} standard parts", "{} standart parça yerleştirildi"),
    ("note_stdp_not_drilled", "Placed; these holes could not be changed and keep their size: {}", "Yerleştirildi; şu delikler değiştirilemedi, çapları kaldı: {}"),
];
