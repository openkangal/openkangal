// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sketch_3d`: Project / Intersect 3D Elements, silhouettes, Isolate and snapping to the solid.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::Sketcher as SK;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("project_3d")
            .on(SK)
            .create(|_| {
                Box::new(project_3d::Project3d::new(
                    crate::sketch::LinkKind::Projection,
                ))
            })
            .order(1180),
    );
    r.command(
        Cmd::new("intersect_3d")
            .on(SK)
            .create(|_| {
                Box::new(project_3d::Project3d::new(
                    crate::sketch::LinkKind::Intersection,
                ))
            })
            .order(1190),
    );
    r.command(
        Cmd::new("silhouette_3d")
            .on(SK)
            .create(|_| {
                Box::new(project_3d::Project3d::new(
                    crate::sketch::LinkKind::Silhouette,
                ))
            })
            .order(1191),
    );
    r.command(
        Cmd::new("sketch_output")
            .on(SK)
            .create(|_| {
                Box::new(sketch_output::SketchOutput::new(
                    sketch_output::Kind::Output,
                ))
            })
            .order(1192),
    );
    r.command(
        Cmd::new("sketch_profile")
            .on(SK)
            .create(|_| {
                Box::new(sketch_output::SketchOutput::new(
                    sketch_output::Kind::Profile,
                ))
            })
            .order(1194),
    );
    r.command(Cmd::new("sketch_isolate").on(SK).order(1200));
    r.command(Cmd::new("snap_3d").on(SK).order(1210));
    // 3D Geometry: one tool with three modes, in MODIFY.
    r.item("tb_modify", 120, "project_3d");
    r.item("tb_modify", 130, "intersect_3d");
    r.item("tb_modify", 135, "silhouette_3d");
    // Curves of the sketch as features of their own.
    r.item("tb_modify", 140, "sketch_output");
    r.item("tb_modify", 150, "sketch_profile");
    r.family(
        "tb_modify",
        Family {
            name: "fam_3d_geometry",
            commands: &["project_3d", "intersect_3d", "silhouette_3d"],
        },
    );
    r.mode_family("fam_3d_geometry");
    // Snapping to the solid in the palette; Isolate in its menu only (it belongs
    // in the contextual menu, which the view offers too).
    r.palette_item("tb_sketch_tools", 50, "snap_3d");
    r.item("tb_sketch_tools", 60, "sketch_isolate");
    r.help(crate::help::sketch_3d::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Project / Intersect 3D Elements and snapping to the solid
    // (sketch-projection.md).
    ("project_3d", "Project 3D Elements", "3B Elemanları İzdüşür"),
    ("project_3d_title", "Projection", "İzdüşüm"),
    ("intersect_3d", "Intersect 3D Elements", "3B Elemanları Kesiştir"),
    ("intersect_3d_title", "Intersection", "Kesişim"),
    ("silhouette_3d", "Project 3D Silhouette Edges", ""),
    ("silhouette_3d_title", "Silhouette", ""),
    (
        "prompt_silhouette_3d",
        "Select curved faces to take the outlines of, as seen square to the sketch plane",
        "",
    ),
    ("s3d_select", "Select the curved faces", ""),
    ("err_s3d_face", "An outline needs a curved face", ""),
    (
        "err_s3d_flat",
        "A flat face has no outline of its own: project its edges with Project 3D Elements",
        "",
    ),
    (
        "err_s3d_none",
        "Seen from here the face is bounded by its edges only: use Project 3D Elements",
        "",
    ),
    (
        "err_s3d_outline",
        "The outline of this face could not be computed",
        "",
    ),
    ("sketch_output", "Output Feature", ""),
    ("sketch_output_title", "Output Feature", ""),
    ("sketch_profile", "Profile Feature", ""),
    ("sketch_profile_title", "Profile Feature", ""),
    (
        "prompt_sketch_output",
        "Select the elements to give out, each as a curve of its own",
        "",
    ),
    (
        "prompt_sketch_profile",
        "Select an element of the profile to give out",
        "",
    ),
    ("so_elements", "Elements", ""),
    ("so_count", "Selected", ""),
    ("so_follow", "Take", ""),
    ("so_follow_chain", "What they are joined to as well", ""),
    ("so_follow_picked", "Only the selected elements", ""),
    ("so_taken", "Elements in the profile", ""),
    ("so_connexity", "Check connexity", ""),
    ("so_tangency", "Check tangency", ""),
    ("so_only", "Leave them out of the sketch's own profile", ""),
    (
        "err_sketch_output_curve",
        "Points and infinite lines are not given out: tools that take a point or a direction take them from the sketch",
        "",
    ),
    ("fam_3d_geometry", "3D Geometry", "3B Geometri"),
    ("sketch_isolate", "Isolate", "Bağı Kopar"),
    // The contextual menu of a sketch dimension.
    ("snap_end_point", "Nearest End Point", ""),
    ("snap_middle", "Nearest Middle", ""),
    ("snap_center", "Nearest Centre", ""),
    ("snap_crossing", "Nearest Crossing", ""),
    ("snap_parallel", "Parallel to the Nearest Line", ""),
    ("snap_perpendicular", "Perpendicular to the Nearest Line", ""),
    ("snap_tangent", "Tangent to the Nearest Curve", ""),
    (
        "err_aim_no_curve",
        "The sketch has no circle, ellipse or spline to be tangent to",
        "",
    ),
    (
        "err_aim_no_touch",
        "No line from this point touches the nearest curve: start outside it, or on it",
        "",
    ),
    ("ctx_definition", "Definition...", "Tanım..."),
    ("ctx_edit_formula", "Edit formula...", "Formülü düzenle..."),
    // Any constraint's contextual menu.
    ("ctx_deactivate", "Deactivate", "Devre dışı bırak"),
    ("ctx_activate", "Activate", "Etkinleştir"),
    // The groups under a sketch in the tree (sketch_tree.rs).
    ("tree_sketch_geometry", "Geometry", "Geometri"),
    ("tree_sketch_constraints", "Constraints", "Kısıtlar"),
    ("tree_sketch_use_edges", "Use-Edges", "Kullanılan kenarlar"),
    ("snap_3d", "Snap to 3D", "3B'ye Yakala"),
    (
        "o_snap_3d",
        "Snap to the edges and corners of the solid",
        "Katının kenar ve köşelerine yakala",
    ),
    (
        "prompt_project_3d",
        "Select edges, vertices or faces of the solid, reference points and lines, or other sketches to project onto the sketch plane",
        "Çizim düzlemine izdüşürülecek katı kenarlarını, köşelerini veya yüzeylerini, referans nokta ve doğrularını ya da başka çizimleri seçin",
    ),
    (
        "prompt_intersect_3d",
        "Select faces, edges, reference lines, planes or other sketches to intersect with the sketch plane",
        "Çizim düzlemiyle kesiştirilecek yüzeyleri, kenarları, referans doğrularını, düzlemleri veya başka çizimleri seçin",
    ),
    ("f_p3d_elements", "Elements", "Elemanlar"),
    ("f_p3d_state", "Note", "Not"),
    (
        "p3d_select",
        "Select the elements to project",
        "İzdüşürülecek elemanları seçin",
    ),
    (
        "x3d_select",
        "Select the elements to intersect",
        "Kesiştirilecek elemanları seçin",
    ),
    (
        "p3d_ready",
        "OK adds the elements to the sketch",
        "Tamam elemanları çizime ekler",
    ),
    (
        "err_p3d_kind",
        "This element cannot be used here",
        "Bu eleman burada kullanılamaz",
    ),
    (
        "err_p3d_curve",
        "This curve has no projection a sketch element can follow",
        "Bu eğrinin bir çizim elemanının izleyebileceği bir izdüşümü yok",
    ),
    (
        "err_p3d_after",
        "This element is made after the sketch, or from it: a sketch can only use what exists before it",
        "Bu eleman çizimden sonra veya çizimden yapılıyor: çizim yalnız kendinden önce var olanı kullanabilir",
    ),
    (
        "err_p3d_changed",
        "The 3D element now gives another kind of curve",
        "3B eleman artık başka türde bir eğri veriyor",
    ),
    (
        "err_p3d_lost",
        "A projected or intersected element lost its 3D element: it stays where it was",
        "İzdüşürülen veya kesiştirilen bir eleman 3B elemanını kaybetti: olduğu yerde kalıyor",
    ),
    (
        "err_p3d_some_edges",
        "Some edges could not be projected; the others were taken",
        "Bazı kenarlar izdüşürülemedi; diğerleri alındı",
    ),
    (
        "err_x3d_parallel",
        "The element is parallel to the sketch plane: they do not intersect",
        "Eleman çizim düzlemine paralel: kesişmiyorlar",
    ),
    (
        "err_x3d_none",
        "The element does not reach the sketch plane",
        "Eleman çizim düzlemine ulaşmıyor",
    ),
    (
        "err_x3d_touch",
        "The face only touches the sketch plane",
        "Yüzey çizim düzlemine yalnız değiyor",
    ),
    (
        "err_x3d_complex",
        "The sketch plane crosses the face more than once",
        "Çizim düzlemi yüzeyi birden çok kez kesiyor",
    ),
    (
        "err_x3d_kind",
        "A point cannot be intersected: select a face, a curve, a line or a plane",
        "Bir nokta kesiştirilemez: yüzey, eğri, doğru veya düzlem seçin",
    ),
    (
        "err_x3d_curve",
        "The section of this element could not be computed",
        "Bu elemanın kesiti hesaplanamadı",
    ),
    (
        "chk_bad_link",
        "Sketch {} links an element it does not have, or links one twice: {}",
        "{} çizimi olmayan bir elemanı veya bir elemanı iki kez bağlıyor: {}",
    ),
];
