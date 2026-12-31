// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `sketch_analysis`: Sketch Analysis and the Sketcher's INSPECT group.

#[allow(unused_imports)]
use crate::commands::*;
use crate::registry::{Cmd, Registrar};
use crate::registry::{Group, Place};
use crate::workbench::WorkbenchId::{self, Sketcher as SK};

pub fn register(r: &mut Registrar) {
    r.command(
        Cmd::new("sketch_analysis")
            .on(SK)
            .create(|_| Box::new(sketch_analysis::SketchAnalysis::default()))
            .order(850),
    );
    r.command(
        Cmd::new("analyse_sketch")
            .on(WorkbenchId::PartDesign)
            .create(|_| Box::new(sketch_analysis::SketchAnalysis::of_part()))
            .order(852),
    );
    r.item("tb_inspect", 35, "analyse_sketch");
    // The Sketcher's INSPECT group: Sketch Solving Status, Sketch Analysis and
    // Measure; one large button keeps the ribbon within 1280 points.
    r.group(Group {
        name: "tb_tools_2d",
        place: Place::Ribbon(SK, "tab_tools"),
        order: 50,
        large: &["sketch_analysis"],
        small: &[],
    });
    r.item("tb_tools_2d", 20, "sketch_analysis");
    r.help(crate::help::sketch_analysis::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; an empty Turkish text falls back to English.
const TEXT: &[(&str, &str, &str)] = &[
    // Sketch diagnostics (Tools > 2D Analysis)
    ("tb_tools_2d", "INSPECT", "İNCELE"),
    // Sketch Analysis
    ("sketch_analysis", "Sketch Analysis", ""),
    ("sketch_analysis_title", "Sketch Analysis", ""),
    (
        "prompt_sketch_analysis",
        "Choose a profile or a problem to see it in the view; OK closes",
        "",
    ),
    ("analyse_sketch", "Sketch Analysis", "Çizim Analizi"),
    ("analyse_sketch_title", "Sketch Analysis", "Çizim Analizi"),
    (
        "prompt_analyse_sketch",
        "Select the sketch to analyse; it opens",
        "Analiz edilecek çizimi seçin; çizim açılır",
    ),
    ("f_analysed", "Sketch", "Çizim"),
    ("f_show_constraints", "Show / Hide Constraints", ""),
    ("f_trim_loose", "Trim loose ends", "Boşta kalan uçları kes"),
    (
        "err_no_loose_end",
        "Every arm here leads on into a profile, or none does: trim it by hand",
        "Buradaki her kol bir profile gidiyor veya hiçbiri gitmiyor: elle kesin",
    ),
    ("f_result", "Result", ""),
    ("f_repair_all", "Repair what is obvious", ""),
    ("analysis_empty", "The sketch has no geometry.", ""),
    ("analysis_clean", "No problems found.", ""),
    ("analysis_problems", "Problems found.", ""),
    ("f_profiles", "Profiles", ""),
    ("f_problems", "Problems", ""),
    ("profile_closed", "Closed profile", ""),
    ("profile_hole", "Closed profile inside another", ""),
    ("profile_open", "Open profile", ""),
    ("problem_open_profile", "Profile does not close", ""),
    ("problem_isolated", "Isolated element", ""),
    ("problem_branching", "Branching point", ""),
    ("problem_t_junction", "End on another element", ""),
    ("problem_self_intersection", "Profile crosses itself", ""),
    ("problem_crossing_profiles", "Profiles cross", ""),
    ("problem_overlap", "Overlapping elements", ""),
    ("problem_near_gap", "Gap between ends", ""),
    ("problem_degenerate", "Zero-size element", ""),
    ("f_to_construction", "Set to Construction", ""),
    ("f_delete", "Delete", ""),
    ("f_close", "Close", ""),
    ("f_prev_problem", "Previous problem", ""),
    ("f_next_problem", "Next problem", ""),
    ("err_no_repair", "This problem has no automatic repair.", ""),
    (
        "err_cannot_close",
        "The ends cannot be joined: the constraints hold them apart.",
        "",
    ),
    ("f_sketch_state", "Sketch", ""),
    ("sketch_unusable", "It holds no closed profile.", ""),
    (
        "sketch_crosses",
        "Its profile crosses itself.",
        "Profili kendini kesiyor.",
    ),
    (
        "err_profile_crosses",
        "The profile crosses itself",
        "Profil kendini kesiyor",
    ),
    ("f_analyse_sketch", "Analyse sketch", ""),
    (
        "note_sketch_problems",
        "The sketch has problems: open Sketch Analysis (INSPECT) to see and repair them.",
        "",
    ),
];
