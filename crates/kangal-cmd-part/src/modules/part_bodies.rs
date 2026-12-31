// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `part_bodies`: Bodies and boolean operations between them.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{FeatureHooks, Group, Menu, Place};
use crate::workbench::WorkbenchId::PartDesign as PD;
use crate::workbench::{Family, TreeMenuEntry};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("insert_body")
            .on(PD)
            .create(|_| Box::new(body::InsertBody))
            .order(940),
    );
    r.command(
        Cmd::new("define_in_work_object")
            .on(PD)
            .create(|_| Box::new(body::DefineInWork))
            .order(950),
    );
    r.command(
        Cmd::new("boolean_add")
            .on(PD)
            .create(|_| Box::new(BooleanCommand::new(crate::doc::BooleanOp::Add)))
            .order(960),
    );
    r.command(
        Cmd::new("boolean_remove")
            .on(PD)
            .create(|_| Box::new(BooleanCommand::new(crate::doc::BooleanOp::Remove)))
            .order(970),
    );
    r.command(
        Cmd::new("boolean_intersect")
            .on(PD)
            .create(|_| Box::new(BooleanCommand::new(crate::doc::BooleanOp::Intersect)))
            .order(980),
    );
    r.command(
        Cmd::new("boolean_assemble")
            .on(PD)
            .create(|_| Box::new(BooleanCommand::new(crate::doc::BooleanOp::Assemble)))
            .order(990),
    );
    r.command(
        Cmd::new("union_trim")
            .on(PD)
            .create(|_| Box::new(UnionTrimCommand::default()))
            .order(995),
    );
    r.command(
        Cmd::new("insert_in_new_body")
            .on(PD)
            .create(|_| Box::new(RegroupCommand::new(Regrouping::NewBody)))
            .order(945),
    );
    r.command(
        Cmd::new("change_main_body")
            .on(PD)
            .create(|_| Box::new(RegroupCommand::new(Regrouping::MainBody)))
            .order(946),
    );
    // Body and the Boolean family large; Geometrical Set (reference/) small
    // beside them, leaving room for every create and modify command at about
    // 1300 points.
    r.group(Group {
        name: "tb_bodies",
        place: Place::Ribbon(PD, "tab_solid"),
        order: 60,
        large: &["fam_body", "fam_boolean"],
        small: &["insert_geometrical_set"],
    });
    r.item("tb_bodies", 10, "insert_body");
    r.item("tb_bodies", 12, "insert_in_new_body");
    r.item("tb_bodies", 14, "change_main_body");
    r.item("tb_bodies", 20, "boolean_add");
    r.item("tb_bodies", 30, "boolean_remove");
    r.item("tb_bodies", 40, "boolean_intersect");
    r.item("tb_bodies", 50, "boolean_assemble");
    r.item("tb_bodies", 55, "union_trim");
    r.family(
        "tb_bodies",
        Family {
            name: "fam_body",
            commands: &["insert_body", "insert_in_new_body", "change_main_body"],
        },
    );
    r.family(
        "tb_bodies",
        Family {
            name: "fam_boolean",
            commands: &[
                "boolean_add",
                "boolean_remove",
                "boolean_intersect",
                "boolean_assemble",
                "union_trim",
                "remove_lump",
            ],
        },
    );
    // A flat face or a sketch for the cutting machine; also in the
    // contextual menu of both (the window shows it there).
    r.command(
        Cmd::new("outline_dxf")
            .create(|_| Box::new(crate::commands::OutlineDxf::default()))
            .order(1016),
    );
    r.menu(Menu::File, 63, "outline_dxf");
    r.tree_menu(90, TreeMenuEntry::Command("define_in_work_object"));
    r.tree_menu(91, TreeMenuEntry::Command("insert_in_new_body"));
    r.tree_menu(92, TreeMenuEntry::Command("change_main_body"));
    r.feature(FeatureHooks {
        kind: "Body",
        command: Some("insert_body"),
        tree_icon: "tree_body",
    });
    r.feature(FeatureHooks {
        kind: "Add",
        command: Some("boolean_add"),
        tree_icon: "boolean_add",
    });
    r.feature(FeatureHooks {
        kind: "Remove",
        command: Some("boolean_remove"),
        tree_icon: "boolean_remove",
    });
    r.feature(FeatureHooks {
        kind: "Intersect",
        command: Some("boolean_intersect"),
        tree_icon: "boolean_intersect",
    });
    r.feature(FeatureHooks {
        kind: "Assemble",
        command: Some("boolean_assemble"),
        tree_icon: "boolean_assemble",
    });
    r.feature(FeatureHooks {
        kind: "UnionTrim",
        command: Some("union_trim"),
        tree_icon: "union_trim",
    });
    super::mould_halves::register(r);
    super::mould_holes::register(r);
    r.help(crate::help::part_bodies::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    ("outline_dxf", "Outline as DXF...", ""),
    ("outline_dxf_title", "Outline as DXF", ""),
    ("prompt_outline_dxf", "Select a flat face or a sketch", ""),
    ("f_outline_object", "Face or Sketch", ""),
    ("f_outline_size", "Size", ""),
    ("f_outline_unit", "Unit of the File", ""),
    ("f_outline_help", "Construction Elements", ""),
    ("f_outline_corner", "Lower Left Corner at the Origin", ""),
    ("f_outline_plain", "Curves as Short Lines", ""),
    ("outline_refused", "{}", ""),
    ("err_outline_pick", "Select a flat face or a sketch", ""),
    ("err_outline_not_flat", "The face is not flat: only a flat one has a true outline", ""),
    ("err_outline_none", "There is no outline to write", ""),
    ("err_outline_curve", "An edge of the face cannot be written as a curve", ""),
    // Bodies and boolean features
    ("tb_bodies", "BODIES", "GÖVDELER"),
    ("fam_boolean", "Boolean Operations", "Boolean İşlemleri"),
    ("insert_body", "Body", "Gövde"),
    ("insert_body_title", "Insert Body", "Gövde Ekle"),
    (
        "define_in_work_object",
        "Define In Work Object",
        "Çalışılan Nesne Olarak Tanımla",
    ),
    (
        "define_in_work_object_title",
        "Define In Work Object",
        "Çalışılan Nesne Olarak Tanımla",
    ),
    ("boolean_add", "Add", "Ekle"),
    ("boolean_add_title", "Add", "Ekle"),
    ("boolean_remove", "Remove", "Çıkar"),
    ("boolean_remove_title", "Remove", "Çıkar"),
    ("boolean_intersect", "Intersect", "Kesiştir"),
    ("boolean_intersect_title", "Intersect", "Kesiştir"),
    ("boolean_assemble", "Assemble", "Birleştir"),
    ("boolean_assemble_title", "Assemble", "Birleştir"),
    // Union Trim
    ("union_trim", "Union Trim", "Union Trim"),
    ("union_trim_title", "Union Trim Definition", "Union Trim Definition"),
    ("prompt_union_trim_remove", "Select a face of each piece to remove, of either body; then OK", "Select a face of each piece to remove, of either body; then OK"),
    ("prompt_union_trim_keep", "Select a face of each piece to keep, of either body; then OK", "Select a face of each piece to keep, of either body; then OK"),
    ("f_union_trim_body", "Trim", "Trim"),
    ("f_union_trim_with", "With", "With"),
    ("f_union_trim_remove", "Faces to remove", "Faces to remove"),
    ("f_union_trim_keep", "Faces to keep", "Faces to keep"),
    ("f_union_trim_middle", "The piece both share goes", ""),
    ("err_union_trim_touching", "The pieces left touch only along an edge or at a point, so they make no solid: keep what both share", ""),
    ("f_union_trim_state", "Note", "Note"),
    ("err_union_trim_no_faces", "Select a face of a piece to remove or to keep, or let the piece both share go", ""),
    ("err_union_trim_no_body", "Union Trim needs material in the target body", "Union Trim needs material in the target body"),
    ("err_union_trim_negative", "This body holds removed material (it begins with a pocket or a hole): Union Trim takes bodies of material only", "This body holds removed material (it begins with a pocket or a hole): Union Trim takes bodies of material only"),
    ("err_union_trim_inside", "This face lies inside the other body, so it bounds no piece that stands out of it", "This face lies inside the other body, so it bounds no piece that stands out of it"),
    ("err_union_trim_both", "A piece is both to remove and to keep", "A piece is both to remove and to keep"),
    ("err_union_trim_empty", "The two bodies have no material in common, so nothing is left without these pieces", "The two bodies have no material in common, so nothing is left without these pieces"),
    ("err_union_trim_other", "This face belongs to neither of the two bodies", "This face belongs to neither of the two bodies"),
    // Features moved between bodies
    ("fam_body", "Bodies", "Bodies"),
    ("insert_in_new_body", "Insert in New Body", "Insert in New Body"),
    ("insert_in_new_body_title", "Insert in New Body", "Insert in New Body"),
    ("change_main_body", "Change Main Body", "Change Main Body"),
    ("change_main_body_title", "Change Main Body", "Change Main Body"),
    ("prompt_main_body", "Select the body that becomes the main body; then OK", "Select the body that becomes the main body; then OK"),
    ("prompt_new_body", "Select the features that go into a body of their own; then OK", "Select the features that go into a body of their own; then OK"),
    ("f_main_body", "Main body", "Main body"),
    ("f_new_body_features", "Features", "Features"),
    ("f_regroup_state", "Note", "Note"),
    ("err_main_body_none", "Select a body", "Select a body"),
    ("err_main_body_used", "This body is operated by a boolean feature, so it cannot be the main body", "This body is operated by a boolean feature, so it cannot be the main body"),
    ("err_new_body_none", "Select the features of a body that go into a new body", "Select the features of a body that go into a new body"),
    ("err_new_body_other", "All features must be of one body, and this one is not", "All features must be of one body, and this one is not"),
    ("err_new_body_no_solid", "Select at least one feature that makes or removes material", "Select at least one feature that makes or removes material"),
    ("err_new_body_works_on", "A selected feature works on this one: select it too", "A selected feature works on this one: select it too"),
    ("err_new_body_between", "This feature stands between the selected ones and needs one of them: select it too, or move it after them", "This feature stands between the selected ones and needs one of them: select it too, or move it after them"),
    ("err_new_body_cycle", "The selected features need the rest of the body and the rest needs them", "The selected features need the rest of the body and the rest needs them"),
    ("f_bool_add", "Add", "Ekle"),
    ("f_bool_remove", "Remove", "Çıkar"),
    ("f_bool_intersect", "Intersect", "Kesiştir"),
    ("f_bool_assemble", "Assemble", "Birleştir"),
    ("f_bool_to", "To", "Hedef"),
    ("f_bool_from", "From", "Kaynak"),
    ("f_bool_state", "Note", "Not"),
    (
        "prompt_bool_body",
        "Select the body to operate",
        "İşlem yapılacak gövdeyi seçin",
    ),
    (
        "prompt_bool_target",
        "Select the target body",
        "Hedef gövdeyi seçin",
    ),
    (
        "prompt_bool_define",
        "Check the bodies, then OK",
        "Gövdeleri denetleyin, sonra Tamam",
    ),
    (
        "err_bool_no_body",
        "Select the body to operate",
        "İşlem yapılacak gövdeyi seçin",
    ),
    (
        "err_bool_no_target",
        "Select the target body",
        "Hedef gövdeyi seçin",
    ),
    (
        "err_bool_self",
        "A body cannot be operated into itself",
        "Bir gövde kendisine uygulanamaz",
    ),
    (
        "err_bool_main",
        "The main body (PartBody) cannot be operated into another body",
        "Ana gövde (PartBody) başka bir gövdeye uygulanamaz",
    ),
    (
        "err_bool_used",
        "This body is already operated by another boolean feature",
        "Bu gövde zaten başka bir boolean özelliğinde kullanılıyor",
    ),
    (
        "err_bool_cycle",
        "The target body depends on the operated body: the operation would make a cycle",
        "Hedef gövde işlenen gövdeye bağlı: işlem bir döngü oluşturur",
    ),
    (
        "err_bool_body_empty",
        "The operated body has no material",
        "İşlenen gövdede malzeme yok",
    ),
    (
        "err_remove_no_body",
        "Remove needs material in the target body",
        "Çıkarma için hedef gövdede malzeme olmalı",
    ),
    (
        "err_remove_empty",
        "Removing the body leaves no material",
        "Gövdeyi çıkarmak malzeme bırakmıyor",
    ),
    (
        "err_intersect_no_body",
        "Intersect needs material in the target body",
        "Kesiştirme için hedef gövdede malzeme olmalı",
    ),
    (
        "err_intersect_empty",
        "The bodies have no material in common",
        "Gövdelerin ortak malzemesi yok",
    ),
    (
        "err_cycle",
        "The feature depends on itself through other features (a cycle)",
        "Özellik başka özellikler üzerinden kendisine bağlı (döngü)",
    ),
    (
        "err_other_body",
        "This face belongs to another body: a dress-up works on its own body only",
        "Bu yüz başka bir gövdeye ait: bir bitirme özelliği yalnız kendi gövdesinde çalışır",
    ),
    (
        "err_in_work_consumed",
        "The body in work is consumed by a boolean and does not have this face or edge: define In Work Object on the boolean or its body to dress up the result",
        "Çalışılan gövde bir Boole işleminde kullanıldı ve bu yüz ya da kenar onda yok: sonucu işlemek için Boole özelliğini ya da gövdesini çalışma nesnesi yapın",
    ),
    (
        "w_consumed_by",
        ", consumed by ",
        ", kullanan: ",
    ),
    (
        "err_in_work_none",
        "Select a body, or the last feature of a body",
        "Bir gövde ya da bir gövdenin son özelliğini seçin",
    ),
    (
        "chk_outside_body",
        "{} is not in a body (it comes before the first body)",
        "{} bir gövdede değil (ilk gövdeden önce geliyor)",
    ),
    (
        "chk_bad_operand",
        "{} operates feature {}, which is not a body other than the main body",
        "{}, ana gövdeden başka bir gövde olmayan {} özelliğini işliyor",
    ),
    (
        "chk_operated_twice",
        "the body {} is operated by two boolean features",
        "{} gövdesi iki boolean özelliğinde kullanılıyor",
    ),
    (
        "chk_body_cycle",
        "the body {} is operated into itself through other bodies",
        "{} gövdesi başka gövdeler üzerinden kendisine uygulanıyor",
    ),
    (
        "chk_in_work",
        "the In Work Object {} is not a body",
        "çalışılan nesne {} bir gövde değil",
    ),
];
