// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tool library: the commands about the window itself
//! (docs/design/interface-customize.md).

use super::{en, Dev, Text, ToolHelp, NONE};

const NOTE: &str = "docs/design/interface-customize.md";
const RUN: &str = "crates/kangal-core/src/interface/run.rs";
const TESTS: &str = "crates/kangal-commands/src/core_tests/interface_tests.rs";

const fn dev(
    code: &'static str,
    files: &'static [&'static str],
    tests: &'static [&'static str],
) -> Dev {
    Dev {
        code,
        files,
        events: "run",
        data: "user preference, not part of the document",
        kernel: "",
        tests,
        notes: &[NOTE],
    }
}

const fn entry(
    id: &'static str,
    summary: &'static str,
    when: &'static str,
    steps: &'static [Text],
    dev: Dev,
) -> ToolHelp {
    ToolHelp {
        id,
        summary: en(summary),
        when: en(when),
        steps,
        inputs: &[],
        creates: NONE,
        shortcuts: NONE,
        tips: NONE,
        dev,
    }
}

const THEME: &[Text] = &[en(
    "Choose it from View > Theme and Background. The window changes at once and stays so in the next run.",
)];

const fn theme(id: &'static str, summary: &'static str, when: &'static str) -> ToolHelp {
    entry(
        id,
        summary,
        when,
        THEME,
        dev(
            "Session::run_interface sets the row `theme`; Session::theme says which theme is in force",
            &[RUN, "crates/kangal-core/src/interface/theme.rs", "crates/kangal-app/src/look.rs"],
            &["crates/kangal-commands/src/core_tests/interface_tests.rs::the_theme_follows_the_background_until_one_is_chosen"],
        ),
    )
}

const TREE_STEPS: &[Text] = &[en(
    "Choose it from View > Tree. Only the branches change, not the part.",
)];

const fn tree(id: &'static str, summary: &'static str) -> ToolHelp {
    entry(
        id,
        summary,
        "In a long tree, to get an overview or to see everything at once.",
        TREE_STEPS,
        dev(
            "Session::run_interface sets a TreeAction; the tree takes it when it is drawn next",
            &[RUN, "crates/kangal-app/src/tree_view.rs"],
            &["crates/kangal-commands/src/core_tests/interface_tests.rs::the_tree_commands_ask_the_window"],
        ),
    )
}

const ARRANGE_STEPS: &[Text] = &[
    en("Open two or more documents and choose it from the Window menu."),
    en("Click a pane to work in it; the others show their document as it was left."),
    en("Choose it again to see one document at a time."),
];

const fn arrange(id: &'static str, summary: &'static str) -> ToolHelp {
    entry(
        id,
        summary,
        "To see several open documents at once, for example a part beside the product it is in.",
        ARRANGE_STEPS,
        dev(
            "Session::run_interface sets the row arrange; the panes are interface::documents::panes",
            &[
                RUN,
                "crates/kangal-core/src/interface/documents.rs",
                "crates/kangal-app/src/document_panes.rs",
            ],
            &["crates/kangal-core/src/interface/documents.rs::panes_fill_the_area_and_stay_in_it"],
        ),
    )
}

const SLOT_STEPS: &[Text] = &[
    en("Record a macro first (Record Macro), then name it in Customize, page Macros."),
    en("Run it there, from the command list, or give it a button or a shortcut."),
];

const fn slot(id: &'static str) -> ToolHelp {
    entry(
        id,
        "Runs the macro stored in this place, under the name you gave it.",
        "For steps you repeat often.",
        SLOT_STEPS,
        dev(
            "Workspace::run_user_macro replays the steps through the journal",
            &[
                "crates/kangal-core/src/interface/macros.rs",
                "crates/kangal-core/src/workspace_journal.rs",
            ],
            &["crates/kangal-commands/src/core_tests/interface_tests.rs::a_recorded_macro_runs_as_a_command"],
        ),
    )
}

pub const ENTRIES: &[ToolHelp] = &[
    ToolHelp {
        inputs: &[
            en("Commands: every command, to run, mark as favourite or put on a toolbar"),
            en("Toolbars: your own toolbars, and tools added to or taken off the others"),
            en("Tabs: your own ribbon tabs in this workbench and the toolbars in them"),
            en("Look: colours, size, spacing, icon size, names under buttons, tooltips"),
            en("Tree: place, text size, lines, order, what is open and what is listed"),
            en("Documents: panes, the start page, readouts in the status line"),
            en("Mouse: which buttons move the view, the wheel, touch"),
            en("Macros: names, running, deleting"),
        ],
        creates: en("Preferences of yours, kept between sessions. Documents do not change."),
        tips: en(
            "Everything you change comes on top of the standard interface. Standard Layout \
             brings that back in one click, and Put My Layout Back undoes it.",
        ),
        ..entry(
            "customize",
            "Your own toolbars, tabs and favourites, and how the window looks.",
            "When you use some tools all the time and want them together, or want a lighter or \
             larger window.",
            &[
                en("Choose Tools > Customize and a page at the top."),
                en("Changes show at once; there is nothing to confirm."),
                en("To make a toolbar, type a title on the page Toolbars and click New Toolbar, then add tools by name."),
            ],
            dev(
                "interface::Interface (rows), toolbar_custom::Custom (toolbars and tabs), Session in customize.rs",
                &[
                    "crates/kangal-core/src/customize.rs",
                    "crates/kangal-core/src/toolbar_custom.rs",
                    "crates/kangal-core/src/interface/rows.rs",
                    "crates/kangal-app/src/customize_window.rs",
                ],
                &["crates/kangal-commands/src/core_tests/customize_tests.rs::an_own_toolbar_stands_beside_the_others"],
            ),
        )
    },
    entry(
        "command_list",
        "Every command with its place, shortcut and state, also those without a button.",
        "To find out what there is, or to give a button to a tool that has none.",
        &[
            en("Choose Tools > Command List and type words of a name, a place or a shortcut."),
            en("Tick Without a button to see only the tools that are in no toolbar shown."),
            en("Click a name to start it; the star makes it a favourite; Add to puts it on a toolbar."),
        ],
        dev(
            "Session::command_list with a CommandFilter",
            &[
                "crates/kangal-core/src/command_list.rs",
                "crates/kangal-app/src/customize_commands.rs",
            ],
            &["crates/kangal-commands/src/core_tests/interface_tests.rs::the_command_list_shows_tools_without_a_button"],
        ),
    ),
    entry(
        "repeat_last",
        "Starts the command used last again.",
        "To use one tool several times with other steps in between.",
        &[en("Choose it from the Edit menu, or give it a shortcut.")],
        dev(
            "Session::repeated turns it into the command before it runs or is recorded",
            &[RUN],
            &["crates/kangal-commands/src/core_tests/interface_tests.rs::repeat_runs_the_command_used_last"],
        ),
    ),
    ToolHelp {
        tips: en("Customize, page Toolbars, Put My Layout Back returns to your own layout."),
        ..entry(
            "standard_layout",
            "The ribbon and toolbars as OpenKangal has them, in one click.",
            "When a toolbar got lost, or to follow instructions written for the standard window.",
            &[en("Choose Tools > Standard Layout. Your shortcuts and the other settings stay.")],
            dev(
                "Session::standard_layout swaps in the default RibbonPins and keeps the old ones",
                &["crates/kangal-core/src/customize.rs"],
                &["crates/kangal-commands/src/core_tests/customize_tests.rs::the_standard_layout_is_one_step_away_and_back"],
            ),
        )
    },
    ToolHelp {
        shortcuts: en("Ctrl+Shift+F opens and closes it. In the box Enter selects the first row found, Esc closes."),
        tips: en("Spaces do not matter: M3x10 finds M3 x 10. A product with many components shows the box by itself."),
        ..entry(
            "tree_filter",
            "Leaves only the rows of the tree that have the words you type.",
            "In a product with many components, or a part with many features, to find one by its name.",
            &[
                en("Choose it from View > Tree and write some words of the name. The branch of what is found opens."),
                en("Press Enter to select the first one, or click a row."),
                en("Press Esc, or the cross beside the box, for the whole tree again."),
            ],
            dev(
                "Session::toggle_tree_filter opens it; product_lines::find::find says which rows stay",
                &["crates/kangal-core/src/product_lines/find.rs", "crates/kangal-app/src/tree_find.rs"],
                &["crates/kangal-commands/src/core_tests/product_lines_tests.rs::typing_leaves_what_has_the_words_and_its_branch"],
            ),
        )
    },
    tree("tree_collapse_all", "Closes every branch of the tree."),
    tree("tree_expand_first", "Opens the first level of the tree and closes the rest."),
    tree("tree_expand_second", "Opens two levels of the tree and closes the rest."),
    tree("tree_expand_all", "Opens every branch of the tree, those of the sketches too."),
    entry(
        "tree_check_names",
        "Finds names that several features share, and selects those features.",
        "Before writing formulas or handing a part on, where a name should mean one thing.",
        &[
            en("Choose it from View > Tree. The status line lists the names."),
            en("Give the selected features other names with Properties."),
        ],
        dev(
            "Session::duplicate_names",
            &["crates/kangal-core/src/interface/tree.rs"],
            &["crates/kangal-commands/src/core_tests/interface_tests.rs::duplicate_names_are_found_and_selected"],
        ),
    ),
    theme("theme_background", "Menus, ribbon, tree and dialogs are light on a light background of the view and dark on a dark one.", "This is how the program starts: choose it again after a theme chosen by hand."),
    theme("theme_dark", "Gives the window dark colours, whatever the background of the view is.", "In a dim room, or when a light view should not make the window light."),
    theme("theme_light", "Gives the window light colours, whatever the background of the view is.", "In a bright room, or when dark menus are hard to read."),
    theme("theme_high_contrast", "Black and white with strong frames.", "When faint colours and thin lines are hard to see."),
    theme("background_dark", "Gives the 3D view the dark gradient; the window follows unless a theme was chosen by hand.", "To go back from a light view in one click."),
    theme("background_light", "Gives the 3D view the light gradient; the window follows unless a theme was chosen by hand.", "In a bright room, or before taking a picture for a document."),
    arrange("window_tile_horizontal", "Shows the open documents one above the other."),
    arrange("window_tile_vertical", "Shows the open documents side by side."),
    arrange("window_cascade", "Shows the open documents behind each other, each a little lower."),
    ToolHelp {
        creates: en("A macro of yours in the first free of ten places."),
        ..entry(
            "macro_record",
            "Records what you do until you choose it again, as a macro.",
            "When you are about to do steps you will need again.",
            &[
                en("Choose Tools > Record Macro and do the steps."),
                en("Choose it again: the macro is stored and the page Macros opens to name it."),
            ],
            dev(
                "Session::toggle_recording keeps the journal's steps since it began",
                &["crates/kangal-core/src/interface/macros.rs", TESTS],
                &["crates/kangal-commands/src/core_tests/interface_tests.rs::a_recorded_macro_runs_as_a_command"],
            ),
        )
    },
    slot("user_macro_1"),
    slot("user_macro_2"),
    slot("user_macro_3"),
    slot("user_macro_4"),
    slot("user_macro_5"),
    slot("user_macro_6"),
    slot("user_macro_7"),
    slot("user_macro_8"),
    slot("user_macro_9"),
    slot("user_macro_10"),
];
