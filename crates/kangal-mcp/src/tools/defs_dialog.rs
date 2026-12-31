// SPDX-License-Identifier: AGPL-3.0-or-later
//! Definitions of the dialog, document and file tools.

use super::*;

pub(super) fn dialog_definitions() -> Vec<Value> {
    vec![
        tool(
            "drag_label",
            "Drag the value of a dimension of the sketch being edited to a new place (sketch coordinates, mm). \
             It is kept relative to the measured geometry, so it moves when that geometry moves.",
            schema(
                json!({
                    "constraint": {"type": "integer"},
                    "at": point2_prop("Where the value goes"),
                    "x": {"type": "number", "description": "Instead of 'at'"},
                    "y": {"type": "number", "description": "Instead of 'at'"},
                }),
                &["constraint"],
            ),
        ),
        tool(
            "set_field",
            "Change a field of the open dialog or of the running tool's settings window (keys from get_state \
             dialog.fields, or tool_settings.fields / more: e.g. tool_mode switches Circle to Three Point Circle \
             and keeps the tool running, profile_segment chooses Profile's next segment). Length fields take mm; angle \
             fields take DEGREES; bool fields true / false; selection boxes take \"activate\" (make it the box the \
             next click fills), \"clear\" (empty it and make it active), an absolute element from the box's \
             context menu, \"X Axis\" / \"Y Axis\" / \"Z Axis\" / \"XY Plane\" / \"YZ Plane\" / \"ZX Plane\" (no \
             axis system needed), or what to fill it with: a feature name (\"Sketch.2\", \"yz plane\") or a face, \
             edge or vertex name in any form click_sub takes (\"Pad.1\\Side.2\", \"Pad.1 Edge.4\"), or a list of \
             them: the box then holds exactly these (it is emptied and each is clicked into it as the user would; with \n             additive true they are added to what it holds, and one it holds stays in); lists take the text of the row to choose, whole or as much as no other row has, or its 0-based number (null for none); buttons take \"press\"; a button that asks for a file takes what the file holds as text (and its name as file_name); rows of type \"edit\" (a name) take text; \
             in a table a cell is the key row_key[row, column] with the first cell of the row and the name of the column \
             (f_matw_sheet[Density, Value]) or both counted from 0 (f_matw_points[#0, #2]), and takes text; a table of points takes \
             the whole table as text, one row on each line.",
            schema(
                json!({
                    "key": {"type": "string", "description": "Field key, e.g. f_length, f_reversed, f_profile, f_value, c_length, tool_mode"},
                    "value": {"type": ["number", "boolean", "string", "array"], "items": {"type": "string"}, "description": "mm, degrees, true / false, \"activate\" / \"clear\" / \"Z Axis\", or for a selection box the names of what fills it"},
                    "path": path_prop(),
                    "overwrite": overwrite_prop(),
                    "file_name": {"type": "string", "description": "The name of the file whose text the value is, for a button that asks for a file"},
                    "additive": {"type": "boolean", "description": "Selection boxes only: add the names to what the box holds instead of replacing it (default false)"},
                }),
                &["key", "value"],
            ),
        ),
        tool("ok", "Press OK in the open dialog. Reports the error if the command refuses. When a feature dialog cannot make its feature, the reason (with its detail) is also a dialog field of type \"text\" in get_state dialog.fields (f_extrude_state, f_hole_state and the like): read it there before pressing OK.", schema(json!({"path": path_prop(), "overwrite": overwrite_prop()}), &[])),
        tool("cancel", "Press Cancel (or Esc): ends the running command without changes.", none()),
        tool(
            "preview",
            "Press Preview in the open dialog: the preview of the current values is shown (get_state preview).              With the option Live preview on (the default) the preview follows every change anyway; with it off              (set_field o_live_preview false in the Options dialog) a dialog shows no preview until Preview is              pressed, a changed field hides it again (get_state dialog.preview_waiting is true) and OK always              computes the result.",
            none(),
        ),
        tool(
            "list_constraints",
            "The assembly constraints of the active product, in tree order: id, name (Coincidence.1), kind \
             (coincidence, contact, offset, angle, fix), value (offset mm, angle radians), orientation, \
             mode, active, state (satisfied, not_satisfied: Update applies it, conflicting: the last Update \
             could not make it hold, broken: an element is gone, inactive), problem (why, in words), \
             components (instances) and elements ({component, name}: stable names in the parts); dof: the \
             degrees of freedom each component at the top keeps; needs_update. To make one: run_command \
             asm_coincidence (asm_contact, asm_offset, asm_angle), click_sub a face, edge or vertex of one \
             component then of another, set_field f_asm_offset / f_asm_angle / f_asm_orientation / \
             f_asm_angle_mode, ok. Nothing moves until run_command asm_update (or update). click_feature a \
             constraint by name selects it: then asm_constraint_edit edits it, asm_constraint_toggle \
             deactivates it, delete deletes it.",
            none(),
        ),
        tool(
            "list_components",
            "The components of a product (the active document or 'document'), nested ones included, in \
             tree order: id, instance (Bolt.1), reference (the document's name), kind (part, product, or \
             component: a component of the product's own), document_id (the permanent id of its document), \
             document (its id in list_documents when open), parent (the component of the product's own \
             holding it), placement {rotation: rows of a 3x3 matrix, translation: [x, y, z] mm}, status \
             (loaded, searching, missing, cycle), fixed (Fix Component), dof (the degrees of freedom \
             its constraints leave a component at the top) and problem (why it is not \
             shown). In a product, 'feature' arguments name components by id or instance name: \
             click_feature selects one (or fills a dialog's box), click_sub picks a face of it. Moves: \
             run_command compass_edit, click_feature the component, then set_field the position \
             (f_compass_x/y/z, then the button f_compass_apply) or the increments (f_compass_axis, \
             f_compass_step, f_compass_angle, buttons f_compass_plus/minus, f_compass_turn_plus/minus). \
             The planes, axes and points of a part are named with its component (\"Shaft.1\\xy plane\"): \
             click_feature and the boxes of assembly constraints take them; elements_of lists them.",
            schema(json!({"elements_of": feature_prop("Also list the planes, axes and points of this component as elements")}), &[]),
        ),
        tool(
            "insert_components",
            "Existing Component in the active product (or 'document'): inserts the part or product files \
             at 'paths' as instances at the origin, below the selected product or component of its own (none \
             selected: the product itself). A document already open is used; a file that is no document, or \
             a product that contains this one, is refused with a notice and the others still go in. With 'at' they \
             go to that place instead, one beside the other (Insert at a Position). For its other rows run_command \
             asm_insert_at, set_field them, then call this instead of ok.",
            schema(
                json!({"paths": {"type": "array", "items": {"type": "string"}, "description": "Locations of .kpart / .kproduct files"}, "at": {"type": "array", "items": {"type": "number"}, "description": "[x, y, z] of the first one's origin in the product, mm (default: the origin, all at one place)"}}),
                &["paths"],
            ),
        ),
        tool(
            "replace_component",
            "Replace Component in the active product (or 'document'): the selected component (click_feature \
             it first), or with 'all' every instance of its document, becomes an instance of the part or \
             product file at 'path', where it is. Constraints whose faces the new document still has keep \
             holding; the others turn broken and the note names them.",
            schema(
                json!({"path": {"type": "string", "description": "Location of the .kpart / .kproduct file"}, "all": {"type": "boolean", "description": "Replace every instance of the same document (default false)"}}),
                &["path"],
            ),
        ),
        tool(
            "open_file",
            "File > Open with this path (.kpart or .kproduct; a product's parts are then found by their \
             ids; meshes and points (.stl, .ply, .obj, .xyz, .asc, .pts), .stp and .step open as new documents: docs/design/import.md). The file counts, not a \
             document open from the same path before: status_text says when it was read again or when \
             the older document lost its file; with unsaved changes in the open one it is refused. If the document has unsaved changes, the save question is asked first: reply with answer.",
            schema(json!({"path": {"type": "string"}}), &["path"]),
        ),
        tool(
            "import_file",
            "File > Import into the active part: a mesh (.stl, .ply, .obj) opens the Import Mesh dialog for its unit \
             (f_mesh_unit: mm, m, inch, cm; then ok) and becomes Mesh.n; bare points (.xyz, .asc, .pts, .ply or .obj \
             without faces) get a mesh through them first; a STEP file adds its solids as \
             dead solids Solid.n and its skins, curves and points as Surface.n, Curve.n, Point.n in a \
             geometrical set (other entities are refused by name and count); IGES the same. The path file of a printer (.gcode, .gco) comes in like an STL file, as the beads it lays; the notice has their volume and the time. gsd_healing \
             lists the gaps and faults of a skin. The settings import_surfaces and import_curves leave them out. \
             While a sketch is open a DXF or SVG file opens Insert DXF or SVG (f_di_unit, f_di_scale, f_di_place; \
             then ok, or a click for the lower left corner); in a drawing a DXF file opens Insert DXF. A dialog that \
             waits for a file (a table, a picture) gets it the same way. \
             The setting import_exact keeps every surface control point for control point. \
             open_file with such a mesh, .stp or .step path opens it as new documents instead.",
            schema(json!({"path": {"type": "string"}}), &["path"]),
        ),
        tool(
            "save_file",
            "File > Save. With a path: Save As to that path. Without: save where the document came from (fails \
             if it was never saved). Another file at the path is written over only with overwrite true, one of another \
             version of the program never. A path ending in .stp / .step (a part or product; the protocol of the options, \
             AP214 by default), .igs / .iges or .stl (a part) saves a copy in that format: \
             the document keeps its own file.",
            schema(json!({"path": {"type": "string"}, "overwrite": overwrite_prop()}), &[]),
        ),
        exports::definition(),
        tool(
            "get_document_text",
            "The current document as .kpart text (JSON), without touching any file.",
            none(),
        ),
        tool(
            "get_format_spec",
            "The specification of the .kpart file format (Markdown: envelope, every field with its type \
             and unit, versioning and unknown-member rules, change log, a minimal example) or its JSON \
             Schema (draft 2020-12), so that a file can be read or written without the OpenKangal source. \
             The schema describes the version the server writes (get_state: document.format).",
            schema(
                json!({"part": {"type": "string", "enum": ["spec", "schema"], "description": "Which one (default: spec)"}}),
                &[],
            ),
        ),
        tool(
            "load_document_text",
            "File > Open with .kpart text instead of a file. If the document has unsaved changes, the save \
             question is asked first: reply with answer.",
            schema(
                json!({
                    "text": {"type": "string", "description": "The .kpart text"},
                    "location": {"type": "string", "description": "Optional name / location the text came from (sets the document name); a path lies inside the folder the server keeps to"},
                }),
                &["text"],
            ),
        ),
        tool(
            "answer",
            "Answer the pending question (get_state: messages.question, messages.answers). \"Save changes?\" of \
             New / Open / Exit takes yes (save first), no (discard) and cancel; for yes on a never-saved document, \
             give the path to save to. When the file of a document was changed by somebody else since it was \
             opened or saved here, its save asks first: yes writes over that state, other_name saves to 'path' \
             and leaves the file alone, open_theirs opens the file as it is now and keeps your document open \
             beside it without a file, cancel saves nothing. If another version of the program wrote the file, only \
             other_name and cancel are taken.",
            schema(
                json!({
                    "reply": {"type": "string", "enum": ["yes", "no", "cancel", "other_name", "open_theirs"]},
                    "path": {"type": "string", "description": "Where to save when replying yes or other_name"},
                    "overwrite": overwrite_prop(),
                }),
                &["reply"],
            ),
        ),
        tool("dismiss_notice", "Close the error notice the program shows.", none()),
        tool(
            "set_language",
            "Language of prompts, labels and messages.",
            schema(json!({"language": {"type": "string", "enum": ["en", "tr"]}}), &["language"]),
        ),
        tool(
            "render",
            "A wireframe picture of the model as SVG text: solid edges and visible sketches (the sketch being \
             edited highlighted), in a standard view or from any side. Lets you check the shape without a screen. Of a drawing: \
             the active sheet in millimetres (view and size do not apply).",
            schema(
                pictures::look_props(json!({
                    "size": {"type": "integer", "description": "Width and height in pixels (default 400)"},
                })),
                &[],
            ),
        ),
    ]
}
