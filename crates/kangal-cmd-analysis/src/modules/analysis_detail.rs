// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `analysis` for bodies in a simpler shape
//! (docs/design/small-detail.md): the texts and the help of Small Detail. Its
//! place is in the group of the model (analysis.rs).

use crate::registry::Registrar;

pub(super) fn register(r: &mut Registrar) {
    r.help(crate::help::analysis_detail::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; English only for now.
const TEXT: &[(&str, &str, &str)] = &[
    ("ana_small_detail", "Small Detail", ""),
    (
        "prompt_ana_small_detail",
        "Click rows, or faces in the view, to mark what goes for this analysis",
        "",
    ),
    (
        "prompt_ana_detail_plain",
        "The plain body stands in for this one; OK when done",
        "",
    ),
    ("f_ana_detail_bodies", "Body", ""),
    ("f_ana_detail_shape", "Computed", ""),
    ("ana_detail_without", "Without small detail", ""),
    ("ana_detail_box", "As a plain box", ""),
    ("ana_detail_bar", "As a plain round bar", ""),
    ("f_ana_detail_plain", "Plain body", ""),
    (
        "ana_detail_mass_kept",
        "{} % of its volume, with the same mass; not as stiff as the real one",
        "",
    ),
    (
        "ana_detail_pick_again",
        "What stands on faces of this body has to be picked again on the plain one",
        "",
    ),
    (
        "err_ana_detail_plain",
        "No plain body can be put around this one",
        "",
    ),
    ("ana_tree_simpler", "Simpler shapes : {}", ""),
    (
        "ana_note_simpler",
        "{} is computed without its small detail: {} % of its volume",
        "",
    ),
    (
        "ana_note_partly_simpler",
        "{} changed: not all of its small detail could go again. {} % of its volume is left; open Small Detail",
        "",
    ),
    (
        "ana_note_plain",
        "{} is computed as a plain body of {} % of its volume and of the same mass; its own stresses mean nothing",
        "",
    ),
    (
        "ana_note_no_plain",
        "{} changed: no plain body can stand in for it, so it is computed as drawn ({} % of its volume)",
        "",
    ),
];
