// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sketch_palette`: The sketch palette: element type, snap and grid.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Place};
use crate::workbench::WorkbenchId::Sketcher as SK;

pub fn register(r: &mut Registrar) {
    r.command(Cmd::new("element_toggle").on(SK).order(800));
    r.command(Cmd::new("snap_to_point").on(SK).order(810));
    r.command(Cmd::new("grid_display").on(SK).order(820));
    // The Geometrical and Dimensional Constraints toggles.
    r.command(Cmd::new("geometrical_constraints").on(SK).order(840));
    r.command(Cmd::new("dimensional_constraints").on(SK).order(850));
    // What the view shows while a sketch is edited (sketch-options.md).
    r.command(Cmd::new("cut_part_by_sketch").on(SK).order(860));
    r.command(Cmd::new("pale_part_in_sketch").on(SK).order(861));
    r.command(Cmd::new("hide_part_in_sketch").on(SK).order(863));
    r.command(Cmd::new("show_geometrical").on(SK).order(862));
    r.command(Cmd::new("show_dimensional").on(SK).order(864));
    r.command(
        Cmd::new("grid_options")
            .on(SK)
            .create(|cx| Box::new(sketch_grid::GridOptions::new(cx)))
            .order(830),
    );
    // The element type (one Construction / Standard toggle) and the snap /
    // grid toggles: a compact palette of small icons; Grid Options is in
    // its menu only.
    r.group(Group {
        name: "tb_sketch_tools",
        place: Place::Ribbon(SK, "tab_tools"),
        order: 40,
        large: &[],
        small: &[],
    });
    r.palette_item("tb_sketch_tools", 10, "element_toggle");
    r.palette_item("tb_sketch_tools", 20, "snap_to_point");
    r.palette_item("tb_sketch_tools", 30, "grid_display");
    r.palette_item("tb_sketch_tools", 34, "geometrical_constraints");
    r.palette_item("tb_sketch_tools", 36, "dimensional_constraints");
    r.palette_item("tb_sketch_tools", 37, "cut_part_by_sketch");
    r.palette_item("tb_sketch_tools", 38, "show_geometrical");
    r.palette_item("tb_sketch_tools", 39, "show_dimensional");
    // Left in the menu of the group: the palette keeps its few icons.
    r.item("tb_sketch_tools", 40, "grid_options");
    r.item("tb_sketch_tools", 42, "pale_part_in_sketch");
    r.item("tb_sketch_tools", 44, "hide_part_in_sketch");
    // The old ids set the element type explicitly.
    r.alias("element_standard", "element_toggle");
    r.alias("element_construction", "element_toggle");
    r.help(crate::help::sketch_palette::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_sketch_tools", "SKETCH PALETTE", "SKETCH PALETİ"),
    (
        "element_toggle",
        "Construction/Standard Element",
        "Yardımcı/Standart Eleman",
    ),
    // Sketch Tools: value fields, snap, grid
    ("lf_h", "H", "H"),
    ("lf_v", "V", "V"),
    ("lf_length", "Length", "Uzunluk"),
    ("lf_angle", "Angle", "Açı"),
    ("lf_width", "Width", "Genişlik"),
    ("lf_height", "Height", "Yükseklik"),
    ("lf_radius", "Radius", "Yarıçap"),
    ("lf_diameter", "Diameter", "Çap"),
    ("sk_line_symmetric", "Symmetric", ""),
    (
        "sk_line_symmetric_help",
        "The first point is the middle of the line, which goes as far to the other side",
        "",
    ),
    ("lf_sweep", "Sweep", "Yay açısı"),
    ("lf_major", "Major radius", ""),
    ("lf_minor", "Minor radius", ""),
    ("lf_length1", "First length", "Birinci uzunluk"),
    ("lf_length2", "Second length", "İkinci uzunluk"),
    ("sk_chamfer_mode", "Mode", "Kip"),
    ("sk_corner_trim", "Trim", "Kırpma"),
    ("sk_trim_mode", "Trim", "Kırpma"),
    ("sk_quick_trim_mode", "Mode", "Kip"),
    ("sk_rubber_in", "Break and rubber in", "Böl ve tıklananı sil"),
    ("sk_rubber_out", "Break and rubber out", "Böl ve tıklananı tut"),
    ("sk_break_and_keep", "Break and keep", "Böl ve hepsini tut"),
    ("sk_trim_all", "Trim all elements", "Tüm elemanları kırp"),
    ("sk_trim_first", "Trim first element", "Birinci elemanı kırp"),
    ("sk_no_trim", "No trim", "Kırpma yok"),
    ("sk_trim_standard_lines", "Standard lines trim", "Standart çizgilerle kırp"),
    ("sk_trim_construction_lines", "Construction lines trim", "Yardımcı çizgilerle kırp"),
    ("sk_construction_lines_no_trim", "Construction lines no trim", "Kırpmadan yardımcı çizgiler"),
    ("sk_chamfer_angle_hypotenuse", "Angle and hypotenuse", "Açı ve hipotenüs"),
    ("sk_chamfer_two_lengths", "First and second length", "Birinci ve ikinci uzunluk"),
    ("sk_chamfer_angle_length", "Angle and first length", "Açı ve birinci uzunluk"),
    (
        "lf_locked",
        "Typed value: stays fixed while you move the mouse. Empty the field and press Enter to release it.",
        "Yazılan değer: fareyi oynatırken sabit kalır. Bırakmak için alanı boşaltıp Enter'a basın.",
    ),
    ("snap_to_point", "Snap to Point", "Noktaya Yakala"),
    ("grid_display", "Grid", "Izgara"),
    ("geometrical_constraints", "Geometrical Constraints", "Geometrik Kısıtlar"),
    ("dimensional_constraints", "Dimensional Constraints", "Ölçüsel Kısıtlar"),
    (
        "cut_part_by_sketch",
        "Cut Part by Sketch Plane",
        "Parçayı Çizim Düzlemiyle Kes",
    ),
    ("pale_part_in_sketch", "Pale Part while Sketching", ""),
    ("hide_part_in_sketch", "Hide Part while Sketching", ""),
    (
        "show_geometrical",
        "Show Geometrical Constraints",
        "Geometrik Kısıtları Göster",
    ),
    (
        "show_dimensional",
        "Show Dimensions",
        "Ölçüleri Göster",
    ),
    ("grid_options", "Grid Options", "Izgara Seçenekleri"),
    ("grid_options_title", "Grid Options", "Izgara Seçenekleri"),
    (
        "prompt_grid_options",
        "Set the grid spacing and press OK",
        "Izgara aralığını girin ve Tamam'a basın",
    ),
    ("f_grid_primary", "Primary spacing", "Ana aralık"),
    ("f_grid_graduations", "Graduations", "Bölüntü sayısı"),
    (
        "err_grid",
        "Primary spacing must be between 0.001 and 1000000 mm, graduations between 1 and 100.",
        "Ana aralık 0,001 ile 1000000 mm, bölüntü sayısı 1 ile 100 arasında olmalı.",
    ),
];
