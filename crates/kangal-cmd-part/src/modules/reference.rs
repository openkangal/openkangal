// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `reference`: Geometrical sets and reference elements: Point, Line, Plane, Axis System.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{FeatureHooks, Group, Place};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("insert_geometrical_set")
            .on(PD)
            .create(|_| Box::new(geometrical_set::InsertGeometricalSet::default()))
            .order(1140),
    );
    r.command(
        Cmd::new("ref_point")
            .on(PD)
            .create(|_| Box::new(RefCommand::new(reference::Kind::Point)))
            .order(1150),
    );
    r.command(
        Cmd::new("ref_line")
            .on(PD)
            .create(|_| Box::new(RefCommand::new(reference::Kind::Line)))
            .order(1160),
    );
    r.command(
        Cmd::new("ref_plane")
            .on(PD)
            .create(|_| Box::new(RefCommand::new(reference::Kind::Plane)))
            .order(1170),
    );
    // Planes Between: repetition of points and planes; Between
    // planes in one step.
    r.command(
        Cmd::new("gsd_planes_between")
            .on(PD)
            .create(|_| Box::new(planes_between::PlanesBetween::default()))
            .order(1175),
    );
    r.command(
        Cmd::new("axis_system")
            .on(PD)
            .create(|_| Box::new(RefCommand::new(reference::Kind::AxisSystem)))
            .order(1220),
    );
    // Point, Line and Plane are large (the reference elements);
    // Axis System, one of the tools, is a small button beside them,
    // so the SOLID tab keeps every create and modify command one click away at
    // about 1300 points.
    r.group(Group {
        name: "tb_reference",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 20,
        large: &["ref_point", "ref_line", "ref_plane"],
        small: &["axis_system", "gsd_planes_between"],
    });
    r.item("tb_reference", 10, "ref_point");
    r.item("tb_reference", 20, "ref_line");
    r.item("tb_reference", 30, "ref_plane");
    r.item("tb_reference", 40, "axis_system");
    r.item("tb_reference", 45, "gsd_planes_between");
    // Geometrical sets sit with the bodies.
    r.item("tb_bodies", 60, "insert_geometrical_set");
    r.feature(FeatureHooks {
        kind: "GeometricalSet",
        command: Some("insert_geometrical_set"),
        tree_icon: "insert_geometrical_set",
    });
    // The part's Axis Systems node: no command of its own.
    r.feature(FeatureHooks {
        kind: "AxisSystems",
        command: None,
        tree_icon: "axis_system",
    });
    r.feature(FeatureHooks {
        kind: "RefPoint",
        command: Some("ref_point"),
        tree_icon: "ref_point",
    });
    r.feature(FeatureHooks {
        kind: "RefLine",
        command: Some("ref_line"),
        tree_icon: "ref_line",
    });
    r.feature(FeatureHooks {
        kind: "RefPlane",
        command: Some("ref_plane"),
        tree_icon: "ref_plane",
    });
    r.feature(FeatureHooks {
        kind: "AxisSystem",
        command: Some("axis_system"),
        tree_icon: "axis_system",
    });
    // Extract (surfaces S0, G2): no command yet; made through the core API
    // (`Session::extract`).
    r.feature(FeatureHooks {
        kind: "Extract",
        command: Some("gsd_extract"),
        tree_icon: "tree_extract",
    });
    r.help(crate::help::reference::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Geometrical sets and reference elements (features.md §16).
    ("tb_reference", "REFERENCE", "REFERANS"),
    ("insert_geometrical_set", "Geometrical Set", "Geometrik Küme"),
    ("insert_geometrical_set_title", "Insert Geometrical Set", "Geometrik Küme Ekle"),
    ("ref_point", "Point", "Nokta"),
    ("ref_point_title", "Point Definition", "Nokta Tanımı"),
    ("ref_line", "Line", "Doğru"),
    ("ref_line_title", "Line Definition", "Doğru Tanımı"),
    ("ref_plane", "Plane", "Düzlem"),
    ("ref_plane_title", "Plane Definition", "Düzlem Tanımı"),
    ("f_pt_type", "Point type", "Nokta tipi"),
    ("f_ln_type", "Line type", "Doğru tipi"),
    ("f_pl_type", "Plane type", "Düzlem tipi"),
    ("pt_type_coordinates", "Coordinates", "Koordinatlar"),
    ("pt_type_on_curve", "On curve", "Eğri üzerinde"),
    ("pt_type_on_plane", "On plane", "Düzlem üzerinde"),
    ("pt_type_center", "Circle / Sphere center", "Çember / küre merkezi"),
    ("pt_type_between", "Between", "Arasında"),
    ("ln_type_point_point", "Point-Point", "Nokta-Nokta"),
    ("ln_type_point_direction", "Point-Direction", "Nokta-Yön"),
    ("ln_type_normal", "Normal to surface", "Yüzeye dik"),
    ("pl_type_offset", "Offset from plane", "Düzlemden ötelenmiş"),
    ("pl_type_parallel_point", "Parallel through point", "Noktadan geçen paralel"),
    ("pl_type_angle", "Angle/Normal to plane", "Düzleme açılı/dik"),
    ("pl_type_three_points", "Through three points", "Üç noktadan geçen"),
    ("pl_type_two_lines", "Through two lines", "İki doğrudan geçen"),
    ("pl_type_point_line", "Through point and line", "Nokta ve doğrudan geçen"),
    ("pl_type_tangent", "Tangent to surface", "Yüzeye teğet"),
    ("pt_type_tangent_on_curve", "Tangent on curve", "Eğri üzerinde teğet"),
    ("pt_type_on_surface", "On surface", "Yüzey üzerinde"),
    ("pt_type_middle", "Centre of a face", ""),
    ("pt_type_middle_body", "Centre of mass of a body", ""),
    ("pt_type_nearest", "Nearest to another element", ""),
    ("f_pt_face", "Face", ""),
    ("f_pt_on", "On", ""),
    ("f_pt_near", "Nearest to", ""),
    ("prompt_pt_face", "Select a face; for the centre of mass it stands for its body", ""),
    ("prompt_pt_on", "Select what the point lies on: a face, a plane, an edge or a point", ""),
    ("prompt_pt_near", "Select what it is to be nearest to", ""),
    ("err_point_middle_face", "Select a face of a body", ""),
    ("err_point_middle_solid", "Only a solid body has a centre of mass: take the centre of a face", ""),
    ("err_point_middle_none", "The middle cannot be worked out", ""),
    ("err_point_nearest_kind", "Nearest points are found between faces, planes, single curves and points", ""),
    ("err_point_nearest_level", "The two lie level with each other, so no point is nearer than the others: select an edge or a vertex", ""),
    ("ln_type_angle_curve", "Angle/Normal to curve", "Eğriye açılı/dik"),
    ("ln_type_tangent", "Tangent to curve", "Eğriye teğet"),
    ("ln_type_bisecting", "Bisecting", "Açıortay"),
    ("ln_type_bitangent", "Tangent to two curves", ""),
    ("pl_type_normal_curve", "Normal to curve", "Eğriye dik"),
    ("pl_type_equation", "Equation", "Denklem"),
    ("pl_type_mean", "Mean through points", "Noktalardan geçen ortalama"),
    ("pt_measure_distance", "Distance on curve", "Eğri üzerinde uzaklık"),
    ("pt_measure_ratio", "Ratio of curve length", "Eğri uzunluğu oranı"),
    ("f_pt_ref_point", "Reference point", "Referans nokta"),
    ("f_pt_curve", "Curve", "Eğri"),
    ("f_pt_plane", "Plane", "Düzlem"),
    ("f_pt_center_of", "Circle / Sphere", "Çember / Küre"),
    ("f_pt_first", "Point 1", "Nokta 1"),
    ("f_pt_second", "Point 2", "Nokta 2"),
    ("f_pt_x", "X", "X"),
    ("f_pt_y", "Y", "Y"),
    ("f_pt_z", "Z", "Z"),
    ("f_pt_measure", "Measure", "Ölçü"),
    ("f_pt_distance", "Length", "Uzunluk"),
    ("f_pt_walk", "Along the surface, two ways", ""),
    ("f_pt_across", "Then across", ""),
    (
        "err_point_surface_walk",
        "The way from the point along the surface runs off it or has no direction there.",
        "",
    ),
    ("f_pt_ratio", "Ratio", "Oran"),
    ("f_pt_reversed", "Reverse Direction", "Yönü Ters Çevir"),
    ("f_pt_h", "H", "Y"),
    ("f_pt_v", "V", "D"),
    ("f_pt_middle", "Middle Point", "Orta Nokta"),
    ("f_ln_first", "Point 1", "Nokta 1"),
    ("f_ln_second", "Point 2", "Nokta 2"),
    ("f_ln_point", "Point", "Nokta"),
    ("f_ln_direction", "Direction", "Yön"),
    ("f_ln_surface", "Surface", "Yüzey"),
    ("f_ln_start", "Start", "Başlangıç"),
    ("f_ln_end", "End", "Bitiş"),
    ("f_ln_reversed", "Reverse Direction", "Yönü Ters Çevir"),
    ("f_pl_reference", "Reference", "Referans"),
    ("f_pl_point", "Point", "Nokta"),
    ("f_pl_axis", "Rotation axis", "Dönme ekseni"),
    ("f_pl_point1", "Point 1", "Nokta 1"),
    ("f_pl_point2", "Point 2", "Nokta 2"),
    ("f_pl_point3", "Point 3", "Nokta 3"),
    ("f_pl_line1", "Line 1", "Doğru 1"),
    ("f_pl_line2", "Line 2", "Doğru 2"),
    ("f_pl_line", "Line", "Doğru"),
    ("f_pl_surface", "Surface", "Yüzey"),
    ("f_pl_offset", "Offset", "Öteleme"),
    ("f_pl_reversed", "Reverse Direction", "Yönü Ters Çevir"),
    ("f_pl_angle", "Angle", "Açı"),
    ("f_pl_normal", "Normal to Plane", "Düzleme Dik"),
    ("f_pt_direction", "Direction", "Yön"),
    ("f_pt_surface", "Surface", "Yüzey"),
    ("f_pt_other", "Second solution", "İkinci çözüm"),
    ("f_ln_curve", "Curve", "Eğri"),
    ("f_ln_support", "Support", "Destek"),
    ("f_ln_line1", "Line 1", "Doğru 1"),
    ("f_ln_line2", "Line 2", "Doğru 2"),
    ("f_ln_angle", "Angle", "Açı"),
    ("f_ln_normal", "Normal to Curve", "Eğriye Dik"),
    ("f_ln_other", "Solution 2", "Çözüm 2"),
    ("f_ln_circle1", "Circle or point 1", ""),
    ("f_ln_circle2", "Circle or point 2", ""),
    ("f_ln_solution", "Solution", ""),
    ("prompt_ref_circle", "Select a circular edge, a circle or arc of a sketch, or a point (at most one of the two)", ""),
    ("err_line_tangent_circle", "A line touches two curves only when they are circles or arcs, or one of them and a point: select circular edges, sketch circles or arcs", ""),
    ("err_line_tangent_plane", "The two circles, or the circle and the point, do not lie in one plane: no line touches both", ""),
    ("err_line_tangent_none", "No line touches both: one circle lies inside the other, they touch each other, or the arcs do not reach the places the lines would touch", ""),
    ("err_line_tangent_solution", "There is no such solution: choose a lower number", ""),
    ("f_pl_curve", "Curve", "Eğri"),
    ("f_pl_points", "Points", "Noktalar"),
    ("f_pl_a", "A", "A"),
    ("f_pl_b", "B", "B"),
    ("f_pl_c", "C", "C"),
    ("f_pl_d", "D", "D"),
    ("f_ref_state", "Note", "Not"),
    ("ref_missing", "Still to select: {}", "Seçilecek: {}"),
    (
        "prompt_ref_point",
        "Select a point: a reference point, a vertex or a sketch point",
        "Bir nokta seçin: referans nokta, köşe ya da çizim noktası",
    ),
    (
        "prompt_ref_point_optional",
        "Select a reference point, or set X, Y, Z from the origin",
        "Bir referans nokta seçin ya da X, Y, Z değerlerini orijinden girin",
    ),
    (
        "prompt_ref_curve",
        "Select a curve: a line, a straight or circular edge, a sketch curve",
        "Bir eğri seçin: doğru, düz ya da dairesel kenar, çizim eğrisi",
    ),
    (
        "prompt_ref_center",
        "Select a circle, an arc, or a cylindrical or spherical face",
        "Bir çember, yay ya da silindirik veya küresel yüz seçin",
    ),
    ("prompt_ref_plane", "Select a plane or a planar face", "Bir düzlem ya da düzlemsel yüz seçin"),
    (
        "prompt_ref_line",
        "Select a line: a reference line, a straight edge or a sketch line",
        "Bir doğru seçin: referans doğru, düz kenar ya da çizim doğrusu",
    ),
    (
        "prompt_ref_surface",
        "Select a surface: any face, or a plane",
        "",
    ),
    (
        "prompt_ref_direction",
        "Select a direction: a line, a straight edge or a plane (its normal)",
        "Bir yön seçin: doğru, düz kenar ya da düzlem (normali)",
    ),
    (
        "prompt_ref_point_default",
        "Select a point (optional: without one a default is used)",
        "Bir nokta seçin (isteğe bağlı: seçilmezse varsayılan kullanılır)",
    ),
    (
        "prompt_ref_direction_optional",
        "Select a direction (optional: the surface's H direction)",
        "Bir yön seçin (isteğe bağlı: yüzeyin Y yönü)",
    ),
    (
        "prompt_ref_support",
        "Select a support plane (optional for a circle or an arc)",
        "Bir destek düzlemi seçin (çember ya da yay için isteğe bağlı)",
    ),
    (
        "prompt_ref_points",
        "Select three or more points; click a selected point again to take it out",
        "Üç ya da daha fazla nokta seçin; çıkarmak için seçili bir noktaya yeniden tıklayın",
    ),
    ("prompt_ref_define", "Set the values, then press OK", "Değerleri girin, sonra Tamam'a basın"),
    ("err_ref_box_empty", "Select every required element first", "Önce gereken tüm öğeleri seçin"),
    ("err_ref_self", "An element cannot refer to itself", "Bir öğe kendine başvuramaz"),
    (
        "err_ref_cycle",
        "This definition would make the element depend on itself through other features",
        "Bu tanım öğeyi başka özellikler üzerinden kendine bağlı yapar",
    ),
    ("err_ref_not_point", "The element is not a point", "Öğe bir nokta değil"),
    ("err_ref_not_line", "The element is not a straight line", "Öğe düz bir doğru değil"),
    (
        "err_ref_not_curve",
        "The element is not a line, a circle or an arc",
        "Öğe doğru, çember ya da yay değil",
    ),
    ("err_ref_no_plane", "The element is not a plane", "Öğe bir düzlem değil"),
    ("err_ref_not_center", "The element has no centre: select a circular or elliptic edge, a cylinder, a cone, a sphere, or a circle or arc of a sketch", "Öğenin merkezi yok"),
    (
        "err_point_off_curve",
        "The point would lie beyond the ends of the curve",
        "Nokta eğrinin uçlarının ötesine düşer",
    ),
    ("err_line_points_coincide", "The two points coincide", "İki nokta çakışıyor"),
    (
        "err_line_zero_length",
        "The line has no length: Start equals End",
        "Doğrunun uzunluğu yok: Başlangıç Bitiş'e eşit",
    ),
    (
        "err_plane_axis_normal",
        "The rotation axis is normal to the reference plane",
        "Dönme ekseni referans düzleme dik",
    ),
    (
        "err_plane_points_collinear",
        "The three points lie on one line",
        "Üç nokta tek bir doğru üzerinde",
    ),
    ("err_plane_lines_collinear", "The two lines are the same line", "İki doğru aynı doğru"),
    ("err_plane_point_on_line", "The point lies on the line", "Nokta doğrunun üzerinde"),
    (
        "err_plane_tangent_surface",
        "A tangent plane needs a plane or a face",
        "",
    ),
    (
        "err_plane_tangent_point",
        "The point has no single projection on the surface: it lies on its axis, at its centre or on a cone's apex; choose another point",
        "Noktanın yüzey üzerinde tek bir izdüşümü yok: ekseni üzerinde, merkezinde ya da koninin tepesinde; başka bir nokta seçin",
    ),
    (
        "err_point_no_tangent",
        "No point of the curve has its tangent along the direction (the curve must be a circle or an arc)",
        "Eğrinin hiçbir noktasında teğet bu yönde değil (eğri çember ya da yay olmalı)",
    ),
    (
        "err_point_tangent_straight",
        "Tangent on curve needs a circle or an arc: a straight curve is tangent to its own direction everywhere",
        "Eğri üzerinde teğet için çember ya da yay gerekir: düz bir eğri her yerde kendi yönüne teğettir",
    ),
    (
        "err_ref_sketch_no_curve",
        "The sketch has no line, circle or arc",
        "Çizimde doğru, çember ya da yay yok",
    ),
    (
        "err_ref_sketch_curves",
        "The sketch has several curves: click the one curve in the view",
        "Çizimde birden çok eğri var: görünümde tek bir eğriye tıklayın",
    ),
    (
        "err_point_surface_direction",
        "The direction is normal to the surface",
        "Yön yüzeye dik",
    ),
    (
        "err_line_support",
        "A straight curve needs a support plane, and the curve must not be normal to it",
        "Düz bir eğri için destek düzlemi gerekir ve eğri ona dik olmamalı",
    ),
    (
        "err_line_bisect_skew",
        "The two lines do not meet: select a point for the bisecting line",
        "İki doğru kesişmiyor: açıortay için bir nokta seçin",
    ),
    ("err_plane_equation", "A, B and C cannot all be 0", "A, B ve C'nin hepsi 0 olamaz"),
    (
        "err_plane_mean_points",
        "At least three points are needed, not all on one line",
        "Hepsi tek doğru üzerinde olmayan en az üç nokta gerekir",
    ),
    (
        "err_axis_not_in_plane",
        "The axis line does not lie in the sketch plane",
        "Eksen doğrusu çizim düzleminde değil",
    ),
    (
        "err_in_work_set",
        "A geometrical set is the In Work Object: make a body the In Work Object (Define In Work Object) to create solid features",
        "Çalışılan nesne bir geometrik küme: katı özellik oluşturmak için bir gövdeyi çalışılan nesne yapın (Çalışılan Nesneyi Tanımla)",
    ),
    (
        "err_reorder_into_set",
        "A geometrical set cannot hold solid features",
        "Geometrik küme katı özellik içeremez",
    ),
    (
        "err_paste_into_set",
        "Solid features cannot be pasted into a geometrical set",
        "Katı özellikler geometrik kümeye yapıştırılamaz",
    ),
    (
        "chk_solid_in_set",
        "{} is a solid feature inside a geometrical set",
        "{} geometrik küme içinde bir katı özellik",
    ),
    // Results that are not solids: Extract (surfaces S0, G2).
    ("role_extracted", "Extracted", "Çıkarılan"),
    ("role_imported", "Imported", "İçe aktarılan"),
    (
        "chk_geometry_in_body",
        "{} is a surface or curve feature inside a body",
        "{} gövde içinde bir yüzey ya da eğri özelliği",
    ),
    (
        "err_reorder_geometry_into_body",
        "A body cannot hold surface or curve features",
        "Gövde yüzey ya da eğri özelliği içeremez",
    ),
    (
        "err_paste_geometry_into_body",
        "Surface and curve features cannot be pasted into a body",
        "Yüzey ve eğri özellikleri gövdeye yapıştırılamaz",
    ),
    ("err_extract_empty", "Select the faces, edges or vertices to extract", "Çıkarılacak yüzleri, kenarları ya da köşeleri seçin"),
    (
        "err_extract_not_sub",
        "Extract takes faces, edges or vertices of a body or a surface",
        "Çıkarma bir gövdenin ya da yüzeyin yüzlerini, kenarlarını ya da köşelerini alır",
    ),
    (
        "err_extract_bodies",
        "The extracted elements must all lie in one body or surface",
        "Çıkarılan öğelerin hepsi bir gövdede ya da yüzeyde olmalı",
    ),
    (
        "err_extract_mixed",
        "Extract faces, edges or vertices, not a mix of them",
        "Yüzleri, kenarları ya da köşeleri çıkarın; karışık olmaz",
    ),
    (
        "err_extract_twice",
        "An element is extracted twice",
        "Bir öğe iki kez çıkarılıyor",
    ),
    (
        "err_extract_failed",
        "The extracted elements do not make a valid result",
        "Çıkarılan öğeler geçerli bir sonuç oluşturmuyor",
    ),
    // Axis System, Scaling, User Pattern, crowns, Keep specifications.
    ("axis_system", "Axis System", "Eksen Sistemi"),
    ("axis_system_title", "Axis System Definition", "Eksen Sistemi Tanımı"),
    ("f_as_type", "Axis system type", "Eksen sistemi tipi"),
    ("as_type_standard", "Standard", "Standart"),
    ("as_type_euler", "Position and Euler angles", ""),
    ("f_as_at_x", "X", ""),
    ("f_as_at_y", "Y", ""),
    ("f_as_at_z", "Z", ""),
    ("f_as_angle1", "Angle 1 (about Z)", ""),
    ("f_as_angle2", "Angle 2 (about the new X)", ""),
    ("f_as_angle3", "Angle 3 (about the new Z)", ""),
    ("f_as_origin", "Origin", "Orijin"),
    ("f_as_x", "X axis", "X ekseni"),
    ("f_as_y", "Y axis", "Y ekseni"),
    ("f_as_z", "Z axis", "Z ekseni"),
    ("f_as_x_reversed", "Reverse X", "X'i ters çevir"),
    ("f_as_y_reversed", "Reverse Y", "Y'yi ters çevir"),
    ("f_as_z_reversed", "Reverse Z", "Z'yi ters çevir"),
    (
        "prompt_as_origin",
        "Select the origin (optional: the part origin), or an axis",
        "Orijini seçin (isteğe bağlı: parça orijini) ya da bir ekseni",
    ),
    (
        "prompt_as_axis",
        "Select the axis direction (optional): a line, an edge, a plane or an axis",
        "Eksen yönünü seçin (isteğe bağlı): bir doğru, kenar, düzlem ya da eksen",
    ),
    (
        "err_axis_degenerate",
        "An axis direction has no length",
        "Bir eksen yönünün uzunluğu yok",
    ),
    (
        "err_axis_parallel",
        "Two axes are parallel: they give no axis system",
        "İki eksen paralel: eksen sistemi oluşmuyor",
    ),
    (
        "err_axis_left_handed",
        "The axes make a left-handed system, which is not offered: reverse one axis",
        "Eksenler sol el sistemi oluşturuyor, bu desteklenmiyor: bir ekseni ters çevirin",
    ),
    (
        "err_axis_not_orthogonal",
        "The Z axis is not perpendicular to X and Y: leave it empty or pick a perpendicular one",
        "Z ekseni X ve Y'ye dik değil: boş bırakın ya da dik bir eksen seçin",
    ),
    ("frame_origin", "Origin", "Orijin"),
    ("frame_x_axis", "X Axis", "X Ekseni"),
    ("frame_y_axis", "Y Axis", "Y Ekseni"),
    ("frame_z_axis", "Z Axis", "Z Ekseni"),
    ("frame_xy_plane", "xy plane", "xy düzlemi"),
    ("frame_yz_plane", "yz plane", "yz düzlemi"),
    ("frame_zx_plane", "zx plane", "zx düzlemi"),
    ("f_scale_reference", "Reference", "Referans"),
    ("f_scale_ratio", "Ratio", "Oran"),
    (
        "prompt_scale_reference",
        "Select the reference: a point (uniform scaling) or a plane (scaling along its normal)",
        "Referansı seçin: bir nokta (düzgün ölçekleme) ya da bir düzlem (normali boyunca ölçekleme)",
    ),
    (
        "err_no_scaling_reference",
        "Select a point, a vertex, a plane or a planar face",
        "Bir nokta, köşe, düzlem ya da düzlemsel yüzey seçin",
    ),
    (
        "err_scaling_reference",
        "The reference must be a point, a vertex, a plane or a planar face",
        "Referans bir nokta, köşe, düzlem ya da düzlemsel yüzey olmalı",
    ),
    (
        "err_scaling_ratio",
        "The ratio must be a number greater than 0",
        "Oran 0'dan büyük bir sayı olmalı",
    ),
    (
        "err_scaling_surface",
        "Scaling along the plane's normal would turn a curved face into a surface the kernel cannot hold (a cylinder or cone stays one only when its axis is along the normal; spheres and tori only under uniform scaling)",
        "Düzlemin normali boyunca ölçekleme eğri bir yüzeyi çekirdeğin tutamadığı bir yüzeye çevirir (silindir ya da koni ancak ekseni normal boyuncaysa öyle kalır; küre ve simit yalnız düzgün ölçeklemede)",
    ),
    (
        "err_scaling_too_large",
        "The scaled body leaves the model space",
        "Ölçeklenen gövde model uzayının dışına çıkıyor",
    ),
    (
        "err_scaling_too_small",
        "The scaled body would have edges or radii below the tolerance",
        "Ölçeklenen gövdenin kenarları ya da yarıçapları toleransın altında kalır",
    ),
    ("f_up_positions", "Positions", "Konumlar"),
    ("f_up_positions_sketch", "Edit positions sketch", "Konum eskizini düzenle"),
    ("f_up_anchor", "Anchor", "Bağlama noktası"),
    ("f_up_anchor_default", "Anchor", "Bağlama noktası"),
    (
        "up_anchor_object",
        "The object's centre of gravity, brought into the positions' plane",
        "Nesnenin ağırlık merkezi, konumların düzlemine taşınmış",
    ),
    (
        "err_up_positions_refused",
        "Positions take a sketch, a point, or an Artisan graph that publishes points",
        "Konumlar bir çizim, bir nokta ya da nokta yayımlayan bir Artisan grafiği alır",
    ),
    (
        "err_up_positions_no_points",
        "This Artisan graph publishes no points: publish a point output to place instances on it",
        "Bu Artisan grafiği nokta yayımlamıyor: örnekleri yerleştirmek için bir nokta çıkışı yayımlayın",
    ),
    (
        "prompt_up_positions",
        "Select the sketch, point or Artisan graph whose points place the instances",
        "Örneklerin yerini noktalarıyla veren çizimi, noktayı ya da Artisan grafiğini seçin",
    ),
    (
        "prompt_up_anchor",
        "Select the anchor point (optional: the object's centre of gravity)",
        "Bağlama noktasını seçin (isteğe bağlı: nesnenin ağırlık merkezi)",
    ),
    (
        "err_pattern_no_positions",
        "Select the sketch, point or Artisan graph whose points place the instances",
        "Örneklerin yerini noktalarıyla veren çizimi, noktayı ya da Artisan grafiğini seçin",
    ),
    (
        "err_pattern_anchor_not_point",
        "The anchor must be a point, a vertex or a sketch point",
        "Bağlama noktası bir nokta, köşe ya da çizim noktası olmalı",
    ),
    ("f_cp_crown", "Crown Definition", "Taç Tanımı"),
    ("f_cp_crown_mode", "Crown parameters", "Taç parametreleri"),
    (
        "cp_crown_circle_spacing",
        "Circle(s) & circle spacing",
        "Daire(ler) ve daire aralığı",
    ),
    (
        "cp_crown_thickness",
        "Circle(s) & crown thickness",
        "Daire(ler) ve taç kalınlığı",
    ),
    (
        "cp_crown_spacing_thickness",
        "Circle spacing & crown thickness",
        "Daire aralığı ve taç kalınlığı",
    ),
    ("f_cp_circles", "Circle(s)", "Daire(ler)"),
    ("f_cp_circle_spacing", "Circle spacing", "Daire aralığı"),
    ("f_cp_crown_thickness", "Crown thickness", "Taç kalınlığı"),
    (
        "f_cp_radial_alignment",
        "Radial alignment of instance(s)",
        "Örneklerin radyal hizalanması",
    ),
    (
        "err_pattern_crown_spacing",
        "The circle spacing or crown thickness must not be 0",
        "Daire aralığı ya da taç kalınlığı 0 olmamalı",
    ),
    (
        "err_pattern_crown_on_axis",
        "The object lies on the axis: its circles have no radial direction",
        "Nesne eksen üzerinde: dairelerinin radyal yönü yok",
    ),
    ("f_pat_keep_specs", "Keep specifications", "Özellikleri koru"),
    (
        "f_pat_position",
        "Position of Object in Pattern",
        "Nesnenin desendeki konumu",
    ),
    ("f_pat_row1", "Row in direction 1", "1. yöndeki sıra"),
    ("f_pat_row2", "Row in direction 2", "2. yöndeki sıra"),
    ("f_cp_row_angular", "Row in angular direction", "Açısal yöndeki sıra"),
    ("f_cp_row_radial", "Row in radial direction", "Radyal yöndeki sıra"),
    (
        "err_pattern_row",
        "The object's row must be one of the pattern's instances: from 1 to the count",
        "Nesnenin sırası desenin örneklerinden biri olmalı: 1'den örnek sayısına kadar",
    ),
    (
        "err_pattern_keep_specs_solid",
        "Keep specifications needs features as the object, not the current solid",
        "Özellikleri koru, mevcut katı değil nesne olarak özellikler ister",
    ),
    (
        "err_pattern_keep_specs_kind",
        "Keep specifications rebuilds pads, pockets, shafts, grooves and holes only",
        "Özellikleri koru yalnız ped, cep, şaft ve oluk yeniden kurar",
    ),
    // The context menu of a selection box: absolute axes and origin planes
    // without an axis system.
    ("slot_xy_plane", "XY Plane", "XY Düzlemi"),
    ("slot_yz_plane", "YZ Plane", "YZ Düzlemi"),
    ("slot_zx_plane", "ZX Plane", "ZX Düzlemi"),
    (
        "slot_menu_none",
        "No absolute element fits this box",
        "Bu kutuya uyan mutlak eleman yok",
    ),
    (
        "err_slot_unknown",
        "The dialog has no such selection box",
        "İletişim kutusunda böyle bir seçim kutusu yok",
    ),
    (
        "err_slot_refuses",
        "This selection box does not take that element",
        "Bu seçim kutusu o elemanı almıyor",
    ),
    // Nested geometrical sets, the Axis Systems node, line length types, plane
    // through a planar curve.
    ("f_gs_name", "Name", "Ad"),
    ("f_gs_father", "Father", "Üst"),
    ("f_gs_features", "Features", "Özellikler"),
    ("f_gs_state", "Note", "Not"),
    (
        "prompt_gs_father",
        "Select the geometrical set the new set goes in (empty: the part)",
        "Yeni kümenin gireceği geometrik kümeyi seçin (boş: parça)",
    ),
    (
        "prompt_gs_features",
        "Select the features to move into the new set",
        "Yeni kümeye taşınacak özellikleri seçin",
    ),
    (
        "err_set_father",
        "Only a geometrical set can hold a geometrical set",
        "Geometrik kümeyi yalnız bir geometrik küme içerebilir",
    ),
    (
        "err_set_into_itself",
        "A geometrical set cannot go into itself or into a set it holds",
        "Geometrik küme kendi içine ya da içerdiği bir kümeye giremez",
    ),
    (
        "err_set_cannot_hold",
        "A geometrical set holds sketches, reference elements, surfaces and curves only",
        "Geometrik küme yalnız çizim, referans eleman, yüzey ve eğri içerir",
    ),
    (
        "chk_set_father",
        "{} is nested in something that is not a geometrical set, or in itself",
        "{} geometrik küme olmayan bir şeyin ya da kendisinin içinde",
    ),
    ("f_ln_length_type", "Length type", "Uzunluk tipi"),
    ("ln_length_length", "Length", "Uzunluk"),
    ("ln_length_infinite", "Infinite", "Sonsuz"),
    ("ln_length_infinite_start", "Infinite Start Point", "Sonsuz Başlangıç Noktası"),
    ("ln_length_infinite_end", "Infinite End Point", "Sonsuz Bitiş Noktası"),
    ("f_ln_mirrored", "Mirrored extent", "Simetrik uzunluk"),
    ("pl_type_through_curve", "Through planar curve", "Düzlemsel eğriden"),
    ("f_pl_planar_curve", "Curve", "Eğri"),
    ("pl_type_between", "Between", "Between"),
    ("gsd_planes_between", "Planes Between", "Planes Between"),
    (
        "gsd_planes_between_title",
        "Planes Between Definition",
        "Planes Between Definition",
    ),
    ("f_pb_plane1", "Plane 1", "Plane 1"),
    ("f_pb_plane2", "Plane 2", "Plane 2"),
    ("f_pb_instances", "Instance(s)", "Instance(s)"),
    ("f_pb_state", "Note", "Note"),
    (
        "err_pb_missing",
        "Select the two planes to place the planes between",
        "Select the two planes to place the planes between",
    ),
    (
        "err_pb_same_plane",
        "Plane 1 and Plane 2 are the same plane",
        "Plane 1 and Plane 2 are the same plane",
    ),
    ("f_pl_plane1", "Plane 1", "Plane 1"),
    ("f_pl_plane2", "Plane 2", "Plane 2"),
    ("f_pl_ratio", "Ratio", "Ratio"),
    (
        "prompt_ref_planar_curve",
        "Select a planar curve: a sketch, a circle or arc, or planar edges",
        "Düzlemsel bir eğri seçin: çizim, çember ya da yay, ya da düzlemsel kenarlar",
    ),
    (
        "err_plane_curve_straight",
        "The curve is straight: it does not define a plane",
        "Eğri düz: bir düzlem tanımlamıyor",
    ),
    (
        "err_plane_curve_not_planar",
        "The curve does not lie in one plane",
        "Eğri tek bir düzlemde değil",
    ),
];
