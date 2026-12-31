// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `update`: Manual update and Update Diagnosis.

use crate::commands::mend_picks::MendPicks;
use crate::registry::Menu;
use crate::registry::{Cmd, Registrar};

pub fn register(r: &mut Registrar) {
    r.command(Cmd::new("update_diagnosis").order(460));
    r.command(
        Cmd::new("mend_picks")
            .create(|_| Box::new(MendPicks::new()))
            .order(461),
    );
    r.command(Cmd::new("update").shortcut("Ctrl+U").order(1280));
    r.command(Cmd::new("compute_again").order(1281));
    r.item("tb_standard", 60, "update");
    r.menu(Menu::Tools, 30, "update_diagnosis");
    r.menu(Menu::Tools, 31, "mend_picks");
    r.menu(Menu::Edit, 80, "update");
    r.menu(Menu::Edit, 81, "compute_again");
    r.help(crate::help::update::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // The update engine, Tools > Update Diagnosis
    (
        "update_diagnosis",
        "Update Diagnosis...",
        "Güncelleme Tanılaması...",
    ),
    (
        "update_diagnosis_title",
        "Update Diagnosis",
        "Güncelleme Tanılaması",
    ),
    (
        "ud_intro",
        "These features could not be updated:",
        "Şu özellikler güncellenemedi:",
    ),
    ("ud_feature", "Feature", "Özellik"),
    ("ud_reason", "Reason", "Neden"),
    ("ud_edit", "Edit...", "Düzenle..."),
    ("ud_delete", "Delete", "Sil"),
    // Isolate cuts a sketch from the 3D geometry it follows.
    ("ud_isolate", "Isolate", "Bağı Kopar"),
    (
        "ud_not_updated",
        "The update stopped at these failures: the features after them are not updated until they are fixed.",
        "Güncelleme bu hatalarda durdu: onlardan sonraki özellikler, hatalar giderilene kadar güncellenmez.",
    ),
    ("ud_mend", "Mend Picks...", ""),
    ("ud_close", "Close", "Kapat"),
    // Mend Lost Picks.
    ("mend_picks", "Mend Lost Picks...", ""),
    ("mend_picks_title", "Mend Lost Picks", ""),
    (
        "prompt_mend",
        "Select the new face, edge or corner for the lost one, or press OK to take what is proposed",
        "",
    ),
    ("f_mend_lost", "Lost picks", ""),
    ("f_mend_says", "Found", ""),
    ("f_mend_new", "New element", ""),
    ("f_mend_near", "It could be", ""),
    ("f_mend_care", "Propose", ""),
    ("f_mend_state", "Note", ""),
    ("mend_normal", "What is clearly the same", ""),
    ("mend_careful", "Only what is beyond doubt", ""),
    ("mend_bold", "What is likely the same", ""),
    ("mend_face", "Face of {}", ""),
    ("mend_edge", "Edge of {}", ""),
    ("mend_corner", "Corner of {}", ""),
    ("mend_like", "{}", ""),
    ("mend_says_chosen", "Chosen by you", ""),
    ("mend_says_propose", "Proposed: nothing else is as like it", ""),
    (
        "mend_says_ask",
        "Not certain: select it in the view or in the list below",
        "",
    ),
    (
        "mend_says_gone",
        "Nothing like it is near: select the new element, or leave it out",
        "",
    ),
    (
        "mend_says_unknown",
        "Where it lay is not known: select the new element",
        "",
    ),
    (
        "err_mend_none",
        "Every pick finds its element: these features fail for another reason",
        "",
    ),
    (
        "err_mend_nothing",
        "No lost pick has a new element yet: select one for it",
        "",
    ),
    (
        "err_mend_kind",
        "Select a face for a face, an edge for an edge, a corner for a corner",
        "",
    ),
    ("err_mend_twice", "One lost pick has two new elements", ""),
    (
        "err_mend_later",
        "This feature cannot use the new element: it is made by the feature itself or after it",
        "",
    ),
    (
        "search_why_no_failures",
        "Every feature is up to date",
        "Bütün özellikler güncel",
    ),
    // Manual update (features.md §14).
    ("o_part", "Part infrastructure", "Parça altyapısı"),
    ("o_update", "Update", "Güncelleme"),
    ("opt_update_automatic", "Automatic", "Otomatik"),
    ("opt_update_manual", "Manual", "Elle"),
    ("update", "Update", "Güncelle"),
    ("compute_again", "Compute Again", ""),
    (
        "kept_earlier",
        "Geometry of an earlier version: Edit > Compute Again renews it",
        "",
    ),
    (
        "kept_earlier_hover",
        "The file shows the shape it was saved with. An earlier version of the program computed it; this one may make some features a little differently. In an analysis or a drawing, compute the part it is of again.",
        "",
    ),
    (
        "kept_refused",
        "Kept geometry was not used: the part was computed",
        "",
    ),
    (
        "kept_refused_hover",
        "The file with the computed geometry beside the part, or a part of it, is damaged or does not hold together. What it lacks was computed from the features. Saving the part writes it anew.",
        "",
    ),
    (
        "search_why_up_to_date",
        "Nothing is to be updated",
        "Güncellenecek bir şey yok",
    ),
    (
        "tree_not_updated",
        "Not updated: an earlier feature failed (Update Diagnosis)",
        "Güncellenmedi: önceki bir özellik hata verdi (Güncelleme Tanılaması)",
    ),
    (
        "tree_to_update",
        "To update: press Update (Ctrl+U)",
        "Güncellenecek: Güncelle'ye basın (Ctrl+U)",
    ),
    // The progress dialog of long operations (long-operations.md).
    ("progress_updating", "Updating", "Updating"),
    (
        "progress_call",
        "An agent works on the document",
        "",
    ),
    (
        "progress_preview",
        "Computing the preview",
        "Computing the preview",
    ),
    (
        "progress_reading",
        "Reading the document...",
        "Reading the document...",
    ),
    (
        "progress_import",
        "Reading the faces of {feature}{place}",
        "",
    ),
    (
        "progress_feature",
        "Updating {feature}{place}",
        "",
    ),
    (
        "progress_computing",
        "Computing {feature}",
        "Computing {feature}",
    ),
    (
        "progress_part",
        "step {part} of {parts}",
        "",
    ),
    // What is known of how far it is (`kangal_base::progress_words`).
    ("progress_place", " ({index} of {total})", ""),
    ("progress_place_done", " ({index} of {total} done)", ""),
    ("progress_place_open", ", {index} so far", ""),
    ("progress_work", "{feature}{place}", ""),
    ("progress_study", "{feature}", ""),
    ("progress_design", "Computing {feature}{place}", ""),
    ("progress_search", "Computing {feature}", ""),
    ("progress_part_open", "step {part}", ""),
    ("progress_percent", "{part} %", ""),
    ("progress_stage", "{part} of {parts}: {name}", ""),
    ("progress_stage_open", "{name}", ""),
    ("progress_try", "try {try}", ""),
    ("progress_round", "round {part}", ""),
    (
        "progress_round_left",
        "round {part}: {left} off, {aim} wanted",
        "",
    ),
    ("progress_found", "Found so far: {count}", ""),
    ("progress_stopping", "Stopping...", "Stopping..."),
    ("progress_working", "Working", ""),
    ("progress_time", "{time} so far", ""),
    ("progress_stop", "Stop", ""),
    ("progress_alive", "Still working, nothing is lost.", ""),
    (
        "progress_no_step",
        "No step told for {time}, but it is still computing.",
        "",
    ),
    (
        "progress_no_sign",
        "No step told for {time}. It may be one long step, or it may hang.",
        "",
    ),
    (
        "err_work_failed",
        "This ended by a fault of the program and was not finished. Your documents are open as they stand: check the last change, and save under a new name. The log file has the details.",
        "",
    ),
    (
        "err_stopped",
        "Stopped: the document is as before, the dialog keeps its values",
        "Stopped: the document is as before, the dialog keeps its values",
    ),
    (
        "tree_computing",
        "Being computed: it is shown when it is done",
        "",
    ),
    ("row_computing", "Being computed", ""),
    (
        "filling_note",
        "Computing {document}: {feature}{place}{documents}",
        "",
    ),
    ("filling_documents", ", {done} of {all} documents done", ""),
    ("filling_starts", "Computing what was opened", ""),
    (
        "filling_hover",
        "The file is shown with the geometry kept from the last time; what has to be computed comes as it is done. You can go on working. After Cancel the rest waits for Update.",
        "",
    ),
    (
        "tree_interrupted",
        "Not updated: the update was interrupted (press Update, Ctrl+U)",
        "Not updated: the update was interrupted (press Update, Ctrl+U)",
    ),
];
