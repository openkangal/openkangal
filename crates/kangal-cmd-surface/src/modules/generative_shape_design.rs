// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `generative_shape_design`: the surface tools of Surface
//! Design, in the SURFACE tab of the Part Design ribbon (the
//! SOLID / SURFACE tabs, ADR-0006): Extrude and Revolve
//! (docs/design/surface-extrude-revolve.md); the wireframe (Circle, Polyline,
//! Intersection, Projection) and the operations Boundary and Extract
//! (docs/design/wireframe.md); Join, Disassemble, Invert Orientation and the
//! transformations of surfaces and curves (docs/design/join.md). The SKETCH
//! and REFERENCE groups (Point, Line, Plane) are shared with the SOLID tab.

use crate::commands::surface_sweep::{ExtrudeCommand, RevolveCommand};
use crate::commands::wireframe::{Tool, WireCommand};
use crate::registry::{Cmd, Factory, FeatureHooks, Group, Place, Registrar};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("gsd_extrude")
            .on(PD)
            .create(|_| Box::new(ExtrudeCommand::default()))
            .order(1242),
    );
    r.command(
        Cmd::new("gsd_revolve")
            .on(PD)
            .create(|_| Box::new(RevolveCommand::default()))
            .order(1244),
    );
    r.group(Group {
        name: "tb_surfaces",
        place: Place::Ribbon(PD, "tab_surface"),
        order: 100,
        // Buttons over the limit of four large ones: the ones a
        // surface is mostly made with large, the analytic sheets, Fill,
        // the Offset family and Blend small beside them (module
        // gsd_surfaces adds Sweep, Fill, Form Finding and Multi-sections Surface, module
        // gsd_shape_ops the Offsets and Blend); none only in the menu.
        large: &[
            "gsd_extrude",
            "gsd_revolve",
            "gsd_sweep",
            "gsd_multi_sections",
        ],
        small: &[
            "gsd_sphere",
            "gsd_cylinder",
            "gsd_fill",
            "gsd_form_finding",
            "fam_gsd_offset",
            "gsd_blend",
        ],
    });
    r.item("tb_surfaces", 10, "gsd_extrude");
    r.item("tb_surfaces", 20, "gsd_revolve");
    // Sphere and Cylinder: analytic sheets.
    r.command(
        Cmd::new("gsd_sphere")
            .on(PD)
            .create(|_| Box::new(WireCommand::new(Tool::Sphere)))
            .order(1244),
    );
    r.command(
        Cmd::new("gsd_cylinder")
            .on(PD)
            .create(|_| Box::new(WireCommand::new(Tool::Cylinder)))
            .order(1244),
    );
    r.item("tb_surfaces", 30, "gsd_sphere");
    r.item("tb_surfaces", 40, "gsd_cylinder");
    // Wireframe and operations.
    let tools: [(u32, &str, Factory); 17] = [
        (1245, "gsd_circle", |_| {
            Box::new(WireCommand::new(Tool::Circle))
        }),
        (1246, "gsd_polyline", |_| {
            Box::new(WireCommand::new(Tool::Polyline))
        }),
        // Free-form curves.
        (1246, "gsd_spline", |_| {
            Box::new(WireCommand::new(Tool::Spline))
        }),
        (1246, "gsd_helix", |_| {
            Box::new(WireCommand::new(Tool::Helix))
        }),
        // Parallel Curve: an offset of a curve on its support.
        (1246, "gsd_parallel", |_| {
            Box::new(WireCommand::new(Tool::Parallel))
        }),
        (1247, "gsd_intersection", |_| {
            Box::new(WireCommand::new(Tool::Intersection))
        }),
        (1248, "gsd_projection", |_| {
            Box::new(WireCommand::new(Tool::Projection))
        }),
        (1249, "gsd_boundary", |_| {
            Box::new(WireCommand::new(Tool::Boundary))
        }),
        (1249, "gsd_extract", |_| {
            Box::new(WireCommand::new(Tool::Extract))
        }),
        // Operations.
        (1249, "gsd_join", |_| Box::new(WireCommand::new(Tool::Join))),
        // Healing (S4).
        (1249, "gsd_healing", |_| {
            Box::new(crate::commands::healing::HealingCommand::new())
        }),
        (1249, "gsd_disassemble", |_| {
            Box::new(WireCommand::new(Tool::Disassemble))
        }),
        (1249, "gsd_invert", |_| {
            Box::new(WireCommand::new(Tool::Invert))
        }),
        (1249, "gsd_translate", |_| {
            Box::new(WireCommand::new(Tool::Translate))
        }),
        (1249, "gsd_rotate", |_| {
            Box::new(WireCommand::new(Tool::Rotate))
        }),
        (1249, "gsd_symmetry", |_| {
            Box::new(WireCommand::new(Tool::Symmetry))
        }),
        (1249, "gsd_scaling", |_| {
            Box::new(WireCommand::new(Tool::Scaling))
        }),
    ];
    for (order, id, factory) in tools {
        r.command(Cmd::new(id).on(PD).create(factory).order(order));
    }
    r.share_group(PD, "tab_surface", "tb_sketcher", 10);
    r.share_group(PD, "tab_surface", "tb_reference", 20);
    r.group(Group {
        name: "tb_wireframe",
        place: Place::Ribbon(PD, "tab_surface"),
        order: 50,
        // Seven tools over the limit of four large buttons: the S1b
        // curves large, the set and the free-form curves (the curve tools:
        // Spline, Helix) small beside them.
        large: &[
            "gsd_circle",
            "gsd_polyline",
            "gsd_intersection",
            "gsd_projection",
        ],
        // The second wireframe set (module gsd_wire_ops) adds its families
        // here: curve offsets, Combine-Reflect Line, the curves taken from a
        // surface or a curve and the extremum points.
        small: &[
            "insert_geometrical_set",
            "fam_gsd_curves",
            "fam_gsd_curve_offsets",
            "fam_gsd_combine",
            "fam_gsd_derived",
            "fam_gsd_extremum",
        ],
    });
    // A set to hold the wireframe, on this tab too.
    r.item("tb_wireframe", 5, "insert_geometrical_set");
    r.item("tb_wireframe", 10, "gsd_circle");
    r.item("tb_wireframe", 20, "gsd_polyline");
    r.item("tb_wireframe", 22, "gsd_spline");
    r.item("tb_wireframe", 24, "gsd_helix");
    r.item("tb_wireframe", 26, "gsd_parallel");
    r.item("tb_wireframe", 30, "gsd_intersection");
    r.item("tb_wireframe", 40, "gsd_projection");
    r.group(Group {
        name: "tb_gsd_operations",
        place: Place::Ribbon(PD, "tab_surface"),
        order: 150,
        large: &[],
        // Extrapolate (module gsd_shape_ops) beside the families.
        small: &["gsd_shape_fillet", "gsd_extrapolate"],
    });
    // The operations: Join-Healing, Extracts, Transformations,
    // Invert Orientation; each family one button.
    r.item("tb_gsd_operations", 10, "gsd_join");
    r.item("tb_gsd_operations", 11, "gsd_healing");
    r.item("tb_gsd_operations", 12, "gsd_disassemble");
    r.item("tb_gsd_operations", 20, "gsd_boundary");
    r.item("tb_gsd_operations", 21, "gsd_extract");
    r.item("tb_gsd_operations", 30, "gsd_translate");
    r.item("tb_gsd_operations", 31, "gsd_rotate");
    r.item("tb_gsd_operations", 32, "gsd_symmetry");
    r.item("tb_gsd_operations", 33, "gsd_scaling");
    r.item("tb_gsd_operations", 40, "gsd_invert");
    r.family(
        "tb_wireframe",
        Family {
            name: "fam_gsd_curves",
            // The Spline family (Spline, Helix, Spiral, Spine); Parallel
            // Curve heads the curve offsets (module gsd_wire_ops).
            commands: &[
                "gsd_spline",
                "gsd_table_curve",
                "gsd_helix",
                "gsd_spiral",
                "gsd_spine",
            ],
        },
    );
    r.family(
        "tb_gsd_operations",
        Family {
            name: "fam_gsd_join",
            commands: &["gsd_join", "gsd_healing", "gsd_disassemble"],
        },
    );
    r.family(
        "tb_gsd_operations",
        Family {
            name: "fam_gsd_extracts",
            commands: &["gsd_boundary", "gsd_extract", "gsd_near"],
        },
    );
    r.family(
        "tb_gsd_operations",
        Family {
            name: "fam_gsd_transform",
            commands: &["gsd_translate", "gsd_rotate", "gsd_symmetry", "gsd_scaling"],
        },
    );
    for (kind, command) in [
        ("Circle", "gsd_circle"),
        ("Polyline", "gsd_polyline"),
        ("Sphere", "gsd_sphere"),
        ("Helix", "gsd_helix"),
        ("Spline", "gsd_spline"),
        ("Parallel", "gsd_parallel"),
        ("Cylinder", "gsd_cylinder"),
        ("Intersection", "gsd_intersection"),
        ("Projection", "gsd_projection"),
        ("Boundary", "gsd_boundary"),
        ("Join", "gsd_join"),
        ("Healing", "gsd_healing"),
        ("Invert", "gsd_invert"),
        ("Disassemble", "gsd_disassemble"),
        // The tree shows the icon of the motion (tree_icons.rs).
        ("Moved", "gsd_translate"),
    ] {
        r.feature(FeatureHooks {
            kind,
            command: Some(command),
            tree_icon: command,
        });
    }
    r.feature(FeatureHooks {
        kind: "SurfaceExtrude",
        command: Some("gsd_extrude"),
        tree_icon: "gsd_extrude",
    });
    r.feature(FeatureHooks {
        kind: "SurfaceRevolve",
        command: Some("gsd_revolve"),
        tree_icon: "gsd_revolve",
    });
    r.help(crate::help::generative_shape_design::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`.
const TEXT: &[(&str, &str, &str)] = &[
    ("tab_solid", "SOLID", "KATI"),
    ("tab_surface", "SURFACE", "YÜZEY"),
    (
        "wb_generative_shape_design",
        "Surface Design",
        "Surface Design",
    ),
    ("tb_surfaces", "SURFACES", "YÜZEYLER"),
    ("gsd_extrude", "Extrude", "Ekstrüzyon"),
    (
        "gsd_extrude_title",
        "Extruded Surface Definition",
        "Ekstrüzyon Yüzeyi Tanımı",
    ),
    ("gsd_revolve", "Revolve", "Döndür"),
    (
        "gsd_revolve_title",
        "Revolution Surface Definition",
        "Dönel Yüzey Tanımı",
    ),
    ("f_gsd_direction", "Direction", "Yön"),
    ("f_gsd_limit1", "Limit 1", "Sınır 1"),
    ("f_gsd_limit2", "Limit 2", "Sınır 2"),
    ("f_gsd_state", "Note", "Not"),
    (
        "prompt_gsd_profile",
        "Select the profile: a sketch, open or closed, or curves and edges",
        "Profili seçin: açık veya kapalı bir eskiz, ya da eğriler ve kenarlar",
    ),
    (
        "prompt_gsd_along",
        "Select the direction: a line, an edge, a plane or an axis",
        "",
    ),
    (
        "prompt_gsd_direction",
        "Select the direction: a line, an edge, a plane or an axis (empty: the sketch normal)",
        "Yönü seçin: bir doğru, kenar, düzlem veya eksen (boş: eskiz normali)",
    ),
    (
        "prompt_gsd_extrude_define",
        "Set the limits and press OK",
        "Sınırları girin ve Tamam'a basın",
    ),
    (
        "prompt_gsd_revolve_define",
        "Set the angles and press OK",
        "Açıları girin ve Tamam'a basın",
    ),
    (
        "err_gsd_no_curves",
        "The sketch has no curve to make a surface of",
        "Eskizde yüzey yapılacak eğri yok",
    ),
    (
        "err_gsd_branch",
        "The profile branches: three or more curves meet at one point",
        "Profil dallanıyor: üç veya daha fazla eğri bir noktada birleşiyor",
    ),
    (
        "err_gsd_extrude_limits",
        "Limit 1 and Limit 2 together give no length",
        "Sınır 1 ve Sınır 2 birlikte bir uzunluk vermiyor",
    ),
    (
        "err_gsd_dir_in_plane",
        "The direction lies in the plane of the profile",
        "Yön eskiz düzleminde",
    ),
    (
        "err_gsd_revolve_touches_axis",
        "The profile touches the axis between two curves",
        "Profil iki eğri arasında eksene değiyor",
    ),
    (
        "f_gsd_single_curves",
        "Pick single curves of a sketch",
        "Pick single curves of a sketch",
    ),
    (
        "err_gsd_box_curve",
        "This box takes a curve: a sketch, an edge or a wireframe curve",
        "This box takes a curve: a sketch, an edge or a wireframe curve",
    ),
    (
        "err_gsd_box_surface",
        "This box takes a surface, a face or a plane",
        "This box takes a surface, a face or a plane",
    ),
    (
        "err_gsd_box_point_curve",
        "This box takes a point, a vertex or a curve",
        "This box takes a point, a vertex or a curve",
    ),
    (
        "err_gsd_box_point",
        "This box takes a point or a vertex",
        "This box takes a point or a vertex",
    ),
    (
        "err_gsd_box_law",
        "This box takes a Law",
        "This box takes a Law",
    ),
    (
        "err_gsd_profile_curve",
        "The Profile box takes curves: a sketch, a curve of one, an edge or a wireframe curve",
        "The Profile box takes curves: a sketch, a curve of one, an edge or a wireframe curve",
    ),
    (
        "err_gsd_curve_direction",
        "The curves lie in no plane: select a Direction",
        "The curves lie in no plane: select a Direction",
    ),
    (
        "err_gsd_curves_branch",
        "Three or more curves meet at one point, at an end of curve",
        "Three or more curves meet at one point, at an end of curve",
    ),
    (
        "err_gsd_curve_along",
        "A curve runs along the direction or round the axis somewhere, the surface would fold there: curve",
        "A curve runs along the direction or round the axis somewhere, the surface would fold there: curve",
    ),
    (
        "err_gsd_curve_meets_axis",
        "A curve meets the axis: curve",
        "A curve meets the axis: curve",
    ),
    (
        "err_gsd_failed",
        "The surface could not be built",
        "Yüzey oluşturulamadı",
    ),
    // Helix and Spline.
    ("gsd_helix", "Helix", "Helis"),
    ("gsd_helix_title", "Helix Curve Definition", "Helis Eğrisi Tanımı"),
    ("gsd_spline", "Spline", "Spline"),
    ("gsd_spline_title", "Spline Definition", "Spline Tanımı"),
    ("f_gsd_starting_point", "Starting Point", "Başlangıç noktası"),
    ("f_gsd_axis", "Axis", "Eksen"),
    ("f_gsd_pitch", "Pitch", "Hatve"),
    ("f_gsd_height", "Height", "Yükseklik"),
    ("f_gsd_clockwise", "Clockwise", "Saat yönünde"),
    ("f_gsd_starting_angle", "Starting angle", "Başlangıç açısı"),
    ("f_gsd_taper", "Taper angle", "Koniklik açısı"),
    ("f_gsd_inward", "Inward", "İçe doğru"),
    ("f_gsd_start_tangent", "Start tangent", "Başlangıç teğeti"),
    ("f_gsd_end_tangent", "End tangent", "Bitiş teğeti"),
    ("f_gsd_close_spline", "Close Spline", "Spline'ı kapat"),
    (
        "err_gsd_helix_axis",
        "The axis must be a line, a straight edge or an axis",
        "Eksen bir doğru, düz bir kenar veya bir eksen olmalı",
    ),
    (
        "err_gsd_helix_pitch",
        "The pitch must be larger than zero",
        "Hatve sıfırdan büyük olmalı",
    ),
    (
        "err_gsd_helix_height",
        "The height must be larger than zero",
        "Yükseklik sıfırdan büyük olmalı",
    ),
    (
        "err_gsd_helix_taper",
        "The taper angle must lie between 0° and 90° and leave a radius above zero",
        "Koniklik açısı 0° ile 90° arasında olmalı ve yarıçapı sıfırın üstünde bırakmalı",
    ),
    (
        "err_gsd_helix_on_axis",
        "The starting point lies on the axis",
        "Başlangıç noktası eksen üzerinde",
    ),
    (
        "err_gsd_spline_points",
        "A spline needs two points, a closed spline three",
        "Bir spline iki nokta, kapalı bir spline üç nokta ister",
    ),
    (
        "err_gsd_spline_coincident",
        "Two points in a row coincide",
        "Ardışık iki nokta çakışıyor",
    ),
    // Helix types, the S law, Spline tangents at inner points.
    ("f_gsd_helix_type", "Type", "Tip"),
    (
        "opt_helix_height_pitch",
        "Height and Pitch",
        "Yükseklik ve Hatve",
    ),
    (
        "opt_helix_pitch_revolutions",
        "Pitch and Revolution",
        "Hatve ve Tur",
    ),
    (
        "opt_helix_height_revolutions",
        "Height and Revolution",
        "Yükseklik ve Tur",
    ),
    ("f_gsd_revolutions", "Revolutions", "Tur sayısı"),
    ("f_gsd_s_law", "S type pitch law", "S tipi hatve kanunu"),
    ("f_gsd_end_pitch", "End pitch", "Bitiş hatvesi"),
    (
        "err_gsd_helix_revolutions",
        "The revolutions must be larger than zero",
        "Tur sayısı sıfırdan büyük olmalı",
    ),
    ("f_gsd_tangent_point", "Tangent at point", "Teğetin noktası"),
    ("f_gsd_point_tangent", "Tangent there", "O noktadaki teğet"),
    // Parallel Curve.
    ("gsd_parallel", "Parallel Curve", "Paralel Eğri"),
    (
        "gsd_parallel_title",
        "Parallel Curve Definition",
        "Paralel Eğri Tanımı",
    ),
    ("f_gsd_curve", "Curve", "Eğri"),
    ("f_gsd_offset", "Constant", "Sabit"),
    ("f_gsd_parallel_mode", "Parallel mode", "Paralel modu"),
    ("opt_parallel_euclidean", "Euclidean", "Öklid"),
    ("opt_parallel_geodesic", "Geodesic", "Jeodezik"),
    ("f_gsd_reverse", "Reverse Direction", "Yönü ters çevir"),
    (
        "err_gsd_parallel_curve",
        "The curve must be a curve: a wire, an edge or a sketch",
        "Eğri bir eğri olmalı: bir tel, bir kenar veya bir eskiz",
    ),
    (
        "err_gsd_parallel_support",
        "The support must be a plane, a face or a surface",
        "The support must be a plane, a face or a surface",
    ),
    (
        "err_gsd_parallel_chain",
        "The curve's pieces do not follow each other",
        "Eğrinin parçaları birbirini izlemiyor",
    ),
    (
        "err_gsd_parallel_off_support",
        "The curve does not lie on the support",
        "Eğri destek üzerinde değil",
    ),
    (
        "err_gsd_parallel_too_far",
        "The distance is too large on that side: it leaves the support, or an arc of the curve is smaller",
        "The distance is too large on that side: it leaves the support, or an arc of the curve is smaller",
    ),
    (
        "err_gsd_parallel_corner",
        "Inside a corner the offsets do not meet within the pieces: the distance is too large there",
        "Bir köşenin içinde ötelemeler parçalar içinde buluşmuyor: mesafe orada çok büyük",
    ),
    (
        "err_gsd_parallel_distance",
        "The offset must not be zero",
        "Öteleme sıfır olmamalı",
    ),
    // Sphere and Cylinder.
    ("gsd_sphere", "Sphere", "Küre"),
    (
        "gsd_sphere_title",
        "Sphere Surface Definition",
        "Küre Yüzeyi Tanımı",
    ),
    ("gsd_cylinder", "Cylinder", "Silindir"),
    (
        "gsd_cylinder_title",
        "Cylinder Surface Definition",
        "Silindir Yüzeyi Tanımı",
    ),
    (
        "f_gsd_parallel_start",
        "Parallel start angle",
        "Paralel başlangıç açısı",
    ),
    ("f_gsd_parallel_end", "Parallel end angle", "Paralel bitiş açısı"),
    (
        "f_gsd_meridian_start",
        "Meridian start angle",
        "Meridyen başlangıç açısı",
    ),
    (
        "f_gsd_meridian_end",
        "Meridian end angle",
        "Meridyen bitiş açısı",
    ),
    (
        "f_gsd_whole_sphere",
        "Create the whole sphere",
        "Tam küre oluştur",
    ),
    ("f_gsd_axis_system", "Axis System", "Eksen Sistemi"),
    (
        "prompt_gsd_axis_system",
        "Select an axis system for the sphere's axis (empty: the absolute one)",
        "Kürenin ekseni için bir eksen sistemi seçin (boş: mutlak eksen sistemi)",
    ),
    (
        "err_gsd_axis_system",
        "The axis system must be an Axis System, or a part of one",
        "Eksen sistemi bir Eksen Sistemi veya onun bir parçası olmalı",
    ),
    ("f_gsd_length1", "Length 1", "Uzunluk 1"),
    ("f_gsd_length2", "Length 2", "Uzunluk 2"),
    ("f_gsd_mirrored", "Mirrored extent", "Simetrik uzanım"),
    (
        "err_gsd_radius",
        "The radius must be larger than zero",
        "Yarıçap sıfırdan büyük olmalı",
    ),
    (
        "err_gsd_sphere_parallels",
        "The parallel angles must lie between -90° and 90°, the start below the end",
        "Paralel açıları -90° ile 90° arasında olmalı, başlangıç bitişten küçük",
    ),
    (
        "err_gsd_sphere_meridians",
        "The meridian end angle must be above the start, at most 360° from it",
        "Meridyen bitiş açısı başlangıçtan büyük, en çok 360° uzakta olmalı",
    ),
    (
        "err_gsd_cylinder_length",
        "The two lengths together must be larger than zero",
        "İki uzunluğun toplamı sıfırdan büyük olmalı",
    ),
    // Wireframe and operations.
    ("tb_wireframe", "WIREFRAME", "TEL KAFES"),
    ("tb_gsd_operations", "OPERATIONS", "İŞLEMLER"),
    ("gsd_circle", "Circle", "Çember"),
    ("gsd_circle_title", "Circle Definition", "Çember Tanımı"),
    ("gsd_polyline", "Polyline", "Çoklu Çizgi"),
    (
        "gsd_polyline_title",
        "Polyline Definition",
        "Çoklu Çizgi Tanımı",
    ),
    ("gsd_intersection", "Intersection", "Kesişim"),
    (
        "gsd_intersection_title",
        "Intersection Definition",
        "Kesişim Tanımı",
    ),
    ("gsd_projection", "Projection", "İzdüşüm"),
    (
        "gsd_projection_title",
        "Projection Definition",
        "İzdüşüm Tanımı",
    ),
    ("gsd_boundary", "Boundary", "Sınır"),
    ("gsd_boundary_title", "Boundary Definition", "Sınır Tanımı"),
    ("gsd_extract", "Extract", "Ayıkla"),
    ("gsd_extract_title", "Extract Definition", "Ayıklama Tanımı"),
    ("f_gsd_circle_type", "Circle type", "Çember tipi"),
    (
        "opt_circle_center_radius",
        "Center and radius",
        "Merkez ve yarıçap",
    ),
    (
        "opt_circle_center_point",
        "Center and point",
        "Merkez ve nokta",
    ),
    ("opt_circle_three_points", "Three points", "Üç nokta"),
    ("f_gsd_center", "Center", "Merkez"),
    ("f_gsd_support", "Support", "Destek"),
    ("f_gsd_point", "Point", "Nokta"),
    ("f_gsd_point1", "Point 1", "Nokta 1"),
    ("f_gsd_point2", "Point 2", "Nokta 2"),
    ("f_gsd_point3", "Point 3", "Nokta 3"),
    ("f_gsd_radius", "Radius", "Yarıçap"),
    ("f_gsd_whole", "Whole circle", "Tam çember"),
    ("f_gsd_start", "Start", "Başlangıç"),
    ("f_gsd_end", "End", "Bitiş"),
    ("f_gsd_points", "Points", "Noktalar"),
    ("f_gsd_closed", "Close polyline", "Çoklu çizgiyi kapat"),
    ("f_gsd_first", "First element", "Birinci eleman"),
    ("f_gsd_second", "Second element", "İkinci eleman"),
    ("f_gsd_project_type", "Projection type", "İzdüşüm tipi"),
    ("opt_project_normal", "Normal", "Dik"),
    ("opt_project_along", "Along a direction", "Bir yön boyunca"),
    ("f_gsd_projected", "Projected", "İzdüşürülen"),
    ("f_gsd_from", "Surface edge", "Yüzey kenarı"),
    (
        "f_gsd_elements",
        "Elements to extract",
        "Ayıklanacak elemanlar",
    ),
    ("f_gsd_propagation", "Propagation type", "Yayılma tipi"),
    ("opt_prop_complete", "Complete boundary", "Tam sınır"),
    ("opt_prop_point", "Point continuity", "Nokta sürekliliği"),
    (
        "opt_prop_tangent",
        "Tangent continuity",
        "Teğet sürekliliği",
    ),
    ("opt_prop_none", "No propagation", "Yayılma yok"),
    (
        "prompt_gsd_point",
        "Select a point: a vertex, a reference point or a sketch point",
        "Bir nokta seçin: bir köşe, referans noktası veya eskiz noktası",
    ),
    (
        "prompt_gsd_points",
        "Select the points in order (a point again takes it out)",
        "Noktaları sırayla seçin (tekrar seçilen nokta çıkarılır)",
    ),
    (
        "prompt_gsd_support",
        "Select the support: a plane or a planar face",
        "Desteği seçin: bir düzlem veya düzlemsel yüz",
    ),
    (
        "prompt_gsd_subs",
        "Select faces, edges or vertices of one result (again takes one out)",
        "Tek bir sonucun yüzlerini, kenarlarını veya köşelerini seçin (tekrar seçilen çıkarılır)",
    ),
    (
        "prompt_gsd_projected",
        "Select the points or curves to project (again takes one out)",
        "İzdüşürülecek noktaları veya eğrileri seçin (tekrar seçilen çıkarılır)",
    ),
    (
        "prompt_gsd_element",
        "Select an element: a surface, a face, a plane, a curve or an edge",
        "Bir eleman seçin: bir yüzey, yüz, düzlem, eğri veya kenar",
    ),
    (
        "err_gsd_missing",
        "Fill in the selection boxes",
        "Seçim kutularını doldurun",
    ),
    (
        "err_gsd_input",
        "An element has no geometry this tool can use",
        "Bir elemanın bu aracın kullanabileceği geometrisi yok",
    ),
    (
        "err_gsd_no_result",
        "The result is empty: the elements do not meet, or nothing falls on the support",
        "Sonuç boş: elemanlar kesişmiyor veya desteğe hiçbir şey düşmüyor",
    ),
    (
        "err_gsd_circle_center",
        "The circle needs a center",
        "Çemberin bir merkezi olmalı",
    ),
    (
        "err_gsd_circle_support",
        "The circle needs a support plane",
        "Çemberin bir destek düzlemi olmalı",
    ),
    (
        "err_gsd_circle_point",
        "The circle needs a point to pass through",
        "Çemberin geçeceği bir nokta olmalı",
    ),
    (
        "err_gsd_circle_points",
        "The circle needs three points",
        "Çemberin üç noktası olmalı",
    ),
    (
        "err_gsd_circle_radius",
        "The radius is zero: the point is on the center's normal",
        "Yarıçap sıfır: nokta merkezin normalinde",
    ),
    (
        "err_gsd_circle_line",
        "The three points are on one line",
        "Üç nokta bir doğru üzerinde",
    ),
    (
        "err_gsd_circle_angles",
        "The start and end angles give no arc",
        "Başlangıç ve bitiş açıları bir yay vermiyor",
    ),
    (
        "err_gsd_polyline_points",
        "A polyline needs two points or more",
        "Çoklu çizgi için en az iki nokta gerekir",
    ),
    (
        "err_gsd_polyline_radius",
        "The radius does not fit at point",
        "Yarıçap şu noktaya sığmıyor:",
    ),
    (
        "err_gsd_polyline_coincide",
        "A point is on the point before it: point",
        "Bir nokta bir öncekinin üzerinde: nokta",
    ),
    (
        "err_gsd_isect_surface",
        "The elements lie in each other: their intersection is a surface",
        "Elemanlar birbirinin içinde: kesişimleri bir yüzey",
    ),
    (
        "err_gsd_isect_unbounded",
        "Two planes meet in an endless line: intersect a surface with a plane",
        "İki düzlem sonsuz bir doğruda kesişir: bir yüzeyi bir düzlemle kesiştirin",
    ),
    (
        "err_gsd_isect_mesh",
        "A mesh can be cut by a plane or a planar face only",
        "A mesh can be cut by a plane or a planar face only",
    ),
    (
        "err_gsd_isect_kinds",
        "Intersect two surfaces, or a curve with a surface",
        "İki yüzeyi veya bir eğriyi bir yüzeyle kesiştirin",
    ),
    (
        "err_gsd_project_none",
        "Select what to project",
        "İzdüşürülecek elemanı seçin",
    ),
    (
        "err_gsd_project_support",
        "The support must be a surface, a face or a plane",
        "Destek bir yüzey, yüz veya düzlem olmalı",
    ),
    (
        "err_gsd_project_mixed",
        "Project points or curves, not both, and no surfaces",
        "Nokta veya eğri izdüşürün, ikisini birden değil, yüzey de değil",
    ),
    (
        "err_gsd_boundary_input",
        "Select a surface or one of its edges",
        "Bir yüzey veya kenarlarından birini seçin",
    ),
    (
        "err_gsd_boundary_none",
        "The surface is closed: it has no boundary",
        "Yüzey kapalı: sınırı yok",
    ),
    (
        "err_gsd_boundary_not_free",
        "The edge is not on the boundary of the surface",
        "Kenar yüzeyin sınırında değil",
    ),
    // Operations.
    ("fam_gsd_join", "Join-Healing", "Birleştir-Onar"),
    ("fam_gsd_curves", "Curves", "Eğriler"),
    ("fam_gsd_extracts", "Extracts", "Ayıklamalar"),
    ("fam_gsd_transform", "Transformations", "Dönüşümler"),
    ("gsd_join", "Join", "Birleştir"),
    ("gsd_join_title", "Join Definition", "Birleştirme Tanımı"),
    ("gsd_healing", "Healing", "Onarma"),
    ("gsd_healing_title", "Healing Definition", "Onarma Tanımı"),
    (
        "f_gsd_heal_elements",
        "Elements to heal",
        "Onarılacak elemanlar",
    ),
    (
        "prompt_gsd_heal",
        "Select the surfaces to heal",
        "Onarılacak yüzeyleri seçin",
    ),
    (
        "err_gsd_heal_input",
        "Healing takes surfaces only",
        "Onarma yalnızca yüzey alır",
    ),
    (
        "err_gsd_heal_refit",
        "A face cannot be rebuilt through its moved edges: Fill cannot fill its outline",
        "A face cannot be rebuilt through its moved edges: Fill cannot fill its outline",
    ),
    (
        "err_gsd_heal_failed",
        "The gap cannot be healed within the merging distance: a face would move",
        "Boşluk birleştirme mesafesi içinde onarılamıyor: bir yüz kayacak",
    ),
    ("f_gsd_heal_continuity", "Continuity", "Continuity"),
    ("f_gsd_heal_angle", "Tangency angle", "Tangency angle"),
    ("f_gsd_heal_distance", "Distance objective", "Distance objective"),
    ("f_gsd_heal_partial", "Gaps along part of an edge", "Gaps along part of an edge"),
    ("f_gsd_heal_objective", "Tangency objective", "Tangency objective"),
    ("f_gsd_heal_sharp", "Edges to keep sharp", "Edges to keep sharp"),
    ("f_gsd_heal_frozen", "Frozen elements", "Frozen elements"),
    ("f_gsd_heal_closed", "Gaps closed", "Gaps closed"),
    ("f_gsd_heal_widest", "Widest gap closed", "Widest gap closed"),
    ("f_gsd_heal_open", "Edges left apart", "Edges left apart"),
    ("f_gsd_heal_moved", "Largest move", "Largest move"),
    ("f_gsd_heal_smoothed", "Edges made tangent", "Edges made tangent"),
    ("f_gsd_heal_left", "Edges not made tangent", "Edges not made tangent"),
    ("f_gsd_heal_kept", "Edges left sharp", "Edges left sharp"),
    ("f_gsd_heal_clean", "Leave out doubled faces and slivers", ""),
    ("f_gsd_heal_pieces", "Pieces as they are", ""),
    ("f_gsd_heal_volume", "Volume inside", ""),
    ("f_gsd_heal_faults", "Faults", ""),
    ("f_gsd_heal_offered", "Distance that closes the gaps", ""),
    ("f_gsd_heal_take", "Take this distance", ""),
    ("fault_doubled", "A face lies on another one (leave it out)", ""),
    ("fault_turned", "Turned to the other side (sewing turns them)", ""),
    ("fault_third_face", "More than two faces at an edge (take one out)", ""),
    ("fault_one_sided", "Faces that cannot all look to one side", ""),
    ("fault_gap", "Gap (a wider merging distance closes it)", ""),
    ("fault_off_face", "Edge off its face", ""),
    ("fault_tiny_face", "Sliver (leave it out)", ""),
    ("fault_tiny_edge", "Tiny edge", ""),
    ("fault_open", "Opening (Fill closes it)", ""),
    ("prompt_gsd_heal_sharp", "Select edges of the elements to keep sharp (optional)", "Select edges of the elements to keep sharp (optional)"),
    ("prompt_gsd_heal_frozen", "Select elements that must not move (optional)", "Select elements that must not move (optional)"),
    ("err_gsd_heal_sharp", "An edge to keep sharp is not an edge of the elements", "An edge to keep sharp is not an edge of the elements"),
    ("err_gsd_heal_frozen", "A frozen element must be one of the elements to heal", "A frozen element must be one of the elements to heal"),
    ("err_gsd_heal_frozen_moves", "A frozen element would have to move: freeze fewer elements", "A frozen element would have to move: freeze fewer elements"),
    ("gsd_disassemble", "Disassemble", "Ayır"),
    ("gsd_disassemble_title", "Disassemble", "Ayır"),
    ("gsd_invert", "Invert Orientation", "Yönü Ters Çevir"),
    (
        "gsd_invert_title",
        "Invert Definition",
        "Ters Çevirme Tanımı",
    ),
    ("gsd_translate", "Translate", "Öteleme"),
    ("gsd_translate_title", "Translate Definition", "Öteleme Tanımı"),
    ("gsd_rotate", "Rotate", "Döndürme"),
    ("gsd_rotate_title", "Rotate Definition", "Döndürme Tanımı"),
    ("gsd_symmetry", "Symmetry", "Simetri"),
    ("gsd_symmetry_title", "Symmetry Definition", "Simetri Tanımı"),
    ("gsd_scaling", "Scaling", "Ölçekleme"),
    ("gsd_scaling_title", "Scaling Definition", "Ölçekleme Tanımı"),
    (
        "f_gsd_join_elements",
        "Elements to join",
        "Birleştirilecek elemanlar",
    ),
    ("f_gsd_connexity", "Check connexity", "Bağlantıyı denetle"),
    ("f_gsd_tangency", "Check tangency", "Teğetliği denetle"),
    ("f_gsd_merge", "Merging distance", "Birleştirme mesafesi"),
    ("f_gsd_simplify", "Simplify the result", "Sonucu sadeleştir"),
    ("f_gsd_list_mode", "List mode", "Liste kipi"),
    ("opt_list_standard", "Standard", "Standart"),
    ("opt_list_add", "Add mode", "Ekleme kipi"),
    ("opt_list_remove", "Remove mode", "Çıkarma kipi"),
    ("f_gsd_element", "Element", "Eleman"),
    ("f_gsd_hide_initial", "Hide initial element", "İlk elemanı gizle"),
    ("f_gsd_repeat", "Repeat object after OK", "Repeat object after OK"),
    ("f_gsd_corner", "Corner", "Corner"),
    ("f_gsd_corner_radius", "Corner radius", "Corner radius"),
    ("f_gsd_instances", "Instance(s)", "Instance(s)"),
    ("f_gsd_disassemble_mode", "Mode", "Kip"),
    ("opt_all_cells", "All cells", "Tüm hücreler"),
    ("opt_domains_only", "Domains only", "Yalnızca alanlar"),
    (
        "prompt_gsd_shape",
        "Select a surface or a curve",
        "Bir yüzey veya eğri seçin",
    ),
    (
        "prompt_gsd_shapes",
        "Select the surfaces or curves to join (again takes one out)",
        "Birleştirilecek yüzeyleri veya eğrileri seçin (tekrar seçilen çıkarılır)",
    ),
    (
        "prompt_gsd_moved",
        "Select the surfaces or curves to move, one result each (again takes one out), then the reference",
        "Taşınacak yüzeyleri veya eğrileri seçin, her biri ayrı sonuç (tekrar seçilen çıkarılır), sonra referansı",
    ),
    (
        "err_gsd_op_input",
        "Select a surface or a curve made in a geometrical set",
        "Geometrik kümede yapılmış bir yüzey veya eğri seçin",
    ),
    (
        "err_gsd_join_twice",
        "An element is selected twice",
        "Bir eleman iki kez seçildi",
    ),
    (
        "err_gsd_join_distance",
        "The merging distance must be above 0 and at most 0.1 mm",
        "Birleştirme mesafesi 0'dan büyük ve en çok 0,1 mm olmalı",
    ),
    (
        "err_gsd_join_mixed",
        "Join surfaces with surfaces and curves with curves",
        "Yüzeyleri yüzeylerle, eğrileri eğrilerle birleştirin",
    ),
    (
        "err_gsd_join_manifold",
        "More than two surfaces would meet at one edge",
        "Bir kenarda ikiden fazla yüzey buluşur",
    ),
    (
        "err_gsd_join_orientation",
        "The surfaces cannot be oriented alike",
        "Yüzeyler aynı yöne çevrilemiyor",
    ),
    (
        "err_gsd_join_inexact",
        "The elements are within the merging distance but do not meet exactly (use Healing): gap",
        "Elemanlar birleştirme mesafesi içinde ama tam buluşmuyor (Onarma kullanın): boşluk",
    ),
    (
        "err_gsd_join_gap",
        "The elements are not connected: gap",
        "Elemanlar bağlı değil: boşluk",
    ),
    (
        "err_gsd_join_tangency",
        "The elements are not tangent where they meet: angle",
        "Elemanlar buluştukları yerde teğet değil: açı",
    ),
    (
        "err_gsd_join_overlap",
        "Two curves lie on top of each other",
        "İki eğri üst üste",
    ),
    (
        "err_gsd_invert_curve",
        "Invert Orientation takes a surface or a curve",
        "Yönü Ters Çevir bir yüzey ya da eğri alır",
    ),
    (
        "err_gsd_disassemble_lost",
        "The element no longer has this piece",
        "Elemanın artık bu parçası yok",
    ),
];
