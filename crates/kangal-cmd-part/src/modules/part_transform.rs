// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `part_transform`: Translation, Rotation, Symmetry, Scaling, Axis To Axis and Affinity
//! of the body.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{FeatureHooks, Group, Place};
use crate::workbench::Family;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("part_translation")
            .on(PD)
            .create(|_| Box::new(BodyTransform::new(body_transform::Kind::Translation)))
            .order(900),
    );
    r.command(
        Cmd::new("part_rotation")
            .on(PD)
            .create(|_| Box::new(BodyTransform::new(body_transform::Kind::Rotation)))
            .order(910),
    );
    r.command(
        Cmd::new("part_symmetry")
            .on(PD)
            .create(|_| Box::new(BodyTransform::new(body_transform::Kind::Symmetry)))
            .order(920),
    );
    r.command(
        Cmd::new("part_scaling")
            .on(PD)
            .create(|_| Box::new(BodyTransform::new(body_transform::Kind::Scaling)))
            .order(1230),
    );
    r.command(
        Cmd::new("part_axis_to_axis")
            .on(PD)
            .create(|_| Box::new(BodyTransform::new(body_transform::Kind::AxisToAxis)))
            .order(925),
    );
    r.command(
        Cmd::new("part_affinity")
            .on(PD)
            .create(|_| Box::new(BodyTransform::new(body_transform::Kind::Affinity)))
            .order(1235),
    );
    // TRANSFORM: Translation, Rotation, Symmetry and Scaling of the body, one
    // family; Mirror and the patterns join it (`part_pattern`).
    r.group(Group {
        name: "tb_transform",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 50,
        large: &[],
        small: &[],
    });
    r.item("tb_transform", 10, "part_translation");
    r.item("tb_transform", 20, "part_rotation");
    r.item("tb_transform", 30, "part_symmetry");
    r.item("tb_transform", 40, "part_scaling");
    r.item("tb_transform", 45, "part_axis_to_axis");
    r.item("tb_transform", 47, "part_affinity");
    r.family(
        "tb_transform",
        Family {
            name: "fam_part_transform",
            commands: &[
                "part_translation",
                "part_rotation",
                "part_symmetry",
                "part_scaling",
                "part_axis_to_axis",
                "part_affinity",
            ],
        },
    );
    r.feature(FeatureHooks {
        kind: "Translation",
        command: Some("part_translation"),
        tree_icon: "part_translation",
    });
    r.feature(FeatureHooks {
        kind: "Rotation",
        command: Some("part_rotation"),
        tree_icon: "part_rotation",
    });
    r.feature(FeatureHooks {
        kind: "Symmetry",
        command: Some("part_symmetry"),
        tree_icon: "part_symmetry",
    });
    r.feature(FeatureHooks {
        kind: "Scaling",
        command: Some("part_scaling"),
        tree_icon: "part_scaling",
    });
    r.feature(FeatureHooks {
        kind: "AxisToAxis",
        command: Some("part_axis_to_axis"),
        tree_icon: "part_axis_to_axis",
    });
    r.feature(FeatureHooks {
        kind: "Affinity",
        command: Some("part_affinity"),
        tree_icon: "part_affinity",
    });
    r.help(crate::help::part_transform::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Transformation features of Part Design
    ("tb_transform", "TRANSFORM", ""),
    ("fam_part_transform", "Transformations", ""),
    ("part_translation", "Translation", ""),
    ("part_translation_title", "Translate Definition", ""),
    ("part_rotation", "Rotation", ""),
    ("part_rotation_title", "Rotate Definition", ""),
    ("part_symmetry", "Symmetry", ""),
    ("part_symmetry_title", "Symmetry Definition", ""),
    (
        "prompt_tr_direction",
        "Select a direction: a plane, a planar face, a straight edge or a line",
        "",
    ),
    (
        "prompt_rot_axis",
        "Select the axis: a straight edge, a line or a cylindrical face",
        "",
    ),
    (
        "prompt_sym_reference",
        "Select the reference: a plane or planar face, a point or vertex, an edge or a line",
        "",
    ),
    (
        "prompt_transform_define",
        "Define the transformation, then click OK",
        "",
    ),
    ("f_tr_mode", "Vector definition", "Vektör tanımı"),
    ("tr_mode_direction", "Direction, distance", "Yön, mesafe"),
    ("tr_mode_point_to_point", "Point to point", "Noktadan noktaya"),
    ("tr_mode_coordinates", "Coordinates", "Koordinatlar"),
    ("f_tr_direction", "Direction", "Yön"),
    ("f_tr_distance", "Distance", "Mesafe"),
    ("f_tr_start", "Start point", "Başlangıç noktası"),
    ("f_tr_end", "End point", "Bitiş noktası"),
    ("f_tr_x", "X", ""),
    ("f_tr_y", "Y", ""),
    ("f_tr_z", "Z", ""),
    ("f_rot_mode", "Definition mode", "Tanım kipi"),
    ("rot_mode_axis_angle", "Axis-Angle", "Eksen-Açı"),
    ("rot_mode_two_elements", "Axis-Two Elements", "Eksen-İki Eleman"),
    ("rot_mode_three_points", "Three Points", "Üç Nokta"),
    ("f_rot_axis", "Axis", "Eksen"),
    ("f_rot_angle", "Angle", "Açı"),
    ("f_rot_first", "First element", "Birinci eleman"),
    ("f_rot_second", "Second element", "İkinci eleman"),
    ("f_rot_point1", "First point", "Birinci nokta"),
    ("f_rot_point2", "Second point", "İkinci nokta"),
    ("f_rot_point3", "Third point", "Üçüncü nokta"),
    ("f_sym_type", "Type", ""),
    ("f_sym_reference", "Reference", ""),
    ("sym_type_none", "Given by the reference", ""),
    ("sym_type_plane", "Mirror in a plane", ""),
    ("sym_type_point", "Symmetry about a point", ""),
    ("sym_type_line", "Half turn about a line", ""),
    ("f_transform_state", "Note", ""),
    ("f_transform_element", "Element", "Öğe"),
    (
        "err_transform_no_body",
        "The body has no material to move yet: pad or shaft something first",
        "",
    ),
    (
        "err_no_direction",
        "Select a direction: a plane, a planar face, a straight edge or a line",
        "",
    ),
    (
        "err_no_rotation_axis",
        "Select the axis: a straight edge, a line or a cylindrical face",
        "",
    ),
    (
        "err_no_symmetry_reference",
        "Select a plane, a planar face, a point, a vertex, an edge or a line",
        "",
    ),
    (
        "err_ref_not_direction",
        "The direction must be a plane, a planar face, a straight edge or a line",
        "",
    ),
    (
        "err_ref_not_axis",
        "The axis must be a straight edge, a line or a cylindrical or conical face",
        "",
    ),
    (
        "err_ref_not_symmetry",
        "The reference must be a plane, a planar face, a point, a vertex, a straight edge or a line",
        "",
    ),
    ("err_bad_value", "A value is not a finite number", ""),
    ("part_scaling", "Scaling", "Ölçekleme"),
    ("f_scale_size_normal", "Size along the normal", ""),
    ("f_scale_size_longest", "Longest side", ""),
    ("part_scaling_title", "Scaling Definition", "Ölçekleme Tanımı"),
    (
        "prompt_tr_start",
        "Select the start point: a point, a vertex or a sketch point",
        "Başlangıç noktasını seçin: bir nokta, bir köşe ya da bir taslak noktası",
    ),
    (
        "prompt_tr_end",
        "Select the end point: a point, a vertex or a sketch point",
        "Bitiş noktasını seçin: bir nokta, bir köşe ya da bir taslak noktası",
    ),
    (
        "prompt_rot_elements",
        "Select the first and the second element: a point, a straight edge or line, a plane or planar face",
        "Birinci ve ikinci elemanı seçin: bir nokta, düz bir kenar ya da çizgi, bir düzlem ya da düz bir yüz",
    ),
    (
        "prompt_rot_points",
        "Select three points: the turn is about the second, from the first to the third",
        "Üç nokta seçin: dönüş ikincinin çevresinde, birinciden üçüncüye doğrudur",
    ),
    (
        "err_no_tr_points",
        "Select the start point and the end point",
        "Başlangıç ve bitiş noktasını seçin",
    ),
    (
        "err_no_rot_points",
        "Select three points",
        "Üç nokta seçin",
    ),
    (
        "err_rot_points_in_line",
        "The three points are in a line: they give no axis",
        "Üç nokta bir doğru üzerinde: eksen vermiyorlar",
    ),
    (
        "err_no_rot_elements",
        "Select the first and the second element",
        "Birinci ve ikinci elemanı seçin",
    ),
    // Axis To Axis and Affinity
    ("part_axis_to_axis", "Axis To Axis", "Axis To Axis"),
    (
        "part_axis_to_axis_title",
        "Axis To Axis Definition",
        "Axis To Axis Definition",
    ),
    ("part_affinity", "Affinity", "Affinity"),
    ("part_affinity_title", "Affinity Definition", "Affinity Definition"),
    ("f_a2a_reference", "Reference", "Reference"),
    ("f_a2a_target", "Target", "Target"),
    ("f_aff_origin", "Origin", "Origin"),
    ("f_aff_plane", "XY plane", "XY plane"),
    ("f_aff_axis", "X axis", "X axis"),
    ("f_aff_x", "Ratio X", "Ratio X"),
    ("f_aff_y", "Ratio Y", "Ratio Y"),
    ("f_aff_z", "Ratio Z", "Ratio Z"),
    (
        "prompt_a2a_reference",
        "Select the reference axis system: the one the body is placed by now",
        "Select the reference axis system: the one the body is placed by now",
    ),
    (
        "prompt_a2a_target",
        "Select the target axis system: the one the body goes to",
        "Select the target axis system: the one the body goes to",
    ),
    (
        "prompt_affinity",
        "Give the ratios; an empty origin, plane or axis is the part's own",
        "Give the ratios; an empty origin, plane or axis is the part's own",
    ),
    (
        "err_no_a2a_reference",
        "Select the reference axis system",
        "Select the reference axis system",
    ),
    (
        "err_no_a2a_target",
        "Select the target axis system",
        "Select the target axis system",
    ),
    (
        "err_ref_not_axis_system",
        "The element must be an axis system, or its origin, an axis or a plane",
        "The element must be an axis system, or its origin, an axis or a plane",
    ),
    (
        "err_affinity_ratio",
        "Each ratio must be a number above 0",
        "Each ratio must be a number above 0",
    ),
    (
        "err_affinity_axis_normal",
        "The X axis is normal to the XY plane: it gives no direction in it",
        "The X axis is normal to the XY plane: it gives no direction in it",
    ),
    (
        "err_affinity_surface",
        "The affinity would turn a face into a surface the kernel cannot hold exactly",
        "The affinity would turn a face into a surface the kernel cannot hold exactly",
    ),
    (
        "err_rot_element_on_axis",
        "An element lies along the axis: it gives no direction about it",
        "Bir eleman eksen boyunca uzanıyor: eksen çevresinde yön vermiyor",
    ),
];
