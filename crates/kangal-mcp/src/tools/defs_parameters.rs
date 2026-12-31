// SPDX-License-Identifier: AGPL-3.0-or-later
//! Definitions of the parameter, Artisan and diagnosis tools.

use super::*;

pub(super) fn parameter_definitions() -> Vec<Value> {
    vec![
        // Parameters and formulas (A12, docs/design/parameters.md).
        tool(
            "list_parameters",
            "Every parameter of the part: the user parameters, then every length, angle and count of every \
             feature by path (Pad.1\\FirstLimit\\Length, Hole.1\\Diameter, Sketch.1\\Length.3 for a sketch \
             dimension), each with kind (Length, Angle, Real, Integer, Truth, Text, Choice, Area, Volume, Mass, Force), \
             value (mm, degrees, mm2, mm3, kg, N, the number, true or false, or the words), \
             text (in the display units), user (true for user parameters) and the formula that drives it if any. \
             filter keeps the names that contain it (any case); user_only keeps the user parameters. \
             A kept measure gives what it reads (Measure.1\\Volume), which formulas can read. A filter with \"active\" \
             also lists whether each feature is there (Pad.1\\Active, true or false), which a formula can set.",
            schema(
                json!({
                    "filter": {"type": "string", "description": "Part of the name or path"},
                    "user_only": {"type": "boolean", "description": "Only the user parameters (default false)"},
                }),
                &[],
            ),
        ),
        tool(
            "add_parameter",
            "Adds a user parameter (Formula dialog > New Parameter): kind Length, Angle, Real, Integer, \
             Truth (yes or no), Text, Choice (one of the words in choices), Area, Volume, Mass or Force, \
             named name (default Length.1, Angle.1, ...), with value: a number (mm for a length, degrees for an \
             angle) or a formula string naming other parameters (\"H * 2\", \"Pad.1\\FirstLimit\\Length / 2 + 5mm\"). \
             One undo step. A refused name or formula says why.",
            schema(
                json!({
                    "kind": {"type": "string", "enum": ["Length", "Angle", "Real", "Integer", "Truth", "Text", "Choice", "Area", "Volume", "Mass", "Force"]},
                    "name": {"type": "string", "description": "The name (optional)"},
                    "value": {"type": ["number", "string", "boolean"], "description": "A number (mm, degrees), a formula, true or false, or for Text and Choice the words (a formula after =); default 0, no, or the first choice"},
                    "choices": {"type": "array", "items": {"type": "string"}, "description": "The words a Choice is out of"},
                }),
                &["kind"],
            ),
        ),
        tool(
            "set_parameter",
            "Gives a parameter (a user parameter by name, or a feature's number by path such as \
             Pad.1\\FirstLimit\\Length) a value: a number (mm for a length, degrees for an angle) or a formula \
             string (it then drives the parameter, like set_formula). A parameter driven by a formula refuses a \
             plain number: remove the formula first. To change several, give them all in 'values' ({\"Height\": \
             1700, \"Twist\": 150}) instead of one call for each: they are checked together, nothing is set when \
             one is refused, and the part is computed once. The features that read it update. One undo step. The \
             reply's notes give the new value; its changes list the parameters, formulas, features and solids \
             that followed.",
            schema(
                json!({
                    "parameter": {"type": "string", "description": "Name or path"},
                    "value": {"type": ["number", "string", "boolean"], "description": "A number (mm, degrees), a formula, true or false, or for Text and Choice the words (a formula after =)"},
                    "values": {"type": "object", "additionalProperties": {"type": ["number", "string", "boolean"]}, "description": "Instead of parameter and value: several by name or path, each with its value"},
                }),
                &[],
            ),
        ),
        tool(
            "set_formula",
            "Drives a parameter (name or path) with a formula: numbers with units (mm, cm, m, in, deg, rad; \
             a number without unit is mm in a length, degrees in an angle), + - * / ^, parentheses, sin cos tan \
             asin acos atan sqrt abs min max round floor ceil, pi, and parameter names or paths (names with \
             spaces in backquotes); if(condition, value, other value), < <= > >= = <>, and, or, not, yes, no, \
             texts in quotes, text(value, digits), + to join texts. What a kept measure reads can be used \
             (Measure.1\\Volume), and a feature's Active set: \"Pocket.1\\Active\" with \"Width > 50mm\". An empty formula removes it (the value stays). Refused with the reason: \
             wrong dimension, unknown name, a cycle. One undo step. The reply's notes give the relation, its \
             formula and the value it gives (\"Formula.1: Pad.1\\FirstLimit\\Length = H * 2, now 10 mm\"); its \
             changes list the relation, the parameters and the features and solids that followed.",
            schema(
                json!({
                    "parameter": {"type": "string", "description": "Name or path of the parameter to drive"},
                    "formula": {"type": "string", "description": "The formula; empty removes it"},
                }),
                &["parameter", "formula"],
            ),
        ),
        // Artisan node graphs (docs/design/artisan-core.md).
        tool(
            "artisan_create",
            "Adds an empty node graph Artisan.N to the part, in the geometrical set in work. Build it with \
             artisan_edit; artisan_read lists the node types. Numbers it publishes become parameters \
             Artisan.N\\name (read by formulas); points it publishes are points a User Pattern can take as \
             its positions. One undo step.",
            schema(json!({}), &[]),
        ),
        tool(
            "artisan_edit",
            "Changes the graph of an Artisan feature, each edit one undo step, in order; the first refused \
             edit stops the rest and says why. An edit is an object with \"edit\" set to one of: \
             add_node {type: \"math.add@1\", at?: [x, y]} (the reply notes the new node id); \
             remove_node {node}; set_constant {node, port, values: [..]} (values are {\"Number\": 2}, \
             {\"Integer\": 6}, {\"Bool\": true}, {\"Text\": \"..\"}, {\"Point\": [x, y, z]}, ...; empty clears; \
             a port whose unit is rad takes radians, or an angle with its unit: {\"Text\": \"360 deg\"}); \
             set_option {node, name, value} (a part.parameter@1 node's \"parameter\" option is a parameter \
             name or path as {\"Text\": \"Length.1\"}; part.expression@1 takes \"expression\" in a, b, c, d; \
             script.macro@1 takes \"inputs\" as width = 20, sizes: list, \"outputs\" as area, places: point, and \"macro\", a \
             text in the language of macros that reads the inputs and gives the outputs values; it only computes); \
             set_flags {node, port, flags: {graft, flatten, simplify, reverse}}; \
             set_matching {node, matching: \"longest\" | \"shortest\" | \"cross\", by_order}; \
             connect / disconnect {from: {node, port}, to: {node, port}}; \
             catalogue {node, change} changes the items of an item.catalogue@1 block, change being one of \
             {do: \"fill\", text} (a table as CSV or tab text; the first row names the columns, with units: Mass (g); \
             the first column names the items), {do: \"name\", name}, {do: \"add_column\", header, kind: \"number\" | \"text\"}, \
             {do: \"remove_column\", column}, {do: \"set_column\", column, header, kind, role?: \"maker\" | \"order_number\" | \
             \"mass\" | \"price\" | \"source\" | \"date\"}, {do: \"add_item\", name}, {do: \"remove_item\", item}, \
             {do: \"rename_item\", item, name}, {do: \"set_cell\", item, column, value: \"12,5\"} (an empty value: not known); \
             publish {name, kind: \"number\" | \"point\", from: {node, port}}; unpublish {name}; \
             move {node, at}; paste {fragment: {nodes: [..], wires: [..], positions: {..}}, offset: [dx, dy]} \
             (nodes and wires as artisan_read gives them; new consecutive ids, the first in the reply); \
             cluster {change}: several blocks as one, change being {do: \"make\", nodes, name} (what is wired \
             to them becomes its inputs and outputs), {do: \"open\", node}, {do: \"outside\", node, inputs, outputs: \
             [{name, port: {node, port}}], settings: [{name, node, of: {option: \"chosen\"} | {input: \"value\"}}]} (what the \
             closed cluster shows of the blocks inside; its settings are set with set_option), {do: \"inside\", node, \
             change: an edit of the blocks inside}, {do: \"unlink\", node}; \
             from_library {block: \"id or name\", linked?: bool, at?: [x, y]} places a block of the user's library \
             (artisan_read with library lists it), update_from_library {node} brings a linked one to what the library \
             has now, to_library {nodes, name, group?, note?, picture?: \"a block type\", new_version?: bool} saves one; \
             from_selection {at?: [x, y]}: a part.reference@1 node for each feature, face, edge or vertex \
             selected now (click_feature / click_sub, additive), in pick order (the reply gives their ids). \
             The reply's notes give the ids made and each node's state after the update.",
            schema(
                json!({
                    "feature": feature_prop("The Artisan feature"),
                    "edits": {"type": "array", "items": {"type": "object"}, "description": "The edits, in order"},
                }),
                &["feature", "edits"],
            ),
        ),
        tool(
            "artisan_read",
            "With feature: the graph of an Artisan feature as stored (nodes with their types, constants and \
             options; wires; published outputs; layout), the ports of blocks whose ports follow from their \
             settings (a catalogue has an output for each column), and what its last update gave: each node's state \
             (ok, warning, error, stale), the published numbers and points, the first failure. Without \
             feature: every node type with its inputs, outputs (type and access: item, list, tree) and options; \
             with library: the user's own blocks.",
            schema(
                json!({
                    "feature": feature_prop("The Artisan feature (optional)"),
                    "library": {"type": "boolean", "description": "List the blocks of the user's library instead"},
                }),
                &[],
            ),
        ),
        tool(
            "rename_parameter",
            "Renames a user parameter or a relation (Formula.1). Formulas that use it keep working.",
            schema(
                json!({
                    "parameter": {"type": "string", "description": "Its name"},
                    "name": {"type": "string", "description": "The new name"},
                }),
                &["parameter", "name"],
            ),
        ),
        tool(
            "delete_parameter",
            "Deletes a user parameter with the formula that drives it, or a relation (Formula.1; its \
             parameter keeps its value). A parameter that formulas, rules or checks read is refused with their \
             names until readers says what becomes of them. One undo step.",
            schema(
                json!({
                    "parameter": {"type": "string", "description": "Its name"},
                    "readers": {"type": "string", "enum": ["keep_value", "delete"], "description": "keep_value: the value it has now stands in its place; delete: they are deleted too"},
                }),
                &["parameter"],
            ),
        ),
        tool(
            "update_diagnosis",
            "The Update Diagnosis window (Tools > Update Diagnosis): the features that failed to update, \
             with the reason. It opens by itself when an action leaves a feature failed that was not failed \
             before (also after opening a file); get_state shows it as update_diagnosis (rows, selected; a \
             row's warning is true for a feature that kept its result with a warning) and always lists \
             failed_features and warned_features (warnings are not failures). Actions: open (refused when nothing failed), edit (closes the \
             window and opens the feature's dialog), delete (deletes it as Delete does, one undo step), \
             deactivate (deactivates it as Deactivate does; its dialog when others depend on it), \
             isolate (a sketch whose projected or intersected elements follow 3D geometry keeps them as \
             ordinary geometry, one undo step), mend (opens Mend Lost Picks, which \
             proposes new elements for all lost faces, edges and corners at once; OK takes them), close. feature selects the row first. The update stops at a \
             failure: the features after it in its body, and what reads them, are not \
             updated (get_state not_updated_features, a tree row's not_updated) until it is fixed.",
            schema(
                json!({
                    "action": {"type": "string", "enum": ["open", "edit", "delete", "deactivate", "isolate", "mend", "close"]},
                    "feature": feature_prop("The row to act on (default: the selected row)"),
                }),
                &["action"],
            ),
        ),
        tool(
            "parents_children",
            "The Parents/Children window (tree context menu Parents/Children...): a feature in the \
             middle, what it refers to (parents) and what refers to it (children). Read-only; \
             get_state shows it as parents_children while it is open, and every tree row lists its \
             parents and children anyway. Actions: open (on feature), center (put feature in the \
             middle, as a double-click on its box does), close.",
            schema(
                json!({
                    "action": {"type": "string", "enum": ["open", "center", "close"]},
                    "feature": feature_prop("The feature to open on or put in the middle"),
                }),
                &["action"],
            ),
        ),
    ]
}
