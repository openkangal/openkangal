// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the macro window.

use kangal_core::help::{en, Dev, ToolHelp};

pub(crate) const ENTRIES: &[ToolHelp] = &[MACROS, PLUGINS, ALONE, RELEASE];

const MACROS: ToolHelp = ToolHelp {
    id: "macro_window",
    summary: en("Shows your macros as text: change them, run them, run them line by line."),
    when: en("When a recorded macro shall ask for a value, repeat something or decide."),
    steps: &[
        en("Record a macro first (Tools > Record Macro), or choose New Macro."),
        en("Choose it at the left. Its text can be changed; a mistake is said with its line."),
        en("Put the cursor on a line that sets a number and choose Ask for This Value: the number becomes a question."),
        en("Run does all of it; Next Line does one line at a time and marks the next one."),
        en("What a macro asks for stands under the buttons before it starts."),
    ],
    inputs: &[en("The text of the macro and the values it asks for")],
    creates: en("What the macro does, as one undo step."),
    shortcuts: en("A macro stored in a place can have a shortcut and a button like any command (Tools > Customize)."),
    tips: en("A macro stops at the first step that is refused and says the line and the reason; what it did before stays, and one Undo takes it back. The functions of macros and the language are in docs/guide/macros.md."),
    dev: Dev {
        code: "kangal_macro::Run carries the text out through Workspace::step; the window is App::macro_window",
        files: &[
            "crates/kangal-macro/src/run.rs",
            "crates/kangal-macro/src/host.rs",
            "crates/kangal-app/src/macro_window.rs",
        ],
        events: "run",
        data: "user preference, not part of the document",
        kernel: "",
        tests: &["crates/kangal-commands/tests/general/session_macro_tests.rs::a_recorded_part_is_made_again_in_a_new_document"],
        notes: &["docs/design/macros.md"],
    },
};

const PLUGINS: ToolHelp = ToolHelp {
    id: "plugin_window",
    summary: en("Shows your plugins: what each adds, what it may do; turns them on and off."),
    when: en("After you put a plugin into the plugin folder, or when one makes trouble."),
    steps: &[
        en("Read what the plugin adds and what it can do."),
        en("Check its name to turn it on; its commands are in the Tools menu and in the tab Plugins."),
        en("Remove takes it out of the plugin folder; its files are moved to a folder beside it, not deleted."),
    ],
    inputs: &[en("On or off for every plugin")],
    creates: en("Nothing in the document."),
    shortcuts: en("A command of a plugin can have a shortcut and a button like any command (Tools > Customize)."),
    tips: en("A plugin that fails leaves the document as it was. New plugins and new Artisan blocks are there after the next start. How to write one: docs/guide/plugins.md."),
    dev: Dev {
        code: "kangal_plugin::{start, all, set_on}; the window is App::plugin_work",
        files: &[
            "crates/kangal-plugin/src/loaded.rs",
            "crates/kangal-plugin/src/command.rs",
            "crates/kangal-app/src/plugin_window.rs",
        ],
        events: "run",
        data: "user preference, not part of the document",
        kernel: "",
        tests: &["crates/kangal-plugin/tests/example.rs::a_command_of_a_plugin_makes_ordinary_features"],
        notes: &["docs/design/plugins.md"],
    },
};

const RESULTS: &[&str] = &[
    "crates/kangal-model/src/plugin_result/mod.rs",
    "crates/kangal-core/src/session_plugin_results.rs",
];

const ALONE: ToolHelp = ToolHelp {
    id: "result_alone",
    summary: en("Opens a feature a plugin made by itself, not the dialog of the plugin."),
    when: en("To change something the plugin's dialog has no value for."),
    steps: &[
        en("Right-click the feature in the tree and choose Edit This Feature Alone."),
        en("Change it like any other feature."),
    ],
    inputs: &[],
    creates: en("What the feature's own dialog changes."),
    shortcuts: en(""),
    tips: en("When the plugin's dialog is opened again, it names such a change, and OK replaces it only when you check that. Release from the Plugin when it shall stay."),
    dev: Dev {
        code: "Session::run_of_result -> activate_alone",
        files: RESULTS,
        events: "click the feature, run",
        data: "DocState::plugin_results",
        kernel: "",
        tests: &["crates/kangal-plugin/tests/results.rs::a_feature_can_be_edited_alone_and_released"],
        notes: &["docs/design/plugin-results.md"],
    },
};

const RELEASE: ToolHelp = ToolHelp {
    id: "result_release",
    summary: en("The features a plugin made are the part's own from now on."),
    when: en(
        "When they shall be changed by hand and the values given to the plugin no longer count.",
    ),
    steps: &[en(
        "Right-click one of the features in the tree and choose Release from the Plugin.",
    )],
    inputs: &[],
    creates: en(
        "Nothing changes in the shape. A double-click opens each feature by itself. One undo step.",
    ),
    shortcuts: en(""),
    tips: en("All features of that one use of the plugin are released together."),
    dev: Dev {
        code: "Session::run_of_result -> Document::forget_result",
        files: RESULTS,
        events: "click the feature, run",
        data: "DocState::plugin_results",
        kernel: "",
        tests: &[
            "crates/kangal-plugin/tests/results.rs::a_feature_can_be_edited_alone_and_released",
        ],
        notes: &["docs/design/plugin-results.md"],
    },
};
