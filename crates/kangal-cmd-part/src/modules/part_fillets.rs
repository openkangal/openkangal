// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `part_fillets`: the Face-Face Fillet, and the words of the Edge
//! Fillet's options (its command is in [`super::part_design`];
//! docs/design/fillet-options.md).

use crate::commands::FaceFilletCommand;
use crate::registry::{Cmd, FeatureHooks, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("face_fillet")
            .on(PD)
            .create(|_| Box::new(FaceFilletCommand::default()))
            .order(933),
    );
    r.item("tb_dress_up", 16, "face_fillet");
    r.feature(FeatureHooks {
        kind: "FaceFillet",
        command: Some("face_fillet"),
        tree_icon: "face_fillet",
    });
    r.strings(TEXT);
    super::fillet_radii::register(r);
    r.help(crate::help::part_fillets::ENTRIES);
}

const TEXT: &[(&str, &str, &str)] = &[
    ("f_between", "All edges between", ""),
    (
        "prompt_between_first",
        "Select the first of two features, in the tree or by a face it made",
        "",
    ),
    (
        "prompt_between_second",
        "Select the second feature: all edges between the two are taken",
        "",
    ),
    (
        "err_between_kind",
        "Select a feature in the tree, or a face it made",
        "",
    ),
    (
        "err_between_no_faces",
        "This feature has no face on the body: select another one",
        "",
    ),
    (
        "err_between_none",
        "These two features have no edge between them",
        "",
    ),
    ("f_all_edges", "All edges", ""),
    ("f_left_out", "Edges left out", ""),
    ("f_dress_largest", "Largest that fits", ""),
    ("f_dress_leave_out", "Go on without the failed edges", ""),
    ("f_fillet_hollow", "Radius of hollow edges (0: the same)", ""),
    ("f_fillet_ridge", "Fillets that overlap may meet in an edge", ""),
    (
        "warn_dress_left_out",
        "Made without these edges, which cannot be made with the others",
        "",
    ),
    ("w_not_tried", "not tried after many others failed", ""),
    (
        "err_dress_no_largest",
        "No smaller size can be made either: the size is not the reason",
        "",
    ),
    (
        "err_dress_none_goes",
        "None of these edges can be made alone either",
        "",
    ),
    ("f_fillet_size", "Size", "Boyut"),
    ("w_size_radius", "Radius", "Yarıçap"),
    ("w_size_width", "Chord width", "Kiriş genişliği"),
    ("w_size_kept_edges", "Up to edges to keep", "Up to edges to keep"),
    (
        "err_fillet_hold",
        "Pick the edges the fillet reaches up to in Edges to keep",
        "Pick the edges the fillet reaches up to in Edges to keep",
    ),
    ("f_fillet_width", "Width", "Genişlik"),
    ("f_fillet_section", "Section", "Kesit"),
    ("w_section_circular", "Circular", "Dairesel"),
    ("w_section_conic", "Conic", "Konik"),
    (
        "w_section_curvature",
        "Curvature continuous",
        "Eğrilik sürekli",
    ),
    ("f_fillet_conic", "Conic parameter", "Konik parametresi"),
    ("f_fillet_tension", "Tension", "Gerginlik"),
    (
        "err_fillet_width",
        "The width must be greater than 0",
        "Genişlik 0'dan büyük olmalı",
    ),
    (
        "err_fillet_shape",
        "The conic parameter and the tension lie between 0.05 and 0.95",
        "Konik parametresi ve gerginlik 0.05 ile 0.95 arasında olmalı",
    ),
    ("f_fillet_keep", "Edges to keep", "Korunacak kenarlar"),
    (
        "f_fillet_limits",
        "Limiting element(s)",
        "Sınırlayan öğe(ler)",
    ),
    (
        "f_fillet_limit_1",
        "Other side of limit 1",
        "Sınır 1: diğer taraf",
    ),
    (
        "f_fillet_limit_2",
        "Other side of limit 2",
        "Sınır 2: diğer taraf",
    ),
    (
        "f_fillet_limit_3",
        "Other side of limit 3",
        "Sınır 3: diğer taraf",
    ),
    (
        "f_fillet_limit_4",
        "Other side of limit 4",
        "Sınır 4: diğer taraf",
    ),
    (
        "f_fillet_limit_5",
        "Other side of limit 5",
        "Sınır 5: diğer taraf",
    ),
    (
        "f_fillet_limit_6",
        "Other side of limit 6",
        "Sınır 6: diğer taraf",
    ),
    (
        "f_fillet_limit_7",
        "Other side of limit 7",
        "Sınır 7: diğer taraf",
    ),
    (
        "f_fillet_limit_8",
        "Other side of limit 8",
        "Sınır 8: diğer taraf",
    ),
    (
        "err_fillet_keep_edge",
        "Edges to keep takes edges of the body",
        "Korunacak kenarlar kutusu gövdenin kenarlarını alır",
    ),
    (
        "err_fillet_keep_lost",
        "An edge the fillet keeps is no longer in the body",
        "Kavisin koruduğu bir kenar artık gövdede yok",
    ),
    (
        "err_fillet_limit_kind",
        "A fillet or chamfer is limited by a plane, a face, a vertex or a point on the edge",
        "Kavisi bir düzlem, bir yüz, bir köşe ya da kenar üzerindeki bir nokta sınırlar",
    ),
    (
        "err_fillet_limit_lost",
        "An element that limits the fillet or chamfer is no longer there",
        "Kavisi sınırlayan bir öğe artık yok",
    ),
    (
        "err_fillet_limits_full",
        "Eight limits at most: click one again to take it out",
        "En çok sekiz sınır: çıkarmak için birine yeniden tıkla",
    ),
    (
        "f_fillet_own",
        "Edges with their own size",
        "Edges with their own size",
    ),
    ("f_fillet_own_1", "Size of edge 1", "Size of edge 1"),
    ("f_fillet_setback_1", "Setback of edge 1", "Setback of edge 1"),
    ("f_fillet_own_2", "Size of edge 2", "Size of edge 2"),
    ("f_fillet_setback_2", "Setback of edge 2", "Setback of edge 2"),
    ("f_fillet_own_3", "Size of edge 3", "Size of edge 3"),
    ("f_fillet_setback_3", "Setback of edge 3", "Setback of edge 3"),
    ("f_fillet_own_4", "Size of edge 4", "Size of edge 4"),
    ("f_fillet_setback_4", "Setback of edge 4", "Setback of edge 4"),
    ("f_fillet_own_5", "Size of edge 5", "Size of edge 5"),
    ("f_fillet_setback_5", "Setback of edge 5", "Setback of edge 5"),
    ("f_fillet_own_6", "Size of edge 6", "Size of edge 6"),
    ("f_fillet_setback_6", "Setback of edge 6", "Setback of edge 6"),
    ("f_fillet_own_7", "Size of edge 7", "Size of edge 7"),
    ("f_fillet_setback_7", "Setback of edge 7", "Setback of edge 7"),
    ("f_fillet_own_8", "Size of edge 8", "Size of edge 8"),
    ("f_fillet_setback_8", "Setback of edge 8", "Setback of edge 8"),
    ("f_fillet_own_9", "Size of edge 9", "Size of edge 9"),
    ("f_fillet_setback_9", "Setback of edge 9", "Setback of edge 9"),
    ("f_fillet_own_10", "Size of edge 10", "Size of edge 10"),
    ("f_fillet_setback_10", "Setback of edge 10", "Setback of edge 10"),
    ("f_fillet_own_11", "Size of edge 11", "Size of edge 11"),
    ("f_fillet_setback_11", "Setback of edge 11", "Setback of edge 11"),
    ("f_fillet_own_12", "Size of edge 12", "Size of edge 12"),
    ("f_fillet_setback_12", "Setback of edge 12", "Setback of edge 12"),
    (
        "err_fillet_own_edge",
        "This box takes edges of the body",
        "This box takes edges of the body",
    ),
    (
        "err_fillet_own_full",
        "Twelve edges at most: click one again to take it out",
        "Twelve edges at most: click one again to take it out",
    ),
    (
        "err_fillet_own_lost",
        "An edge with a size or setback of its own is no longer in the body",
        "An edge with a size or setback of its own is no longer in the body",
    ),
    ("f_fillet_corners", "Corners", "Corners"),
    (
        "w_corner_automatic",
        "Automatic",
        "Automatic",
    ),
    (
        "w_corner_tangent",
        "Patch, tangent",
        "Patch, tangent",
    ),
    (
        "w_corner_curvature",
        "Patch, curvature continuous",
        "Patch, curvature continuous",
    ),
    (
        "f_fillet_setback",
        "Setback (0: proposed)",
        "Setback (0: proposed)",
    ),
    (
        "f_fillet_setbacks",
        "Edges with their own setback",
        "Edges with their own setback",
    ),
    (
        "err_fillet_setback",
        "A setback must be greater than 0 (0 for all corners: as proposed)",
        "A setback must be greater than 0 (0 for all corners: as proposed)",
    ),
    (
        "err_fillet_setback_short",
        "The setback of this edge ends inside the fillets beside it",
        "The setback of this edge ends inside the fillets beside it",
    ),
    (
        "err_fillet_setback_closed",
        "A closed edge has no corner to set back from",
        "A closed edge has no corner to set back from",
    ),
    ("draft_type_variable", "Variable angle", "Variable angle"),
    ("draft_type_round", "From a round (reflect line)", "From a round (reflect line)"),
    ("f_draft_angle_rounds", "Round(s) to draft from", "Round(s) to draft from"),
    ("f_draft_angle_points", "Points with their own angle", "Points with their own angle"),
    ("f_draft_angle_point_1", "Angle at point 1", "Angle at point 1"),
    ("f_draft_angle_point_2", "Angle at point 2", "Angle at point 2"),
    ("f_draft_angle_point_3", "Angle at point 3", "Angle at point 3"),
    ("f_draft_angle_point_4", "Angle at point 4", "Angle at point 4"),
    ("f_draft_angle_point_5", "Angle at point 5", "Angle at point 5"),
    ("f_draft_angle_point_6", "Angle at point 6", "Angle at point 6"),
    ("f_draft_angle_point_7", "Angle at point 7", "Angle at point 7"),
    ("f_draft_angle_point_8", "Angle at point 8", "Angle at point 8"),
    (
        "prompt_draft_angle_rounds",
        "Select the rounds the walls run into: each wall turns about its round",
        "Select the rounds the walls run into: each wall turns about its round",
    ),
    (
        "prompt_draft_angle_points",
        "Select corners or points on edges of the neutral line, then give each its angle",
        "Select corners or points on edges of the neutral line, then give each its angle",
    ),
    ("err_draft_angle_no_rounds", "Select the rounds to draft from", "Select the rounds to draft from"),
    ("err_draft_angle_no_pulling", "Select the pulling direction", "Select the pulling direction"),
    (
        "err_draft_angle_point",
        "Select a corner, or a point on an open edge of the neutral line",
        "Select a corner, or a point on an open edge of the neutral line",
    ),
    (
        "err_draft_angle_points_full",
        "A draft takes up to 8 points with an angle of their own",
        "A draft takes up to 8 points with an angle of their own",
    ),
    ("f_thickness_ignored", "Faces to ignore", "Faces to ignore"),
    (
        "prompt_thickness_ignored",
        "Select faces to leave out: the faces beside them are extended over them before the others move",
        "Select faces to leave out: the faces beside them are extended over them before the others move",
    ),
    (
        "err_thickness_ignore",
        "These faces cannot be ignored: the faces beside them do not meet when they are extended",
        "These faces cannot be ignored: the faces beside them do not meet when they are extended",
    ),
    ("face_fillet", "Face-Face Fillet", "Yüzden Yüze Kavis"),
    (
        "face_fillet_title",
        "Face-Face Fillet Definition",
        "Yüzden Yüze Kavis Tanımı",
    ),
    (
        "prompt_face_fillet",
        "Select the two faces the round touches; they need not meet",
        "Kavisin değeceği iki yüzü seç; birbirine değmeleri gerekmez",
    ),
    ("f_face_fillet_faces", "Faces to fillet", "Kavis yüzleri"),
    ("f_face_fillet_state", "Note", "Not"),
    ("f_face_fillet_size", "Size", ""),
    ("w_size_two_radii", "Two radii", ""),
    ("w_size_hold_curve", "Up to a hold curve", ""),
    ("f_face_fillet_end_radius", "End radius", ""),
    ("f_face_fillet_hold", "Hold curve", ""),
    (
        "prompt_face_fillet_hold",
        "Select the edges of one of the two faces the round reaches up to",
        "",
    ),
    (
        "err_face_fillet_hold",
        "Select the edges the round reaches up to in Hold curve",
        "",
    ),
    (
        "err_face_fillet_hold_lost",
        "An edge the round reaches up to is no longer in the body",
        "",
    ),
    (
        "err_face_fillet_faces",
        "Select the two faces to fillet",
        "Kavis yapılacak iki yüzü seç",
    ),
    (
        "err_face_fillet_lost",
        "A face of the face-face fillet is no longer in the body",
        "Yüzden yüze kavisin bir yüzü artık gövdede yok",
    ),
    (
        "err_face_fillet_unsupported",
        "No fillet can be made between these faces",
        "Bu yüzler arasında kavis yapılamıyor",
    ),
    (
        "err_face_fillet_fit",
        "The fillet does not fit between these faces",
        "Kavis bu yüzlerin arasına sığmıyor",
    ),
];
