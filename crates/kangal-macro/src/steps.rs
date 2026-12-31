// SPDX-License-Identifier: AGPL-3.0-or-later
//! The functions of a macro that are steps of the journal, one to one. The
//! values stand in the order of the table; what is left out of it, or left
//! away, is given in a map at the end: `run("line", #{sticky: true})`.

/// A step: its name, its values in order, what it does.
pub struct StepFunction {
    pub name: &'static str,
    pub values: &'static [&'static str],
    pub help: &'static str,
}

const fn step(
    name: &'static str,
    values: &'static [&'static str],
    help: &'static str,
) -> StepFunction {
    StepFunction { name, values, help }
}

/// Every step but the ones of `host.rs` (`set`, `live`), which look at the
/// open dialog for the kind of the value.
pub static STEPS: [StepFunction; 40] = [
    step("run", &["command"], "Starts a command by its id."),
    step("ok", &[], "OK of the open dialog."),
    step("cancel", &[], "Cancels the running command."),
    step("press", &["key"], "Presses a button of the open dialog."),
    step("click", &["feature"], "Picks a feature."),
    step(
        "click_sub",
        &["feature", "name"],
        "Picks a face, edge or vertex of the solid a feature is in.",
    ),
    step(
        "click_element",
        &["sketch", "element"],
        "Picks an element of a sketch by its number.",
    ),
    step(
        "click_point",
        &["at"],
        "Picks a point of the sketch being edited.",
    ),
    step("click_frame", &["frame"], "Picks a part of an axis system."),
    step(
        "click_handle",
        &["index"],
        "Clicks a point the running command offers.",
    ),
    step(
        "drag_handle",
        &["index", "by"],
        "Moves such a point by [x, y, z] mm.",
    ),
    step(
        "click_constraint",
        &["constraint"],
        "Picks a constraint of the sketch.",
    ),
    step(
        "click_empty",
        &[],
        "Clicks beside everything: nothing is selected.",
    ),
    step(
        "select_trapped",
        &["items"],
        "Selects several things at once.",
    ),
    step(
        "edit_constraint",
        &["constraint"],
        "Opens the definition of a constraint.",
    ),
    step(
        "edit_point",
        &["at"],
        "Opens the definition of a sketch point.",
    ),
    step(
        "activate",
        &["feature"],
        "Opens a feature to change it, as a double-click.",
    ),
    step(
        "point",
        &["x", "y", "tol"],
        "Indicates a point on the sketch plane, mm; `tol` is the snapping distance.",
    ),
    step("hold_snap", &["to"], "What the next point is held to."),
    step(
        "command_drag_start",
        &["x", "y", "tol"],
        "Begins a drag of the running sketch tool.",
    ),
    step("command_drag_end", &["x", "y", "tol"], "Ends it."),
    step(
        "double_click",
        &[],
        "Ends the input of a sketch tool that takes many points.",
    ),
    step(
        "switch_mode",
        &["command"],
        "Another mode of the running tool.",
    ),
    step("cycle_mode", &[], "The next mode of the running tool."),
    step("drag_start", &[], "Begins a drag of sketch geometry."),
    step("drag", &["targets"], "Where it is pulled to."),
    step("drag_end", &[], "Ends it."),
    step(
        "drag_label",
        &["constraint", "x", "y"],
        "Puts the value of a dimension elsewhere.",
    ),
    step(
        "sheet_point",
        &["x", "y"],
        "Clicks a point of the sheet of a drawing for the running tool, mm.",
    ),
    step(
        "sheet_move",
        &["feature", "by"],
        "Drags a view, dimension or note of the sheet by [[x, y]] mm, one pair per leg.",
    ),
    step(
        "add_parameter",
        &["kind", "value", "name"],
        "Adds a parameter; kind is \"Length\", \"Angle\", \"Real\", \"Integer\", \"Truth\", \"Text\", \"Choice\", \"Area\", \"Volume\", \"Mass\" or \"Force\"; mm, radians, 1 for yes; `text` and `choices` for words.",
    ),
    step(
        "set_parameter",
        &["target", "value"],
        "Gives a parameter a value (`text`: its words) by its place; see also `change`.",
    ),
    step(
        "remove_formula",
        &["target"],
        "Takes the formula of a parameter away.",
    ),
    step("rename_parameter", &["id", "name"], "Renames a parameter."),
    step("delete_parameter", &["id"], "Deletes a parameter; `readers` is \"keep_value\" or \"delete\" for what reads it."),
    step(
        "isolate",
        &["feature"],
        "A feature forgets the geometry it followed.",
    ),
    step("product", &["edit"], "A change of a product."),
    step(
        "artisan",
        &["feature", "edit"],
        "A change of the graph of an Artisan feature.",
    ),
    step("graph", &["edit"], "A change of a design graph."),
    step("note", &["text"], "Does nothing: a remark."),
];

pub(crate) fn find(name: &str) -> Option<&'static StepFunction> {
    STEPS.iter().find(|s| s.name == name)
}
