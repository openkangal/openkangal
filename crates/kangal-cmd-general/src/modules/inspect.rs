// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `inspect`: Export (meshes; a drawing as PDF or DXF), File > Properties, Measure
//! (Between, Item; kept measures) and Measure Inertia.

#[allow(unused_imports)]
use crate::commands::choices::MEASURE;
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{FeatureHooks, Group, Menu, Place};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("export")
            .create(|_| Box::new(export::ExportCommand::new(crate::export::Format::StlBinary)))
            .order(400),
    );
    // The active drawing as PDF, DXF or SVG; shown in the File menu only while
    // a drawing is active (Session::menu_shown).
    r.command(Cmd::new("drawing_print").shortcut("Ctrl+P").order(401));
    r.command(Cmd::new("drawing_export_pdf").order(402));
    r.command(Cmd::new("view_picture").order(408));
    r.menu(Menu::File, 66, "view_picture");
    r.command(
        Cmd::new("picture_size")
            .create(|_| Box::new(view::PictureSize::default()))
            .order(409),
    );
    r.menu(Menu::File, 66, "picture_size");
    r.command(Cmd::new("drawing_export_dxf").order(404));
    r.command(Cmd::new("drawing_export_svg").order(406));
    // Every drawing of a product in one run.
    r.command(
        Cmd::new("export_drawings")
            .create(|_| Box::new(export_drawings::ExportDrawings::default()))
            .order(407),
    );
    r.menu(Menu::File, 67, "export_drawings");
    r.command(
        Cmd::new("properties")
            .create(|_| Box::new(properties::PropertiesCommand::new()))
            .order(410),
    );
    r.command(
        Cmd::new("measure_between")
            .create(|_| Box::new(measure::MeasureBetween::default()))
            .order(860),
    );
    r.command(
        Cmd::new("measure_item")
            .create(|_| Box::new(measure::MeasureItem::default()))
            .order(870),
    );
    // Measure Inertia (materials.md).
    r.command(
        Cmd::new("measure_inertia")
            .create(|_| Box::new(inertia::MeasureInertia::default()))
            .order(875),
    );
    // Measure Between and Measure Item: one family, in the INSPECT group of
    // every workbench (the same family, so the one used last is current in all).
    r.group(Group {
        name: "tb_inspect",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 70,
        // Measure only: Measure Inertia and the materials (materials.rs) are in the
        // group's menu (and pinnable), so the solid tab fits at 1300.
        large: &["fam_measure"],
        small: &[],
    });
    r.item("tb_inspect", 10, "measure_between");
    r.item("tb_inspect", 20, "measure_item");
    r.family("tb_inspect", MEASURE);
    r.item("tb_inspect", 30, "measure_inertia");
    r.item("tb_space_analysis", 40, "measure_inertia");
    r.item("tb_tools_2d", 30, "measure_between");
    r.item("tb_tools_2d", 40, "measure_item");
    r.family("tb_tools_2d", MEASURE);
    r.mode_family("fam_measure");
    r.menu(Menu::File, 60, "export");
    r.menu(Menu::File, 61, "drawing_print");
    r.menu(Menu::File, 62, "drawing_export_pdf");
    r.menu(Menu::File, 64, "drawing_export_dxf");
    r.menu(Menu::File, 65, "drawing_export_svg");
    r.menu(Menu::File, 70, "properties");
    r.feature(FeatureHooks {
        kind: "Measure",
        command: Some("measure_item"),
        tree_icon: "measure_item",
    });
    r.help(crate::help::inspect::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Export and Measure
    ("export", "Export...", ""),
    ("export_title", "Export", ""),
    // Drawing export
    ("drawing_print", "Print...", ""),
    ("view_picture", "Save Picture of the View...", ""),
    ("picture_size", "Picture in a Size...", ""),
    ("picture_size_title", "Picture in a Size", ""),
    ("prompt_picture_size", "Type the size of the picture in pixels, then OK", ""),
    ("ps_width", "Width, pixels", ""),
    ("ps_height", "Height, pixels", ""),
    ("ps_clear", "Clear ground", ""),
    ("err_picture_of_drawing", "A drawing is exported as SVG or PDF, which stay sharp at any size", ""),
    ("err_picture_too_large", "More than 128 million pixels do not fit into one picture: make it narrower or lower", ""),
    ("drawing_export_pdf", "Export PDF...", ""),
    ("export_drawings", "All Drawings...", ""),
    ("export_drawings_title", "All Drawings", ""),
    (
        "prompt_export_drawings",
        "The drawings of this document and all below it, written in one run",
        "",
    ),
    ("f_dwo_found", "Drawings", ""),
    ("f_dwo_without", "Without a drawing", ""),
    ("f_dwo_pdf", "PDF, a page a sheet", ""),
    ("f_dwo_dxf", "DXF, a file a sheet", ""),
    ("f_dwo_write", "Write...", ""),
    ("f_dwo_result", "Written", ""),
    ("dwo_in", "\u{2022}", ""),
    ("dwo_out", "\u{2013}", ""),
    ("dwo_open", "open", ""),
    ("dwo_vault", "vault, {}", ""),
    ("dwo_shows", "Part", ""),
    ("dwo_drawing", "Drawing", ""),
    ("dwo_files", "Files", ""),
    ("dwo_missing", "Missing", ""),
    ("dwo_none", "no drawing", ""),
    ("dwo_gone", "it is no longer there", ""),
    ("dwo_failed", "failed: {}", ""),
    ("dwo_not_made", "a sheet could not be laid out", ""),
    ("dwo_stopped", "stopped before it", ""),
    (
        "dwo_behind",
        "not up to date: written as it is after an update",
        "",
    ),
    (
        "dwo_released_behind",
        "its part has changed since it was released",
        "",
    ),
    ("dwo_not_released", "not released", ""),
    (
        "progress_drawings",
        "Drawing {feature}{place}",
        "",
    ),
    ("drawing_export_dxf", "Export DXF...", ""),
    (
        "note_dxf_drawn",
        "{} dimension(s) are written as lines, not as dimensions",
        "",
    ),
    ("drawing_export_svg", "Export SVG...", ""),
    (
        "prompt_export",
        "Choose the format and tolerances, then click OK",
        "",
    ),
    ("f_format", "Format", ""),
    ("fmt_stl_binary", "STL (binary)", ""),
    ("fmt_stl_ascii", "STL (ASCII)", ""),
    ("fmt_obj", "OBJ", ""),
    ("fmt_3mf", "3MF", ""),
    (
        "fmt_iges",
        "IGES (trimmed surfaces)",
        "IGES (kırpılmış yüzeyler)",
    ),
    (
        "fmt_iges_brep",
        "IGES (B-rep solids)",
        "IGES (B-rep katılar)",
    ),
    ("fmt_step", "STEP AP214", "STEP AP214"),
    ("fmt_step_ap242", "STEP AP242", "STEP AP242"),
    ("fmt_glb", "glTF (.glb), a light copy to look at", ""),
    ("fmt_page", "Page that turns in a browser (.html)", ""),
    ("f_export_files", "Files", ""),
    ("export_whole", "One of the whole product", ""),
    ("export_each", "One for each part, with a list", ""),
    (
        "err_export_iges_product",
        "IGES has no products: choose STEP, or a mesh format",
        "",
    ),
    (
        "note_export_page_large",
        "The page has {} MB: a browser takes a while to open it, a coarser quality makes it smaller",
        "",
    ),
    (
        "err_export_glb",
        "The file cannot be written: the product contains itself or is too large for one file",
        "",
    ),
    ("f_export_body", "Bodies (empty: whole part)", ""),
    ("f_export_quality", "Quality", ""),
    ("export_coarse", "Coarse", ""),
    ("export_normal", "Normal", ""),
    ("export_fine", "Fine", ""),
    ("export_very_fine", "Very fine", ""),
    ("export_own", "Own tolerances", ""),
    ("f_export_unit", "Unit in the file", ""),
    ("f_export_scale", "Scale", ""),
    ("f_export_grounded", "Stand on the ground at the origin", ""),
    ("f_export_y_up", "Y axis up", ""),
    ("f_export_hidden", "Hidden bodies too", ""),
    ("f_linear_tolerance", "Linear tolerance", ""),
    ("f_angular_tolerance", "Angular tolerance", ""),
    ("f_triangles", "Triangles", ""),
    // File > Properties
    ("properties", "Properties...", ""),
    ("properties_title", "Document Properties", ""),
    (
        "prompt_properties",
        "The properties of the document; click OK to close",
        "",
    ),
    ("f_prop_file", "File", ""),
    ("f_prop_name", "Part name", ""),
    ("f_prop_format", "Format", ""),
    ("f_prop_written_by", "Written by", ""),
    ("f_prop_id", "Document id", ""),
    ("f_prop_created", "Created", ""),
    ("f_prop_modified", "Modified", ""),
    ("f_prop_features", "Features", ""),
    ("f_prop_sketches", "Sketches", ""),
    ("f_prop_solids", "Solids", ""),
    ("f_prop_part_number", "Part number", "Parça numarası"),
    ("f_prop_description", "Description", ""),
    ("f_prop_material", "Material", ""),
    ("err_nothing_to_export", "There is no body to export", ""),
    (
        "err_export_only_curves",
        "There are only curves and points, and a mesh file holds faces: choose IGES or STEP",
        "",
    ),
    (
        "err_export_only_meshes",
        "There are only meshes, and IGES holds exact surfaces: choose STEP or a mesh format",
        "",
    ),
    (
        "err_export_only_hidden",
        "Every body is hidden: pick one, or switch on Hidden bodies too",
        "",
    ),
    ("note_export_without", "Written without: {}", ""),
    ("f_export_without", "Left out", ""),
    ("f_export_coarser", "Coarser than asked", ""),
    (
        "note_export_coarser",
        "Coarser than asked, at a million triangles a body: {}",
        "",
    ),
    (
        "export_left_curves",
        "curves and points have no faces for a mesh; IGES and STEP take them",
        "",
    ),
    (
        "export_left_mesh",
        "a mesh has no exact surfaces for IGES; STEP and the mesh formats take it",
        "",
    ),
    ("export_left_hidden", "hidden", ""),
    (
        "export_left_large",
        "a mesh, over the size budget of the file",
        "",
    ),
    (
        "err_export_iges",
        "The bodies could not be written as IGES: a face or curve has no B-spline form",
        "Gövdeler IGES olarak yazılamadı: bir yüzün veya eğrinin B-spline biçimi yok",
    ),
    (
        "err_export_step",
        "The bodies could not be written as STEP: a face or curve has no STEP form",
        "The bodies could not be written as STEP: a face or curve has no STEP form",
    ),
    (
        "note_step_meshes_skipped",
        "STEP export: mesh bodies left out (over the size budget of the file): {}",
        "STEP export: mesh bodies left out (over the size budget of the file): {}",
    ),
    ("name_face", "Face", ""),
    ("name_edge", "Edge", ""),
    ("name_vertex", "Vertex", ""),
    ("tb_inspect", "INSPECT", ""),
    // Measure Inertia (materials.md).
    ("measure_inertia", "Measure Inertia", ""),
    ("measure_inertia_title", "Measure Inertia", ""),
    (
        "prompt_measure_inertia",
        "Pick a body or component, or leave the box empty for everything shown; OK closes",
        "",
    ),
    ("f_mi_target", "Selection", ""),
    ("f_mi_note", "Measured", ""),
    ("mi_whole_part", "Every body shown in the part", ""),
    ("mi_whole_product", "Every part shown in the product", ""),
    ("f_mi_result", "Result", ""),
    ("mi_no_volume", "Nothing with a volume to measure", ""),
    ("f_mi_several", "Measure several together", ""),
    ("f_mi_own_density", "Another density", ""),
    ("f_mi_density_kg", "Density (kg/m\u{b3})", ""),
    ("f_mi_about", "About a point, axis or axis system", ""),
    ("f_mi_about_point", "Inertia matrix at the point", ""),
    ("f_mi_about_system", "Inertia matrix in the axis system", ""),
    ("f_mi_pxx", "Ixx", ""),
    ("f_mi_pyy", "Iyy", ""),
    ("f_mi_pzz", "Izz", ""),
    ("f_mi_pxy", "Ixy", ""),
    ("f_mi_pyz", "Iyz", ""),
    ("f_mi_pxz", "Ixz", ""),
    ("f_mi_about_axis", "Moment about the axis", ""),
    ("f_mi_axis_moment", "Moment of inertia", ""),
    ("f_mi_gyration", "Radius of gyration", ""),
    ("f_mi_axis_offset", "Center of gravity from the axis", ""),
    (
        "f_mi_cog_system",
        "Center of gravity in the axis system",
        "",
    ),
    ("f_mi_volume", "Volume", ""),
    ("f_mi_area", "Area", ""),
    ("f_mi_mass", "Mass", ""),
    ("f_mi_density", "Density", ""),
    ("f_mi_material", "Material", ""),
    (
        "mi_default_density",
        "A body has no material: it weighs 1000 kg/m\u{b3} (Apply Material)",
        "",
    ),
    ("f_mi_cog", "Center of gravity", ""),
    ("f_mi_matrix", "Inertia matrix at the center of gravity", ""),
    ("f_mi_ixx", "Ixx", ""),
    ("f_mi_iyy", "Iyy", ""),
    ("f_mi_izz", "Izz", ""),
    ("f_mi_ixy", "Ixy", ""),
    ("f_mi_iyz", "Iyz", ""),
    ("f_mi_ixz", "Ixz", ""),
    ("f_mi_principal", "Principal moments and axes", ""),
    ("f_mi_m1", "M1", ""),
    ("f_mi_m2", "M2", ""),
    ("f_mi_m3", "M3", ""),
    ("f_mi_a1", "Axis A1", ""),
    ("f_mi_a2", "Axis A2", ""),
    ("f_mi_a3", "Axis A3", ""),
    (
        "err_inertia_3d_only",
        "Measure Inertia measures a part or a product",
        "",
    ),
    // Properties: the editable standard properties.
    ("f_prop_nomenclature", "Nomenclature", ""),
    ("f_prop_revision", "Revision", ""),
    ("f_prop_apply_material", "Apply Material...", ""),
    ("f_prop_custom", "Custom properties", ""),
    ("f_prop_custom_key", "Property", ""),
    ("f_prop_custom_value", "Value", ""),
    ("f_prop_custom_set", "Set", ""),
    ("f_prop_custom_remove", "Remove", ""),
    (
        "err_prop_custom_key_empty",
        "Type the name of the property",
        "",
    ),
    ("measure_between", "Measure Between", ""),
    ("measure_between_title", "Measure Between", ""),
    (
        "prompt_measure_between",
        "Select two elements to measure between; OK closes",
        "",
    ),
    ("measure_item", "Measure Item", ""),
    ("measure_item_title", "Measure Item", ""),
    (
        "prompt_measure_item",
        "Select an element to measure; OK closes",
        "",
    ),
    ("fam_measure", "Measure", ""),
    ("f_measure_item", "Element", ""),
    ("f_m_first", "First element", ""),
    ("f_m_second", "Second element", ""),
    ("f_m_kind", "Type", ""),
    ("f_m_note", "Result", ""),
    ("f_m_accuracy", "Accuracy", ""),
    ("f_m_distance", "Minimum distance", ""),
    ("f_m_dx", "Distance along X", ""),
    ("f_m_dy", "Distance along Y", ""),
    ("f_m_dz", "Distance along Z", ""),
    ("f_m_point_1", "Closest point on first", ""),
    ("f_m_point_2", "Closest point on second", ""),
    ("f_m_angle", "Angle", ""),
    ("f_m_coordinates", "Coordinates", ""),
    ("f_m_length", "Length", ""),
    ("f_m_start", "Start point", ""),
    ("f_m_end", "End point", ""),
    ("f_m_radius", "Radius", ""),
    ("f_m_diameter", "Diameter", ""),
    ("f_m_arc_angle", "Arc angle", ""),
    ("f_m_semi_major", "Semi-major axis", ""),
    ("f_m_semi_minor", "Semi-minor axis", ""),
    ("f_m_center", "Center", ""),
    ("f_m_direction", "Direction", ""),
    ("f_m_axis", "Axis direction", ""),
    ("f_m_axis_point", "Point on axis", ""),
    ("f_m_half_angle", "Half angle", ""),
    ("f_m_apex", "Apex", ""),
    ("f_m_major_radius", "Major radius", ""),
    ("f_m_minor_radius", "Minor radius", ""),
    ("f_m_normal", "Normal", ""),
    ("f_m_origin", "Origin", ""),
    ("f_m_area", "Area", ""),
    ("f_m_perimeter", "Perimeter", ""),
    ("f_m_area_center", "Center of area", ""),
    ("f_m_volume", "Volume", ""),
    ("f_m_surface_area", "Surface area", ""),
    ("f_m_cavity_area", "Cavity area", "Boşluk alanı"),
    ("f_m_cog", "Center of gravity", ""),
    ("m_kind_vertex", "Point", ""),
    ("m_kind_line", "Line", ""),
    ("m_kind_circle", "Circle", ""),
    ("m_kind_arc", "Arc", ""),
    ("m_kind_ellipse", "Ellipse", ""),
    ("m_kind_curve", "Intersection curve", ""),
    ("m_kind_plane", "Plane", ""),
    ("m_kind_cylinder", "Cylindrical face", ""),
    ("m_kind_cone", "Conical face", ""),
    ("m_kind_sphere", "Spherical face", ""),
    ("m_kind_torus", "Toroidal face", ""),
    ("m_kind_spline", "Spline", "Eğri"),
    ("m_kind_bspline", "Spline curve", ""),
    ("m_kind_sweep", "Swept fillet face", ""),
    ("m_kind_nurbs", "Free-form face", "Serbest biçimli yüz"),
    (
        "m_kind_extrusion",
        "Extruded spline face",
        "Çekilmiş eğri yüzeyi",
    ),
    ("m_kind_body", "Body", ""),
    // Results that are not solids (G2).
    ("m_kind_sheet", "Surface", "Yüzey"),
    ("m_kind_wire", "Curve", "Eğri"),
    ("m_kind_points", "Points", "Noktalar"),
    ("f_m_boundary_length", "Boundary length", "Sınır uzunluğu"),
    ("f_m_center_of_area", "Center of area", "Alan merkezi"),
    (
        "m_no_volume_sheet",
        "None: a surface encloses no volume",
        "Yok: yüzey bir hacim çevrelemez",
    ),
    (
        "m_no_volume_wire",
        "None: curves and points enclose no volume",
        "Yok: eğri ve noktalar bir hacim çevrelemez",
    ),
    ("m_exact", "Exact", ""),
    (
        "m_numeric",
        "Numeric: integrated on the exact geometry, relative error below 1e-9 (~)",
        "",
    ),
    ("m_select_two", "Select two elements", ""),
    ("m_select_one", "Select an element", ""),
    ("m_not_available", "Not available for this pair", ""),
    ("m_not_available_item", "Not available for this element", ""),
    ("m_intersect", "They touch or cross: distance 0", ""),
    // Keep measure (measure.md).
    ("f_m_keep", "Keep measure", "Ölçümü sakla"),
    (
        "err_measure_lost",
        "A measured element no longer exists",
        "Ölçülen bir öğe artık yok",
    ),
    (
        "err_measure_keep_empty",
        "Select what to measure before keeping the measure",
        "Ölçümü saklamadan önce ölçülecek öğeyi seçin",
    ),
    (
        "err_measure_keep_ref",
        "This element cannot be kept in a measure",
        "Bu öğe bir ölçümde saklanamaz",
    ),
    // The selection modes of Measure Between (measure.md).
    ("f_m_selection_1", "Selection 1 mode", "Seçim 1 kipi"),
    ("f_m_selection_2", "Selection 2 mode", "Seçim 2 kipi"),
    ("m_sel_center", "Center", ""),
    ("m_sel_middle", "Middle of the edge", ""),
    ("f_m_reach", "Distance", ""),
    ("f_m_chain", "Chain: go on from the second element", ""),
    ("f_m_chain_total", "Sum of the chain", ""),
    ("m_reach_least", "Minimum", ""),
    ("m_reach_greatest", "Maximum", ""),
    ("f_m_axes", "Values in axis system", ""),
    ("f_m_after", "Read by formulas after", ""),
    ("m_after_feature", "Feature", ""),
    ("f_m_distance_greatest", "Maximum distance", ""),
    ("f_m_far_point_1", "Farthest point on first", ""),
    ("f_m_far_point_2", "Farthest point on second", ""),
    ("f_m_size_x", "Size along X", ""),
    ("f_m_size_y", "Size along Y", ""),
    ("f_m_size_z", "Size along Z", ""),
    // Measure Item: the wall at the clicked place.
    ("f_m_wall", "Wall thickness here", ""),
    ("f_m_wall_ball", "Largest ball in the wall here", ""),
    (
        "f_m_wall_look",
        "Look for the thinnest wall of the face",
        "",
    ),
    ("f_m_wall_least", "Thinnest wall", ""),
    ("f_m_wall_least_at", "Thinnest at", ""),
    ("m_no_wall", "No face lies opposite", ""),
    // The area moments of a flat face.
    ("f_m_filled", "Area moments without the holes", ""),
    ("f_m_area_filled", "Area without the holes", ""),
    ("f_m_moment_1", "Largest second moment of area", ""),
    ("f_m_moment_axis_1", "About the axis along", ""),
    ("f_m_moment_2", "Smallest second moment of area", ""),
    ("f_m_moment_axis_2", "About the axis along", ""),
    ("f_m_moment_polar", "Polar second moment of area", ""),
    // What a curve, a face or a sheet is made of.
    ("f_m_radius_least", "Least radius", ""),
    ("f_m_radius_least_at", "Least radius at", ""),
    (
        "m_radius_to_a_point",
        "It bends ever more towards a point of the face",
        "",
    ),
    (
        "m_radius_unread",
        "Too many pieces to read here: see Curvature Analysis",
        "",
    ),
    ("f_m_degree", "Degree", ""),
    ("f_m_degree_u", "Degree along u", ""),
    ("f_m_degree_v", "Degree along v", ""),
    ("f_m_points", "Control points", ""),
    ("f_m_points_u", "Control points along u", ""),
    ("f_m_points_v", "Control points along v", ""),
    ("f_m_spans", "Spans", ""),
    ("f_m_spans_u", "Spans along u", ""),
    ("f_m_spans_v", "Spans along v", ""),
    ("f_m_weights", "Weighted points", ""),
    ("f_m_closed", "Closed", ""),
    ("f_m_closed_u", "Closed along u", ""),
    ("f_m_closed_v", "Closed along v", ""),
    ("f_m_trimmed", "Trimmed", ""),
    ("f_m_faces", "Faces", ""),
    ("f_m_points_all", "Control points of all faces", ""),
    (
        "m_no_greatest",
        "No maximum distance: an element has no bounds",
        "",
    ),
    (
        "m_inside",
        "One lies inside the other: the distance is to its faces",
        "",
    ),
    (
        "err_measure_axes_lost",
        "The axis system the measure is given in no longer exists",
        "",
    ),
    ("m_sel_any", "Any geometry", "Herhangi bir geometri"),
    (
        "m_sel_infinite",
        "Any geometry, infinite",
        "Herhangi bir geometri, sonsuz",
    ),
];
