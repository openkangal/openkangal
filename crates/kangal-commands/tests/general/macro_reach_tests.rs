// SPDX-License-Identifier: AGPL-3.0-or-later
//! What macros, plugins and journals reach (docs/design/macros.md): every
//! command of the program is decided about, and no step of theirs leaves a
//! request for a file behind.

use crate::command::{FieldValue, FileRequest};
use crate::journal::Step;
use crate::workspace::Workspace;
use kangal_macro::{Progress, Run, OPEN};
use std::collections::BTreeSet;

/// Commands closed to macros and plugins, and why.
#[rustfmt::skip]
const CLOSED: [(&str, &[&str]); 5] = [
    ("results of plugins: whose they are is for the user to say", &[
        "result_alone", "result_release",
    ]),
    ("files: they read or write some", &[
        "new", "open", "new_from", "save", "save_as", "save_all", "save_as_new", "import",
        "mesh_import", "replace_solid", "export", "export_drawings", "journal_save", "journal_run", "save_bug_report",
        "open_guide", "report_problem", "drawing_print", "drawing_export_pdf", "drawing_export_dxf",
        "drawing_export_svg", "view_picture", "picture_size", "save_management", "send_to_directory", "desk",
        "links", "compute_again", "asm_existing_component", "asm_replace_component", "asm_insert_at",
        "asm_take_found", "asm_new_version", "open_parts", "make_sheet_files", "asm_sheet_files",
        "make_drill_program", "make_mill_program", "template_save", "template_insert",
        "template_renew", "template_block", "artisan_insert_file", "know_design_table",
        "make_path_list", "make_form_program", "make_turning_program", "make_follow_program",
        "make_path_list", "make_form_program", "make_turning_program", "make_joined_program", "make_touch_program",
        "sm_flat_dxf", "outline_dxf", "sketch_insert_file", "gt_image_texture", "drw_insert_dxf",
        "drw_sheet_template", "drw_table_file", "drw_export_pdf",
        "ana_report", "ana_give_out", "ana_template_save", "ana_template_insert", "ana_sound_file", "make_shop", "vault_new", "vault_open", "vault_save", "vault_open_item",
        "vault_check_out", "vault_check_in", "vault_undo_check_out", "vault_promote",
        "vault_demote", "vault_revise", "vault_where_used", "vault_impact", "vault_history",
        "vault_compare", "vault_baselines", "vault_changes", "vault_search", "vault_verify",
    ]),
    ("documents: a run stays in the one it began in", &[
        "new_product", "new_drawing", "drw_new_drawing", "new_analysis", "new_design_graph",
        "graph_example", "close", "window_next", "window_previous", "middle_sizes",
    ]),
    ("the user's own: settings, windows, the library of materials, other macros", &[
        "view_background", "theme_background", "theme_dark", "theme_light", "theme_high_contrast",
        "background_dark", "background_light",
        "exit", "options", "shortcuts", "about", "customize", "command_list", "standard_layout",
        "repeat_last", "macro_record", "macro_window", "plugin_window", "material_new", "material_from_test", "materials", "ana_cell_material",
        "view_appearance", "view_lighting", "view_accuracy", "view_smooth_fast",
        "view_smooth_automatic", "view_smooth_fine", "view_smooth_finest", "view_custom_style", "view_frame_time",
        "view_full_screen", "view_fly", "window_tile_horizontal", "window_tile_vertical",
        "window_cascade", "tree_filter", "tree_collapse_all", "tree_expand_first", "tree_expand_second",
        "tree_expand_all", "tree_check_names", "user_macro_1", "user_macro_2", "user_macro_3",
        "user_macro_4", "user_macro_5", "user_macro_6", "user_macro_7", "user_macro_8",
        "user_macro_9", "user_macro_10",
    ]),
    ("what a person looks at or picks from", &[
        "compare_shapes", "select_other", "select_preselection", "zoom_area", "update_diagnosis", "parents_children",
        "feature_net", "feature_times",
    ]),
];

/// Commands open to macros whose dialog reads or writes a file when a person
/// confirms it: the run gets none of it.
const OPEN_WITH_A_FILE: [&str; 0] = [];

fn commands() -> impl Iterator<Item = &'static str> {
    let all = crate::workbench::commands();
    all.iter().map(|c| c.id)
}

fn closed() -> BTreeSet<&'static str> {
    CLOSED
        .iter()
        .flat_map(|(_, ids)| ids.iter().copied())
        .collect()
}

#[test]
fn every_command_is_open_to_macros_or_closed_for_a_reason() {
    let all: BTreeSet<&str> = commands().collect();
    let open: BTreeSet<&str> = OPEN.iter().flat_map(|ids| ids.iter().copied()).collect();
    let closed = closed();
    let gone: Vec<_> = open
        .union(&closed)
        .filter(|id| !all.contains(*id))
        .collect();
    assert!(gone.is_empty(), "there are no commands {gone:?}");
    let both: Vec<_> = open.intersection(&closed).collect();
    assert!(both.is_empty(), "open and closed: {both:?}");
    let undecided: Vec<_> = all
        .iter()
        .filter(|id| !open.contains(*id) && !closed.contains(*id))
        .collect();
    assert!(
        undecided.is_empty(),
        "may a macro run these? Put them into kangal-macro/src/allowed.rs or into CLOSED here: {undecided:?}"
    );
    for id in all {
        assert_eq!(crate::runs_in_macro(id), open.contains(id), "{id}");
    }
    assert!(!crate::runs_in_macro("a_command_of_tomorrow"));
}

/// A new document of each kind.
fn documents() -> [Workspace; 3] {
    [None, Some("new_product"), Some("new_drawing")].map(|kind| {
        let mut ws = Workspace::new();
        assert!(kind.is_none_or(|id| ws.run(id)));
        while ws.take_file_request().is_some() {}
        ws
    })
}

/// Is there a request about a file? The folder of own parts is the user's
/// setting.
fn asks_for_a_file(ws: &mut Workspace) -> bool {
    while let Some(request) = ws.take_file_request() {
        if !matches!(
            request,
            FileRequest::OwnParts { .. } | FileRequest::BlockLibrary { .. }
        ) {
            return true;
        }
    }
    false
}

#[test]
fn commands_that_ask_for_files_are_known() {
    let closed = closed();
    let mut unknown = BTreeSet::new();
    for id in commands() {
        for mut ws in documents() {
            if !ws.run(id) {
                continue;
            }
            let asked = asks_for_a_file(&mut ws);
            ws.ok();
            let known = closed.contains(id) || OPEN_WITH_A_FILE.contains(&id);
            if (asked || asks_for_a_file(&mut ws)) && !known {
                unknown.insert(id);
            }
        }
    }
    assert!(
        unknown.is_empty(),
        "these ask for files; close them or name them in OPEN_WITH_A_FILE: {unknown:?}"
    );
}

/// Carries out one step the user recorded: more is open to those than to a
/// macro.
fn repeats(ws: &mut Workspace, step: Step) -> bool {
    let steps = vec![step];
    let journal = crate::journal::Journal { start: None, steps };
    let done = ws.run_macro(&journal.text());
    done.is_ok_and(|r| r.is_ok())
}

#[test]
fn no_step_leaves_a_request_for_a_file() {
    for id in commands() {
        for mut ws in documents() {
            let run = Step::Run {
                command: id.to_owned(),
                sticky: false,
            };
            if !repeats(&mut ws, run) {
                assert!(ws.take_file_request().is_none(), "{id}");
                continue;
            }
            let buttons: Vec<String> = ws
                .dialog()
                .unwrap_or_default()
                .into_iter()
                .filter(|f| matches!(f.value, FieldValue::Button { .. }))
                .map(|f| f.key.to_string())
                .collect();
            for key in buttons {
                repeats(&mut ws, Step::Press { key });
            }
            repeats(&mut ws, Step::Ok);
            assert!(ws.take_file_request().is_none(), "{id}");
        }
    }
}

fn refused(text: &str, part: &str) {
    let mut ws = Workspace::new();
    let mut run = Run::new(&ws, "Out", text).expect(text);
    match run.advance(&mut ws, u64::MAX) {
        Progress::Failed(e) => assert!(e.message.contains(part), "{text}: {e}"),
        other => panic!("{text}: {other:?}"),
    }
    assert!(ws.take_file_request().is_none(), "{text}");
    assert!(ws.cx.doc.state.macros.is_empty(), "{text}");
    assert_eq!(ws.active_id(), None, "{text}");
}

#[test]
fn a_macro_cannot_run_a_command_that_reaches_files() {
    for id in [
        "send_to_directory",
        "vault_new",
        "know_design_table",
        "import",
    ] {
        refused(&format!("run(\"{id}\");"), "not for macros");
    }
}

#[test]
fn a_call_makes_its_own_step_and_no_other() {
    let keep = "ok(#{step: \"keep_macro\", name: \"x\", text: \"y\"});";
    refused(keep, "not named in the map");
    refused("ok(#{step: \"group_end\"});", "not named in the map");
    refused(
        "run(\"pad\", #{\"step\": \"run\"});",
        "not named in the map",
    );
}

#[test]
fn a_repeated_journal_reaches_no_file() {
    let line = |command: &str| {
        let journal = crate::journal::Journal {
            start: None,
            steps: vec![Step::Run {
                command: command.to_owned(),
                sticky: false,
            }],
        };
        journal.text()
    };
    for id in [
        "save",
        "open",
        "export",
        "options",
        "journal_save",
        "customize",
    ] {
        let mut ws = Workspace::new();
        let done = ws.run_macro(&line(id)).expect("a journal");
        assert!(!done.is_ok(), "{id}");
        assert!(ws.take_file_request().is_none(), "{id}");
    }
    // One a recording may hold: it goes on, without the file.
    let mut ws = Workspace::new();
    let done = ws.run_macro(&line("import")).expect("a journal");
    assert!(done.is_ok(), "{done:?}");
    assert_eq!(done.exports, 1);
    assert!(ws.take_file_request().is_none());
}
