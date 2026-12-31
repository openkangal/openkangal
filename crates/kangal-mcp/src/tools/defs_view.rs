// SPDX-License-Identifier: AGPL-3.0-or-later
//! Definitions of the tools that read the state, select and draw.

use super::*;

pub(super) fn view_definitions() -> Vec<Value> {
    let part_enum = json!(["start", "end", "center", "origin", "h_axis", "v_axis"]);
    let point_target = json!({
        "type": "object",
        "properties": {
            "element": {"type": "integer", "description": "Element id"},
            "part": {"type": "string", "enum": ["start", "end", "center"], "description": "Which point of the element"},
            "to": point2_prop("Target"),
            "x": {"type": "number", "description": "Target x, mm (instead of 'to')"},
            "y": {"type": "number", "description": "Target y, mm (instead of 'to')"},
            "feature": feature_prop("In a drawing, instead of element and part: what is moved"),
            "by": {"type": ["array", "object"], "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "In a drawing: how far, [x, y] mm of the sheet"},
        },
    });
    let item = json!({
        "type": "object",
        "description": "One object: {\"feature\": ...} alone, {\"feature\": ..., \"face\"|\"edge\"|\"vertex\": index}, {\"name\": a face, edge or vertex name} (any form click_sub takes; \"feature\" optional), {\"element\": id} or {\"element\": id, \"part\": \"start\"|\"end\"|\"center\"}, or {\"constraint\": id}",
        "properties": {
            "feature": feature_prop("A feature"),
            "name": {"type": "string", "description": "A face, edge or vertex by name: Face(Pad.1:Side.2), Pad.1 Face.3 or Pad.1\\Side.2"},
            "face": {"type": "integer"},
            "edge": {"type": "integer"},
            "vertex": {"type": "integer"},
            "element": {"type": "integer"},
            "part": {"type": "string", "enum": ["start", "end", "center"]},
            "constraint": {"type": "integer"},
        },
    });
    vec![
        tool(
            "get_state",
            "Everything the program shows: status bar prompt, workbench, active command and what it waits for, \
             open dialog fields, selection, error / notice / save question, specification tree (ids, names, kinds, \
             hidden, update errors and warnings; failed_features and warned_features), solids (volume mm3 \
             from the exact geometry with volume_approximate, surface_area mm2, center_of_gravity, bounding \
             box, face / edge / vertex counts), sheets, wires and points (point results such as an Artisan \
             graph's published points: count and coordinates, no volume), the running \
             command's preview (volume: exact for a fillet or chamfer, the body OK commits; otherwise the \
             64-segment display mesh with volume_approximate, about 0.16 % off what curved faces bound), the overlay the \
             running command draws (Measure Between: closest points, line, value), in an analysis its tree (analysis.tree: rows with the id a click takes, and what is missing, out of date or failed) and, in the Sketcher, the sketch being edited (elements with ids, coordinates and roles; constraints with ids, \
             kinds and values; solve status and degrees of freedom). Lengths in mm, angles in degrees.              update.updates counts the updates run so far. Over HTTP, while another call runs long, it              answers at once with the last state, stale true and activity.busy true (activity.running              names the call); a call that runs past the answer time is answered still_running and goes              on: poll running_work until busy is false. last_volume_change is the last call that \
             changed a solid: its tool and volumes ({body, features, before, after, delta, bbox_before, \
             bbox_after}), as that call's reply gave them.",
            none(),
        ),
        command_list::definition(),
        tool(
            "run_command",
            "Start a command, exactly like pressing its toolbar button or menu item (e.g. \"sketch\", \"pad\", \
             \"rectangle\", \"line\", \"circle\", \"constraint\", \"constraint_dialog\", \"contact\", \"exit_sketch\", \
             \"undo\", \"redo\", \"delete\", \"hide_show\", \"new\"). Commands use the current selection \
             (selection -> command) or wait for picks (command -> selection). Starting a command ends \
             the one running with its dialog and values (view, filter and option commands do not); the reply's \
             notes then name it. Use open_file / save_file for files.",
            schema(
                json!({
                    "command": {"type": "string", "description": "Command id from list_commands"},
                    "path": path_prop(),
                    "overwrite": overwrite_prop(),
                    "sticky": {"type": "boolean", "description": "Like double-clicking the button: the command starts again when it finishes, until cancel or another command. Ignored for toggles and commands that finish at once (default false)"},
                    "on": {"type": "array", "items": {"type": ["string", "integer"]}, "description": "hide_show in a product: these components instead of the selection; a running command and its picks stay (put away what covers a face)"},
                }),
                &["command"],
            ),
        ),
        tool(
            "click_feature",
            "Click a feature in the specification tree or the 3D view: selects it, or hands it to the running \
             command when it waits for such a selection (e.g. a plane for Sketch, a sketch for Pad's Profile). \
             Give 'at' to click a plane at that point (Hole goes there). A group of the tree selects its \
             members. In a product also a plane, axis or point of a part (\"Shaft.1\\xy plane\", see \
             list_components), for a constraint that waits for one. In a drawing: a sheet, view, \
             dimension, note, table or block, by its name or id from get_state's drawing.",
            schema(
                json!({"feature": feature_prop("The feature"), "additive": additive_prop(), "at": at_prop()}),
                &["feature"],
            ),
        ),
        tool(
            "list_subs",
            "The faces, edges and vertices of a feature's result (a solid, or an open body: a sheet, a wire \
             or points; 'kind' says which), with index, topological name and geometry \
             (face plane origin / outward normal or cylinder; edge end points and curve, 'free' when it \
             bounds one face only (a sheet's boundary); vertex position), \
             so you can choose one for click_sub. Every face also says where it is: 'box' {min, max} in model \
             coordinates, 'area' (mm2), 'centre', its exact centre of area (may lie off the face), and \
             'inside', a point [x, y, z] on the face away from its edges and holes, safe as click_sub's \
             'at' but not its middle (a Hole goes to the 'at' given, or to 'centre' without one); a cylinder or cone also 'axial_range' [from, to] along its axis \
             from its origin. Coplanar faces are told apart by these. Every face, edge and vertex also has \
             'display', the name the dialogs and the selection show (\"Pad.1 Edge.2\": the feature that made \
             it, the newest of its faces' features for an edge or vertex, and its number counted from 1, so \
             Edge.2 is index 1 and Face.31 is index 30); indexes and numbers are those of the body's solid. \
             Of a view of a drawing: its lines, circles, arcs and curves ('edges'), thread lines and axis \
             lines, named Edge.1, Thread.1, Axis.1, with their points on the sheet (mm); a view may have \
             thousands, find_subs gives only those that match.",
            schema(json!({"feature": feature_prop("The solid feature (e.g. Pad.1), or the view of a drawing")}), &["feature"]),
        ),
        tool(
            "find_subs",
            "Finds faces, edges and vertices of a body by geometry instead of listing them all              (list_subs): every filter given must hold. kind: face, edge or vertex. type: a surface type              (plane, cylinder, cone, sphere, torus, extruded_spline, swept, bspline) or curve type (line,              circle, ellipse, intersection, bspline, spline), or a list. normal [x, y, z]: planar faces              whose outward normal points that way; axis [x, y, z]: cylinder, cone, torus and extrusion              faces, circle and ellipse edges by their axis, straight edges by their direction (either              sense); both within angle_tolerance degrees (default 1). radius (within radius_tolerance,              default 0.001 mm) or radius_min / radius_max: cylinder, cone (at its origin), sphere, torus              (its minor radius, a fillet's) and circle edges. within {min, max}: the centre (a face's              centre of area, an edge's middle point, a vertex) in that box. near [x, y, z]: sorted by              distance to the point (given as 'distance'). limit: at most that many rows ('count' says              how many matched). made_by: faces that feature made, edges and vertices on such a face.              between [A, B]: the edges between faces A and B; adjacent_to A: the faces that share an              edge with A; of_face A: the edges of face A (its vertices with kind vertex); a face is              given by index or by any of its names. feature: a feature of the body (default: the body              in work; in a product or an analysis every solid, each match then naming its own in              'feature'). Each match has kind, index, name (topological), display (as the selection              shows it), label for a face (as face boxes and messages show it, Pad.1\\Side.2), its              surface or curve as in list_subs, area and centre for a face, start, end, middle, length              and the faces of an edge, and a one-line description. Example: {\"type\": \"cylinder\",              \"radius\": 4} finds the 8 mm holes and bosses.",
            schema(
                json!({
                    "feature": feature_prop("A feature of the body to search (default: the body in work; in a product or an analysis all solids; in a drawing a view, default all of the sheet in front)"),
                    "kind": {"type": "string", "enum": ["face", "edge", "vertex", "thread", "axis"], "description": "thread and axis only in a drawing"},
                    "type": {"type": ["string", "array"], "items": {"type": "string"}, "description": "Surface or curve type, or a list of them; in a drawing line, circle, arc or curve"},
                    "normal": {"type": ["array", "object"], "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Outward normal of planar faces [x, y, z]"},
                    "axis": {"type": ["array", "object"], "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "Axis of faces of revolution and circular edges, direction of straight edges [x, y, z] (either sense)"},
                    "angle_tolerance": {"type": "number", "description": "Degrees for normal and axis (default 1)"},
                    "radius": {"type": "number", "description": "Radius, mm"},
                    "radius_tolerance": {"type": "number", "description": "For radius, mm (default 0.001)"},
                    "radius_min": {"type": "number", "description": "Smallest radius, mm"},
                    "radius_max": {"type": "number", "description": "Largest radius, mm"},
                    "within": {"type": "object", "description": "{\"min\": [x, y, z], \"max\": [x, y, z]}: the centre lies in this box (mm); in a drawing [x, y] of the sheet"},
                    "near": {"type": ["array", "object"], "items": {"type": "number"}, "minItems": 2, "maxItems": 3, "description": "Sort by distance to this point [x, y, z] (mm); in a drawing [x, y] of the sheet"},
                    "limit": {"type": "integer", "description": "At most this many matches"},
                    "made_by": feature_prop("Only what this feature made"),
                    "between": {"type": "array", "items": {"type": ["string", "integer"]}, "minItems": 2, "maxItems": 2, "description": "Two faces: the edges between them"},
                    "adjacent_to": {"type": ["string", "integer"], "description": "A face: the faces sharing an edge with it"},
                    "of_face": {"type": ["string", "integer"], "description": "A face: its edges (or its vertices with kind vertex)"},
                }),
                &[],
            ),
        ),
        tool(
            "click_sub",
            "Click a face, edge or vertex of a feature's solid in the 3D view (e.g. a planar face to sketch on). \
             Give kind and index from list_subs, or its name in any form: the topological name \
             (\"Face(Pad.1:Side.2)\"), the display name the dialogs show (\"Pad.1 Edge.2\", numbered from 1) or \
             the label selection boxes and messages give a face (\"Pad.1\\Side.2\"). In a product and an analysis \
             of one the last two stand after the component (\"Plate.1\\Pad.1\\Side.2\"). With a name, 'feature' may be \
             left out: the name is looked up in every body (the body in work first). Give 'at' to click a face at \
             that point (Hole goes there). In a drawing, while a tool takes points (Dimension, Balloon, ...): \
             a line, circle or arc of the view 'feature' by its name (\"Edge.3\"), or a point of it \
             (\"Edge.3.start\", .end, .middle, .center); the click lands on the sheet where it picks just that.",
            schema(
                json!({
                    "feature": feature_prop("The solid feature, or the view of a drawing"),
                    "kind": {"type": "string", "enum": ["face", "edge", "vertex", "thread", "axis"], "description": "thread and axis only in a drawing"},
                    "index": {"type": "integer", "description": "Index from list_subs"},
                    "name": {"type": "string", "description": "Name from list_subs or find_subs (instead of kind + index): the topological name, e.g. \"Face(Pad.1:EndCap.1)\" (the given feature's own faces may leave it out: \"Face(EndCap.1)\"), the display name, e.g. \"Pad.1 Face.3\", or a face's label, e.g. \"Pad.1\\EndCap.1\""},
                    "additive": additive_prop(),
                    "at": at_prop(),
                }),
                &[],
            ),
        ),
        tool(
            "click_empty",
            "Click empty space: clears the selection (ignored while a command runs).",
            none(),
        ),
        tool(
            "activate",
            "Double-click a feature: edit it (a sketch opens in the Sketcher; a pad opens its definition dialog). In a product: a constraint, mechanism or joint opens its dialog, a component the document it stands for, in its place. In a drawing: a view opens its properties, a sheet becomes the active one. In an analysis: a row of its tree, whose dialog opens. Also rows that are no features: a group, a parameter, formula, design table, rule or check by its name, \"material\" (of a body: \"PartBody\\material\"), and the name of the product a part is edited in (document.in_product of get_state), which goes back to it. What has nothing to edit is refused.",
            schema(json!({"feature": feature_prop("The feature")}), &["feature"]),
        ),
        tool(
            "select_trapped",
            "A selection trap (rectangle drag) caught these objects: replaces the selection, or adds to it. \
             Objects the selection filter refuses are left out. While a command runs they go into its waiting \
             selection box, with one update for all of them.",
            schema(
                json!({
                    "items": {"type": "array", "items": item},
                    "additive": additive_prop(),
                    "op": {"type": "string", "enum": ["replace", "add", "remove", "toggle"],
                           "description": "What the caught objects do to the selection; it goes before 'additive'"},
                }),
                &["items"],
            ),
        ),
        tool(
            "drag_area",
            "A rectangle was dragged in the view for the running tool that waits for one (Zoom Area: run_command \
             zoom_area first). The corners are fractions of the view: (0, 0) is its top left, (1, 1) its bottom \
             right. The camera zooms so that the rectangle fills the view and the tool ends; a rectangle smaller \
             than 1% of the view ends it without a zoom. Headless there is no camera: the request is dropped.",
            schema(
                json!({
                    "x0": {"type": "number", "description": "First corner, horizontal (0..1)"},
                    "y0": {"type": "number", "description": "First corner, vertical (0..1)"},
                    "x1": {"type": "number", "description": "Opposite corner, horizontal (0..1)"},
                    "y1": {"type": "number", "description": "Opposite corner, vertical (0..1)"},
                }),
                &["x0", "y0", "x1", "y1"],
            ),
        ),
        tool(
            "sketch_point",
            "Indicate (click) a point on the sketch plane, for the running sketch tool (profile, line, rectangle, \
             circle, arc, point, ...) or to place a dimension of the quick Constraint command (one element: the \
             dimension is made there; two elements: it is made at the second pick and this places its value; \
             any other call instead leaves it where the view puts it). Snaps within tolerance \
            : to a sketch point (coincidence), onto a sketch curve (point on curve; a line end that \
             nearly touches a circle there is made tangent), or to a corner or edge of the solid (the point is \
             only placed). Automatic constraints the solver finds redundant or conflicting are left out. A \
             Profile closes (and ends) when a point lands on its first point. In a drawing: a click at that \
             place of the sheet, mm from its lower left corner: for the running tool (a cut line, a text, where a \
             dimension goes), without one it selects what lies there.",
            schema(
                {
                    let mut own = xy("Point");
                    own["snap"] = json!({"type": "string", "enum": super::calls_sketcher::SNAPS, "description": "Hold this point as the contextual menu or the keys do: to the nearest end_point, middle, center or crossing; the segment parallel, perpendicular or tangent to the element at snap_at; hold (Ctrl): stay on the curve or direction found at snap_at; off (Shift): no snap, no automatic constraint"});
                    own["snap_at"] = point2_prop("Where the element of snap lies (default: the point itself)");
                    own
                },
                &[],
            ),
        ),
        tool(
            "sketch_double_click",
            "Double-click in the sketch, after its clicks were given as sketch_point: ends a Profile where it is \
             (open). Profile options while it runs: run_command profile_line, profile_tangent_arc, profile_arc_3pt.",
            none(),
        ),
        tool(
            "sketch_hover",
            "Move the cursor on the sketch plane, or on the sheet of a drawing, without clicking (updates the rubber band / dimension preview).",
            schema(xy("Cursor"), &[]),
        ),
        tool(
            "set_value_field",
            "Type a value into a value field of the running sketch tool (the fields get_state lists as              value_fields: lf_h / lf_v coordinates, lf_length, lf_angle (degrees), lf_width, lf_height,              lf_radius), like typing it in the Sketch Tools bar and pressing Enter. The value stays locked              while the cursor moves; when the locked values fix the point (H and V, length and angle,              width and height, a radius) the point is created. A typed length, angle, width, height or              radius also becomes a dimension constraint of the new element. Omit value to release the lock.",
            schema(
                json!({
                    "key": {"type": "string", "description": "Field key from value_fields, e.g. lf_length"},
                    "value": {"type": ["number", "null"], "description": "mm, or degrees for lf_angle; omit or null to unlock"},
                    "hold": {"type": "boolean", "description": "Like Tab instead of Enter: the value is locked, but the point is not placed yet even when the locked values fix it"},
                }),
                &["key"],
            ),
        ),
        tool(
            "click_element",
            "Click an element (a whole line or circle) of the sketch being edited: selects it, or hands it to \
             the running command (Constraint, Contact, constraint dialog). With 'sketch', an element of a sketch \
             shown in Part Design: taken by a command waiting for one (the Axis box of Shaft / Groove), else the \
             click selects the sketch.",
            schema(
                json!({
                    "element": {"type": "integer", "description": "Element id from get_state"},
                    "sketch": feature_prop("The sketch, when it is not the one being edited"),
                    "additive": additive_prop(),
                }),
                &["element"],
            ),
        ),
        tool(
            "click_frame",
            "Click a part of an axis system (its origin, X / Y / Z axis or xy / yz / zx plane, as under it in \
             the tree), or without 'system' an arrow (x, y, z) or the origin point of the part origin: \
             selects it, or hands it to the running command wherever a point, a direction, an axis or a \
             plane is asked for (Sketch, Pad up to plane, Rotation, Shaft, patterns, Scaling, Measure).",
            schema(
                json!({
                    "system": feature_prop("The Axis System feature; omit for the part origin"),
                    "part": {"type": "string", "enum": ["origin", "x", "y", "z", "xy", "yz", "zx"]},
                    "additive": additive_prop(),
                }),
                &["part"],
            ),
        ),
        tool(
            "click_handle",
            "Click a point the running command offers in the view, by its index in get_state's \
             overlay.handles: a pattern's instances (all but the original, in number order) are \
             removed by a click and restored by a second one.",
            schema(
                json!({
                    "index": {"type": "integer", "description": "Index into overlay.handles"},
                }),
                &["index"],
            ),
        ),
        tool(
            "drag_handle",
            "Drag a point the running command offers in the view, by its index in get_state's \
             overlay.handles, by a vector in mm (what a drag of it in the view does): Control \
             Points moves that control point in space (the edit's mode becomes Plane, X Y Z), \
             adding to the last edit when it is the same point.",
            schema(
                json!({
                    "index": {"type": "integer", "description": "Index into overlay.handles"},
                    "by": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "The move [x, y, z] in mm"},
                }),
                &["index", "by"],
            ),
        ),
        tool(
            "move_grip",
            "Move an arrow the running command shows in the view for a number of its dialog \
             (get_state's grips), as pulling it does: to a value, or to the place nearest to a \
             point of the model (the height of a face for the length of a pad). The same as \
             set_field on that row; a value outside the arrow's range is refused.",
            schema(
                json!({
                    "field": {"type": "string", "description": "The row, as in grips"},
                    "value": {"type": "number", "description": "mm or degrees"},
                    "at": {"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3, "description": "A point [x, y, z] in mm, instead of value"},
                }),
                &["field"],
            ),
        ),
        tool(
            "click_point",
            "Click a point of the sketch being edited (a line's start / end, a circle's centre) or the sketch's \
             origin, H axis or V axis.",
            schema(
                json!({
                    "part": {"type": "string", "enum": part_enum, "description": "start / end / center of an element, or origin / h_axis / v_axis"},
                    "element": {"type": "integer", "description": "Element id (for start / end / center)"},
                    "additive": additive_prop(),
                }),
                &["part"],
            ),
        ),
        tool(
            "click_constraint",
            "Click a constraint symbol of the sketch being edited: selects it (e.g. to delete it).",
            schema(json!({"constraint": {"type": "integer", "description": "Constraint id from get_state"}, "additive": additive_prop()}), &["constraint"]),
        ),
        tool(
            "edit_constraint",
            "Double-click a dimension of the sketch being edited: opens its value dialog (field f_value; then \
             set_field and ok). With active: switches any constraint off (kept, not solved) or on instead.",
            schema(json!({"constraint": {"type": "integer", "description": "Constraint id from get_state"}, "active": {"type": "boolean", "description": "false: Deactivate, true: Activate; no dialog opens"}}), &["constraint"]),
        ),
        tool(
            "edit_point",
            "Double-click a point element of the sketch being edited (a hole's positioning point): opens its              definition (fields pc_h and pc_v, the position from the sketch origin; then set_field and ok).",
            schema(json!({"element": {"type": "integer", "description": "Id of the point element from get_state"}}), &["element"]),
        ),
        tool(
            "drag",
            "Drag sketch points with the mouse (no command running): the points move towards their targets as \
             far as the constraints allow. One undo step. In a drawing the targets are views, dimensions, notes, \
             tables and blocks: {\"feature\": name or id, \"by\": [x, y]} in mm of the sheet; views in line with a \
             moved view come along. All targets move as one undo step, or none and the answer names the one that \
             cannot.",
            schema(
                json!({
                    "targets": {"type": "array", "items": point_target},
                    "steps": {"type": "integer", "description": "Intermediate mouse positions from the current position to the target (default 10)"},
                }),
                &["targets"],
            ),
        ),
        tool(
            "sketch_drag",
            "Press the mouse button at a point of the sketch plane, move to another and release, while a \
             sketch tool runs. Profile: a drag that starts on the end of the chain draws a tangent arc ending \
             where the button is released; the next segment is a line again. Commands that do not use \
             drags ignore it (reported as an error, nothing changes). To move geometry with no command \
             running use drag instead.",
            schema(
                json!({
                    "from": point2_prop("Where the button is pressed"),
                    "to": point2_prop("Where it is released"),
                    "tolerance": tolerance_prop(),
                    "steps": {"type": "integer", "description": "Intermediate cursor positions (default 10)"},
                }),
                &["from", "to"],
            ),
        ),
    ]
}
