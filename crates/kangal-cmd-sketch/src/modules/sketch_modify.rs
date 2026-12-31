// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sketch_modify`: The Sketcher's MODIFY group: corners, trims, transformations.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Place};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::Sketcher as SK;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("corner")
            .on(SK)
            .create(|cx| Box::new(corner::Corner::corner(&cx.memory)))
            .order(630),
    );
    r.command(
        Cmd::new("chamfer")
            .on(SK)
            .create(|cx| Box::new(corner::Corner::chamfer(&cx.memory)))
            .order(640),
    );
    r.command(
        Cmd::new("trim")
            .on(SK)
            .create(|cx| Box::new(trim::TrimTool::remembered(trim::Mode::Trim, &cx.memory)))
            .order(650),
    );
    r.command(
        Cmd::new("quick_trim")
            .on(SK)
            .create(|cx| Box::new(trim::TrimTool::remembered(trim::Mode::Quick, &cx.memory)))
            .order(660),
    );
    r.command(
        Cmd::new("break")
            .on(SK)
            .create(|_| Box::new(trim::TrimTool::new(trim::Mode::Break)))
            .order(670),
    );
    r.command(
        Cmd::new("close_arc")
            .on(SK)
            .create(|_| Box::new(relimit::Relimit::close()))
            .order(672),
    );
    r.command(
        Cmd::new("complement")
            .on(SK)
            .create(|_| Box::new(relimit::Relimit::complement()))
            .order(674),
    );
    r.command(
        Cmd::new("mirror")
            .on(SK)
            .create(|_| Box::new(transform::Transform::new(transform::Kind::Mirror)))
            .order(680),
    );
    r.command(
        Cmd::new("symmetry")
            .on(SK)
            .create(|_| Box::new(transform::Transform::new(transform::Kind::Symmetry)))
            .order(690),
    );
    r.command(
        Cmd::new("translate")
            .on(SK)
            .create(|_| Box::new(transform::Transform::new(transform::Kind::Translate)))
            .order(700),
    );
    r.command(
        Cmd::new("rotate")
            .on(SK)
            .create(|_| Box::new(transform::Transform::new(transform::Kind::Rotate)))
            .order(710),
    );
    r.command(
        Cmd::new("scale")
            .on(SK)
            .create(|_| Box::new(transform::Transform::new(transform::Kind::Scale)))
            .order(720),
    );
    r.command(
        Cmd::new("offset")
            .on(SK)
            .create(|_| Box::new(transform::Transform::new(transform::Kind::Offset)))
            .order(730),
    );
    r.command(
        Cmd::new("sketch_pattern")
            .on(SK)
            .create(|_| Box::new(sketch_pattern::SketchPattern::default()))
            .order(735),
    );
    r.group(Group {
        name: "tb_modify",
        place: Place::Ribbon(SK, "tab_tools"),
        order: 20,
        // The operations: Corner, Relimitations, Transformation
        // and 3D Geometry (module sketch_3d) all at hand.
        large: &["fam_corner", "fam_trim", "fam_transform", "fam_3d_geometry"],
        small: &[],
    });
    r.item("tb_modify", 10, "corner");
    r.item("tb_modify", 20, "chamfer");
    r.item("tb_modify", 30, "trim");
    r.item("tb_modify", 40, "quick_trim");
    r.item("tb_modify", 50, "break");
    r.item("tb_modify", 52, "close_arc");
    r.item("tb_modify", 54, "complement");
    r.item("tb_modify", 60, "mirror");
    r.item("tb_modify", 70, "symmetry");
    r.item("tb_modify", 80, "translate");
    r.item("tb_modify", 90, "rotate");
    r.item("tb_modify", 100, "scale");
    r.item("tb_modify", 110, "offset");
    r.item("tb_modify", 115, "sketch_pattern");
    r.family(
        "tb_modify",
        Family {
            name: "fam_corner",
            commands: &["corner", "chamfer"],
        },
    );
    r.family(
        "tb_modify",
        Family {
            name: "fam_trim",
            commands: &["trim", "quick_trim", "break", "close_arc", "complement"],
        },
    );
    r.family(
        "tb_modify",
        Family {
            name: "fam_transform",
            commands: &[
                "mirror",
                "symmetry",
                "translate",
                "rotate",
                "scale",
                "offset",
                "sketch_pattern",
            ],
        },
    );
    r.help(crate::help::sketch_modify::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("tb_modify", "MODIFY", "DÜZENLE"),
    ("fam_corner", "Corners", ""),
    ("fam_trim", "Trimming", ""),
    ("fam_transform", "Transform", ""),
    // Modify toolbar. Turkish names are the usual Turkish CAD terms.
    ("corner", "Corner", "Köşe"),
    ("chamfer", "Chamfer", "Pah"),
    ("trim", "Trim", "Buda"),
    ("quick_trim", "Quick Trim", "Hızlı Buda"),
    ("close_arc", "Close", ""),
    ("complement", "Complement", ""),
    (
        "prompt_close_arc",
        "Click the arc or elliptic arc to close",
        "",
    ),
    (
        "prompt_complement",
        "Click the arc or elliptic arc to complement",
        "",
    ),
    ("break", "Break", "Böl"),
    ("mirror", "Mirror", "Ayna"),
    ("symmetry", "Symmetry", "Simetri"),
    ("translate", "Translate", "Taşı"),
    ("rotate", "Rotate", "Döndür"),
    ("scale", "Scale", "Ölçekle"),
    ("offset", "Offset", "Ofset"),
    ("mirror_title", "Mirror Definition", "Ayna Tanımı"),
    ("symmetry_title", "Symmetry Definition", "Simetri Tanımı"),
    ("translate_title", "Translation Definition", "Taşıma Tanımı"),
    ("rotate_title", "Rotation Definition", "Döndürme Tanımı"),
    ("scale_title", "Scale Definition", "Ölçekleme Tanımı"),
    ("offset_title", "Offset Definition", "Ofset Tanımı"),
    // Pattern
    ("sketch_pattern", "Pattern", ""),
    ("sketch_pattern_title", "Pattern Definition", ""),
    ("skp_type", "Type", ""),
    ("skp_rows", "Rows and columns", ""),
    ("skp_circle", "Around a point", ""),
    ("skp_along", "Along a curve", ""),
    ("skp_curve", "Curve", ""),
    ("skp_curve_number", "Instances", ""),
    ("skp_whole", "Spread over the curve", ""),
    ("skp_curve_spacing", "Spacing along the curve", ""),
    ("skp_curve_reversed", "Reverse", ""),
    ("skp_staggered", "Every second row half a spacing further", ""),
    ("prompt_skp_curve", "Select the curve the copies follow", ""),
    ("err_skp_curve", "Select the curve the copies follow", ""),
    (
        "err_skp_curve_own",
        "The curve is one of the elements to copy: select another one",
        "",
    ),
    (
        "err_skp_curve_short",
        "The curve is too short for so many copies at this spacing",
        "",
    ),
    ("skp_line1", "First direction", ""),
    ("skp_number1", "Instances", ""),
    ("skp_spacing1", "Spacing", ""),
    ("skp_reversed1", "Reverse", ""),
    ("skp_line2", "Second direction", ""),
    ("skp_number2", "Instances", ""),
    ("skp_spacing2", "Spacing", ""),
    ("skp_reversed2", "Reverse", ""),
    ("skp_full", "Full circle", ""),
    ("skp_angle", "Angle between instances", ""),
    ("skp_turned", "Turn the copies", ""),
    ("skp_keep", "Keep relation", ""),
    ("prompt_skp_line", "Select a line or axis for the direction", ""),
    ("err_skp_infinite", "An infinite line cannot be patterned", ""),
    ("err_skp_one", "The pattern has one instance: raise a number of instances", ""),
    ("err_skp_many", "A pattern holds at most 500 copies", ""),
    ("err_skp_parallel", "The two directions must not be parallel", ""),
    ("f_offset_caps", "Close the ends", ""),
    ("f_offset_round", "Round the outer corners", ""),
    ("offset_caps_none", "Open", ""),
    ("offset_caps_line", "Straight", ""),
    ("offset_caps_round", "Round", ""),
    ("sk_rectangle_radius", "Corner radius", "Köşe yarıçapı"),
    (
        "prompt_corner_chain",
        "Click to make all corners of the selection this size, or type the size",
        "Seçimin tüm köşelerini bu ölçüde yapmak için tıklayın veya ölçüyü yazın",
    ),
    ("sk_corner_second", "Second radius", ""),
    ("sk_corner_repeat", "Same size for the next ones", ""),
    ("f_elements", "Elements", "Elemanlar"),
    ("f_count", "Selected", "Seçilen"),
    ("f_axis", "Mirror line", "Ayna çizgisi"),
    ("f_center", "Centre", "Merkez"),
    ("f_cx", "Centre H", "Merkez H"),
    ("f_cy", "Centre V", "Merkez V"),
    ("f_angle", "Angle", "Açı"),
    ("f_factor", "Scale factor", "Ölçek katsayısı"),
    ("f_duplicate", "Duplicate mode", "Çoğaltma kipi"),
    ("f_instances", "Instances", "Adet"),
    ("f_keep_internal", "Keep internal constraints", "İç kısıtları koru"),
    ("f_keep_external", "Keep external constraints", "Dış kısıtları koru"),
    ("f_conservation", "Constraint conservation", "Kısıtları koruma"),
    ("f_distance", "Distance", "Mesafe"),
    (
        "prompt_modify_elements",
        "Select the elements to modify",
        "Düzenlenecek elemanları seçin",
    ),
    (
        "prompt_mirror_axis",
        "Select a line or an axis as the mirror line",
        "Ayna çizgisi olarak bir çizgi veya eksen seçin",
    ),
    (
        "prompt_translate",
        "Click the start and the end point of the move, or type the length and the angle, then press OK",
        "Taşımanın başlangıç ve bitiş noktasına tıklayın veya uzunluk ve açıyı yazıp Tamam'a basın",
    ),
    (
        "prompt_scale_from",
        "Click a reference point, then where it is to be, or type the factor, then press OK",
        "",
    ),
    (
        "prompt_scale_point",
        "Click how far from the centre the reference point is to be",
        "",
    ),
    (
        "prompt_rotate_reference",
        "Click a reference point, then the angle point, or type the angle, then press OK",
        "Bir referans noktasına, sonra açı noktasına tıklayın veya açıyı yazıp Tamam'a basın",
    ),
    (
        "prompt_rotate_angle",
        "Click the angle point: the turn from the reference point about the centre",
        "Açı noktasına tıklayın: merkez etrafında referans noktasından dönüş",
    ),
    (
        "prompt_center",
        "Select a point or click to locate the centre, then press OK",
        "Merkez için bir nokta seçin veya tıklayın, sonra Tamam'a basın",
    ),
    (
        "prompt_offset_elements",
        "Select the elements to offset, or edges of the solid",
        "Ofset edilecek elemanları veya katının kenarlarını seçin",
    ),
    (
        "prompt_offset",
        "Click on the side to offset to, or type the distance, then press OK",
        "Ofset tarafına tıklayın veya mesafeyi yazıp Tamam'a basın",
    ),
    (
        "prompt_modify_ok",
        "Press OK to apply",
        "Uygulamak için Tamam'a basın",
    ),
    (
        "err_linked_move",
        "A projected element stays on its 3D element and cannot be moved: move a copy (Duplicate mode), or isolate it first",
        "İzdüşürülen eleman 3B elemanının üzerinde kalır, taşınamaz: kopyasını taşıyın (Çoğaltma modu) veya önce bağını koparın",
    ),
    (
        "err_modify_elements",
        "Select the elements to modify",
        "Önce düzenlenecek elemanları seçin.",
    ),
    (
        "err_modify_axis",
        "Select a line or an axis as the mirror line.",
        "Ayna çizgisi olarak bir çizgi veya eksen seçin.",
    ),
    (
        "err_modify_value",
        "The values given do not make a change.",
        "Verilen değerler bir değişiklik oluşturmuyor.",
    ),
    (
        "prompt_corner_first",
        "Select the first element, or the point where two elements meet",
        "Birinci elemanı veya iki elemanın buluştuğu noktayı seçin",
    ),
    // Points at crossings and feet
    ("poc_by_crossing", "Where it crosses another curve", ""),
    ("poc_by_foot", "Nearest to a point", ""),
    ("poc_other", "Other curve", ""),
    ("poc_point", "Point", ""),
    ("poc_held", "Held", ""),
    (
        "poc_foot_loose",
        "On the curve only: it is not kept nearest when the curve changes",
        "",
    ),
    (
        "prompt_poc_crossing",
        "Select the two curves, an axis also: a point stands at each crossing",
        "",
    ),
    (
        "prompt_poc_foot",
        "Select the curve, then the point",
        "",
    ),
    ("err_poc_other", "Select the other curve", ""),
    ("err_poc_point", "Select the point", ""),
    ("err_poc_no_crossing", "The two curves do not cross", ""),
    (
        "err_poc_no_foot",
        "The curve has no place square to this point: it lies on the curve or in its centre, or the place is past the curve's end",
        "",
    ),
    // Connect by arcs
    ("connect_arc_ends", "Tangent to", ""),
    ("connect_both_ends", "Both curves", ""),
    ("connect_first_end", "The first curve only", ""),
    (
        "connect_arc_ends_help",
        "Both curves: two arcs that go on smoothly from one curve into the other, or one arc where one does it. The first curve only: one arc, which meets the second curve in a corner.",
        "",
    ),
    (
        "err_connect_arcs",
        "No arcs join these ends smoothly: they lie in one line, or so nearly that the arcs would be almost straight. Draw a line, or connect by a spline",
        "",
    ),
    (
        "prompt_corner_second",
        "Select the second element",
        "İkinci elemanı seçin",
    ),
    (
        "prompt_corner_place",
        "Click to round this corner, or type the radius",
        "Bu köşeyi yuvarlamak için tıklayın veya yarıçapı yazın",
    ),
    (
        "prompt_chamfer_first",
        "Select the first line, or the point where two lines meet",
        "Birinci çizgiyi veya iki çizginin buluştuğu noktayı seçin",
    ),
    (
        "prompt_chamfer_second",
        "Select the second line",
        "İkinci çizgiyi seçin",
    ),
    (
        "prompt_chamfer_place",
        "Click to bevel this corner, or type the lengths or the angle",
        "Bu köşeyi pahlamak için tıklayın veya uzunlukları ya da açıyı yazın",
    ),
    (
        "prompt_trim_cutter",
        "Select the element that cuts the selected ones",
        "Seçili elemanları kesecek elemanı seçin",
    ),
    (
        "prompt_trim_side",
        "Click the side that stays",
        "Kalacak tarafa tıklayın",
    ),
    (
        "prompt_trim_first",
        "Click the part of the first element to keep",
        "Birinci elemanın korunacak parçasına tıklayın",
    ),
    (
        "prompt_trim_second",
        "Click the part of the second element to keep",
        "İkinci elemanın korunacak parçasına tıklayın",
    ),
    (
        "prompt_quick_trim",
        "Click the part of an element to delete",
        "Silinecek eleman parçasına tıklayın",
    ),
    (
        "prompt_break_first",
        "Click the element to break",
        "Bölünecek elemana tıklayın",
    ),
    (
        "prompt_break_second",
        "Click the breaking point, or the element that limits it",
        "Bölme noktasına veya onu sınırlayan elemana tıklayın",
    ),
];
