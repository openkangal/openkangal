// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `tree_ops`: Operations of the specification tree.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::Menu;
use crate::registry::{Cmd, Registrar};
use crate::workbench::TreeMenuEntry;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("reorder")
            .on(PD)
            .create(|_| Box::new(tree_ops::Reorder::new()))
            .order(1060),
    );
    r.command(
        Cmd::new("deactivate")
            .on(PD)
            .create(|_| Box::new(tree_ops::Activation::new(false)))
            .order(1070),
    );
    r.command(
        Cmd::new("activate")
            .on(PD)
            .create(|_| Box::new(tree_ops::Activation::new(true)))
            .order(1080),
    );
    r.command(
        Cmd::new("replace")
            .on(PD)
            .create(|_| Box::new(replace::Replace::new()))
            .order(1085),
    );
    r.command(Cmd::new("parents_children").on(PD).order(1090));
    r.command(
        Cmd::new("feature_net")
            .on(PD)
            .create(|_| Box::new(overview::DependenceNet::default())),
    );
    r.command(
        Cmd::new("feature_times")
            .on(PD)
            .create(|_| Box::new(overview::FeatureTimes::default())),
    );
    r.menu(Menu::Tools, 32, "feature_net");
    r.menu(Menu::Tools, 33, "feature_times");
    r.command(Cmd::new("cut").on(PD).shortcut("Ctrl+X").order(1100));
    r.command(Cmd::new("copy").on(PD).shortcut("Ctrl+C").order(1110));
    r.command(Cmd::new("paste").on(PD).shortcut("Ctrl+V").order(1120));
    r.command(
        Cmd::new("paste_special")
            .on(PD)
            .create(|_| Box::new(paste_special::PasteSpecial::new()))
            .order(1125),
    );
    r.command(
        Cmd::new("rename")
            .on(PD)
            .create(|_| Box::new(object_properties::ObjectProperties::new()))
            .order(1130),
    );
    r.menu(Menu::Edit, 50, "cut");
    r.menu(Menu::Edit, 60, "copy");
    r.menu(Menu::Edit, 70, "paste");
    r.menu(Menu::Edit, 75, "paste_special");
    r.menu(Menu::Edit, 80, "replace");
    r.tree_menu(100, TreeMenuEntry::Command("reorder"));
    r.tree_menu(105, TreeMenuEntry::Command("replace"));
    r.tree_menu(110, TreeMenuEntry::Command("parents_children"));
    r.tree_menu(120, TreeMenuEntry::Command("deactivate"));
    r.tree_menu(130, TreeMenuEntry::Command("activate"));
    r.tree_menu(140, TreeMenuEntry::Separator);
    r.tree_menu(150, TreeMenuEntry::Command("cut"));
    r.tree_menu(160, TreeMenuEntry::Command("copy"));
    r.tree_menu(170, TreeMenuEntry::Command("paste"));
    r.tree_menu(175, TreeMenuEntry::Command("paste_special"));
    r.tree_menu(180, TreeMenuEntry::Command("rename"));
    r.help(crate::help::tree_ops::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Tree operations (features.md §15).
    ("tree_drop_move", "Move {} after {} (Ctrl: copy)", ""),
    ("tree_drop_copy", "Copy {} into {}", ""),
    ("tree_drop_nowhere", "A copy goes into a body or a geometrical set", ""),
    ("reorder", "Reorder...", "Yeniden Sırala..."),
    ("reorder_title", "Reorder", "Yeniden Sırala"),
    ("f_reorder_feature", "Feature", "Özellik"),
    ("f_reorder_after", "After", "Sonrası"),
    ("f_reorder_state", "Reorder", "Yeniden sıralama"),
    (
        "prompt_reorder_feature",
        "Select the feature to move",
        "Taşınacak özelliği seçin",
    ),
    (
        "prompt_reorder_after",
        "Select the feature it is to follow, or a body to put it first",
        "Ardından geleceği özelliği, ya da başa koymak için bir gövdeyi seçin",
    ),
    (
        "prompt_reorder_ok",
        "Click OK to move the feature",
        "Özelliği taşımak için Tamam'a tıklayın",
    ),
    (
        "err_reorder_no_feature",
        "Select the feature to move",
        "Taşınacak özelliği seçin",
    ),
    (
        "err_reorder_no_after",
        "Select the feature it is to follow",
        "Ardından geleceği özelliği seçin",
    ),
    (
        "err_reorder_kind",
        "Only a sketch or a solid feature of a body can be reordered",
        "Yalnız bir gövdenin çizimi ya da katı özelliği yeniden sıralanabilir",
    ),
    (
        "err_reorder_absorbed",
        "The sketch belongs to its feature: reorder the feature, the sketch moves with it",
        "Çizim özelliğine aittir: özelliği taşıyın, çizim onunla gider",
    ),
    (
        "err_reorder_self",
        "A feature cannot follow itself",
        "Bir özellik kendi ardından gelemez",
    ),
    (
        "err_reorder_target",
        "Select a feature of a body, or a body",
        "Bir gövdenin özelliğini ya da bir gövdeyi seçin",
    ),
    (
        "err_reorder_boolean",
        "A boolean feature stays in its target body: redefine it to change the target",
        "Boole özelliği hedef gövdesinde kalır: hedefi değiştirmek için yeniden tanımlayın",
    ),
    (
        "err_reorder_before_parent",
        "It would come before a feature it uses",
        "Kullandığı bir özellikten önceye gelirdi",
    ),
    (
        "err_reorder_after_child",
        "It would come after a feature that uses it",
        "Onu kullanan bir özellikten sonraya gelirdi",
    ),
    (
        "err_reorder_cycle",
        "It would make a cycle of references",
        "Bir başvuru döngüsü oluştururdu",
    ),
    (
        "err_reorder_invalid",
        "The objects of a pattern must stay in the pattern's body",
        "Bir örüntünün nesneleri örüntünün gövdesinde kalmalıdır",
    ),
    ("feature_net", "Net of Features...", ""),
    ("feature_net_title", "Net of Features", ""),
    ("prompt_feature_net", "Click a feature to see what it reads and what reads it", ""),
    ("fn_picture", "Net", ""),
    ("fn_reads", "Reads", ""),
    ("fn_read_by", "Read by", ""),
    ("fn_all", "Every line, also the needless ones", ""),
    ("fn_note", "Note", ""),
    ("fn_ring", "Some features read each other in a ring, so there is no order to draw", ""),
    ("fn_cut", "More than 300 features: only two steps around the chosen one are shown", ""),
    ("feature_times", "Time per Feature...", ""),
    ("feature_times_title", "Time per Feature", ""),
    ("prompt_feature_times", "Click a row to select the feature", ""),
    ("ft_list", "Features, slowest first", ""),
    ("ft_feature", "Feature", ""),
    ("ft_ms", "ms", ""),
    ("ft_share", "Share", ""),
    ("ft_when", "Computed", ""),
    ("ft_now", "now", ""),
    ("ft_kept", "earlier, kept", ""),
    ("ft_rest", "The rest", ""),
    ("ft_side_by_side", "Some ran side by side", ""),
    ("ft_total", "The last update took", ""),
    ("ft_all", "All features, computed one after the other", ""),
    ("value_copy", "Copy", ""),
    ("value_copy_exact", "Copy with every digit", ""),
    ("value_copy_all", "Copy all values", ""),
    ("deactivate", "Deactivate", "Devre Dışı Bırak"),
    ("deactivate_title", "Deactivate", "Devre Dışı Bırak"),
    ("activate", "Activate", "Etkinleştir"),
    ("activate_title", "Activate", "Etkinleştir"),
    ("f_deact_objects", "Deactivate", "Devre dışı"),
    ("f_deact_children", "Children", "Alt özellikler"),
    (
        "f_deact_all",
        "Deactivate all children",
        "Tüm alt özellikleri devre dışı bırak",
    ),
    ("f_deact_state", "State", "Durum"),
    ("f_act_objects", "Activate", "Etkinleştir"),
    (
        "f_act_parents",
        "Deactivated parents",
        "Devre dışı üst özellikler",
    ),
    (
        "f_act_all",
        "Activate all parents",
        "Tüm üst özellikleri etkinleştir",
    ),
    (
        "f_act_children",
        "Deactivated children",
        "Devre dışı alt özellikler",
    ),
    (
        "f_act_all_children",
        "Activate all children",
        "Tüm alt özellikleri etkinleştir",
    ),
    (
        "prompt_deactivate",
        "Select the feature to deactivate",
        "Devre dışı bırakılacak özelliği seçin",
    ),
    (
        "prompt_activate",
        "Select the deactivated feature to activate",
        "Etkinleştirilecek devre dışı özelliği seçin",
    ),
    (
        "prompt_tree_ok",
        "Click OK to go on",
        "Devam etmek için Tamam'a tıklayın",
    ),
    (
        "err_deact_none",
        "Select a feature to deactivate",
        "Devre dışı bırakılacak bir özellik seçin",
    ),
    (
        "err_act_none",
        "Select a deactivated feature",
        "Devre dışı bir özellik seçin",
    ),
    (
        "err_deact_kind",
        "Only an active sketch or solid feature can be deactivated",
        "Yalnız etkin bir çizim ya da katı özellik devre dışı bırakılabilir",
    ),
    (
        "err_act_kind",
        "Only a deactivated feature can be activated",
        "Yalnız devre dışı bir özellik etkinleştirilebilir",
    ),
    ("err_switched", "A formula, a rule or a table says whether this feature is there: change it there", ""),
    ("tree_child", "Child", "Alt"),
    ("tree_parent", "Parent", "Üst"),
    ("replace", "Replace...", ""),
    ("replace_title", "Replace", ""),
    ("prompt_replace_old", "Select the element to replace: a sketch, plane, face, edge, curve or surface", ""),
    ("prompt_replace_new", "Select the element that takes its place", ""),
    ("f_replace_old", "Replace", ""),
    ("f_replace_new", "With", ""),
    ("f_replace_delete", "Delete the replaced element", ""),
    ("f_replace_users", "Used by", ""),
    ("f_replace_state", "Note", ""),
    ("err_replace_no_old", "Select the element to replace", ""),
    ("err_replace_no_new", "Select the element that takes its place", ""),
    ("err_replace_same", "This is the same element", ""),
    ("err_replace_unused", "No feature that can take the new element refers to the old one", ""),
    ("err_replace_misfit", "This feature cannot use the new element in the place of the old one", ""),
    (
        "err_replace_curves",
        "This feature names a curve of the old sketch by its number, and the new sketch has another curve or none under it: redefine the feature instead",
        "",
    ),
    ("err_replace_cycle", "The new element depends on a feature that would refer to it", ""),
    ("err_replace_body", "The new body cannot take the place of the old one: it is the main body or already operated", ""),
    ("f_delete_parents", "Delete exclusive parents", ""),
    ("f_delete_parents_list", "Used by nothing else", ""),
    ("f_delete_objects", "Delete", "Sil"),
    ("f_delete_children", "Children", "Alt özellikler"),
    (
        "f_delete_kept",
        "Kept, losing the deleted edges",
        "Kalır, silinen kenarları kaybeder",
    ),
    ("tree_kept_dress_up", "Kept", "Kalır"),
    (
        "f_delete_all",
        "Delete all children",
        "Tüm alt özellikleri sil",
    ),
    (
        "err_delete_none",
        "Select what to delete",
        "Silinecek olanı seçin",
    ),
    (
        "parents_children",
        "Parents/Children...",
        "Üstler/Altlar...",
    ),
    (
        "parents_children_title",
        "Parents and Children",
        "Üstler ve Altlar",
    ),
    ("pc_parents", "Parents", "Üstler"),
    ("pc_children", "Children", "Altlar"),
    (
        "pc_intro",
        "Double-click a box to put it in the middle",
        "Ortaya almak için bir kutuya çift tıklayın",
    ),
    ("pc_none", "None", "Yok"),
    ("pc_close", "Close", "Kapat"),
    ("cut", "Cut", "Kes"),
    ("copy", "Copy", "Kopyala"),
    ("paste", "Paste", "Yapıştır"),
    // Paste Special (paste-special.md).
    ("paste_special", "Paste Special...", "Paste Special..."),
    ("paste_special_title", "Paste Special", "Paste Special"),
    ("f_ps_target", "Paste into", "Paste into"),
    ("f_ps_mode", "Paste as", "Paste as"),
    (
        "ps_as_specified",
        "As specified in Part document",
        "As specified in Part document",
    ),
    (
        "ps_as_result_link",
        "As Result With Link",
        "As Result With Link",
    ),
    ("ps_as_result", "As Result", "As Result"),
    (
        "prompt_paste_special_target",
        "Select the body or geometrical set to paste into",
        "Select the body or geometrical set to paste into",
    ),
    (
        "prompt_paste_special_ok",
        "Choose how to paste, then click OK",
        "Choose how to paste, then click OK",
    ),
    (
        "err_paste_special_empty",
        "Nothing has been copied",
        "Nothing has been copied",
    ),
    (
        "err_paste_special_target",
        "Select the body or geometrical set to paste into",
        "Select the body or geometrical set to paste into",
    ),
    (
        "err_paste_special_result_only",
        "Only a solid was copied (the body of a feature in a geometrical set): paste it As Result",
        "Only a solid was copied (the body of a feature in a geometrical set): paste it As Result",
    ),
    (
        "err_paste_special_no_result",
        "No body with a solid was copied: As Result pastes the solids of copied bodies",
        "No body with a solid was copied: As Result pastes the solids of copied bodies",
    ),
    (
        "err_paste_link_same_part",
        "A result is linked to another part only; paste As Result here",
        "A result is linked to another part only; paste As Result here",
    ),
    ("rename", "Rename", "Yeniden Adlandır"),
    ("ud_deactivate", "Deactivate", "Devre Dışı Bırak"),
    ("tree_deactivated", "Deactivated", "Devre dışı"),
    (
        "tree_not_applied",
        "After the In Work Object: not applied",
        "Çalışılan nesneden sonra: uygulanmadı",
    ),
];
