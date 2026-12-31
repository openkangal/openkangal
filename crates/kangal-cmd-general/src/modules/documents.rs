// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `documents`: Several documents: Close, the Window menu, the ribbon without a document, recovery.

use crate::commands::file_management;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Menu, Place};

pub fn register(r: &mut Registrar) {
    // File management (docs/design/file-management.md).
    r.command(
        Cmd::new("save_management")
            .create(|_| Box::new(file_management::SaveManagement::new()))
            .order(1280),
    );
    r.command(
        Cmd::new("send_to_directory")
            .create(|_| Box::new(file_management::SendToDirectory::new()))
            .order(1281),
    );
    r.command(
        Cmd::new("desk")
            .create(|_| Box::new(file_management::Desk::desk()))
            .order(1282),
    );
    r.command(
        Cmd::new("links")
            .create(|_| Box::new(file_management::Desk::links()))
            .order(1283),
    );
    r.menu(Menu::File, 56, "save_management");
    r.menu(Menu::File, 58, "send_to_directory");
    r.menu(Menu::File, 72, "desk");
    r.menu(Menu::Edit, 50, "links");
    r.command(Cmd::new("close").shortcut("Ctrl+W").order(1250));
    r.command(Cmd::new("window_next").shortcut("Ctrl+Tab").order(1260));
    r.command(
        Cmd::new("window_previous")
            .shortcut("Ctrl+Shift+Tab")
            .order(1270),
    );
    r.group(Group {
        name: "tb_no_document",
        place: Place::NoDocument,
        order: 10,
        large: &[],
        small: &[],
    });
    r.item("tb_no_document", 10, "new");
    r.item("tb_no_document", 20, "open");
    r.item("tb_no_document", 30, "options");
    r.item("tb_no_document", 40, "shortcuts");
    r.menu(Menu::File, 30, "close");
    r.menu(Menu::Window, 10, "window_next");
    r.menu(Menu::Window, 20, "window_previous");
    r.help(crate::help::documents::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Recovery and backup
    ("o_files", "Files", "Dosyalar"),
    (
        "o_recovery",
        "Write recovery data",
        "Kurtarma verisi yaz",
    ),
    (
        "o_backup",
        "Keep a backup copy when saving",
        "Kaydederken yedek kopya tut",
    ),
    // Diagnostics: how much goes to the log (docs/design/diagnostics.md)
    ("o_log_level", "Log detail", "Günlük ayrıntısı"),
    (
        "opt_log_warn",
        "Warnings and errors",
        "Uyarılar ve hatalar",
    ),
    (
        "opt_log_info",
        "Information (timings)",
        "Bilgi (süreler)",
    ),
    ("opt_log_debug", "Debug (everything)", "Hata ayıklama (her şey)"),
    // The window after a lost graphics device does not open
    ("window_gone_title", "OpenKangal: no window", ""),
    (
        "window_gone",
        "The graphics device was lost and no other window could be opened. Unsaved work was kept: start OpenKangal again and choose Recover.",
        "",
    ),
    (
        "window_gone_lost",
        "The graphics device was lost and no other window could be opened. The unsaved changes of these documents could not be kept: {}",
        "",
    ),
    (
        "recovery_title",
        "The last session ended unexpectedly",
        "Son oturum beklenmedik şekilde sona erdi",
    ),
    (
        "recovery_intro",
        "These documents had unsaved changes. Choose which to recover.",
        "Bu belgelerde kaydedilmemiş değişiklikler vardı. Hangilerinin kurtarılacağını seçin.",
    ),
    ("recovery_document", "Document", ""),
    ("recovery_kind", "Kind", ""),
    ("recovery_changed", "Last change", ""),
    ("recovery_unsaved", "Unsaved", ""),
    ("recovery_kind_part", "Part", ""),
    ("recovery_kind_product", "Product", ""),
    ("recovery_kind_drawing", "Drawing", ""),
    ("recovery_kind_analysis", "Analysis", ""),
    ("recovery_kind_graph", "Design graph", ""),
    ("recovery_whole", "Whole document", ""),
    ("recovery_one_step", "1 step", ""),
    ("recovery_steps", "{} steps", ""),
    ("recovery_new_part", "never saved", "hiç kaydedilmedi"),
    ("recovery_unknown_time", "unknown", "bilinmiyor"),
    ("recovery_just_now", "just now", "az önce"),
    ("recovery_minutes_ago", "{} min ago", "{} dk önce"),
    ("recovery_hours_ago", "{} h ago", "{} sa önce"),
    ("recovery_days_ago", "{} days ago", "{} gün önce"),
    ("recovery_all", "All", "Tümü"),
    ("recovery_damaged", "(the end of the record is damaged)", "(kaydın sonu bozuk)"),
    ("recovery_one_unreadable", "1 record cannot be opened", ""),
    ("recovery_unreadable", "{} records cannot be opened", ""),
    ("recovery_no_name", "Name not known", ""),
    ("recovery_no_head", "Damaged", ""),
    ("recovery_newer", "Needs a newer version", ""),
    ("recovery_delete", "Delete", ""),
    ("recovery_delete_all", "Delete all", ""),
    (
        "recovery_discard_loses",
        "Discard deletes the unsaved work of the ticked documents for good.",
        "",
    ),
    ("recovery_recover", "Recover", "Kurtar"),
    ("recovery_discard", "Discard", "At"),
    ("recovery_later", "Later", "Sonra"),
    (
        "recovery_done",
        "Recovered {} document(s)",
        "{} belge kurtarıldı",
    ),
    (
        "recovery_stopped",
        "Recovered {name}, but its steps stopped at step {step}: {reason}",
        "{name} kurtarıldı, ancak adımları {step}. adımda durdu: {reason}",
    ),
    (
        "recovery_failed",
        "Could not recover {name}: {reason}",
        "{name} kurtarılamadı: {reason}",
    ),
    (
        "recovery_too_large",
        "A document is too large for recovery data in the browser: it will not be recovered after a crash",
        "Bir belge tarayıcıdaki kurtarma verisi için çok büyük: çökme sonrası kurtarılamayacak",
    ),
    (
        "recovery_write_failed",
        "Recovery data could not be written",
        "Kurtarma verisi yazılamadı",
    ),
    ("o_origin", "Origin display", "Başlangıç gösterimi"),
    ("opt_origin_axis", "Axis", "Eksen"),
    ("opt_origin_planes", "Planes", "Düzlemler"),
    ("opt_origin_both", "Both", "İkisi"),
    // File management (docs/design/file-management.md).
    ("save_management", "Save Management...", ""),
    ("save_management_title", "Save Management", ""),
    ("prompt_save_management", "Choose what to do with each document, then click OK", ""),
    ("f_sm_documents", "Documents", ""),
    ("f_sm_action", "Action", ""),
    ("f_sm_name", "File name", ""),
    ("f_sm_directory", "Directory", ""),
    ("f_sm_propagate", "Propagate directory", ""),
    ("sm_action_save", "Save", ""),
    ("sm_action_save_as", "Save As", ""),
    ("sm_action_skip", "Don't save", ""),
    ("sm_state_new", "New", ""),
    ("sm_state_modified", "Modified", ""),
    ("sm_state_unmodified", "Unmodified", ""),
    ("err_sm_name_empty", "A document saved with Save As needs a file name", ""),
    ("send_to_directory", "Send To Directory...", ""),
    ("send_to_directory_title", "Send To Directory", ""),
    ("prompt_send_to", "Rename the files if you like, give the directory, then click OK", ""),
    ("f_st_documents", "Documents sent", ""),
    ("f_st_name", "New file name", ""),
    ("f_st_directory", "Directory", ""),
    ("f_st_missing", "Linked documents not open (not sent)", ""),
    ("f_st_packed", "One Packed File (ZIP)", ""),
    ("err_no_document", "No document is open", ""),
    ("err_send_to_directory", "Give the directory the copies go to", ""),
    ("err_send_to_name", "A file name has no folder part and is not empty", ""),
    ("err_send_to_duplicate", "Two documents would get the same file name", ""),
    ("note_sent_to", "Documents sent to the directory: {}", ""),
    ("desk", "Desk...", ""),
    ("desk_title", "Desk", ""),
    ("desk_missing", "MISSING", ""),
    ("links", "Links...", ""),
    ("links_title", "Links", ""),
    ("prompt_desk", "The documents this document points to; missing ones are marked", ""),
    ("f_desk_links", "Linked documents", ""),
    ("f_desk_find", "Find", ""),
    ("f_desk_open", "Open", ""),
    ("f_desk_with", "Replace with the open document", ""),
    ("f_desk_different", "Allow a document with another identity", ""),
    ("f_desk_replace", "Replace", ""),
    ("err_desk_replace_id", "That is not the same document: tick the box to replace it anyway", ""),
    ("err_desk_replace_none", "Choose the open document to replace it with", ""),
    (
        "err_desk_replace_kind",
        "A document of that kind cannot stand there",
        "",
    ),
    ("f_desk_isolate", "Isolate", ""),
    ("f_st_find", "Take the ones that are not open along", ""),
    ("sm_document", "Document", ""),
    ("sm_state", "State", ""),
    ("sm_file", "File", ""),
    ("sm_action_save_new", "Save as new document", ""),
    // Several documents (docs/design/workspace.md).
    ("close", "Close", "Kapat"),
    ("window_next", "Next Document", "Sonraki Belge"),
    ("window_previous", "Previous Document", "Önceki Belge"),
    ("menu_window", "Window", "Pencere"),
    ("tb_no_document", "START", "BAŞLANGIÇ"),
    (
        "prompt_no_document",
        "No document is open: create one with New or open a file",
        "Açık belge yok: Yeni ile oluşturun veya bir dosya açın",
    ),
    (
        "reason_no_document",
        "Needs an open document",
        "Açık bir belge gerektirir",
    ),
    (
        "confirm_close",
        "{} has been modified. Do you want to save it before closing?",
        "{} değiştirildi. Kapatmadan önce kaydetmek ister misiniz?",
    ),
    ("window_none", "No document is open", "Açık belge yok"),
];
