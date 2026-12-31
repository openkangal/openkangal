// SPDX-License-Identifier: AGPL-3.0-or-later
//! Definitions of the help, ribbon, journal and shortcut tools.

use super::*;

pub(super) fn shell_definitions() -> Vec<Value> {
    vec![
        tool(
            "get_tool_help",
            "The tool library (the same text the program shows on F2): for one command its summary, when to \
             use it, step-by-step use, options and value fields, what it creates, shortcuts, tips (in \
             the language of the session) and how it is defined in code (Rust type, files, Session events, data, kernel \
             operation, tests, design notes). With 'section' the tools of a section with \
             their summaries, without both the sections.",
            schema(
                json!({
                    "command": {"type": "string", "description": "Command id from list_commands"},
                    "section": {"type": "string", "description": "A section, or words of its heading"},
                }),
                &[],
            ),
        ),
        tool(
            "set_ribbon_pin",
            "Choose how an item of a ribbon group is shown: a large button, a small button beside the \
             large ones, or only in the group's menu (the box beside it in the group's menu), or reset the \
             group. An item is a command or a family of commands (name any command of the family, or the \
             family key from list_commands). A group shows at most four large and six small items; a full \
             size is refused. size: large, small or menu; without size, pinned true gives a button (large \
             while there is room, else small) and pinned false leaves only the menu entry. A user \
             preference the window keeps across runs; list_commands reports it as ribbon_group / pinned \
             (large) / ribbon_size / family / family_current.",
            schema(
                json!({
                    "command": {"type": "string", "description": "Command id or family key (with reset: any command of the group)"},
                    "pinned": {"type": "boolean", "description": "Give it a button, large while there is room, else small (default true); false: menu only"},
                    "size": {"type": "string", "enum": ["large", "small", "menu"], "description": "Show it exactly so (overrides pinned)"},
                    "reset": {"type": "boolean", "description": "Restore the group's default large buttons instead"},
                }),
                &["command"],
            ),
        ),
        tool(
            "set_toolbar_layout",
            "Move, show or hide a toolbar of the current workbench, show or hide a whole dock, or restore \
             the default layout (View > Toolbars, dragging a toolbar by its name or grip). Docks: ribbon, \
             bottom (the bar over the bottom of the view), left, right (edges of the view), floating (x, y: \
             top left corner in points from the corner below the ribbon at the left of the window). Toolbars are the workbench's groups, \
             tb_select, tb_selection_filter and tb_view. With toolbar and dock: move it there at index \
             (default: last). With toolbar and shown: show or hide it. With dock and shown: show or hide the \
             dock (not the ribbon). With reset: default places, every toolbar and dock shown, pins kept. \
             get_state reports it under toolbars. A user preference the window keeps across runs, per \
             workbench; not a document step.",
            schema(
                json!({
                    "toolbar": {"type": "string", "description": "A toolbar key from get_state toolbars (tb_modify, tb_select, tb_view)"},
                    "dock": {"type": "string", "enum": ["ribbon", "bottom", "left", "right", "floating"]},
                    "index": {"type": "integer", "description": "Position in the dock among the other toolbars there (0 = first; default last)"},
                    "x": {"type": "number", "description": "Floating: left edge, points from the window's left edge"},
                    "y": {"type": "number", "description": "Floating: top edge, points from the ribbon's lower edge"},
                    "shown": {"type": "boolean", "description": "Show (true) or hide (false) the toolbar or, without toolbar, the dock"},
                    "reset": {"type": "boolean", "description": "Restore the default layout of the current workbench"},
                }),
                &[],
            ),
        ),
        tool(
            "set_ribbon_visibility",
            "Show or hide a ribbon group or a family of the current workbench (the Tools menu's check              boxes), or restore the default ribbon (reset: default pins, every group shown). Hidden tools              stay in the menus, the tool library and run_command, and a running command is not cut off; a              group that leaves a mode cannot be hidden. get_state reports it under ribbon. A user              preference the window keeps across runs.",
            schema(
                json!({
                    "name": {"type": "string", "description": "A group key (tb_selection_filter) or a family key (fam_circle) from get_state ribbon"},
                    "shown": {"type": "boolean", "description": "Show it (default true); false hides it"},
                    "reset": {"type": "boolean", "description": "Restore the default ribbon instead (no name needed)"},
                }),
                &[],
            ),
        ),
        tool(
            "switch_workbench",
            "Choose a row of the Start menu / workbench switcher, as a click on it does: a workbench and the \
             ribbon tab it opens on (wb_part_design = Part Design's SOLID tab, wb_generative_shape_design = its \
             SURFACE tab, tab_sheet_metal, tab_freeform, wb_manufacturing, wb_assembly, wb_drafting), or a tab of the current \
             workbench's ribbon by its key (get_state ribbon_tabs). Leaving the Sketcher this way \
             finishes the sketch, and Assembly Design in a part opens a new product. get_state reports the \
             workbench, ribbon_tab and start_row shown.",
            schema(
                json!({
                    "name": {"type": "string", "description": "A Start menu row (get_state start_rows) or a ribbon tab key (get_state ribbon_tabs), e.g. \"tab_freeform\""},
                }),
                &["name"],
            ),
        ),
        tool(
            "get_journal",
            "The journal of this session as text: one JSON step per line after a header line              (\"openkangal_journal\": 1). Every action that changed the session is in it (commands started,              objects picked by id or topological name, points, value fields, dialog rows, OK / Cancel, undo /              redo ...); camera, hover, window layout, options and shortcut changes are not. It starts again              with a new or opened document (the open is a note, not a step). Save it as a macro or a bug              report and replay it with run_journal.",
            none(),
        ),
        tool(
            "run_journal",
            "Replays a journal text (from get_journal or a saved .kjournal file) through the same entry points              the other tools use, on the document that is open now. Each step keeps its own undo entry, and the              steps are recorded in this session's journal too. Stops at the first step the session refuses: the              reply says its 1-based number, the step and the reason, and the steps before it stay applied. A command              that is closed to macros (files, a vault, the options) stops it too, and so does a step that keeps              a macro in the part. A text              that is not a journal, or of a newer version, is an error and changes nothing.",
            schema(
                json!({"text": {"type": "string", "description": "The journal text, header line first"}}),
                &["text"],
            ),
        ),
        tool(
            "run_macro",
            "Runs a macro of the user (Tools > Macros...), one kept in the part, or the text of one, with the values it asks for. The \
             whole run is one undo step. It stops at the first step that is refused; the answer says the line \
             and the reason, and what it did before stays. A macro with a value unanswered is not started: \
             the error names the values with their kinds, limits and first values. The language is described \
             in docs/guide/macros.md. Example: {\"macro\": \"Bolt circle\", \"answers\": {\"Holes\": 6}}.",
            schema(
                json!({
                    "macro": {"type": "string", "description": "The macro's name or its command (user_macro_1 ...)"},
                    "kept": {"type": "string", "description": "A macro kept in the part (the tool macros lists them), by its name; the person at the window must have agreed to it"},
                    "text": {"type": "string", "description": "The text of a macro, instead of a stored one"},
                    "answers": {"type": "object", "description": "The values by their questions: numbers (lengths in mm, angles in degrees), texts, true or false"},
                }),
                &[],
            ),
        ),
        tool(
            "save_bug_report",
            "Writes a bug report of the open document as one zip (Help > Save Bug Report...): the part as it is              now (.kpart), the session journal (.kjournal, replays the steps), the end of the program log,              and report.json with the version, commit, operating system, graphics adapter, log filter, the last              update's timings feature by feature and the failed features with stage, error, message and inputs              by topological name. No personal data beyond what the part holds. A running command and its dialog              stay open. Without a path the zip comes back as base64. Example: {\"path\": \"bracket-bug.zip\"}.",
            schema(
                json!({"path": {"type": "string", "description": "Where to write the zip (relative to the server's working directory)"}, "overwrite": overwrite_prop()}),
                &[],
            ),
        ),
        tool(
            "get_shortcuts",
            "Every command with its keyboard shortcuts now (the defaults of the command table changed by the \
             user's bindings): id, name, shortcuts (e.g. \"Ctrl+Z\"), default shortcuts, whether the user changed \
             it. Also lists the reserved keys no command can use. A user preference the window keeps across runs.",
            schema(json!({}), &[]),
        ),
        tool(
            "set_shortcut",
            "Give a command a keyboard shortcut (Tools > Keyboard Shortcuts). Write it like \"Ctrl+Shift+Z\", \
             \"F5\" or \"L\", and two keys pressed one after the other with a space: \"S R\", \"Ctrl+J Ctrl+L\" \
             (a comma only separates several shortcuts of one command where they are listed). By default it replaces the command's shortcuts; add:true keeps them. A combination \
             another command already has is refused and the reply names that command (a conflict), and so is a key \
             alone that starts shortcuts of two keys, or the other way round; repeat with \
             reassign:true to move it (the other command loses it). Reserved keys (Esc, Enter, Tab, F2, Ctrl+K, \
             M) are refused with the reason.",
            schema(
                json!({
                    "command": {"type": "string", "description": "Command id from list_commands"},
                    "shortcut": {"type": "string", "description": "The keys, e.g. Ctrl+Alt+P, or two with a space: S R"},
                    "add": {"type": "boolean", "description": "Keep the command's other shortcuts (default false: replace them)"},
                    "reassign": {"type": "boolean", "description": "Take the combination from the command that has it (default false: report the conflict)"},
                }),
                &["command", "shortcut"],
            ),
        ),
        tool(
            "clear_shortcut",
            "Remove every keyboard shortcut of a command.",
            schema(
                json!({"command": {"type": "string", "description": "Command id from list_commands"}}),
                &["command"],
            ),
        ),
        tool(
            "reset_shortcuts",
            "Put one command's keyboard shortcuts back to the defaults (a default another command has taken \
             stays with it), or with all:true every command's.",
            schema(
                json!({
                    "command": {"type": "string", "description": "Command id (not with all)"},
                    "all": {"type": "boolean", "description": "Reset every command"},
                }),
                &[],
            ),
        ),
    ]
}
