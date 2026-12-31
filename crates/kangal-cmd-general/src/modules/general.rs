// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `general`: Files, undo, the view tools, selection traps and filters, Tools > Options, shortcuts and macros.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Menu, Place};
use crate::workbench::TreeMenuEntry;
use crate::workbench::WorkbenchId::PartDesign as PD;

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("new")
            .shortcut("Ctrl+N")
            .without_document()
            .order(10),
    );
    r.command(
        Cmd::new("open")
            .shortcut("Ctrl+O")
            .without_document()
            .order(20),
    );
    r.command(Cmd::new("save").shortcut("Ctrl+S").order(30));
    r.command(Cmd::new("save_as").order(40));
    r.command(Cmd::new("save_as_new").order(1285));
    r.command(Cmd::new("new_from").without_document().order(1288));
    r.command(Cmd::new("save_all").order(45));
    r.command(Cmd::new("exit").without_document().order(50));
    r.command(Cmd::new("undo").shortcut("Ctrl+Z").order(60));
    r.command(Cmd::new("redo").shortcut("Ctrl+Y, Ctrl+Shift+Z").order(70));
    r.command(
        Cmd::new("delete")
            .shortcut("Del")
            .create(|_| Box::new(tree_ops::DeleteDialog::new()))
            .order(80),
    );
    r.command(Cmd::new("hide_show").order(90));
    r.command(
        Cmd::new("object_properties")
            .shortcut("Alt+Enter")
            .create(|_| Box::new(object_properties::ObjectProperties::new()))
            .order(100),
    );
    r.command(Cmd::new("fit_all").order(110));
    r.command(Cmd::new("normal_view").order(120));
    r.command(Cmd::new("view_iso").order(130));
    r.command(Cmd::new("view_front").order(140));
    r.command(Cmd::new("view_back").order(150));
    r.command(Cmd::new("view_left").order(160));
    r.command(Cmd::new("view_right").order(170));
    r.command(Cmd::new("view_top").order(180));
    r.command(Cmd::new("view_bottom").order(190));
    r.command(Cmd::new("trap_rectangle").order(200));
    r.command(Cmd::new("trap_intersecting").order(210));
    r.command(Cmd::new("view_specifications").shortcut("F3").order(220));
    r.command(Cmd::new("view_origin_axes").on(PD).order(225));
    r.command(Cmd::new("center_graph").order(230));
    r.command(Cmd::new("reframe_on").order(240));
    r.command(Cmd::new("view_shading").order(250));
    r.command(Cmd::new("view_shading_edges").order(260));
    r.command(Cmd::new("view_hidden_edges").order(270));
    r.command(Cmd::new("view_wireframe").order(280));
    r.command(Cmd::new("view_shading_material").order(285));
    r.command(Cmd::new("view_perspective").order(290));
    r.command(Cmd::new("view_parallel").order(300));
    r.command(Cmd::new("filter_point").order(310));
    r.command(Cmd::new("filter_curve").order(320));
    r.command(Cmd::new("filter_surface").order(330));
    r.command(Cmd::new("filter_volume").order(340));
    r.command(Cmd::new("filter_feature").order(341));
    r.command(Cmd::new("filter_geometry").order(342));
    r.command(
        Cmd::new("options")
            .create(|cx| Box::new(options::OptionsCommand::new(cx)))
            .without_document()
            .order(420),
    );
    r.command(
        Cmd::new("document_units")
            .create(|_| Box::new(document_units::DocumentUnits::default()))
            .order(425),
    );
    r.command(Cmd::new("shortcuts").without_document().order(430));
    r.command(Cmd::new("open_guide").without_document().order(434));
    r.command(Cmd::new("about").without_document().order(435));
    r.command(Cmd::new("report_problem").without_document().order(436));
    r.command(Cmd::new("save_bug_report").order(437));
    r.command(Cmd::new("journal_save").order(440));
    r.command(Cmd::new("journal_run").order(450));
    r.command(
        Cmd::new("zoom_area")
            .create(|_| Box::new(zoom_area::ZoomArea))
            .order(1030),
    );
    r.command(Cmd::new("swap_visible_space").on(PD).order(1040));
    // Freeform analysis views: toggles of the view, not features.
    r.command(Cmd::new("view_zebra").order(1050));
    r.command(Cmd::new("view_curvature_comb").order(1060));
    r.group(Group {
        name: "tb_standard",
        place: Place::QuickAccess,
        order: 10,
        large: &[],
        small: &[],
    });
    r.item("tb_standard", 10, "new");
    r.item("tb_standard", 20, "open");
    r.item("tb_standard", 30, "save");
    r.item("tb_standard", 40, "undo");
    r.item("tb_standard", 50, "redo");
    r.group(Group {
        name: "tb_view",
        place: Place::Navigation,
        order: 10,
        large: &[],
        small: &[],
    });
    r.item("tb_view", 10, "fit_all");
    r.item("tb_view", 20, "normal_view");
    r.item("tb_view", 30, "view_iso");
    r.item("tb_view", 40, "view_front");
    r.item("tb_view", 50, "view_back");
    r.item("tb_view", 60, "view_left");
    r.item("tb_view", 70, "view_right");
    r.item("tb_view", 80, "view_top");
    r.item("tb_view", 90, "view_bottom");
    r.item("tb_view", 100, "hide_show");
    r.item("tb_view", 110, "swap_visible_space");
    r.group(Group {
        name: "tb_view_mode",
        place: Place::Navigation,
        order: 20,
        large: &[],
        small: &[],
    });
    r.item("tb_view_mode", 10, "view_shading");
    r.item("tb_view_mode", 20, "view_shading_edges");
    r.item("tb_view_mode", 30, "view_hidden_edges");
    r.item("tb_view_mode", 40, "view_wireframe");
    r.item("tb_view_mode", 50, "view_shading_material");
    r.item("tb_view_mode", 60, "view_hidden_removed");
    r.item("tb_view_mode", 64, "view_smooth_fast");
    r.item("tb_view_mode", 65, "view_smooth_automatic");
    r.item("tb_view_mode", 66, "view_smooth_fine");
    r.item("tb_view_mode", 67, "view_smooth_finest");
    r.item("tb_view_mode", 70, "view_section");
    // SELECT and FILTER stay lists of single commands: two and four toggles of
    // one kind each, already within the size limit of a group.
    r.group(Group {
        name: "tb_select",
        place: Place::Selection,
        order: 10,
        large: &[],
        small: &[],
    });
    r.item("tb_select", 10, "trap_rectangle");
    r.item("tb_select", 20, "trap_intersecting");
    r.group(Group {
        name: "tb_selection_filter",
        place: Place::Selection,
        order: 20,
        large: &[],
        small: &[],
    });
    r.item("tb_selection_filter", 10, "filter_point");
    r.item("tb_selection_filter", 20, "filter_curve");
    r.item("tb_selection_filter", 30, "filter_surface");
    r.item("tb_selection_filter", 40, "filter_volume");
    r.item("tb_selection_filter", 50, "filter_feature");
    r.item("tb_selection_filter", 60, "filter_geometry");
    r.menu(Menu::File, 10, "new");
    r.menu(Menu::File, 20, "open");
    r.menu(Menu::File, 40, "save");
    r.menu(Menu::File, 50, "save_as");
    r.menu(Menu::File, 52, "save_as_new");
    r.menu(Menu::File, 12, "new_from");
    r.menu(Menu::File, 55, "save_all");
    r.menu(Menu::File, 80, "exit");
    r.menu(Menu::Tools, 10, "options");
    r.menu(Menu::Tools, 12, "document_units");
    r.menu(Menu::Tools, 20, "shortcuts");
    r.menu(Menu::Help, 5, "open_guide");
    r.menu(Menu::Help, 10, "about");
    r.menu(Menu::Help, 20, "report_problem");
    r.menu(Menu::Help, 30, "save_bug_report");
    r.menu(Menu::Tools, 50, "journal_save");
    r.menu(Menu::Tools, 60, "journal_run");
    r.menu(Menu::Edit, 10, "undo");
    r.menu(Menu::Edit, 20, "redo");
    r.menu(Menu::Edit, 30, "delete");
    r.menu(Menu::Edit, 40, "object_properties");
    r.menu(Menu::View, 10, "view_specifications");
    r.menu(Menu::View, 15, "view_origin_axes");
    r.menu(Menu::View, 18, "view_zebra");
    r.menu(Menu::View, 19, "view_curvature_comb");
    r.menu(Menu::View, 20, "center_graph");
    r.menu(Menu::View, 30, "reframe_on");
    r.menu(Menu::View, 40, "zoom_area");
    r.menu(Menu::RenderStyle, 10, "view_perspective");
    r.menu(Menu::RenderStyle, 20, "view_parallel");
    r.tree_menu(10, TreeMenuEntry::Command("center_graph"));
    r.tree_menu(20, TreeMenuEntry::Command("reframe_on"));
    r.tree_menu(30, TreeMenuEntry::Separator);
    r.tree_menu(40, TreeMenuEntry::Definition);
    r.tree_menu(50, TreeMenuEntry::Command("hide_show"));
    r.tree_menu(60, TreeMenuEntry::Command("delete"));
    r.tree_menu(70, TreeMenuEntry::Command("object_properties"));
    r.tree_menu(80, TreeMenuEntry::Separator);
    r.help(crate::help::general::ENTRIES);
    r.strings(TEXT);
    r.strings(super::shortcut_text::TEXT);
    r.strings(crate::commands::small_detail::TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Tables of two columns of numbers in dialogs (cmd-base, pair_table.rs).
    (
        "err_given_no_part",
        "Only a part takes a curve: a product or a component without a file of its own does not",
        "",
    ),
    ("err_pairs_number", "Type a number", ""),
    ("kin_way_rest", "Rests at every row", ""),
    ("kin_way_steady", "Goes through, never beyond the rows", ""),
    ("kin_way_smooth", "Goes through without a jerk", ""),
    (
        "err_pairs_paste",
        "Every line needs two numbers, parted by a tab, a semicolon or a space",
        "",
    ),
    ("tb_standard", "FILE", "DOSYA"),
    ("tb_view", "VIEW", "GÖRÜNÜM"),
    ("tb_selection_filter", "FILTER", "FİLTRE"),
    ("tb_view_mode", "DISPLAY", "GÖSTERİM"),
    ("view_specifications", "Specifications", "Belirtimler"),
    ("view_origin_axes", "Origin Axes", "Başlangıç Eksenleri"),
    ("tb_select", "SELECT", "SEÇİM"),
    (
        "trap_rectangle",
        "Rectangle Selection Trap",
        "Dikdörtgen Seçim Tuzağı",
    ),
    ("trap_intersecting", "Intersecting Trap", "Kesişen Tuzak"),
    ("center_graph", "Center Graph", "Ağacı Ortala"),
    ("reframe_on", "Reframe On", "Üzerine Odaklan"),
    ("view_shading", "Shading", "Gölgeli"),
    (
        "view_shading_edges",
        "Shading with Edges",
        "Kenarlı Gölgeli",
    ),
    (
        "view_hidden_edges",
        "Shading with Edges and Hidden Edges",
        "Kenarlı ve Gizli Kenarlı Gölgeli",
    ),
    ("view_wireframe", "Wireframe", "Tel Kafes"),
    ("view_shading_material", "Shading with Material", ""),
    ("view_perspective", "Perspective", "Perspektif"),
    ("view_parallel", "Parallel", "Paralel"),
    ("filter_point", "Point Filter", "Nokta Filtresi"),
    ("filter_curve", "Curve Filter", "Eğri Filtresi"),
    ("filter_surface", "Surface Filter", "Yüzey Filtresi"),
    ("filter_volume", "Volume Filter", "Hacim Filtresi"),
    ("filter_feature", "Feature Element Filter", "Öznitelik Öğesi Filtresi"),
    (
        "filter_geometry",
        "Geometrical Element Filter",
        "Geometrik Öğe Filtresi",
    ),
    // Commands
    ("new", "New", "Yeni"),
    ("open", "Open...", "Aç..."),
    ("save", "Save", "Kaydet"),
    ("save_as", "Save As...", "Farklı Kaydet..."),
    ("save_as_new", "Save As New Document...", ""),
    ("new_from", "New From...", ""),
    (
        "read_only_file",
        "This document is read-only (its file is): use Save As to make an editable copy",
        "",
    ),
    ("save_all", "Save All", "Save All"),
    (
        "note_save_all_unsaved",
        "Save All: never saved, use Save As for: {}",
        "Save All: never saved, use Save As for: {}",
    ),
    (
        "note_save_all_nothing",
        "Save All: no document has unsaved changes",
        "Save All: no document has unsaved changes",
    ),
    ("exit", "Exit", "Çıkış"),
    ("undo", "Undo", "Geri Al"),
    ("redo", "Redo", "Yinele"),
    ("delete", "Delete", "Sil"),
    ("hide_show", "Hide/Show", "Gizle/Göster"),
    ("fit_all", "Fit All In", "Hepsini Sığdır"),
    ("normal_view", "Normal View", "Dik Görünüm"),
    ("view_iso", "Isometric View", "İzometrik"),
    ("view_front", "Front View", "Ön"),
    ("view_back", "Back View", "Arka"),
    ("view_left", "Left View", "Sol"),
    ("view_right", "Right View", "Sağ"),
    ("view_top", "Top View", "Üst"),
    ("view_bottom", "Bottom View", "Alt"),
    // Tools > Keyboard Shortcuts
    ("shortcuts", "Keyboard Shortcuts...", "Klavye Kısayolları..."),
    ("open_guide", "Guide...", "Kılavuz..."),
    ("about", "About OpenKangal...", "OpenKangal Hakkında..."),
    ("about_title", "About OpenKangal", "OpenKangal Hakkında"),
    (
        "about_tagline",
        "An open-source, parametric CAD program",
        "Açık kaynaklı, parametrik bir CAD programı",
    ),
    ("about_motto", "Don’t draw it. Design it.", ""),
    ("about_format", "File format {}", "Dosya biçimi {}"),
    (
        "report_problem",
        "Report a Problem...",
        "Sorun Bildir...",
    ),
    (
        "about_licence",
        "Free software under the GNU Affero General Public License, version 3 or later (AGPL-3.0-or-later).",
        "GNU Affero Genel Kamu Lisansı, sürüm 3 veya sonrası (AGPL-3.0-or-later) altında özgür yazılım.",
    ),
    (
        "about_fonts",
        "Text is set in Roboto (Apache License 2.0), bundled with the program and embedded in the PDF drawings it writes.",
        "Metinler programla birlikte gelen Roboto (Apache Lisansı 2.0) ile yazılır; yazdığı PDF çizimlerine de gömülür.",
    ),
    (
        "about_source",
        "Source code and the right to receive it:",
        "Source code and the right to receive it:",
    ),
    (
        "about_third_party",
        "Built with open-source libraries under permissive licences. The list with their licences:",
        "Built with open-source libraries under permissive licences. The list with their licences:",
    ),
    ("about_third_party_link", "Third-party licences", "Third-party licences"),
    ("view_zebra", "Zebra", "Zebra"),
    ("view_curvature_comb", "Curvature Comb", "Curvature Comb"),
    ("about_close", "Close", "Kapat"),
    ("shortcuts_title", "Keyboard Shortcuts", "Klavye Kısayolları"),
    (
        "sc_search_hint",
        "Search commands",
        "Komut ara",
    ),
    ("sc_col_command", "Command", "Komut"),
    ("sc_col_where", "Where", "Yer"),
    ("sc_col_keys", "Shortcut", "Kısayol"),
    ("sc_none", "none", "yok"),
    ("sc_assign", "Assign", "Ata"),
    ("sc_clear", "Clear", "Temizle"),
    ("sc_reset", "Reset", "Sıfırla"),
    ("sc_reset_all", "Reset all", "Tümünü sıfırla"),
    ("sc_reassign", "Reassign", "Yeniden ata"),
    ("sc_keep", "Keep", "Koru"),
    (
        "sc_pick",
        "Select a command, then press Assign",
        "Bir komut seçin, sonra Ata'ya basın",
    ),
    (
        "sc_press_key",
        "Press the key combination for {} (Esc stops)",
        "{} için tuş birleşimine basın (Esc durdurur)",
    ),
    (
        "sc_conflict",
        "{} is already the shortcut of {}. Reassign it to {}?",
        "{}, {} komutunun kısayolu. {} komutuna atansın mı?",
    ),
    ("sc_refused", "{} cannot be used: {}", "{} kullanılamaz: {}"),
    (
        "sc_reserved_esc",
        "Esc cancels the running command",
        "Esc çalışan komutu iptal eder",
    ),
    (
        "sc_reserved_enter",
        "Enter is OK in a dialog",
        "Enter, bir iletişim kutusunda Tamam'dır",
    ),
    (
        "sc_reserved_tab",
        "Tab moves between value fields",
        "Tab, değer alanları arasında geçer",
    ),
    (
        "sc_reserved_library",
        "F2 opens the tool library",
        "F2 araç kitaplığını açar",
    ),
    (
        "sc_reserved_search",
        "Ctrl+K goes to the tool search",
        "Ctrl+K araç aramasına gider",
    ),
    (
        "sc_reserved_mode",
        "M switches the mode of the running tool",
        "M çalışan aracın kipini değiştirir",
    ),
    (
        "sc_reserved_tabs",
        "Ctrl+PageUp and Ctrl+PageDown step through the ribbon tabs",
        "Ctrl+PageUp ve Ctrl+PageDown şerit sekmeleri arasında geçer",
    ),
    // Command journal and macros
    ("journal_save", "Save Journal...", "Günlüğü Kaydet..."),
    ("journal_save_title", "Save Journal", "Günlüğü Kaydet"),
    // Diagnostics: Help > Save Bug Report... (docs/design/diagnostics.md)
    (
        "save_bug_report",
        "Save Bug Report...",
        "Hata Raporunu Kaydet...",
    ),
    ("save_bug_report_title", "Save Bug Report", "Hata Raporunu Kaydet"),
    ("journal_run", "Run Macro...", "Makro Çalıştır..."),
    ("journal_run_title", "Run Macro", "Makro Çalıştır"),
    (
        "journal_err_not",
        "This file is not an OpenKangal journal",
        "Bu dosya bir OpenKangal günlüğü değil",
    ),
    (
        "journal_err_newer",
        "This journal was written by a newer version (format {}); this program reads up to format {v}",
        "Bu günlük daha yeni bir sürümle yazılmış (biçim {}); bu program {v} biçimine kadar okur",
    ),
    ("journal_err_line", "Journal line {}: {m}", "Günlük satırı {}: {m}"),
    ("journal_done", "Macro done: {} steps", "Makro bitti: {} adım"),
    (
        "journal_stopped",
        "Macro stopped at step {}: {s} ({r})",
        "Makro {}. adımda durdu: {s} ({r})",
    ),
    (
        "journal_no_exports",
        "; {} request(s) for files were left out",
        "",
    ),
    (
        "journal_why_named",
        "there is no {} in this document",
        "",
    ),
    (
        "journal_why_object",
        "there is no object {} in this document",
        "bu belgede {} numaralı nesne yok",
    ),
    (
        "journal_why_element",
        "there is no element {} in that sketch",
        "o sketch'te {} numaralı öğe yok",
    ),
    (
        "journal_why_constraint",
        "there is no constraint {} in the sketch being edited",
        "düzenlenen sketch'te {} numaralı kısıt yok",
    ),
    (
        "journal_why_value",
        "the value does not fit the row",
        "değer satıra uymuyor",
    ),
    (
        "journal_why_number",
        "a number is out of range",
        "bir sayı aralık dışında",
    ),
    (
        "journal_why_closed",
        "{} is about files, the program itself or the user's own things, which this journal does not reach",
        "",
    ),
    (
        "journal_why_keeps_macro",
        "it keeps the macro {} in the part, which only the user does",
        "",
    ),
    ("journal_whose_title", "Is this journal yours?", ""),
    (
        "journal_whose",
        "It holds steps that a macro of somebody else may not take: {}. Run it only if you \
         recorded it yourself or trust who did.\nRun it?",
        "",
    ),
    ("journal_keeps_macro", "Keep in the Part", ""),
    (
        "journal_why_internal",
        "the step could not be carried out",
        "adım uygulanamadı",
    ),
    (
        "journal_why_no_command",
        "no command is running",
        "çalışan bir komut yok",
    ),
    (
        "journal_why_no_sketch",
        "no sketch is being edited",
        "düzenlenen bir sketch yok",
    ),
    (
        "journal_why_no_point",
        "no command is waiting for a point",
        "nokta bekleyen bir komut yok",
    ),
    (
        "journal_why_field",
        "the open dialog has no row {}",
        "açık pencerede {} satırı yok",
    ),
    (
        "journal_why_no_solid",
        "that object has no solid",
        "bu nesnenin katısı yok",
    ),
    (
        "journal_why_run",
        "the command cannot start now",
        "komut şimdi başlatılamaz",
    ),
    (
        "journal_why_mode",
        "the running tool has no such mode",
        "çalışan aracın böyle bir kipi yok",
    ),
    (
        "journal_why_drag",
        "sketch geometry cannot be dragged now",
        "sketch geometrisi şimdi sürüklenemez",
    ),
    // Tools > Options
    ("options", "Options...", "Seçenekler..."),
    ("document_units", "Document Units...", ""),
    ("prompt_document_units", "Choose the units the document keeps", ""),
    ("f_document_units", "Units", ""),
    ("opt_units_person", "Those of whoever opens it", ""),
    ("status_units_document", "{}, kept by the document", ""),
    (
        "status_units_hover",
        "The units shown. Click to choose the units the document keeps, or your decimal sign",
        "",
    ),
    ("options_title", "Options", "Seçenekler"),
    (
        "prompt_options",
        "Change the options and press OK; Cancel drops the changes",
        "Seçenekleri değiştirin ve Tamam'a basın; İptal değişiklikleri atar",
    ),
    ("o_general", "General", "Genel"),
    ("o_display", "Display", "Görünüm"),
    ("o_sketcher", "Sketcher", "Sketcher"),
    ("o_navigation", "Navigation", "Gezinme"),
    ("o_zebra_stripes", "Zebra stripes", "Zebra stripes"),
    ("o_zebra_angle", "Zebra direction (degrees)", "Zebra direction (degrees)"),
    ("o_comb_scale", "Curvature comb scale (%)", "Curvature comb scale (%)"),
    ("o_language", "Language", "Dil"),
    ("opt_lang_en", "English", "English"),
    ("opt_lang_tr", "Turkish", "Türkçe"),
    ("o_field_decimals", "Decimals in dialogs", "Pencerelerde ondalık"),
    ("o_reading_decimals", "Decimals in measures", "Ölçümlerde ondalık"),
    ("o_view_mode", "View mode", "Görünüm kipi"),
    ("o_projection", "Projection", "İzdüşüm"),
    ("o_background", "Background", "Arka plan"),
    ("opt_bg_gradient", "Dark gradient", "Koyu geçişli"),
    ("opt_bg_light", "Light gradient", "Açık geçişli"),
    ("opt_bg_single", "Single colour", "Tek renk"),
    ("opt_bg_two", "Two own colours", ""),
    ("o_background_top", "Colour at the top", ""),
    ("o_background_color", "Background colour", "Arka plan rengi"),
    ("gp_pick", "Pick a colour", "Renk seçin"),
    ("gp_recent", "Last used", "Son kullanılanlar"),
    // Graphic properties and the Properties window
    ("object_properties", "Properties", "Özellikler"),
    ("object_properties_title", "Properties", "Özellikler"),
    (
        "prompt_object_properties",
        "Set the name, colour and line properties; OK or Apply keeps them, Cancel drops them",
        "Adı, rengi ve çizgi özelliklerini ayarlayın; Tamam veya Uygula saklar, İptal atar",
    ),
    (
        "err_properties_nothing",
        "Select a body, a feature, a face or a sketch to see its properties",
        "Özelliklerini görmek için bir gövde, özellik, yüz veya sketch seçin",
    ),
    (
        "err_properties_kinds",
        "Select objects of one kind: bodies, features, faces or sketches",
        "Tek türden nesneler seçin: gövdeler, özellikler, yüzler veya sketch'ler",
    ),
    (
        "err_properties_row",
        "This row cannot be changed here",
        "Bu satır burada değiştirilemez",
    ),
    ("err_name_empty", "The name cannot be empty", "Ad boş olamaz"),
    (
        "err_name_duplicate",
        "Another feature of the part already has this name",
        "Parçadaki başka bir özelliğin adı zaten bu",
    ),
    ("p_head_feature", "Feature Properties", "Özellik Özellikleri"),
    ("p_head_graphic", "Graphic", "Grafik"),
    ("p_target", "Object", "Nesne"),
    ("p_name", "Name", "Ad"),
    ("p_remark", "Remark", ""),
    ("p_fill", "Fill colour", "Dolgu rengi"),
    ("p_transparency", "Transparency (%)", "Saydamlık (%)"),
    ("p_transparency_default", "Default transparency", "Varsayılan saydamlık"),
    ("p_line_color", "Line colour", "Çizgi rengi"),
    ("p_line_width", "Thickness", "Kalınlık"),
    ("p_line_type", "Line type", "Çizgi türü"),
    ("p_look_from", "Look like", ""),
    ("prompt_properties_look", "Click the object whose look the selected ones are to have", ""),
    (
        "err_properties_look",
        "Its look does not fit: faces, features and bodies give theirs to each other, and so do sketches, curves, points and planes",
        "",
    ),
    ("p_apply", "Apply", "Uygula"),
    ("gp_default", "Default", "Varsayılan"),
    ("gp_mixed", "Mixed", "Karışık"),
    ("gp_black", "Black", "Siyah"),
    ("gp_white", "White", "Beyaz"),
    ("gp_grey", "Grey", "Gri"),
    ("gp_red", "Red", "Kırmızı"),
    ("gp_orange", "Orange", "Turuncu"),
    ("gp_yellow", "Yellow", "Sarı"),
    ("gp_green", "Green", "Yeşil"),
    ("gp_cyan", "Cyan", "Camgöbeği"),
    ("gp_blue", "Blue", "Mavi"),
    ("gp_purple", "Purple", "Mor"),
    ("gp_thin", "Thin", "İnce"),
    ("gp_medium", "Medium", "Orta"),
    ("gp_thick", "Thick", "Kalın"),
    ("gp_solid", "Solid", "Düz"),
    ("gp_dashed", "Dashed", "Kesik"),
    ("gp_dotted", "Dotted", "Noktalı"),
    // Zoom Area, Swap Visible Space, Point by Using Coordinates
    ("zoom_area", "Zoom Area", "Alanı Yakınlaştır"),
    (
        "prompt_zoom_area",
        "Drag a rectangle in the view to zoom to it",
        "Yakınlaştırılacak alanı görünümde bir dikdörtgenle seçin",
    ),
    (
        "swap_visible_space",
        "Swap Visible Space",
        "Görünür Alanı Değiştir",
    ),
    ("pc_reference", "Reference point", "Referans noktası"),
    ("pc_note", "Measured from", "Ölçü alınan"),
    (
        "pc_note_origin",
        "the sketch origin",
        "çizim başlangıcı",
    ),
    (
        "pc_note_point",
        "the selected point ({}, {})",
        "seçilen nokta ({}, {})",
    ),
    ("pc_system", "Coordinates", "Koordinatlar"),
    ("point_edit_title", "Point Definition", "Nokta Tanımı"),
    (
        "prompt_point_edit",
        "Type the H and V position of the point, then click OK",
        "Noktanın H ve V konumunu yazın, sonra Tamam'a tıklayın",
    ),
    ("pc_cartesian", "Cartesian", "Kartezyen"),
    ("pc_polar", "Polar", "Kutupsal"),
    ("pc_h", "H", "H"),
    ("pc_v", "V", "V"),
    ("pc_radius", "Radius", "Yarıçap"),
    ("pc_angle", "Angle", "Açı"),
    ("delete_title", "Delete", "Sil"),
    ("prompt_delete", "Select what to delete", "Silinecek olanı seçin"),
    // The dialog footer's Preview button and Options > General > Live preview.
    ("preview", "Preview", "Önizleme"),
    (
        "preview_waiting",
        "The values changed: press Preview to see the result",
        "Değerler değişti: sonucu görmek için Önizleme'ye basın",
    ),
    ("o_live_preview", "Live preview", "Canlı önizleme"),
    // File > Save As with an exchange type (docs/design/save-as-types.md)
    ("save_type_step", "STEP (*.stp)", "STEP (*.stp)"),
    ("save_type_iges", "IGES (*.igs)", "IGES (*.igs)"),
    ("save_type_stl", "STL (*.stl)", "STL (*.stl)"),
    (
        "note_saved_as_type",
        "Saved a copy as {}; the document keeps its own file",
        "Saved a copy as {}; the document keeps its own file",
    ),
    (
        "o_step_schema",
        "STEP application protocol (Save As)",
        "STEP application protocol (Save As)",
    ),
];
