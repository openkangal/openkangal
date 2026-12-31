// SPDX-License-Identifier: AGPL-3.0-or-later
//! The page of Tools > Options of the Analysis workbench
//! (docs/design/options.md): what the report starts with. The element order
//! of a new analysis is `kangal_core::options::table::ELEMENT_ORDER`: the
//! workspace makes the document. What computing may take of the computer is
//! in `kangal_core::options::computing`.

use kangal_core::options::computing::{APART, MEMORY, PLACE, THREADS};
use kangal_core::options::table::{ANALYSIS, ELEMENT_ORDER, KEEP_MESHES};
use kangal_core::options::{Row, RowKind};

/// The report holds pictures of the results.
pub static REPORT_PICTURES: Row = report("o_ana_pictures", "report_pictures");
/// The report covers every study, not the chosen one alone.
pub static REPORT_ALL: Row = report("o_ana_report_all", "report_all_studies");

const fn report(key: &'static str, stored: &'static str) -> Row {
    Row::new(key, stored, &ANALYSIS, "og_report", RowKind::Flag(true))
}

pub const ROWS: &[Row] = &[
    ELEMENT_ORDER,
    KEEP_MESHES,
    REPORT_PICTURES,
    REPORT_ALL,
    THREADS,
    MEMORY,
    PLACE,
    APART,
];

pub const TEXTS: &[(&str, &str, &str)] = &[
    ("og_new_analysis", "New analyses", ""),
    ("o_ana_order", "Elements", ""),
    ("og_ana_saving", "Saving results", ""),
    ("o_ana_keep_meshes", "With the volume mesh", ""),
    (
        "o_ana_keep_meshes_help",
        "A cut, values inside the part and Solution Quality then work at once when the analysis is opened, and a changed load is computed on the same mesh. The results file is about twice as large.",
        "",
    ),
    ("og_report", "Report", ""),
    ("o_ana_pictures", "Pictures of the results", ""),
    ("o_ana_report_all", "Every study", ""),
    ("og_computing", "Computing", ""),
    ("o_ana_threads", "Threads at the same time (0: all)", ""),
    (
        "o_ana_threads_help",
        "Fewer leave the computer free for other work, and computing takes longer. The results are the same. Updates of parts keep to it too.",
        "",
    ),
    ("o_ana_memory", "Memory for the equations, GB", ""),
    (
        "o_ana_memory_help",
        "A study whose equations need more is solved in steps where that can be done, which takes less memory and more time; else it is refused and says so. About half of the memory of the computer is a good value.",
        "",
    ),
    ("o_ana_place", "Large equations are solved on", ""),
    ("place_automatic", "Automatic", ""),
    ("place_processor", "The processor", ""),
    ("place_card", "The graphics card", ""),
    (
        "o_ana_place_help",
        "For the solids of static, frequency and heat studies whose equations are solved in steps, and for the pressure of flows; smaller solids always go to the processor, which solves them at once. The results are equally exact. Automatic takes a card with memory of its own for solids of 400,000 equations and more; heat and flows stay on the processor. Without a card, or when it has too little memory, the processor does it; the remarks of the result say where it was solved, how long it took, and why the card did not do it.",
        "",
    ),
    ("o_ana_apart", "Compute beside the program", ""),
    (
        "o_ana_apart_help",
        "Each study is computed by a second process: should it fail or run out of memory, the program and your documents stay as they are, and so do the studies computed before it. Off: studies are computed inside the program, which starts very small ones a moment sooner.",
        "",
    ),
    (
        "o_ana_pictures_help",
        "What the report window starts with.",
        "",
    ),
    (
        "o_ana_report_all_help",
        "What the report window starts with.",
        "",
    ),
];
