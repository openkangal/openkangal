// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `part_pattern`: Mirror and the patterns of Part Design.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::FeatureHooks;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;
use crate::workbench::{Family, TreeMenuEntry};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("part_mirror")
            .on(PD)
            .create(|_| Box::new(PatternCommand::new(pattern::Kind::Mirror)))
            .order(1000),
    );
    r.command(
        Cmd::new("rect_pattern")
            .on(PD)
            .create(|cx| Box::new(PatternCommand::fresh(pattern::Kind::Rect, &cx.options)))
            .order(1010),
    );
    r.command(
        Cmd::new("circ_pattern")
            .on(PD)
            .create(|cx| Box::new(PatternCommand::fresh(pattern::Kind::Circ, &cx.options)))
            .order(1020),
    );
    r.command(
        Cmd::new("user_pattern")
            .on(PD)
            .create(|cx| Box::new(PatternCommand::fresh(pattern::Kind::User, &cx.options)))
            .order(1240),
    );
    r.command(
        Cmd::new("explode_pattern")
            .on(PD)
            .create(|cx| Box::new(ExplodePatternCommand::new(cx)))
            .order(1245),
    );
    r.tree_menu(93, TreeMenuEntry::Command("explode_pattern"));
    // Mirror single, the patterns a family, in the TRANSFORM group.
    r.item("tb_transform", 50, "part_mirror");
    r.item("tb_transform", 60, "rect_pattern");
    r.item("tb_transform", 70, "circ_pattern");
    r.item("tb_transform", 80, "user_pattern");
    r.item("tb_transform", 85, "explode_pattern");
    r.family(
        "tb_transform",
        Family {
            name: "fam_pattern",
            commands: &[
                "rect_pattern",
                "circ_pattern",
                "user_pattern",
                "explode_pattern",
            ],
        },
    );
    r.feature(FeatureHooks {
        kind: "RectPattern",
        command: Some("rect_pattern"),
        tree_icon: "rect_pattern",
    });
    r.feature(FeatureHooks {
        kind: "CircPattern",
        command: Some("circ_pattern"),
        tree_icon: "circ_pattern",
    });
    r.feature(FeatureHooks {
        kind: "UserPattern",
        command: Some("user_pattern"),
        tree_icon: "user_pattern",
    });
    r.feature(FeatureHooks {
        kind: "Mirror",
        command: Some("part_mirror"),
        tree_icon: "part_mirror",
    });
    r.help(crate::help::part_pattern::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Mirror and patterns
    ("part_mirror", "Mirror", "Mirror"),
    ("part_mirror_title", "Mirror Definition", "Mirror Tanımı"),
    ("rect_pattern", "Rectangular Pattern", "Rectangular Pattern"),
    (
        "rect_pattern_title",
        "Rectangular Pattern Definition",
        "Rectangular Pattern Tanımı",
    ),
    ("circ_pattern", "Circular Pattern", "Circular Pattern"),
    (
        "circ_pattern_title",
        "Circular Pattern Definition",
        "Circular Pattern Tanımı",
    ),
    ("fam_pattern", "Patterns", "Desenler"),
    ("f_pat_first", "First Direction", "Birinci Yön"),
    ("f_pat_second", "Second Direction", "İkinci Yön"),
    ("f_pat_mode1", "Parameters", "Parametreler"),
    ("f_pat_mode2", "Parameters", "Parametreler"),
    ("f_pat_instances1", "Instance(s)", "Kopya sayısı"),
    ("f_pat_instances2", "Instance(s)", "Kopya sayısı"),
    ("f_pat_spacing1", "Spacing", "Aralık"),
    ("f_pat_spacing2", "Spacing", "Aralık"),
    ("f_pat_length1", "Length", "Uzunluk"),
    ("f_pat_length2", "Length", "Uzunluk"),
    ("f_pat_reference1", "Reference element", "Referans eleman"),
    ("f_pat_reference2", "Reference element", "Referans eleman"),
    ("f_pat_reversed1", "Reverse", "Ters çevir"),
    ("f_pat_reversed2", "Reverse", "Ters çevir"),
    (
        "pat_mode_instances_spacing",
        "Instance(s) & Spacing",
        "Kopya sayısı ve aralık",
    ),
    (
        "pat_mode_instances_length",
        "Instance(s) & Length",
        "Kopya sayısı ve uzunluk",
    ),
    (
        "pat_mode_spacing_length",
        "Spacing & Length",
        "Aralık ve uzunluk",
    ),
    ("f_cp_mode", "Parameters", "Parametreler"),
    (
        "cp_mode_instances_angle",
        "Instance(s) & angular spacing",
        "Kopya sayısı ve açı aralığı",
    ),
    (
        "cp_mode_instances_total",
        "Instance(s) & total angle",
        "Kopya sayısı ve toplam açı",
    ),
    ("cp_mode_complete_crown", "Complete crown", "Tam çember"),
    (
        "cp_mode_angle_total",
        "Angular spacing & total angle",
        "Açı aralığı ve toplam açı",
    ),
    ("f_cp_instances", "Instance(s)", "Kopya sayısı"),
    ("f_cp_angle", "Angular spacing", "Açı aralığı"),
    ("f_cp_total", "Total angle", "Toplam açı"),
    ("f_cp_axis", "Reference element", "Referans eleman"),
    ("f_cp_reversed", "Reverse", "Ters çevir"),
    ("f_mirror_element", "Mirroring element", "Ayna elemanı"),
    ("f_mirror_objects", "Object to mirror", "Aynalanacak nesne"),
    ("f_pat_objects", "Object to pattern", "Çoğaltılacak nesne"),
    ("f_pat_current_solid", "Object", "Nesne"),
    (
        "pat_current_solid",
        "Current solid (the whole body)",
        "Geçerli katı (bütün gövde)",
    ),
    ("f_pat_overlap", "Warning", "Uyarı"),
    (
        "pat_overlap",
        "The instances overlap each other: they fuse into one block.",
        "Kopyalar birbirine biniyor: tek blok olarak birleşir.",
    ),
    ("f_pat_instance", "Instance", "Kopya"),
    ("f_pat_skip", "Remove / Restore", "Kaldır / Geri al"),
    ("f_pat_skipped", "Removed", "Kaldırılanlar"),
    ("pat_none", "none", "yok"),
    ("f_pattern_state", "Note", "Not"),
    (
        "prompt_pat_direction",
        "Select the direction (a plane, a planar face, a straight edge, a line) or a curve to go along",
        "Yönü seçin: bir düzlem, düzlemsel yüz, düz kenar ya da çizgi",
    ),
    (
        "prompt_pat_axis",
        "Select the axis: a straight edge, a line or a cylindrical face",
        "Ekseni seçin: düz bir kenar, bir çizgi ya da silindirik bir yüz",
    ),
    (
        "prompt_mirror_element",
        "Select the mirroring element: a plane or a planar face",
        "Ayna elemanını seçin: bir düzlem ya da düzlemsel bir yüz",
    ),
    (
        "prompt_pat_objects",
        "Select the features to copy, or the body for its current solid",
        "Kopyalanacak özellikleri ya da geçerli katısı için gövdeyi seçin",
    ),
    (
        "prompt_pat_define",
        "Define the pattern, then click OK",
        "Deseni tanımlayın, sonra Tamam'a tıklayın",
    ),
    (
        "err_pattern_no_body",
        "The body has no material to copy yet: pad or shaft something first",
        "Gövdede henüz kopyalanacak malzeme yok: önce bir şey uzatın",
    ),
    (
        "err_pattern_object_kind",
        "Transformations cannot be copied: pick features that add or remove material (pads, pockets, holes, shells, joined bodies), fillets, chamfers or patterns",
        "Dönüşümler ve boolean özellikleri kopyalanamaz: pad, pocket, shaft, groove, hole, fillet, chamfer ya da desen seçin",
    ),
    (
        "err_pattern_list_dress_up_first",
        "A list of features cannot begin with a dress-up: add the feature it dresses to the list, or copy the dress-up alone",
        "Bir özellik listesi bir kaplama özelliğiyle başlayamaz: kapladığı özelliği listeye ekleyin ya da kaplamayı tek başına kopyalayın",
    ),
    (
        "err_pattern_keep_specs_list",
        "Keep specifications works with one feature, not a list: keep one feature, or clear Keep specifications",
        "Özellikleri koru bir listeyle değil tek özellikle çalışır: tek özellik bırakın ya da Özellikleri koru'yu kaldırın",
    ),
    (
        "err_pattern_object_solid",
        "A pattern of the whole solid cannot be copied as an object: copy the current solid instead",
        "Tüm katının deseni nesne olarak kopyalanamaz: onun yerine geçerli katıyı kopyalayın",
    ),
    (
        "err_pattern_dress_up_left_out",
        "Made without a copy of a fillet or chamfer",
        "Bir fillet ya da chamfer kopyası olmadan yapıldı",
    ),
    (
        "err_pattern_dress_up_edge",
        "no edge of the copy lies where its edge would be",
        "kopyada kenarının olacağı yerde kenar yok",
    ),
    (
        "err_pattern_chamfer_sides",
        "its edges turn different ways at the copy, so its two lengths would not stay on the same faces; give it equal lengths",
        "kenarları kopyada farklı yönlere dönüyor, iki uzunluğu aynı yüzlerde kalmaz; eşit uzunluk verin",
    ),
    (
        "err_pattern_other_body",
        "The feature belongs to another body: a pattern copies features of its own body",
        "Özellik başka bir gövdeye ait: desen yalnız kendi gövdesinin özelliklerini kopyalar",
    ),
    (
        "err_pattern_object_failed",
        "The feature to copy did not update, so there is nothing to copy",
        "Kopyalanacak özellik güncellenmedi, kopyalanacak bir şey yok",
    ),
    (
        "err_pattern_too_many",
        "Too many instances: at most 1000 in all",
        "Çok fazla kopya: toplam en çok 1000",
    ),
    (
        "err_pattern_spacing",
        "The spacing and the length must be greater than 0",
        "Aralık ve uzunluk 0'dan büyük olmalı",
    ),
    (
        "err_pattern_angle",
        "The angles must be greater than 0",
        "Açılar 0'dan büyük olmalı",
    ),
    (
        "err_pattern_instances",
        "There must be at least one instance",
        "En az bir kopya olmalı",
    ),
    (
        "err_pattern_no_direction",
        "Select the reference element of the first direction",
        "Birinci yönün referans elemanını seçin",
    ),
    (
        "err_pattern_no_second_direction",
        "Select the reference element of the second direction",
        "İkinci yönün referans elemanını seçin",
    ),
    (
        "err_pattern_no_axis",
        "Select the axis: a straight edge, a line or a cylindrical face",
        "Ekseni seçin: düz bir kenar, bir çizgi ya da silindirik bir yüz",
    ),
    (
        "err_mirror_no_element",
        "Select the mirroring element: a plane or a planar face",
        "Ayna elemanını seçin: bir düzlem ya da düzlemsel bir yüz",
    ),
    (
        "err_ref_not_plane",
        "The mirroring element must be a plane or a planar face",
        "Ayna elemanı bir düzlem ya da düzlemsel bir yüz olmalı",
    ),
    (
        "err_pattern_empty",
        "The copies remove all the material of the body",
        "Kopyalar gövdenin bütün malzemesini kaldırıyor",
    ),
    ("face_instance", "instance {} of {}", "{} kopyası, {}"),
    (
        "chk_pattern_object",
        "{} copies feature {}, which is not a feature of its body",
        "{}, kendi gövdesinin özelliği olmayan {} özelliğini kopyalıyor",
    ),
    (
        "chk_pattern_instance",
        "{} removes instance {}, which it does not have",
        "{}, sahip olmadığı {} kopyasını kaldırıyor",
    ),
    ("user_pattern", "User Pattern", "Kullanıcı Deseni"),
    (
        "user_pattern_title",
        "User Pattern Definition",
        "Kullanıcı Deseni Tanımı",
    ),
    ("explode_pattern", "Explode Pattern", ""),
    ("explode_pattern_title", "Explode Pattern", ""),
    ("f_explode_pattern", "Pattern", ""),
    ("f_explode_state", "Note", ""),
    (
        "prompt_explode_pattern",
        "Select the pattern whose instances become features of their own",
        "",
    ),
    ("err_explode_none", "Select a pattern", ""),
    ("err_explode_no_pattern", "This is not a pattern", ""),
    (
        "err_explode_mirror",
        "The other side of a mirror cannot be drawn by a sketch of the same shape: a mirror cannot be exploded",
        "",
    ),
    (
        "err_explode_solid",
        "This pattern copies the whole body: only a pattern of features can be exploded",
        "",
    ),
    (
        "err_explode_not_made",
        "This feature is not made in the last update: repair or update it first",
        "",
    ),
    (
        "err_explode_object",
        "This feature does not move with its sketch (its direction, axis or path lies elsewhere, or it has no sketch): the pattern cannot be exploded",
        "",
    ),
    (
        "err_explode_used",
        "This feature works on the pattern as a whole: change or explode it first",
        "",
    ),
    (
        "err_explode_cycle",
        "The new features would depend on each other in a circle",
        "",
    ),
    (
        "err_explode_fails",
        "This feature would fail with the pattern exploded",
        "",
    ),
    (
        "err_explode_differs",
        "The new features would give another solid, because their limits are found anew at each place: tick Keep specifications in this pattern first",
        "",
    ),
];
