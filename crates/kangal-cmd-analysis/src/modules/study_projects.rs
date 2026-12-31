// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of module `analysis` for work with several studies
//! (docs/design/study-projects.md): comparing two of them and keeping them as
//! templates, with its texts. The ribbon places are in analysis.rs.

use crate::commands::study_projects::{
    compare::CompareStudies, insert::InsertStudies, save::SaveStudies, COMPARE, INSERT, SAVE,
};
use crate::registry::icon::{Ink, Stroke};
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(super) fn register(r: &mut Registrar) {
    r.command(
        Cmd::new(COMPARE)
            .on(ANA)
            .create(|_| Box::new(CompareStudies::default())),
    );
    r.command(
        Cmd::new(SAVE)
            .on(ANA)
            .create(|_| Box::new(SaveStudies::default())),
    );
    r.command(
        Cmd::new(INSERT)
            .on(ANA)
            .create(|_| Box::new(InsertStudies::default())),
    );
    r.icons(&[
        (COMPARE, COMPARE_ICON),
        (SAVE, SAVE_ICON),
        (INSERT, INSERT_ICON),
    ]);
    r.help(crate::help::study_projects::ENTRIES);
    r.strings(TEXT);
}

/// Two sheets, one line of which is not the same.
const COMPARE_ICON: &[Stroke] = &[
    Stroke::Closed(
        Ink::Plain,
        &[(0.06, 0.12), (0.44, 0.12), (0.44, 0.88), (0.06, 0.88)],
    ),
    Stroke::Closed(
        Ink::Plain,
        &[(0.56, 0.12), (0.94, 0.12), (0.94, 0.88), (0.56, 0.88)],
    ),
    Stroke::Line(Ink::Plain, &[(0.14, 0.32), (0.36, 0.32)]),
    Stroke::Line(Ink::Plain, &[(0.64, 0.32), (0.86, 0.32)]),
    Stroke::Line(Ink::Accent, &[(0.14, 0.56), (0.36, 0.56)]),
    Stroke::Line(Ink::Accent, &[(0.64, 0.56), (0.74, 0.56)]),
];

/// Two cards with a wire, and an arrow down into a tray.
const SAVE_ICON: &[Stroke] = &[
    Stroke::Closed(
        Ink::Plain,
        &[(0.08, 0.08), (0.36, 0.08), (0.36, 0.3), (0.08, 0.3)],
    ),
    Stroke::Closed(
        Ink::Plain,
        &[(0.64, 0.08), (0.92, 0.08), (0.92, 0.3), (0.64, 0.3)],
    ),
    Stroke::Line(Ink::Plain, &[(0.36, 0.19), (0.64, 0.19)]),
    Stroke::Line(Ink::Accent, &[(0.5, 0.38), (0.5, 0.74)]),
    Stroke::Line(Ink::Accent, &[(0.38, 0.62), (0.5, 0.74), (0.62, 0.62)]),
    Stroke::Line(
        Ink::Plain,
        &[(0.1, 0.7), (0.1, 0.92), (0.9, 0.92), (0.9, 0.7)],
    ),
];

/// The same with the arrow up, out of it.
const INSERT_ICON: &[Stroke] = &[
    Stroke::Closed(
        Ink::Plain,
        &[(0.08, 0.08), (0.36, 0.08), (0.36, 0.3), (0.08, 0.3)],
    ),
    Stroke::Closed(
        Ink::Plain,
        &[(0.64, 0.08), (0.92, 0.08), (0.92, 0.3), (0.64, 0.3)],
    ),
    Stroke::Line(Ink::Plain, &[(0.36, 0.19), (0.64, 0.19)]),
    Stroke::Line(Ink::Accent, &[(0.5, 0.78), (0.5, 0.4)]),
    Stroke::Line(Ink::Accent, &[(0.38, 0.52), (0.5, 0.4), (0.62, 0.52)]),
    Stroke::Line(
        Ink::Plain,
        &[(0.1, 0.7), (0.1, 0.92), (0.9, 0.92), (0.9, 0.7)],
    ),
];

const TEXT: &[(&str, &str, &str)] = &[
    (COMPARE, "Compare Studies", ""),
    (
        "prompt_ana_compare_studies",
        "Choose two studies: the table has every setting that is not the same in both",
        "",
    ),
    ("f_ana_cmp_first", "First study", ""),
    ("f_ana_cmp_second", "Second study", ""),
    ("f_ana_cmp_rows", "What differs", ""),
    ("f_ana_cmp_results", "Results", ""),
    ("ana_cmp_result", "Result", ""),
    ("ana_cmp_more", "Difference", ""),
    ("ana_cmp_part", "Of the larger", ""),
    ("f_ana_cmp_none", "Differences", ""),
    ("ana_cmp_same", "none: both are computed from the same", ""),
    ("ana_cmp_setting", "Setting", ""),
    ("ana_leaf_value", "value", ""),
    ("ana_cmp_open", "Not led yet", ""),
    ("ana_cmp_curve", "Table", ""),
    ("ana_cmp_material", "Material", ""),
    ("ana_cmp_of_part", "of the part", ""),
    ("ana_cmp_mesh", "Mesh", ""),
    ("ana_cmp_size", "size", ""),
    ("ana_cmp_sag", "sag", ""),
    ("ana_cmp_body", "body", ""),
    ("ana_cmp_on", "Active", ""),
    ("ana_cmp_only", "Support that moves alone", ""),
    (
        "err_ana_compare_two",
        "Two studies are needed to compare",
        "",
    ),
    (SAVE, "Save Studies as Template", ""),
    (
        "prompt_ana_template_save",
        "Choose the studies and the values the form is to ask for, then OK",
        "",
    ),
    ("f_ana_tpl_name", "Name", ""),
    ("f_ana_tpl_comment", "What it is for", ""),
    ("f_ana_tpl_studies", "Studies", ""),
    ("f_ana_tpl_values", "Values", ""),
    ("f_ana_tpl_to_file", "Save to File...", ""),
    ("ana_tpl_study", "Study", ""),
    ("ana_tpl_in", "In the template", ""),
    ("ana_tpl_value", "Value", ""),
    ("ana_tpl_now", "Now", ""),
    ("ana_tpl_asked", "Asked for", ""),
    ("ana_tpl_least", "Least", ""),
    ("ana_tpl_most", "Most", ""),
    ("err_ana_template_empty", "Choose at least one study", ""),
    ("err_ana_template_name", "Type a name", ""),
    (INSERT, "Study from Template", ""),
    (
        "prompt_ana_template_insert",
        "Choose a template, fill its form, then OK",
        "",
    ),
    (
        "prompt_ana_template_none",
        "No template yet: open a file with some, or make one with Save Studies as Template",
        "",
    ),
    ("f_ana_tpl_list", "Template", ""),
    ("f_ana_tpl_file", "From File...", ""),
    ("f_ana_tpl_remove", "Take Out of This Analysis", ""),
    ("f_ana_tpl_form", "Form", ""),
    ("f_ana_tpl_notes", "Notes", ""),
    (
        "ana_tpl_no_faces",
        "Made on another part: its restraints and loads come without faces, pick them afterwards",
        "",
    ),
    (
        "ana_tpl_other_warmth",
        "Made with the values of materials at another temperature than this analysis has",
        "",
    ),
    (
        "err_ana_template_limit",
        "Not within the limits of the form",
        "",
    ),
    (
        "err_ana_template_limits",
        "Not a limit of that value: a number, the least not above the most",
        "",
    ),
    (
        "err_ana_template_value",
        "The study cannot be computed with that value",
        "",
    ),
    (
        "err_ana_template_file",
        "There is no study template in that file",
        "",
    ),
    ("err_ana_template_none", "Choose a template first", ""),
    (
        "note_ana_template_open",
        "Faces are still to be picked for: {}",
        "",
    ),
    (
        "f_ana_rep_by_itself",
        "Write it anew after each run, beside the analysis",
        "",
    ),
    ("note_ana_report", "Report written: {}", ""),
    ("ana_note_no_report", "No report was written: {}", ""),
];
