// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `gsd_surfaces`: the swept and filled surfaces of Surface
//! Design (docs/design/surfaces.md §4): Sweep, Multi-sections Surface and
//! Fill, in the SURFACES group of the SURFACE tab beside Extrude, Revolve,
//! Sphere and Cylinder; Shape Fillet among the
//! operations Develop and Curve Smooth among the curves.

use crate::commands::gsd_surface::{SurfaceCommand, SurfaceTool};
use crate::registry::{Cmd, Factory, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    let tools: [(u32, &str, Factory); 7] = [
        (1244, "gsd_sweep", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::Sweep))
        }),
        (1244, "gsd_fill", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::Fill))
        }),
        (1244, "gsd_multi_sections", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::MultiSections))
        }),
        (1245, "gsd_shape_fillet", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::Fillet))
        }),
        (1245, "gsd_edge_fillet", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::SkinEdges))
        }),
        (1246, "gsd_develop", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::Develop))
        }),
        (1247, "gsd_curve_smooth", |_| {
            Box::new(SurfaceCommand::new(SurfaceTool::Smooth))
        }),
    ];
    for (order, id, factory) in tools {
        r.command(Cmd::new(id).on(PD).create(factory).order(order));
    }
    // After Sphere and Cylinder.
    r.item("tb_surfaces", 50, "gsd_sweep");
    r.item("tb_surfaces", 60, "gsd_fill");
    r.item("tb_surfaces", 70, "gsd_multi_sections");
    r.item("tb_gsd_operations", 44, "gsd_shape_fillet");
    r.item("tb_gsd_operations", 44, "gsd_edge_fillet");
    r.item("tb_wireframe", 45, "gsd_develop");
    r.item("tb_wireframe", 45, "gsd_curve_smooth");
    for (kind, command) in [
        ("Sweep", "gsd_sweep"),
        ("MultiSectionsSurface", "gsd_multi_sections"),
        ("Fill", "gsd_fill"),
        ("SurfaceFillet", "gsd_shape_fillet"),
        ("SkinFillet", "gsd_edge_fillet"),
        ("Develop", "gsd_develop"),
        ("CurveSmooth", "gsd_curve_smooth"),
    ] {
        r.feature(FeatureHooks {
            kind,
            command: Some(command),
            tree_icon: command,
        });
    }
    r.help(crate::help::gsd_surfaces::ENTRIES);
    r.strings(TEXT);
    super::form_finding::register(r);
}

/// `(key, English, Turkish)`.
const TEXT: &[(&str, &str, &str)] = &[
    ("gsd_sweep", "Sweep", "Süpürme"),
    (
        "gsd_sweep_title",
        "Swept Surface Definition",
        "Süpürülmüş Yüzey Tanımı",
    ),
    ("f_gsd_sweep_type", "Profile type", "Profil tipi"),
    ("opt_sweep_explicit", "Explicit", "Belirtilmiş"),
    ("opt_sweep_line", "Line", "Doğru"),
    ("opt_sweep_circle", "Circle", "Çember"),
    ("f_gsd_sweep_subtype", "Subtype", "Alt tip"),
    ("opt_sweep_three_guides", "Three guides", "Üç kılavuz"),
    (
        "opt_sweep_center_radius",
        "Center and radius",
        "Merkez ve yarıçap",
    ),
    ("f_gsd_sweep_profile", "Profile", "Profil"),
    ("f_gsd_sweep_guide", "Guide curve 1", "Kılavuz eğri 1"),
    ("f_gsd_sweep_guide2", "Guide curve 2", "Kılavuz eğri 2"),
    ("f_gsd_sweep_guide3", "Guide curve 3", "Kılavuz eğri 3"),
    ("f_gsd_sweep_center", "Center curve", "Merkez eğrisi"),
    (
        "prompt_gsd_sweep_profile",
        "Select the profile: a curve, a sketch or an edge",
        "Profili seçin: bir eğri, eskiz veya kenar",
    ),
    (
        "prompt_gsd_sweep_guide",
        "Select the guide curve",
        "Kılavuz eğriyi seçin",
    ),
    (
        "prompt_gsd_sweep_center",
        "Select the center curve",
        "Merkez eğrisini seçin",
    ),
    (
        "err_gsd_sweep_curve",
        "Every box of a sweep takes a curve: a wire, an edge or a sketch",
        "Süpürmenin her kutusu bir eğri alır: bir tel, kenar veya eskiz",
    ),
    (
        "err_gsd_sweep_guide_corner",
        "The guide curve has a corner: it must be tangent continuous",
        "Kılavuz eğride köşe var: teğet sürekli olmalı",
    ),
    (
        "err_gsd_sweep_collinear",
        "The three guides lie on a line at some point: no circle passes through them",
        "Üç kılavuz bir yerde aynı doğru üzerinde: içlerinden çember geçmez",
    ),
    ("gsd_multi_sections", "Multi-sections Surface", "Çok Kesitli Yüzey"),
    (
        "gsd_multi_sections_title",
        "Multi-sections Surface Definition",
        "Çok Kesitli Yüzey Tanımı",
    ),
    ("f_gsd_ms_sections", "Sections", "Kesitler"),
    ("f_gsd_ms_coupling", "Coupling", "Eşleme"),
    ("f_gsd_ms_section", "Section", "Kesit"),
    (
        "f_gsd_ms_closing",
        "Closing point (vertex, 0 automatic)",
        "Kapanış noktası (köşe, 0 otomatik)",
    ),
    ("f_gsd_ms_reverse", "Reverse direction", "Yönü ters çevir"),
    (
        "prompt_gsd_ms_sections",
        "Select the sections in order (a second click takes one out)",
        "Kesitleri sırayla seçin (ikinci tıklama çıkarır)",
    ),
    (
        "err_gsd_ms_curve",
        "A section must be a curve: a wire, an edge or a sketch",
        "Bir kesit bir eğri olmalı: bir tel, kenar veya eskiz",
    ),
    (
        "f_gsd_ms_unrolls",
        "Can be laid flat",
        "Can be laid flat",
    ),
    (
        "f_gsd_ms_pieces",
        "Of flat pieces",
        "Of flat pieces",
    ),
    (
        "f_gsd_ms_piece_count",
        "Pieces where it bends",
        "Pieces where it bends",
    ),
    (
        "f_gsd_ms_folds",
        "Folds",
        "Folds",
    ),
    (
        "f_gsd_ms_sharpest",
        "Sharpest fold",
        "Sharpest fold",
    ),
    (
        "err_gsd_ms_unroll_two",
        "A sheet that can be laid flat goes between two sections: pick exactly two",
        "A sheet that can be laid flat goes between two sections: pick exactly two",
    ),
    (
        "err_gsd_ms_unroll",
        "No sheet that can be laid flat goes between these two sections: their straight lines would cross. Bring the sections apart or make their shapes more alike",
        "No sheet that can be laid flat goes between these two sections: their straight lines would cross. Bring the sections apart or make their shapes more alike",
    ),
    (
        "err_gsd_ms_pieces",
        "The number of pieces is out of its range",
        "The number of pieces is out of its range",
    ),
    (
        "f_gsd_fill_joint",
        "Joint of ducts",
        "Joint of ducts",
    ),
    (
        "f_gsd_fill_joint_curved",
        "The bend of the ducts goes on too",
        "The bend of the ducts goes on too",
    ),
    (
        "prompt_gsd_fill_rims",
        "Click the rim of each duct",
        "Click the rim of each duct",
    ),
    (
        "prompt_gsd_fill_ducts",
        "Click the surface of each duct",
        "Click the surface of each duct",
    ),
    (
        "err_gsd_fill_joint_duct",
        "A rim lies on none of the ducts picked: pick the surface each rim ends",
        "A rim lies on none of the ducts picked: pick the surface each rim ends",
    ),
    (
        "err_gsd_fill_joint_few",
        "A joint needs three ducts or more, each with one closed rim; between two, use Blend",
        "A joint needs three ducts or more, each with one closed rim; between two, use Blend",
    ),
    (
        "err_gsd_fill_joint_open",
        "The rim of a duct must be one closed curve",
        "The rim of a duct must be one closed curve",
    ),
    (
        "err_gsd_fill_joint_line",
        "The rims stand in one line: no middle lies between them",
        "The rims stand in one line: no middle lies between them",
    ),
    (
        "err_gsd_fill_joint_room",
        "The parts of the joint do not go together: bring the ducts apart or change the Tension",
        "The parts of the joint do not go together: bring the ducts apart or change the Tension",
    ),
    (
        "f_develop_stretch",
        "Lay flat with the least stretch",
        "Lay flat with the least stretch",
    ),
    (
        "f_develop_keep",
        "Lengths stay along",
        "Lengths stay along",
    ),
    (
        "prompt_develop_keep",
        "Click a curve on the surface whose length is to stay",
        "Click a curve on the surface whose length is to stay",
    ),
    (
        "f_develop_least",
        "Shortest against the surface (%)",
        "Shortest against the surface (%)",
    ),
    (
        "f_develop_most",
        "Longest against the surface (%)",
        "Longest against the surface (%)",
    ),
    (
        "f_develop_mean",
        "Change of length on the whole (%)",
        "Change of length on the whole (%)",
    ),
    (
        "f_develop_area",
        "Change of area (%)",
        "Change of area (%)",
    ),
    (
        "f_develop_much",
        "Note",
        "Note",
    ),
    (
        "info_develop_much",
        "Lengths change by more than 5 %: a stiff sheet wrinkles or tears there. Cut the surface into pieces and lay each flat",
        "Lengths change by more than 5 %: a stiff sheet wrinkles or tears there. Cut the surface into pieces and lay each flat",
    ),
    (
        "err_develop_closed",
        "The surface closes on itself or has several borders: cut it open first",
        "The surface closes on itself or has several borders: cut it open first",
    ),
    (
        "err_develop_folds",
        "The surface cannot be laid flat without lying over itself: cut it into pieces first",
        "The surface cannot be laid flat without lying over itself: cut it into pieces first",
    ),
    (
        "err_gsd_ms_few_sections",
        "A multi-sections surface needs two sections at least",
        "Çok kesitli yüzey en az iki kesit ister",
    ),
    (
        "err_gsd_ms_mixed",
        "The sections must be all closed or all open",
        "Kesitlerin hepsi kapalı ya da hepsi açık olmalı",
    ),
    (
        "err_gsd_ms_closing",
        "The closing point is not a vertex of that section",
        "Kapanış noktası o kesitin bir köşesi değil",
    ),
    (
        "err_gsd_ms_coupling",
        "The sections do not have as many coupling points: choose Ratio coupling or match the vertices",
        "Kesitlerin eşleme noktası sayıları farklı: Oran eşlemesini seçin veya köşeleri eşitleyin",
    ),
    ("gsd_fill", "Fill", "Doldur"),
    ("gsd_fill_title", "Fill Surface Definition", "Doldurma Yüzeyi Tanımı"),
    ("f_gsd_fill_boundary", "Boundary", "Sınır"),
    (
        "prompt_gsd_fill_boundary",
        "Select the boundary curves (a second click takes one out)",
        "Sınır eğrilerini seçin (ikinci tıklama çıkarır)",
    ),
    (
        "err_gsd_fill_curve",
        "The boundary must be made of curves: wires, edges or sketches",
        "Sınır eğrilerden oluşmalı: teller, kenarlar veya eskizler",
    ),
    (
        "err_gsd_fill_open",
        "The boundary is not closed",
        "Sınır kapalı değil",
    ),
    (
        "err_gsd_surface_empty",
        "A curve has no length",
        "Bir eğrinin uzunluğu yok",
    ),
    (
        "err_gsd_surface_chain",
        "The curves of a box do not follow each other end to end",
        "Bir kutunun eğrileri uç uca birbirini izlemiyor",
    ),
    (
        "err_gsd_surface_degenerate",
        "The surface degenerates",
        "Yüzey dejenere oluyor",
    ),
    // Spines, laws, supports and couplings.
    (
        "opt_sweep_two_limits",
        "Two limits",
        "İki sınır",
    ),
    (
        "opt_sweep_draft",
        "With draft direction",
        "Kalıp yönüyle",
    ),
    (
        "f_gsd_sweep_spine",
        "Spine",
        "Omurga",
    ),
    (
        "f_gsd_sweep_direction",
        "Draft direction",
        "Kalıp yönü",
    ),
    (
        "f_gsd_sweep_angle",
        "Angle",
        "Açı",
    ),
    (
        "f_gsd_sweep_angle_end",
        "End angle",
        "Bitiş açısı",
    ),
    (
        "f_gsd_sweep_law",
        "Angular law",
        "Açı yasası",
    ),
    (
        "opt_sweep_law_constant",
        "Constant",
        "Sabit",
    ),
    (
        "opt_sweep_law_linear",
        "Linear",
        "Doğrusal",
    ),
    (
        "opt_sweep_law_s",
        "S type",
        "S tipi",
    ),
    (
        "f_gsd_draft_angle",
        "Draft angle",
        "Kalıp açısı",
    ),
    (
        "f_gsd_ms_guides",
        "Guides",
        "Kılavuzlar",
    ),
    (
        "f_gsd_ms_start_tangent",
        "Start tangent",
        "Başlangıç teğeti",
    ),
    (
        "f_gsd_ms_end_tangent",
        "End tangent",
        "Bitiş teğeti",
    ),
    (
        "f_gsd_fill_supports",
        "Supports",
        "Destekler",
    ),
    (
        "f_gsd_fill_passing",
        "Passing points and curves",
        "Passing points and curves",
    ),
    (
        "f_gsd_fill_continuity",
        "Continuity",
        "Süreklilik",
    ),
    (
        "opt_fill_point",
        "Point",
        "Nokta",
    ),
    (
        "opt_fill_tangent",
        "Tangent",
        "Teğet",
    ),
    (
        "prompt_gsd_sweep_spine",
        "Select a spine curve (optional)",
        "Bir omurga eğrisi seçin (isteğe bağlı)",
    ),
    (
        "prompt_gsd_sweep_direction",
        "Select the draft direction: a line, an edge or a plane",
        "Kalıp yönünü seçin: bir doğru, bir kenar veya bir düzlem",
    ),
    (
        "prompt_gsd_ms_guides",
        "Select guide curves crossing every section (optional)",
        "Her kesiti kesen kılavuz eğrileri seçin (isteğe bağlı)",
    ),
    (
        "prompt_gsd_ms_tangent",
        "Select a surface to be tangent to at this section (optional)",
        "Bu kesitte teğet olunacak bir yüzey seçin (isteğe bağlı)",
    ),
    (
        "prompt_gsd_fill_supports",
        "Select the surfaces the boundary lies on (optional)",
        "Sınırın üzerinde durduğu yüzeyleri seçin (isteğe bağlı)",
    ),
    (
        "prompt_gsd_fill_passing",
        "Select points and curves to pass through (optional)",
        "Select points and curves to pass through (optional)",
    ),
    (
        "err_gsd_ms_guide",
        "A guide does not cross every section in order",
        "Bir kılavuz her kesiti sırayla kesmiyor",
    ),
    (
        "err_gsd_sweep_length",
        "Both lengths are zero",
        "İki uzunluk da sıfır",
    ),
    (
        "err_gsd_sweep_draft_along",
        "The draft direction runs along the guide",
        "Kalıp yönü kılavuz boyunca uzanıyor",
    ),
    (
        "err_gsd_sweep_direction",
        "The draft direction must be a line, an edge or a plane",
        "Kalıp yönü bir doğru, bir kenar veya bir düzlem olmalı",
    ),
    (
        "err_gsd_support",
        "A support must be a face, a surface or a plane",
        "Destek bir yüz, bir yüzey veya bir düzlem olmalı",
    ),
    (
        "err_gsd_support_one",
        "A tangent support must be one face or plane",
        "Teğet destek tek bir yüz veya düzlem olmalı",
    ),
    // Depth options.
    ("opt_sweep_conic", "Conic", "Conic"),
    ("opt_sweep_limit_middle", "Limit and middle", "Limit and middle"),
    ("opt_sweep_reference_surface", "With reference surface", "With reference surface"),
    ("opt_sweep_reference_curve", "With reference curve", "With reference curve"),
    ("opt_sweep_tangency_surface", "With tangency surface", "With tangency surface"),
    ("opt_sweep_guides_radius", "Two guides and radius", "Two guides and radius"),
    ("opt_sweep_center_angles", "Center and two angles", "Center and two angles"),
    ("opt_sweep_guides_tangency", "Two guides and tangency surface", "Two guides and tangency surface"),
    ("opt_sweep_guide_tangency", "One guide and tangency surface", "One guide and tangency surface"),
    ("opt_sweep_conic2", "Two guides", "Two guides"),
    ("opt_sweep_conic3", "Three guides", "Three guides"),
    ("opt_sweep_conic4", "Four guides", "Four guides"),
    ("opt_sweep_conic5", "Five guides", "Five guides"),
    ("f_gsd_sweep_guide4", "Guide curve 4", "Guide curve 4"),
    ("f_gsd_sweep_guide5", "Guide curve 5", "Guide curve 5"),
    ("f_gsd_sweep_middle", "Middle curve", "Middle curve"),
    ("f_gsd_sweep_reference", "Reference curve", "Reference curve"),
    ("f_gsd_sweep_support", "Reference or tangency surface", "Reference or tangency surface"),
    ("f_gsd_sweep_tangency1", "Tangency at the first guide", "Tangency at the first guide"),
    ("f_gsd_sweep_tangency2", "Tangency at the last guide", "Tangency at the last guide"),
    ("f_gsd_sweep_angle1", "Angle 1", "Angle 1"),
    ("f_gsd_sweep_angle2", "Angle 2", "Angle 2"),
    ("f_gsd_sweep_parameter", "Parameter", "Parameter"),
    ("f_gsd_sweep_solution", "Solution", "Solution"),
    ("f_gsd_sweep_angle_by", "Angle by a law", "Angle by a law"),
    ("f_gsd_sweep_radius_by", "Radius by a law", "Radius by a law"),
    ("f_gsd_sweep_length1_by", "Length 1 by a law", "Length 1 by a law"),
    ("f_gsd_sweep_length2_by", "Length 2 by a law", "Length 2 by a law"),
    ("prompt_gsd_sweep_middle", "Select the curve the lines have their middle on", "Select the curve the lines have their middle on"),
    ("prompt_gsd_sweep_reference", "Select the reference curve the angles are measured from", "Select the reference curve the angles are measured from"),
    ("prompt_gsd_sweep_support", "Select the surface: a face, a surface or a plane", "Select the surface: a face, a surface or a plane"),
    ("prompt_gsd_sweep_tangency", "Select the surface to be tangent to along this guide", "Select the surface to be tangent to along this guide"),
    ("prompt_gsd_sweep_law", "Select a Law in the tree (optional)", "Select a Law in the tree (optional)"),
    ("err_gsd_sweep_law_angle", "The law must give an angle", "The law must give an angle"),
    ("err_gsd_sweep_law_length", "The law must give a length", "The law must give a length"),
    ("err_gsd_sweep_no_shape", "No profile exists at this share of the spine (a radius too small, a surface out of reach, a law without a value)", "No profile exists at this share of the spine (a radius too small, a surface out of reach, a law without a value)"),
    ("err_gsd_sweep_conic", "The conic parameter must be between 0 and 1", "The conic parameter must be between 0 and 1"),
    ("err_gsd_sweep_apart", "The planes of the spine meet no part where all the guides run", "The planes of the spine meet no part where all the guides run"),
    ("err_gsd_surface_fit", "The surface cannot be followed closely enough: it strays by", "The surface cannot be followed closely enough: it strays by"),
    ("f_gsd_ms_spine", "Spine", "Spine"),
    ("f_gsd_ms_cut_start", "Relimited on start section", "Relimited on start section"),
    ("f_gsd_ms_cut_end", "Relimited on end section", "Relimited on end section"),
    ("f_gsd_ms_coupling_line", "Coupling by hand", "Coupling by hand"),
    ("f_gsd_ms_coupling_points", "Coupling points", "Coupling points"),
    ("prompt_gsd_ms_spine", "Select a spine curve crossing every section (optional)", "Select a spine curve crossing every section (optional)"),
    ("prompt_gsd_ms_coupling", "Select a point on every section, in the order of the sections (optional)", "Select a point on every section, in the order of the sections (optional)"),
    ("err_gsd_ms_spine_miss", "The spine does not cross the plane of section", "The spine does not cross the plane of section"),
    ("err_gsd_ms_spine_order", "The sections do not follow each other along the spine, or the spine is closed", "The sections do not follow each other along the spine, or the spine is closed"),
    ("err_gsd_ms_no_limit", "An end that is not relimited needs a spine or a guide to run along", "An end that is not relimited needs a spine or a guide to run along"),
    ("err_gsd_ms_coupling_points", "A coupling needs one point on every section", "A coupling needs one point on every section"),
    ("err_gsd_ms_coupling_off", "A coupling point is not on its section (coupling, section)", "A coupling point is not on its section (coupling, section)"),
    ("err_gsd_ms_coupling_order", "The couplings cross each other or a corner of a section", "The couplings cross each other or a corner of a section"),
    ("opt_fill_curvature", "Curvature", "Curvature"),
    ("opt_fill_as_fill", "As the fill", "As the fill"),
    ("f_gsd_fill_side", "Boundary curve", "Boundary curve"),
    ("f_gsd_fill_side_support", "Support of this curve", "Support of this curve"),
    ("f_gsd_fill_side_continuity", "Continuity of this curve", "Continuity of this curve"),
    (
        "f_gsd_fill_even",
        "Least bend",
        "Least bend",
    ),
    (
        "f_gsd_fill_free",
        "Free sides",
        "Free sides",
    ),
    (
        "f_gsd_fill_holes",
        "Openings inside",
        "Openings inside",
    ),
    (
        "prompt_gsd_fill_free",
        "Select curves the surface only ends at: their height is not met",
        "Select curves the surface only ends at: their height is not met",
    ),
    (
        "prompt_gsd_fill_holes",
        "Select closed curves the surface leaves open",
        "Select closed curves the surface leaves open",
    ),
    (
        "err_gsd_fill_hole_open",
        "An opening must be a closed curve",
        "An opening must be a closed curve",
    ),
    (
        "err_gsd_fill_steep",
        "A support stands more than 60 degrees steep over the plane of the boundary: uncheck Least bend",
        "A support stands more than 60 degrees steep over the plane of the boundary: uncheck Least bend",
    ),
    (
        "err_gsd_fill_outside",
        "A passing point lies beside the boundary or in an opening",
        "A passing point lies beside the boundary or in an opening",
    ),
    ("f_gsd_fill_one_face", "One face", "One face"),
    (
        "f_gsd_fill_light",
        "Light patch",
        "Light patch",
    ),
    (
        "f_gsd_fill_count_u",
        "Control points U",
        "Control points U",
    ),
    (
        "f_gsd_fill_count_v",
        "Control points V",
        "Control points V",
    ),
    (
        "f_gsd_fill_degree_u",
        "Degree U",
        "Degree U",
    ),
    (
        "f_gsd_fill_degree_v",
        "Degree V",
        "Degree V",
    ),
    (
        "prompt_gsd_fill_light",
        "Select two, three or four curves, or four points round the patch",
        "Select two, three or four curves, or four points round the patch",
    ),
    (
        "err_gsd_fill_light_count",
        "A light patch lies between two, three or four curves, or four points",
        "A light patch lies between two, three or four curves, or four points",
    ),
    (
        "err_gsd_fill_light_closed",
        "The curves leave no fourth side: use the fill without Light patch",
        "The curves leave no fourth side: use the fill without Light patch",
    ),
    (
        "err_gsd_fill_light_apart",
        "The ends of two curves do not meet",
        "The ends of two curves do not meet",
    ),
    ("f_gsd_fill_gap", "Largest gap", "Largest gap"),
    ("f_gsd_fill_angle", "Largest tangency gap", "Largest tangency gap"),
    ("prompt_gsd_fill_side_support", "Select the surface this boundary curve lies on (optional)", "Select the surface this boundary curve lies on (optional)"),
    ("err_gsd_fill_support_off", "A boundary curve does not lie on the support chosen for it", "A boundary curve does not lie on the support chosen for it"),
    ("err_gsd_fill_no_support", "A boundary curve with a continuity of its own lies on no support", "A boundary curve with a continuity of its own lies on no support"),
    (
        "f_gsd_path_smooth",
        "Smooth the path within",
        "Smooth the path within",
    ),
    (
        "f_gsd_sweep_limit1",
        "Start limit",
        "Start limit",
    ),
    (
        "f_gsd_sweep_limit2",
        "End limit",
        "End limit",
    ),
    (
        "prompt_gsd_sweep_limit",
        "Select a point or a plane on the path where the sweep starts or ends (optional)",
        "Select a point or a plane on the path where the sweep starts or ends (optional)",
    ),
    (
        "err_gsd_box_limit",
        "A limit must be a point or a plane",
        "A limit must be a point or a plane",
    ),
    (
        "err_gsd_sweep_limit",
        "The limits do not cross the path, or leave nothing of it; a closed path needs both",
        "The limits do not cross the path, or leave nothing of it; a closed path needs both",
    ),
    (
        "err_gsd_tension",
        "The tension must be within",
        "The tension must be within",
    ),
    (
        "err_gsd_fill_tension",
        "A tension needs a boundary that is smooth or has three corners or more, and not One face",
        "A tension needs a boundary that is smooth or has three corners or more, and not One face",
    ),
    (
        "f_gsd_ms_tension",
        "Tension",
        "Tension",
    ),
    (
        "f_gsd_ms_start_tension",
        "Start tension",
        "Start tension",
    ),
    (
        "f_gsd_ms_end_tension",
        "End tension",
        "End tension",
    ),
    (
        "f_gsd_ms_guide_supports",
        "Tangent along the guides to",
        "Tangent along the guides to",
    ),
    (
        "f_gsd_ms_guides_curved",
        "Curvature along the guides too",
        "Curvature along the guides too",
    ),
    (
        "f_gsd_ms_closing_point",
        "Closing point of the section",
        "Closing point of the section",
    ),
    (
        "prompt_gsd_ms_guide_supports",
        "Select the surfaces the guides lie on, to be tangent to them (optional)",
        "Select the surfaces the guides lie on, to be tangent to them (optional)",
    ),
    (
        "prompt_gsd_ms_closing",
        "Select a point where the section shown starts (optional)",
        "Select a point where the section shown starts (optional)",
    ),
    (
        "err_gsd_ms_guide_support_off",
        "No guide lies on these surfaces over its whole length",
        "No guide lies on these surfaces over its whole length",
    ),
    (
        "err_gsd_ms_guide_tangent",
        "A section does not cross the guide tangent to the surface the guide lies on",
        "A section does not cross the guide tangent to the surface the guide lies on",
    ),
    (
        "err_gsd_ms_guide_bend",
        "A section does not bend as the surface the guide lies on where it crosses the guide",
        "A section does not bend as the surface the guide lies on where it crosses the guide",
    ),
    (
        "f_gsd_fill_tension",
        "Tension",
        "Tension",
    ),
    (
        "f_gsd_fill_side_tension",
        "Tension of this curve",
        "Tension of this curve",
    ),
    (
        "f_gsd_ms_start_curvature",
        "Curvature of the start support too",
        "Curvature of the start support too",
    ),
    (
        "f_gsd_ms_end_curvature",
        "Curvature of the end support too",
        "Curvature of the end support too",
    ),
    (
        "gsd_shape_fillet",
        "Shape Fillet",
        "Shape Fillet",
    ),
    (
        "gsd_shape_fillet_title",
        "Shape Fillet Definition",
        "Shape Fillet Definition",
    ),
    (
        "f_sfillet_first",
        "First surface",
        "First surface",
    ),
    (
        "f_sfillet_second",
        "Second surface",
        "Second surface",
    ),
    (
        "f_sfillet_flip1",
        "Other side of the first",
        "Other side of the first",
    ),
    (
        "f_sfillet_flip2",
        "Other side of the second",
        "Other side of the second",
    ),
    (
        "f_sfillet_radius",
        "Radius",
        "Radius",
    ),
    (
        "f_sfillet_section",
        "Section",
        "Section",
    ),
    (
        "f_sfillet_conic",
        "Conic parameter",
        "Conic parameter",
    ),
    (
        "f_sfillet_tension",
        "Tension",
        "Tension",
    ),
    (
        "f_sfillet_trim",
        "Trim and join",
        "Trim and join",
    ),
    (
        "opt_sfillet_circular",
        "Circular",
        "Circular",
    ),
    (
        "opt_sfillet_conic",
        "Conic",
        "Conic",
    ),
    (
        "opt_sfillet_curvature",
        "Curvature continuous",
        "Curvature continuous",
    ),
    (
        "prompt_sfillet_first",
        "Click the first surface, on the face the fillet touches",
        "Click the first surface, on the face the fillet touches",
    ),
    (
        "prompt_sfillet_second",
        "Click the second surface, on the face the fillet touches",
        "Click the second surface, on the face the fillet touches",
    ),
    (
        "err_sfillet_face",
        "The surface has several faces: click the face the fillet touches",
        "The surface has several faces: click the face the fillet touches",
    ),
    (
        "err_sfillet_ball",
        "No ball of this radius rolls between the two faces",
        "No ball of this radius rolls between the two faces",
    ),
    (
        "err_sfillet_ends",
        "A surface goes on past the end of the fillet: let it run to the end of the longer one, extrapolate the shorter one, or do not trim",
        "A surface goes on past the end of the fillet: let it run to the end of the longer one, extrapolate the shorter one, or do not trim",
    ),
    (
        "err_sfillet_cut",
        "A surface cannot be trimmed at the fillet",
        "A surface cannot be trimmed at the fillet",
    ),
    (
        "err_sfillet_join",
        "The fillet and what is left of the surfaces do not join",
        "The fillet and what is left of the surfaces do not join",
    ),
    (
        "err_sfillet_folded",
        "The fillet turns over itself: the radius is too large",
        "The fillet turns over itself: the radius is too large",
    ),
    (
        "err_sfillet_same",
        "Both faces are of one surface: choose Neither under Trim and join, or round the edge between them with Surface Edge Fillet",
        "Both faces are of one surface: choose Neither under Trim and join, or round the edge between them with Surface Edge Fillet",
    ),
    (
        "f_sfillet_middle",
        "Surface it takes the place of",
        "Surface it takes the place of",
    ),
    (
        "f_sfillet_flip3",
        "Other side of the third",
        "Other side of the third",
    ),
    (
        "f_sfillet_size",
        "Size by",
        "Size by",
    ),
    (
        "opt_sfillet_radius",
        "One radius",
        "One radius",
    ),
    (
        "opt_sfillet_two_radii",
        "A radius at each end",
        "A radius at each end",
    ),
    (
        "opt_sfillet_width",
        "Width",
        "Width",
    ),
    (
        "opt_sfillet_hold",
        "An edge it reaches up to",
        "An edge it reaches up to",
    ),
    (
        "f_sfillet_end_radius",
        "Radius at the other end",
        "Radius at the other end",
    ),
    (
        "f_sfillet_variation",
        "Goes over",
        "Goes over",
    ),
    (
        "opt_sfillet_soft",
        "Softly",
        "Softly",
    ),
    (
        "opt_sfillet_even",
        "Evenly",
        "Evenly",
    ),
    (
        "f_sfillet_width",
        "Width",
        "Width",
    ),
    (
        "f_sfillet_hold",
        "Edges to reach",
        "Edges to reach",
    ),
    (
        "f_sfillet_stops",
        "Begins and ends at",
        "Begins and ends at",
    ),
    (
        "f_sfillet_other_part",
        "The other part",
        "The other part",
    ),
    (
        "f_sfillet_ends",
        "Where a surface ends first",
        "Where a surface ends first",
    ),
    (
        "opt_sfillet_short",
        "End there",
        "End there",
    ),
    (
        "opt_sfillet_long",
        "Go on to the end of the longer",
        "Go on to the end of the longer",
    ),
    (
        "opt_sfillet_trim_both",
        "Both surfaces",
        "Both surfaces",
    ),
    (
        "opt_sfillet_trim_first",
        "The first only",
        "The first only",
    ),
    (
        "opt_sfillet_trim_second",
        "The second only",
        "The second only",
    ),
    (
        "opt_sfillet_trim_none",
        "Neither",
        "Neither",
    ),
    (
        "prompt_sfillet_middle",
        "Click a third surface between the two, which the fillet takes the place of (or none)",
        "Click a third surface between the two, which the fillet takes the place of (or none)",
    ),
    (
        "prompt_sfillet_hold",
        "Click the edges of one of the two faces that the fillet is to reach",
        "Click the edges of one of the two faces that the fillet is to reach",
    ),
    (
        "prompt_sfillet_stops",
        "Click up to two points or planes where the fillet begins and ends (or none)",
        "Click up to two points or planes where the fillet begins and ends (or none)",
    ),
    (
        "err_sfillet_hold",
        "The edges to reach must be edges of the first or the second surface, all on the face you clicked",
        "The edges to reach must be edges of the first or the second surface, all on the face you clicked",
    ),
    (
        "err_sfillet_stop",
        "The fillet does not come to one of its stops, or nothing is left of it",
        "The fillet does not come to one of its stops, or nothing is left of it",
    ),
    (
        "err_sfillet_stops",
        "A fillet begins at one stop and ends at another: two at most",
        "A fillet begins at one stop and ends at another: two at most",
    ),
    (
        "err_gsd_box_skin_edge",
        "Click an edge of a surface",
        "Click an edge of a surface",
    ),
    (
        "err_gsd_box_skin_vertex",
        "Click a corner where edges of the surface meet",
        "Click a corner where edges of the surface meet",
    ),
    (
        "gsd_edge_fillet",
        "Surface Edge Fillet",
        "Surface Edge Fillet",
    ),
    (
        "gsd_edge_fillet_title",
        "Surface Edge Fillet Definition",
        "Surface Edge Fillet Definition",
    ),
    (
        "f_skinf_edges",
        "Edges",
        "Edges",
    ),
    (
        "f_skinf_points",
        "Points with a radius",
        "Points with a radius",
    ),
    (
        "f_skinf_keep",
        "Edges to keep",
        "Edges to keep",
    ),
    (
        "f_skinf_stops",
        "Stops at",
        "Stops at",
    ),
    (
        "f_skinf_size",
        "Size by",
        "Size by",
    ),
    (
        "opt_skinf_radius",
        "Radius",
        "Radius",
    ),
    (
        "opt_skinf_width",
        "Width",
        "Width",
    ),
    (
        "opt_skinf_keep",
        "The edges to keep",
        "The edges to keep",
    ),
    (
        "f_skinf_at_point",
        "Radius at the point",
        "Radius at the point",
    ),
    (
        "f_skinf_tangent",
        "Go on along smooth edges",
        "Go on along smooth edges",
    ),
    (
        "prompt_skinf_edges",
        "Click the edges of one surface to round (a face takes all its edges)",
        "Click the edges of one surface to round (a face takes all its edges)",
    ),
    (
        "prompt_skinf_points",
        "Click a corner on the edges that has a radius of its own (or none)",
        "Click a corner on the edges that has a radius of its own (or none)",
    ),
    (
        "prompt_skinf_keep",
        "Click edges that the rounds are not to pass (or none)",
        "Click edges that the rounds are not to pass (or none)",
    ),
    (
        "prompt_skinf_stops",
        "Click points or planes where the rounds stop (or none)",
        "Click points or planes where the rounds stop (or none)",
    ),
    (
        "err_skinf_other",
        "This belongs to another surface: join the two first, or make a second fillet",
        "This belongs to another surface: join the two first, or make a second fillet",
    ),
    (
        "gsd_curve_smooth",
        "Curve Smooth",
        "Curve Smooth",
    ),
    (
        "gsd_curve_smooth_title",
        "Curve Smooth Definition",
        "Curve Smooth Definition",
    ),
    (
        "f_smooth_curve",
        "Curve to smooth",
        "Curve to smooth",
    ),
    (
        "f_smooth_deviation",
        "Maximum deviation",
        "Maximum deviation",
    ),
    (
        "f_smooth_corners_only",
        "Corners only",
        "Corners only",
    ),
    (
        "prompt_smooth_curve",
        "Select the curve to smooth",
        "Select the curve to smooth",
    ),
    (
        "err_smooth_deviation",
        "The deviation must be above zero",
        "The deviation must be above zero",
    ),
    (
        "f_smooth_way",
        "What to do",
        "What to do",
    ),
    (
        "opt_smooth_corners",
        "Take out corners and jumps",
        "Take out corners and jumps",
    ),
    (
        "opt_smooth_even",
        "Even out the whole curve",
        "Even out the whole curve",
    ),
    (
        "f_smooth_ends",
        "The ends keep",
        "The ends keep",
    ),
    (
        "opt_smooth_end_point",
        "Point",
        "Point",
    ),
    (
        "opt_smooth_end_direction",
        "Point and direction",
        "Point and direction",
    ),
    (
        "opt_smooth_end_bend",
        "Point, direction and bend",
        "Point, direction and bend",
    ),
    (
        "f_smooth_combs",
        "Show the combs before and after",
        "Show the combs before and after",
    ),
    (
        "f_smooth_places",
        "Places changed",
        "Places changed",
    ),
    (
        "f_smooth_largest",
        "Largest departure",
        "Largest departure",
    ),
    (
        "err_smooth_fine",
        "The curve cannot be made one even curve this close to the old one: allow a larger deviation",
        "The curve cannot be made one even curve this close to the old one: allow a larger deviation",
    ),
    (
        "err_smooth_even_nothing",
        "The bend of the curve is even already",
        "The bend of the curve is even already",
    ),
    (
        "err_smooth_nothing",
        "The curve is smooth already: it has no corner and no jump of curvature",
        "The curve is smooth already: it has no corner and no jump of curvature",
    ),
    (
        "gsd_develop",
        "Develop",
        "Develop",
    ),
    (
        "gsd_develop_title",
        "Develop Definition",
        "Develop Definition",
    ),
    (
        "f_develop_way",
        "Type",
        "Type",
    ),
    (
        "opt_develop_wrap",
        "Wrap onto the surface",
        "Wrap onto the surface",
    ),
    (
        "opt_develop_unroll",
        "Unroll into a plane",
        "Unroll into a plane",
    ),
    (
        "f_develop_curve",
        "Curve",
        "Curve",
    ),
    (
        "f_develop_surface",
        "Surface",
        "Surface",
    ),
    (
        "f_develop_plane",
        "Plane",
        "Plane",
    ),
    (
        "f_develop_point",
        "Point on the surface",
        "Point on the surface",
    ),
    (
        "f_develop_direction",
        "Direction on the surface",
        "Direction on the surface",
    ),
    (
        "f_develop_mirrored",
        "Mirrored",
        "Mirrored",
    ),
    (
        "prompt_develop_curve",
        "Select the curve or sketch",
        "Select the curve or sketch",
    ),
    (
        "prompt_develop_surface",
        "Select the surface: a cylinder, a cone, an extruded surface or a plane",
        "Select the surface: a cylinder, a cone, an extruded surface or a plane",
    ),
    (
        "prompt_develop_plane",
        "Select the plane of the flat side (optional)",
        "Select the plane of the flat side (optional)",
    ),
    (
        "prompt_develop_point",
        "Select the point that stays with the origin of the plane (optional)",
        "Select the point that stays with the origin of the plane (optional)",
    ),
    (
        "prompt_develop_direction",
        "Select the direction that stays with the first axis of the plane (optional)",
        "Select the direction that stays with the first axis of the plane (optional)",
    ),
    (
        "err_develop_one_face",
        "Click one face, or a surface of one face",
        "Click one face, or a surface of one face",
    ),
    (
        "err_develop_surface",
        "The surface bends in two directions: take one that bends in one direction only",
        "The surface bends in two directions: take one that bends in one direction only",
    ),
    (
        "err_develop_stretch",
        "The surface bends in two directions: a flat sheet would stretch on it by about",
        "The surface bends in two directions: a flat sheet would stretch on it by about",
    ),
    (
        "err_develop_flat",
        "A part of the surface is flat and a part bent: split it there and take one part",
        "A part of the surface is flat and a part bent: split it there and take one part",
    ),
    (
        "err_develop_rulings",
        "The straight lines of the surface could not be followed all over it: take a smaller part",
        "The straight lines of the surface could not be followed all over it: take a smaller part",
    ),
    (
        "err_develop_point",
        "The point is the tip of the cone: take another one",
        "The point is the tip of the cone: take another one",
    ),
    (
        "err_develop_direction",
        "The direction is square to the surface at that point",
        "The direction is square to the surface at that point",
    ),
    (
        "err_develop_off",
        "The curve does not lie on the surface, or in the plane",
        "The curve does not lie on the surface, or in the plane",
    ),
    (
        "err_develop_past_end",
        "The curve reaches past the end of the surface",
        "The curve reaches past the end of the surface",
    ),
    (
        "err_develop_tip",
        "The curve meets the tip of the cone",
        "The curve meets the tip of the cone",
    ),
    (
        "err_develop_no_plane",
        "The curve does not lie in one plane: select a plane",
        "The curve does not lie in one plane: select a plane",
    ),
    ("err_gsd_fill_points", "Several points need a boundary with three corners or more, or a smooth one, and One face off", "Several points need a boundary with three corners or more, or a smooth one, and One face off"),
    ("err_gsd_fill_corners", "Curvature continuity needs a boundary with three corners or more, or a smooth one, and more than one face", "Curvature continuity needs a boundary with three corners or more, or a smooth one, and more than one face"),
];
