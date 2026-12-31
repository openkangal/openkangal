// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sketch_create`: The Sketcher workbench and its CREATE group (the profile tools).

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Place};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::Sketcher as SK;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("line")
            .on(SK)
            .create(|cx| Box::new(sketch_tools::TwoPoint::line(&cx.memory)))
            .order(490),
    );
    r.command(
        Cmd::new("rectangle")
            .on(SK)
            .create(|cx| Box::new(sketch_tools::TwoPoint::rectangle(&cx.memory)))
            .order(500),
    );
    r.command(
        Cmd::new("circle")
            .on(SK)
            .create(|_| Box::new(sketch_tools::TwoPoint::new(sketch_tools::Shape::Circle)))
            .order(510),
    );
    r.command(
        Cmd::new("profile")
            .on(SK)
            .create(|_| Box::new(profile::Profile::default()))
            .order(520),
    );
    r.command(
        Cmd::new("arc")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::ArcCenter))
            .order(530),
    );
    r.command(
        Cmd::new("point")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::Point))
            .order(540),
    );
    r.command(
        Cmd::new("arc_3pt")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::Arc3))
            .order(550),
    );
    r.command(
        Cmd::new("arc_3pt_limits")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::ArcLimits))
            .order(560),
    );
    r.command(
        Cmd::new("circle_3pt")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::Circle3))
            .order(570),
    );
    r.command(
        Cmd::new("rectangle_centered")
            .on(SK)
            .create(|cx| rectangle(cx, sketch_shapes::Kind::CenteredRect))
            .order(580),
    );
    r.command(
        Cmd::new("rectangle_oriented")
            .on(SK)
            .create(|cx| rectangle(cx, sketch_shapes::Kind::OrientedRect))
            .order(590),
    );
    r.command(
        Cmd::new("parallelogram")
            .on(SK)
            .create(|cx| rectangle(cx, sketch_shapes::Kind::Parallelogram))
            .order(595),
    );
    r.command(
        Cmd::new("elongated_hole")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::ElongatedHole))
            .order(600),
    );
    r.command(
        Cmd::new("cylindrical_elongated_hole")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::CylindricalHole))
            .order(605),
    );
    r.command(
        Cmd::new("polygon")
            .on(SK)
            .create(|cx| Box::new(sketch_shapes::Clicks::polygon(&cx.memory)))
            .order(610),
    );
    r.command(
        Cmd::new("ellipse")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::Ellipse))
            .order(615),
    );
    r.command(
        Cmd::new("ellipse_box")
            .on(SK)
            .create(|_| Box::new(ellipse_ways::EllipseWays::new(ellipse_ways::Kind::Box)))
            .order(616),
    );
    r.command(
        Cmd::new("ellipse_foci")
            .on(SK)
            .create(|_| Box::new(ellipse_ways::EllipseWays::new(ellipse_ways::Kind::Foci)))
            .order(617),
    );
    r.command(
        Cmd::new("axis")
            .on(SK)
            .create(|_| Box::new(sketch_tools::TwoPoint::axis()))
            .order(620),
    );
    r.command(
        Cmd::new("spline")
            .on(SK)
            .create(|cx| Box::new(spline::Spline::remembered(&cx.memory)))
            .order(625),
    );
    r.command(
        Cmd::new("conic")
            .on(SK)
            .create(|_| Box::new(conic::Conic::new(conic::Kind::Conic)))
            .order(626),
    );
    r.command(
        Cmd::new("parabola")
            .on(SK)
            .create(|_| Box::new(conic::Conic::new(conic::Kind::Parabola)))
            .order(627),
    );
    r.command(
        Cmd::new("hyperbola")
            .on(SK)
            .create(|_| Box::new(conic::Conic::new(conic::Kind::Hyperbola)))
            .order(628),
    );
    r.command(
        Cmd::new("conic_5pt")
            .on(SK)
            .create(|_| Box::new(conic::Conic::new(conic::Kind::FivePoints)))
            .order(629),
    );
    r.command(
        Cmd::new("conic_4pt")
            .on(SK)
            .create(|_| Box::new(conic::Conic::new(conic::Kind::FourPoints)))
            .order(630),
    );
    r.command(Cmd::new("profile_line").on(SK).tool_option().order(740));
    r.command(
        Cmd::new("profile_tangent_arc")
            .on(SK)
            .tool_option()
            .order(750),
    );
    r.command(Cmd::new("profile_arc_3pt").on(SK).tool_option().order(760));
    r.command(
        Cmd::new("point_coordinates")
            .on(SK)
            .create(|_| Box::new(point_coordinates::PointCoordinates::new()))
            .order(1050),
    );
    r.command(
        Cmd::new("points_on_curve")
            .on(SK)
            .create(|_| Box::new(points_on_curve::PointsOnCurve::default()))
            .order(1052),
    );
    r.command(
        Cmd::new("sketch_text")
            .on(SK)
            .create(|_| Box::new(text_lines::TextLines::default()))
            .order(1060),
    );
    r.command(
        Cmd::new("sketch_formula_curve")
            .on(SK)
            .create(|_| Box::new(formula_curve::FormulaCurve::default()))
            .order(1063),
    );
    r.command(
        Cmd::new("circle_coordinates")
            .on(SK)
            .create(|_| Box::new(point_coordinates::PointCoordinates::circle()))
            .order(1055),
    );
    r.command(
        Cmd::new("circle_tritangent")
            .on(SK)
            .create(|_| Box::new(tri_tangent::TriTangent::default()))
            .order(1057),
    );
    r.command(
        Cmd::new("line_bitangent")
            .on(SK)
            .create(|_| Box::new(line_kinds::BiTangent::default()))
            .order(495),
    );
    r.command(
        Cmd::new("line_normal")
            .on(SK)
            .create(|_| Box::new(line_kinds::NormalLine::default()))
            .order(497),
    );
    r.command(
        Cmd::new("line_infinite")
            .on(SK)
            .create(|cx| {
                Box::new(infinite_line::InfiniteLine::new(
                    cx.memory.infinite_line_kind,
                ))
            })
            .order(498),
    );
    r.command(
        Cmd::new("line_bisecting")
            .on(SK)
            .create(|_| Box::new(infinite_line::Bisecting::default()))
            .order(499),
    );
    r.command(
        Cmd::new("parallelogram_centered")
            .on(SK)
            .create(|_| Box::new(centered_parallelogram::CenteredParallelogram::default()))
            .order(596),
    );
    r.command(
        Cmd::new("keyhole_profile")
            .on(SK)
            .create(|_| shape(sketch_shapes::Kind::Keyhole))
            .order(607),
    );
    r.command(
        Cmd::new("sketch_connect")
            .on(SK)
            .create(|_| Box::new(connect::Connect::default()))
            .order(627),
    );
    r.workbench(SK, "wb_sketcher", Some("exit_sketch"), 20);
    // CREATE: family members sit side by side, a family stands where its
    // first member is (`Toolbar::items`).
    r.group(Group {
        name: "tb_profile",
        place: Place::Ribbon(SK, "tab_tools"),
        order: 10,
        large: &["profile", "line", "fam_rectangle", "fam_circle"],
        small: &[],
    });
    r.item("tb_profile", 10, "profile");
    r.item("tb_profile", 20, "line");
    r.item("tb_profile", 22, "line_bitangent");
    r.item("tb_profile", 24, "line_normal");
    r.item("tb_profile", 26, "line_infinite");
    r.item("tb_profile", 27, "line_bisecting");
    r.item("tb_profile", 30, "rectangle");
    r.item("tb_profile", 40, "rectangle_centered");
    r.item("tb_profile", 50, "rectangle_oriented");
    r.item("tb_profile", 55, "parallelogram");
    r.item("tb_profile", 56, "parallelogram_centered");
    r.item("tb_profile", 60, "circle");
    r.item("tb_profile", 62, "circle_3pt");
    r.item("tb_profile", 64, "circle_coordinates");
    r.item("tb_profile", 66, "circle_tritangent");
    r.item("tb_profile", 70, "ellipse");
    r.item("tb_profile", 71, "ellipse_box");
    r.item("tb_profile", 72, "ellipse_foci");
    r.item("tb_profile", 75, "spline");
    r.item("tb_profile", 76, "sketch_connect");
    r.item("tb_profile", 77, "conic");
    r.item("tb_profile", 78, "conic_5pt");
    r.item("tb_profile", 79, "conic_4pt");
    r.item("tb_profile", 80, "parabola");
    r.item("tb_profile", 81, "hyperbola");
    r.item("tb_profile", 85, "arc");
    r.item("tb_profile", 90, "arc_3pt");
    r.item("tb_profile", 100, "arc_3pt_limits");
    r.item("tb_profile", 110, "elongated_hole");
    r.item("tb_profile", 115, "cylindrical_elongated_hole");
    r.item("tb_profile", 117, "keyhole_profile");
    r.item("tb_profile", 120, "polygon");
    r.item("tb_profile", 130, "point");
    r.item("tb_profile", 140, "point_coordinates");
    r.item("tb_profile", 142, "points_on_curve");
    r.item("tb_profile", 150, "axis");
    r.item("tb_profile", 160, "sketch_text");
    r.item("tb_profile", 170, "sketch_formula_curve");
    r.command(
        Cmd::new("sketch_insert_file")
            .on(SK)
            .create(|_| Box::new(insert_file::InsertFile::default()))
            .order(1062),
    );
    r.item("tb_profile", 165, "sketch_insert_file");
    // Bi-Tangent Line, Line Normal To Curve, Circle Using Coordinates,
    // Tri-Tangent Circle and Ellipse are in the group's menu (pinnable):
    // they run their own way, so they are not modes of Line or Circle.
    r.family(
        "tb_profile",
        Family {
            name: "fam_rectangle",
            commands: &[
                "rectangle",
                "rectangle_centered",
                "rectangle_oriented",
                "parallelogram",
            ],
        },
    );
    r.family(
        "tb_profile",
        Family {
            name: "fam_circle",
            commands: &["circle", "circle_3pt"],
        },
    );
    r.family(
        "tb_profile",
        Family {
            name: "fam_arc",
            commands: &["arc", "arc_3pt", "arc_3pt_limits"],
        },
    );
    r.family(
        "tb_profile",
        Family {
            name: "fam_shapes",
            commands: &[
                "elongated_hole",
                "cylindrical_elongated_hole",
                "keyhole_profile",
                "polygon",
            ],
        },
    );
    r.family(
        "tb_profile",
        Family {
            name: "fam_conic",
            commands: &["conic", "conic_5pt", "conic_4pt", "parabola", "hyperbola"],
        },
    );
    r.family(
        "tb_profile",
        Family {
            name: "fam_ellipse",
            commands: &["ellipse", "ellipse_box", "ellipse_foci"],
        },
    );
    r.family(
        "tb_profile",
        Family {
            name: "fam_point",
            commands: &["point", "point_coordinates"],
        },
    );
    for name in ["fam_rectangle", "fam_circle", "fam_arc", "fam_point"] {
        r.mode_family(name);
    }
    r.help(crate::help::sketch_create::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("wb_sketcher", "Sketcher", "Sketcher"),
    ("tb_profile", "CREATE", "OLUŞTUR"),
    ("sketch_insert_file", "Insert DXF or SVG...", ""),
    ("sketch_insert_file_title", "Insert DXF or SVG", ""),
    ("prompt_di_file", "Choose a DXF or SVG file", ""),
    (
        "prompt_di_unit",
        "The file does not say its unit: check the size, then click where its lower left corner goes, or press OK",
        "",
    ),
    (
        "prompt_di_place",
        "Click where the lower left corner goes, or press OK",
        "",
    ),
    ("f_di_file", "File", ""),
    ("f_di_size", "Size", ""),
    ("f_di_unit", "Unit of the File", ""),
    ("f_di_scale", "Scale", ""),
    ("f_di_place", "Position", ""),
    ("f_di_dashed", "Dashed Lines", ""),
    ("f_di_join", "Join Ends That Meet", ""),
    ("f_di_gap", "Largest Gap", ""),
    ("f_di_tie", "Keep Them Joined", ""),
    ("di_unit_file", "As the file says", ""),
    ("di_unit_screen", "Pixels, 96 per inch", ""),
    ("di_unit_foot", "Foot (ft)", ""),
    ("di_place_corner", "Lower left corner at the origin", ""),
    ("di_place_file", "As in the file", ""),
    ("di_dashed_help", "Construction elements", ""),
    ("di_dashed_line", "Like the others", ""),
    ("di_dashed_out", "Leave out", ""),
    ("di_no_file", "None chosen yet", ""),
    ("di_without", "without", ""),
    ("err_di_no_file", "Choose a DXF or SVG file first", ""),
    ("err_di_nothing", "Nothing of the file is left to insert", ""),
    ("err_di_no_sketch", "Open the sketch the file goes into first", ""),
    (
        "err_di_not_svg",
        "{} is not an SVG file, or it is cut off: nothing was inserted.",
        "",
    ),
    (
        "err_di_empty",
        "{} has no lines, arcs or curves: texts, areas and pictures are not outlines. Nothing was inserted.",
        "",
    ),
    (
        "err_di_many",
        "{} has more curves than a sketch takes (10000): leave out what is not needed and save it again.",
        "",
    ),
    ("line", "Line", "Line"),
    ("rectangle", "Rectangle", "Rectangle"),
    ("circle", "Circle", "Circle"),
    // Profile toolbar. Turkish names are the usual Turkish CAD terms.
    ("profile", "Profile", "Profil"),
    ("arc", "Arc", "Yay"),
    ("point", "Point by Clicking", "Tıklayarak Nokta"),
    ("points_on_curve", "Equidistant Points", ""),
    ("points_on_curve_title", "Equidistant Points", ""),
    ("prompt_points_on_curve", "Select the curve the points stand on", ""),
    (
        "prompt_points_on_curve_ok",
        "Set the number or the spacing of the points and press OK",
        "",
    ),
    ("err_points_on_curve", "Select a curve for the points", ""),
    ("poc_curve", "Curve", ""),
    ("poc_by", "Given by", ""),
    ("poc_by_number", "Number of points", ""),
    ("poc_by_spacing", "Spacing along the curve", ""),
    ("poc_number", "Points", ""),
    ("poc_spacing", "Spacing", ""),
    ("poc_note", "Points", ""),
    ("poc_ends", "Points at the ends too", ""),
    ("poc_reversed", "From the other end", ""),
    ("poc_tied", "Keep the spacing even", ""),
    ("ellipse_keep_foci", "Foci as points", ""),
    (
        "ellipse_keep_foci_help",
        "The two foci stay in the sketch as construction points that belong to the ellipse: move or dimension them to change it. A focus clicked on a point of the sketch is held there in any case.",
        "",
    ),
    ("sketch_formula_curve", "Curve from Formulas", ""),
    ("sketch_formula_curve_title", "Curve from Formulas", ""),
    (
        "prompt_sketch_formula_curve",
        "Type H and V as formulas of t, for example 10 mm * cos(t); click where the origin of the curve lies",
        "",
    ),
    ("fc_x", "H of t", ""),
    ("fc_y", "V of t", ""),
    ("fc_t", "t is", ""),
    ("fc_from", "From", ""),
    ("fc_to", "To", ""),
    ("fc_h", "Origin H", ""),
    ("fc_v", "Origin V", ""),
    ("fc_angle", "Turned by", ""),
    ("fc_tolerance", "Allowed error", ""),
    ("fc_rigid", "Hold its shape", ""),
    ("fc_note", "Curve", ""),
    ("fc_points", "Points", ""),
    ("err_formula_empty", "Type a formula of t for H and one for V.", ""),
    (
        "err_formula_x",
        "The formula for H cannot be read, or does not give a length.",
        "",
    ),
    (
        "err_formula_y",
        "The formula for V cannot be read, or does not give a length.",
        "",
    ),
    (
        "err_formula_range",
        "The range needs two different ends and the allowed error must be more than 0.",
        "",
    ),
    ("err_formula_value", "The formulas have no value there.", ""),
    (
        "err_formula_still",
        "The curve stands still there: two values of t give the same point.",
        "",
    ),
    (
        "err_formula_kink",
        "The curve has a kink or turns too fast there: draw it in parts, or allow a larger error.",
        "",
    ),
    ("sketch_text", "Text", ""),
    ("sketch_text_title", "Text", ""),
    (
        "prompt_sketch_text",
        "Type the text; click a point where it stands",
        "",
    ),
    ("txt_text", "Text", ""),
    ("txt_height", "Height of capitals", ""),
    ("txt_at", "Point", ""),
    ("txt_h", "H", ""),
    ("txt_v", "V", ""),
    ("txt_angle", "Angle", ""),
    ("txt_align", "The point is at", ""),
    ("txt_left", "The start", ""),
    ("txt_middle", "The middle", ""),
    ("txt_right", "The end", ""),
    ("txt_spacing", "Extra space between letters", ""),
    ("txt_font", "Font file (empty: Roboto)", ""),
    ("txt_together", "Hold the letters together", ""),
    ("txt_note", "Note", ""),
    ("err_text_empty", "Type the text first", ""),
    ("err_text_long", "At most 60 letters in one line of text", ""),
    ("err_text_letter", "The font has no such letter", ""),
    ("err_text_font", "This file is not a font that can be read", ""),
    ("err_text_file", "The font file cannot be opened", ""),
    ("arc_3pt", "Three Point Arc", "Üç Noktalı Yay"),
    (
        "arc_3pt_limits",
        "Three Point Arc Starting With Limits",
        "Uçlarından Başlayan Üç Noktalı Yay",
    ),
    ("circle_3pt", "Three Point Circle", "Üç Noktalı Çember"),
    ("rectangle_centered", "Centered Rectangle", "Merkezli Dikdörtgen"),
    ("rectangle_oriented", "Oriented Rectangle", "Yönlendirilmiş Dikdörtgen"),
    ("elongated_hole", "Elongated Hole", "Uzatılmış Delik"),
    (
        "cylindrical_elongated_hole",
        "Cylindrical Elongated Hole",
        "Silindirik Uzatılmış Delik",
    ),
    (
        "err_cyl_hole_width",
        "The radius of the ends must be smaller than the radius of the arc",
        "Uçların yarıçapı yayın yarıçapından küçük olmalı",
    ),
    (
        "err_cyl_hole_ends",
        "The ends would overlap across the gap of the arc: shorten the arc or narrow the hole",
        "Uçlar yayın boşluğunda üst üste biner: yayı kısaltın veya deliği daraltın",
    ),
    ("polygon", "Polygon", "Çokgen"),
    (
        "line_infinite",
        "Infinite Line",
        "Infinite Line",
    ),
    (
        "il_kind",
        "Direction",
        "Direction",
    ),
    (
        "il_horizontal",
        "Horizontal",
        "Horizontal",
    ),
    (
        "il_vertical",
        "Vertical",
        "Vertical",
    ),
    (
        "il_two_points",
        "Through two points",
        "Through two points",
    ),
    (
        "prompt_infinite_point",
        "Click a point the infinite line passes through",
        "Click a point the infinite line passes through",
    ),
    (
        "prompt_infinite_first",
        "Click the first point of the infinite line",
        "Click the first point of the infinite line",
    ),
    (
        "prompt_infinite_second",
        "Click the second point of the infinite line",
        "Click the second point of the infinite line",
    ),
    (
        "line_bisecting",
        "Bisecting Line",
        "Bisecting Line",
    ),
    (
        "prompt_bisecting_first",
        "Click the first line, on the side of the angle to bisect",
        "Click the first line, on the side of the angle to bisect",
    ),
    (
        "prompt_bisecting_second",
        "Click the second line, on the side of the angle to bisect",
        "Click the second line, on the side of the angle to bisect",
    ),
    (
        "parallelogram_centered",
        "Centered Parallelogram",
        "Centered Parallelogram",
    ),
    (
        "prompt_cpar_first",
        "Click the first line the parallelogram is centred on",
        "Click the first line the parallelogram is centred on",
    ),
    (
        "prompt_cpar_second",
        "Click the second line the parallelogram is centred on",
        "Click the second line the parallelogram is centred on",
    ),
    (
        "prompt_cpar_corner",
        "Click a corner of the parallelogram",
        "Click a corner of the parallelogram",
    ),
    (
        "keyhole_profile",
        "Keyhole Profile",
        "Keyhole Profile",
    ),
    (
        "prompt_keyhole_large",
        "Click the centre of the large arc",
        "Click the centre of the large arc",
    ),
    (
        "prompt_keyhole_small",
        "Click the centre of the small arc",
        "Click the centre of the small arc",
    ),
    (
        "prompt_keyhole_small_radius",
        "Click a point on the small arc, or type its radius",
        "Click a point on the small arc, or type its radius",
    ),
    (
        "prompt_keyhole_large_radius",
        "Click a point on the large arc, or type its radius",
        "Click a point on the large arc, or type its radius",
    ),
    (
        "err_keyhole_large_radius",
        "The radius of the large arc must be larger than the radius of the small arc",
        "The radius of the large arc must be larger than the radius of the small arc",
    ),
    (
        "err_keyhole_centres",
        "The large arc reaches the small arc: move the centres apart or make the large arc smaller",
        "The large arc reaches the small arc: move the centres apart or make the large arc smaller",
    ),
    (
        "sketch_connect",
        "Connect",
        "Connect",
    ),
    (
        "connect_type",
        "Connection",
        "Connection",
    ),
    (
        "connect_arc",
        "Arc",
        "Arc",
    ),
    (
        "connect_spline",
        "Spline",
        "Spline",
    ),
    (
        "connect_continuity",
        "Continuity",
        "Continuity",
    ),
    (
        "connect_point",
        "Point",
        "Point",
    ),
    (
        "connect_tangency",
        "Tangency",
        "Tangency",
    ),
    ("connect_curvature", "Curvature", ""),
    ("connect_tension1", "Tension at the first curve", ""),
    ("connect_tension2", "Tension at the second curve", ""),
    (
        "connect_continuity_help",
        "Point: the spline only ends on the curves. Tangency: it leaves them in their direction. Curvature: it bends as they do where it meets them, so no edge shows in a reflection.",
        "",
    ),
    (
        "connect_tension_help",
        "How long the spline follows the curve before it turns away, 0.05 to 10; 1 is neutral.",
        "",
    ),
    (
        "prompt_connect_first",
        "Click the first curve near the end to connect",
        "Click the first curve near the end to connect",
    ),
    (
        "prompt_connect_second",
        "Click the second curve near the end to connect",
        "Click the second curve near the end to connect",
    ),
    ("ellipse", "Ellipse", ""),
    ("parallelogram", "Parallelogram", ""),
    ("circle_coordinates", "Circle Using Coordinates", ""),
    ("cc_radius", "Circle radius", ""),
    ("circle_tritangent", "Tri-Tangent Circle", ""),
    ("prompt_tritangent_first", "Click the first element the circle touches", ""),
    ("prompt_tritangent_second", "Click the second element the circle touches", ""),
    ("prompt_tritangent_third", "Click the third element the circle touches", ""),
    (
        "prompt_tritangent_none",
        "No circle touches these three elements near the clicks: click the first element again",
        "",
    ),
    (
        "prompt_circle_coordinates",
        "Enter the coordinates of the center and the radius, or select a point to measure from, then press OK",
        "",
    ),
    (
        "prompt_parallelogram_third",
        "Select a point or click to locate the third corner",
        "",
    ),
    (
        "prompt_ellipse_center",
        "Select a point or click to locate the center of the ellipse",
        "",
    ),
    (
        "prompt_ellipse_major",
        "Select a point or click to define the major semi-axis",
        "",
    ),
    (
        "prompt_ellipse_minor",
        "Select a point or click to define the minor semi-axis",
        "",
    ),
    ("axis", "Axis", "Eksen"),
    ("profile_line", "Profile: Line", "Profil: Çizgi"),
    ("profile_tangent_arc", "Profile: Tangent Arc", "Profil: Teğet Yay"),
    ("profile_arc_3pt", "Profile: Three Point Arc", "Profil: Üç Noktalı Yay"),
    ("definition", "Definition...", "Tanım..."),
    (
        "prompt_point",
        "Select a point or click to locate the point",
        "Noktanın yerini gösterin",
    ),
    // Profile: drag for a tangent arc
    (
        "prompt_profile_line_drag",
        "Click the next point, or drag from the last point to draw a tangent arc; click the first point or double-click to end",
        "Sonraki noktayı gösterin veya teğet yay için son noktadan sürükleyin; bitirmek için ilk noktaya tıklayın veya çift tıklayın",
    ),
    ("profile_chain", "Type a chain", ""),
    ("profile_chain_draw", "Draw it", ""),
    (
        "err_profile_chain",
        "An entry of the chain cannot be read. Write 10 20 (a point), @5 0 (a step), 40<90 (length and angle), 40<<30 (length and turn), ~ before one for a tangent arc, c to close; part them with ;",
        "",
    ),
    (
        "err_profile_chain_step",
        "The chain cannot be drawn: it needs a first point, no entry may stay where it is, an arc needs a segment before it, and nothing comes after the profile is closed",
        "",
    ),
    ("err_profile_chain_empty", "Type the chain first", ""),
    (
        "prompt_profile_drag_arc",
        "Release the button at the end of the tangent arc",
        "Teğet yayın bitişinde düğmeyi bırakın",
    ),
    ("tool_options", "Options", "Seçenekler"),
    ("fam_rectangle", "Rectangles", ""),
    ("fam_circle", "Circles", ""),
    ("fam_arc", "Arcs", ""),
    ("line_bitangent", "Bi-Tangent Line", ""),
    ("line_normal", "Line Normal To Curve", ""),
    ("prompt_bitangent_first", "Click the first circle, arc or ellipse the line touches", ""),
    ("prompt_bitangent_second", "Click the second circle, arc or ellipse the line touches", ""),
    (
        "prompt_bitangent_none",
        "No line touches these two curves near the clicks: click the first curve again",
        "",
    ),
    ("prompt_normal_start", "Select a point or click to locate the start of the line", ""),
    (
        "prompt_normal_leave",
        "Click where the line ends or type its length, or click another curve to end square to that",
        "",
    ),
    ("pc_keep", "Keep radius and angle", ""),
    ("prompt_normal_curve", "Click the line, circle or arc the line is normal to", ""),
    ("fam_shapes", "Shapes", ""),
    // Conics and the definitions of drawn elements
    ("fam_conic", "Conics", ""),
    ("conic", "Conic", ""),
    ("conic_5pt", "Conic by Five Points", ""),
    ("conic_4pt", "Conic by Four Points and a Tangent", ""),
    (
        "prompt_conic_ahead",
        "Click a point the tangent at the start runs through",
        "",
    ),
    ("prompt_conic_on", "Click a point the curve passes through", ""),
    (
        "prompt_conic_no_piece",
        "No single piece of a conic, less than half an ellipse, runs from the start through these points to the end: click elsewhere",
        "",
    ),
    ("fam_ellipse", "Ellipse", ""),
    ("ellipse_box", "Ellipse in a Box", ""),
    ("ellipse_foci", "Ellipse by Foci", ""),
    (
        "prompt_ellipse_corner",
        "Click a corner of the box the ellipse fills",
        "",
    ),
    ("prompt_ellipse_opposite", "Click the opposite corner", ""),
    ("prompt_ellipse_focus", "Click the first focus", ""),
    ("prompt_ellipse_focus_2", "Click the second focus", ""),
    (
        "prompt_ellipse_through",
        "Click a point the ellipse passes through",
        "",
    ),
    ("parabola", "Parabola by Focus", ""),
    ("hyperbola", "Hyperbola by Focus", ""),
    ("conic_rho", "Parameter (rho)", ""),
    ("prompt_conic_start", "Click where the curve starts", ""),
    ("prompt_conic_end", "Click where the curve ends", ""),
    ("prompt_conic_apex", "Click the point where the tangents of the two ends meet", ""),
    ("prompt_conic_through", "Click a point the curve passes through, or type its parameter", ""),
    ("prompt_conic_focus", "Click the focus", ""),
    ("prompt_conic_centre", "Click the centre of the hyperbola", ""),
    ("prompt_conic_vertex", "Click the apex", ""),
    ("sp_points", "Points", ""),
    ("sp_through", "The curve passes through them", ""),
    ("sp_control", "They control the curve", ""),
    ("sp_degree", "Degree", ""),
    ("sp_closed", "Closed", ""),
    ("sp_point", "Point", ""),
    ("sp_h", "Point H", ""),
    ("sp_v", "Point V", ""),
    ("sp_tangent", "Set the tangent here", ""),
    ("sp_angle", "Tangent angle", ""),
    ("sp_tension", "Tension", ""),
    ("sp_curved", "Set the curvature here", ""),
    ("sp_weight", "Weight (1: neutral, 0.01 to 100)", ""),
    ("sp_radius", "Radius of curvature (0: straight)", ""),
    ("sp_add", "Add a point after this one", ""),
    ("sp_remove", "Remove this point", ""),
    ("err_spline_points", "These points give no curve: two that follow each other lie in one place", ""),
    ("spline_edit_title", "Spline Definition", ""),
    ("prompt_spline_edit", "Change the points of the spline: pick one to see its values, or another point of the sketch to lead the spline through it; then press OK", ""),
    ("element_edit_title", "Element Definition", ""),
    ("prompt_element_edit", "Type the values of the element, then press OK", ""),
    ("ee_start_h", "Start H", ""),
    ("ee_start_v", "Start V", ""),
    ("ee_end_h", "End H", ""),
    ("ee_end_v", "End V", ""),
    ("ee_centre_h", "Centre H", ""),
    ("ee_centre_v", "Centre V", ""),
    ("ee_length", "Length", ""),
    ("ee_angle", "Angle", ""),
    ("ee_radius", "Radius", ""),
    ("ee_start_angle", "Start angle", ""),
    ("ee_end_angle", "End angle", ""),
    ("ee_major", "First semi-axis", ""),
    ("ee_minor", "Second semi-axis", ""),
    ("ee_construction", "Construction element", ""),
    // Polygon and Offset settings
    ("polygon_sides", "Sides", ""),
    ("polygon_base", "Type", ""),
    ("polygon_inscribed", "Inscribed", ""),
    ("polygon_circumscribed", "Circumscribed", ""),
    ("polygon_constrain", "Add constraints", ""),
    ("offset_no_propagation", "No propagation", ""),
    ("offset_tangent_propagation", "Tangent propagation", ""),
    ("offset_point_propagation", "Point propagation", ""),
    ("f_both_sides", "Both sides", ""),
    ("err_offset_fold", "The offset would fold back on itself: the distance reaches the radius of curvature", ""),
    ("err_offset_fit", "The offset of this curve cannot be fitted within tolerance", ""),
    ("err_offset_edge", "This edge cannot be offset: it gives no curve in this sketch", ""),
    ("err_offset_chain", "The offset of this chain cannot be built: a corner has no intersection at that distance, or an element would vanish", ""),
    ("search_tools", "Search tools", ""),
    ("search_hint", "Search tools (Ctrl+K)", ""),
    ("search_none", "No tool found", ""),
    ("search_why_workbench", "Needs the {} workbench", ""),
    ("search_why_option", "Only while the tool that offers it runs", ""),
    ("search_why_undo", "Nothing to undo", ""),
    ("search_why_redo", "Nothing to redo", ""),
    ("search_why_selection", "Select something first", ""),
    ("search_why_unknown", "Not available now", ""),
    ("search_cmd_unknown", "Unknown command: {}", "Bilinmeyen komut: {}"),
    ("search_cmd_hint", "c: runs a command by its id or name", "c: bir komutu kimliği veya adıyla çalıştırır"),
    ("search_f2", "F2 opens the tool library entry", ""),
    ("point_coordinates", "Point by Using Coordinates", "Koordinatlarla Nokta"),
    ("point_coordinates_title", "Point Definition", "Nokta Tanımı"),
    ("fam_point", "Points", "Noktalar"),
    ("spline", "Spline", "Eğri"),
    (
        "prompt_spline_start",
        "Click the first point of the spline",
        "Eğrinin ilk noktasını gösterin",
    ),
    (
        "prompt_spline_next",
        "Click the next point of the spline; double-click to end it",
        "Eğrinin sonraki noktasını gösterin; bitirmek için çift tıklayın",
    ),
    (
        "prompt_spline_more",
        "Click the next point; double-click to end the spline, or click its first point to close it",
        "Sonraki noktayı gösterin; bitirmek için çift tıklayın, kapatmak için ilk noktaya tıklayın",
    ),
    (
        "prompt_point_coordinates",
        "Enter the coordinates, or select a point to measure from, then press OK",
        "Koordinatları girin veya ölçü alınacak bir nokta seçin, sonra Tamam'a basın",
    ),
];
