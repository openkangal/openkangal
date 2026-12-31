// SPDX-License-Identifier: AGPL-3.0-or-later
//! Structured results (docs/design/mcp.md §3, "Structured results"): every
//! tool declares an `outputSchema` in `tools/list`, and every result whose
//! text is a JSON answer carries the same answer as `structuredContent`
//! where the client was given the schemas (`--output-schemas`): the same long
//! content twice helps nobody else.
//! The schemas are a plain subset of JSON Schema; [`validate`] checks a
//! value against one (the tests check every tool's real output with it).

use serde_json::{json, Value};

// ---- schema pieces ------------------------------------------------------------

fn obj(properties: Value, required: &[&str]) -> Value {
    json!({"type": "object", "properties": properties, "required": required})
}

fn arr(items: Value) -> Value {
    json!({"type": "array", "items": items})
}

fn t(ty: &str) -> Value {
    json!({"type": ty})
}

/// Any value.
fn any() -> Value {
    json!({})
}

fn or_null(ty: &str) -> Value {
    json!({"type": [ty, "null"]})
}

fn described(mut schema: Value, text: &str) -> Value {
    schema["description"] = json!(text);
    schema
}

fn point() -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 3})
}

/// A dialog or tool-settings row (`field_json`).
fn field() -> Value {
    obj(
        json!({
            "key": t("string"),
            "label": t("string"),
            "type": t("string"),
            "unit": t("string"),
            "text": t("string"),
            "formula": t("string"),
        }),
        &["key", "label", "type"],
    )
}

/// The open dialog: its title and rows, or after a selection or a field
/// change its short form (`state::short_dialog`).
fn dialog() -> Value {
    let full = obj(
        json!({
            "command": t("string"),
            "title": t("string"),
            "fields": arr(field()),
            "live_preview": t("boolean"),
            "can_ok": described(or_null("boolean"), "Would OK make the feature now (null: OK decides)"),
            "why_not": t("string"),
            "computing": described(t("string"), "The result is not there yet: can_ok is null until get_state"),
        }),
        &["title", "fields"],
    );
    let short = obj(
        json!({
            "command": t("string"),
            "title": t("string"),
            "short": {"const": true},
            "changed": described(arr(field()), "The rows this call changed"),
            "can_ok": or_null("boolean"),
            "why_not": t("string"),
            "computing": described(t("string"), "The result is not there yet: can_ok is null until get_state"),
            "note": t("string"),
            "active_box": or_null("string"),
            "empty_boxes": arr(t("string")),
        }),
        &[
            "title",
            "short",
            "changed",
            "can_ok",
            "active_box",
            "empty_boxes",
        ],
    );
    json!({"anyOf": [full, short]})
}

/// A body's solid before and after a call (`Snapshot::volume_changes`).
fn volume_change() -> Value {
    let bbox = json!({"anyOf": [
        obj(json!({"min": point(), "max": point()}), &["min", "max"]),
        t("null"),
    ]});
    obj(
        json!({
            "body": t("string"),
            "features": described(arr(t("string")), "Its features the call added or changed"),
            "before": described(or_null("number"), "mm3; null: the body had no solid"),
            "after": described(or_null("number"), "mm3; null: the body has no solid now"),
            "delta": described(t("number"), "after - before, mm3"),
            "bbox_before": bbox.clone(),
            "bbox_after": bbox,
            "volume_approximate": t("boolean"),
        }),
        &[
            "body",
            "features",
            "before",
            "after",
            "delta",
            "bbox_before",
            "bbox_after",
        ],
    )
}

/// A face a message names, with the names to pick it by
/// (`names::faces_in_text`).
fn named_face() -> Value {
    obj(
        json!({
            "label": described(t("string"), "As the message writes it, e.g. Shaft.1\\Side.5"),
            "name": t("string"),
            "display": t("string"),
            "body": t("string"),
        }),
        &["label", "name", "display", "body"],
    )
}

/// The answer of every tool that changes something (`state::summary_json`).
fn summary() -> Value {
    obj(
        json!({
            "changes": described(arr(t("string")), "What the call changed, one line each"),
            "prompt": t("string"),
            "workbench": t("string"),
            "units": described(t("object"), "document: the unit system the document keeps or null; length and angle: the units shown. Numbers of this interface stay mm and degrees"),
            "ribbon_tab": described(t("string"), "The ribbon tab shown, for a workbench of several tabs"),
            "active_command": or_null("string"),
            "sticky_command": or_null("string"),
            "parked_command": t("string"),
            "value_fields": arr(field()),
            "dialog": dialog(),
            "tool_settings": t("object"),
            "error": t("string"),
            "notice": t("string"),
            "question": t("string"),
            "notes": arr(t("string")),
            "failed": described(t("string"), "Why the call did nothing (isError is true)"),
            "document": or_null("integer"),
            "named_faces": described(arr(named_face()), "The faces the messages name"),
            "volumes": described(arr(volume_change()), "The bodies whose solid changed"),
            "sketch_axes": described(t("object"), "Of the sketch just opened: which way h, v and the normal go in the part (+X, or a direction) and where its origin lies"),
            "holes": described(arr(obj(json!({
                "feature": t("string"),
                "at": point(),
                "measured_from": {"type": ["string", "array"], "items": t("string")},
                "origin": point(),
                "h": t("number"),
                "v": t("number"),
                "h_axis": {"type": ["string", "array"]},
                "v_axis": {"type": ["string", "array"]},
            }), &["feature", "at", "measured_from"])), "The holes that were made or moved: their centre, and what it is measured from"),
        }),
        &["changes", "prompt", "workbench"],
    )
}

/// `get_state`.
fn state() -> Value {
    obj(
        json!({
            "version": t("string"),
            "file_format": t("integer"),
            "prompt": t("string"),
            "workbench": t("string"),
            "ribbon_tab": or_null("string"),
            "ribbon_tabs": arr(t("string")),
            "start_row": or_null("string"),
            "start_rows": arr(obj(
                json!({
                    "name": t("string"),
                    "label": t("string"),
                    "workbench": t("string"),
                    "tab": or_null("string"),
                    "current": t("boolean"),
                    "enabled": t("boolean"),
                    "note": or_null("string"),
                }),
                &["name", "workbench", "current", "enabled"],
            )),
            "active_command": any(),
            "dialog": {"anyOf": [dialog(), t("null")]},
            "selection": arr(t("object")),
            "document": obj(
                json!({
                    "name": t("string"),
                    "modified": t("boolean"),
                    "in_product": described(or_null("string"), "The product a part is edited in; activate with this name goes back"),
                }),
                &["name"],
            ),
            "documents": arr(t("object")),
            "tree": arr(t("object")),
            "drawing": described(
                obj(json!({"sheets": arr(t("object"))}), &["sheets"]),
                "Of a drawing: the sheets with their views, dimensions, notes, tables and blocks: ids, names, boxes on the sheet (mm), what they hang on",
            ),
            "parameters": t("object"),
            "bodies": arr(t("object")),
            "solids": arr(obj(json!({"feature": t("string"), "volume": t("number")}), &["feature"])),
            "points": described(
                arr(obj(
                    json!({
                        "feature": t("string"),
                        "kind": {"const": "points"},
                        "count": t("integer"),
                        "points": arr(point()),
                    }),
                    &["feature", "count", "points"],
                )),
                "Point results (an Extract's vertices, an Artisan graph's published points): a count, no volume",
            ),
            "failed_features": arr(obj(
                json!({"feature": t("string"), "reason": t("string"), "faces": arr(named_face())}),
                &["feature"],
            )),
            "warned_features": described(
                arr(obj(json!({"feature": t("string"), "reason": t("string")}), &["feature"])),
                "Features made with a warning: the result is kept, not failed",
            ),
            "not_updated_features": arr(t("string")),
            "needs_update": t("boolean"),
            "graph_canvas": described(
                json!({"type": ["object", "null"]}),
                "The canvas of a graph in the window: fill is whole, split or strip (program_window canvas); null while none shows",
            ),
            "first_word_on_notices": described(
                t("boolean"),
                "The person has not answered yet whether the program may ask its site for notices once a day. The window says so once for some seconds, then in the panel of messages; it hinders no call",
            ),
            "activity": t("object"),
            "last_volume_change": {"anyOf": [
                obj(json!({"tool": t("string"), "volumes": arr(volume_change())}), &["tool", "volumes"]),
                t("null"),
            ]},
        }),
        &[
            "version",
            "prompt",
            "workbench",
            "document",
            "tree",
            "solids",
            "selection",
        ],
    )
}

/// The `get_state` answer while the application is busy with another call
/// and has no earlier state to give.
fn stale_state() -> Value {
    obj(
        json!({"stale": {"const": true}, "activity": t("object"), "note": t("string")}),
        &["stale", "activity", "note"],
    )
}

/// The answer to a call that runs longer than the answer time (it goes on
/// in the application).
fn still_running() -> Value {
    obj(
        json!({
            "still_running": {"const": true},
            "tool": t("string"),
            "waited_seconds": t("integer"),
            "note": t("string"),
        }),
        &["still_running", "tool", "note"],
    )
}

/// The rows of a face, edge or vertex list (`list_subs`, `find_subs`).
fn sub_row(required: &[&str]) -> Value {
    obj(
        json!({
            "kind": {"enum": ["face", "edge", "vertex"]},
            "index": t("integer"),
            "name": described(t("string"), "Topological name, e.g. Face(Pad.1:Side.2)"),
            "display": described(t("string"), "The name dialogs show, e.g. Pad.1 Face.3"),
            "label": described(or_null("string"), "Of a face: as selection boxes and messages show it, e.g. Pad.1\\Side.2"),
            "feature": described(t("string"), "In a product or an analysis: the solid it lies on"),
            "made_by": t("string"),
            "description": t("string"),
            "surface": obj(json!({"type": t("string")}), &["type"]),
            "curve": obj(json!({"type": t("string")}), &["type"]),
            "area": t("number"),
            "length": t("number"),
            "centre": point(),
            "position": point(),
            "start": point(),
            "end": point(),
            "distance": t("number"),
        }),
        required,
    )
}

/// A line, circle or arc of a view of a drawing (`find/drawn.rs`).
fn drawn_row() -> Value {
    obj(
        json!({
            "kind": {"enum": ["edge", "thread", "axis"]},
            "index": t("integer"),
            "name": described(t("string"), "What click_sub takes, e.g. Edge.3; Edge.3.start is a point of it"),
            "type": {"enum": ["line", "circle", "arc", "curve"]},
            "feature": described(t("string"), "The view, in find_subs"),
            "start": described(point(), "Points are mm of the sheet"),
            "end": point(),
            "middle": point(),
            "center": point(),
            "length": described(t("number"), "Of a line, mm of the model"),
            "radius": described(t("number"), "mm of the model"),
            "visible": t("boolean"),
            "clickable": described(json!({"const": false}), "It comes from no edge of the 3D"),
            "mark": {"enum": ["axis", "center", "bend"]},
            "distance": described(t("number"), "From 'near', mm of the sheet"),
        }),
        &["kind", "index", "name", "type"],
    )
}

/// The text answers: a document, a format description, the journal, an SVG.
fn text() -> Value {
    obj(
        json!({
            "media_type": described(t("string"), "What the text is, e.g. image/svg+xml"),
            "text": t("string"),
        }),
        &["media_type", "text"],
    )
}

/// One setting of Tools > Options (tools/settings.rs).
fn setting() -> Value {
    obj(
        json!({
            "key": t("string"),
            "setting": t("string"),
            "label": t("string"),
            "page": t("string"),
            "group": t("string"),
            "help": t("string"),
            "value": any(),
            "text": t("string"),
            "default": any(),
            "changed": t("boolean"),
            "locked": t("boolean"),
            "person_only": t("boolean"),
            "advanced": t("boolean"),
            "in_use": t("boolean"),
            "choices": arr(t("string")),
            "range": arr(t("number")),
        }),
        &["key", "setting", "value", "changed"],
    )
}

fn shortcuts() -> Value {
    obj(
        json!({
            "commands": arr(obj(
                json!({
                    "id": t("string"),
                    "name": t("string"),
                    "shortcuts": arr(t("string")),
                    "default": arr(t("string")),
                    "changed": t("boolean"),
                }),
                &["id", "shortcuts"],
            )),
            "reserved": arr(t("string")),
        }),
        &["commands", "reserved"],
    )
}

/// The main answer of tool `name`, before the still-running alternative.
fn main_schema(name: &str) -> Value {
    match name {
        // The vault queries answer with their own JSON (vault_tools.rs).
        n if crate::vault_tools::QUERIES.contains(&n)
            || crate::vault_stage_tools::QUERIES.contains(&n) =>
        {
            json!({"type": "object"})
        }
        "list_documents" => obj(
            json!({
                "documents": arr(obj(
                    json!({
                        "id": t("integer"),
                        "name": t("string"),
                        "location": or_null("string"),
                        "kind": t("string"),
                        "modified": t("boolean"),
                        "units": described(or_null("string"), "The unit system the document keeps (mm, m, cm, in, ft-in); null: that of the user's settings"),
                        "active": t("boolean"),
                    }),
                    &["id", "name", "kind", "modified", "active"],
                )),
                "active": or_null("integer"),
            }),
            &["documents", "active"],
        ),
        "list_recovery" => obj(
            json!({
                "records": arr(obj(
                    json!({
                        "key": t("string"),
                        "document": any(),
                        "name": t("string"),
                        "location": or_null("string"),
                        "kind": t("string"),
                        "steps": t("integer"),
                        "unsaved": t("string"),
                        "last_change": any(),
                        "new_part": t("boolean"),
                        "damaged": t("boolean"),
                        "contents": t("string"),
                    }),
                    &["key", "name", "steps"],
                )),
                "unreadable": arr(obj(
                    json!({"key": t("string"), "name": or_null("string"), "bytes": t("integer"), "why": t("string")}),
                    &["key", "why"],
                )),
                "question": t("boolean"),
                "enabled": t("boolean"),
            }),
            &["records", "question", "enabled"],
        ),
        "discard_recovery" => obj(json!({"discarded": t("string")}), &["discarded"]),
        "list_constraints" => obj(
            json!({
                "constraints": arr(obj(
                    json!({
                        "id": t("integer"),
                        "name": t("string"),
                        "kind": t("string"),
                        "value": or_null("number"),
                        "orientation": or_null("string"),
                        "mode": or_null("string"),
                        "active": t("boolean"),
                        "state": t("string"),
                        "problem": or_null("string"),
                        "components": arr(t("string")),
                        "elements": arr(obj(
                            json!({"component": t("integer"), "name": {}}),
                            &["component", "name"],
                        )),
                    }),
                    &["id", "name", "kind", "active", "state", "components", "elements"],
                )),
                "dof": arr(obj(
                    json!({"id": t("integer"), "instance": t("string"), "dof": t("integer")}),
                    &["id", "instance", "dof"],
                )),
                "needs_update": t("boolean"),
            }),
            &["constraints", "dof", "needs_update"],
        ),
        "list_components" => obj(
            json!({
                "product": t("string"),
                "components": arr(obj(
                    json!({
                        "id": t("integer"),
                        "instance": t("string"),
                        "reference": t("string"),
                        "kind": t("string"),
                        "document_id": or_null("string"),
                        "document": or_null("integer"),
                        "parent": or_null("integer"),
                        "placement": obj(
                            json!({"rotation": arr(arr(t("number"))), "translation": arr(t("number"))}),
                            &["rotation", "translation"],
                        ),
                        "status": t("string"),
                        "fixed": t("boolean"),
                        "dof": or_null("integer"),
                        "problem": or_null("string"),
                    }),
                    &["id", "instance", "reference", "kind", "placement", "status", "fixed"],
                )),
                "elements": described(arr(t("string")), "The planes, axes and points of the component asked for"),
                "not_here": described(
                    arr(obj(
                        json!({"component": t("string"), "reason": t("string")}),
                        &["component", "reason"],
                    )),
                    "What a check or a sum over the product is without: components not loaded, without a body, or not up to date",
                ),
            }),
            &["product", "components"],
        ),
        "get_state" => json!({"anyOf": [state(), stale_state()]}),
        "list_commands" => obj(
            json!({
                "commands": arr(obj(
                    json!({"id": t("string"), "name": t("string"), "enabled": t("boolean"), "why_not": t("string")}),
                    &["id", "name"],
                )),
                "blocks": described(
                    arr(obj(
                        json!({"type": t("string"), "name": t("string"), "summary": t("string"), "in": t("string"), "how": t("string")}),
                        &["type", "name", "in", "how"],
                    )),
                    "Blocks of graphs that fit the query, and how each is placed",
                ),
                "workbenches": arr(obj(
                    json!({"workbench": t("string"), "name": t("string"), "commands": t("integer"), "enabled": t("integer")}),
                    &["workbench", "commands", "enabled"],
                )),
                "count": described(t("integer"), "How many commands there are, or how many fit"),
                "how": t("string"),
            }),
            &["count"],
        ),
        crate::answers::READ_MORE => obj(
            json!({
                "answer": t("string"),
                "at": t("string"),
                "from": t("integer"),
                "of": described(t("integer"), "How many rows, entries or characters there are at this place"),
                "part": described(any(), "Rows of the list, entries of the object or characters of the text there"),
                "left_out": any(),
            }),
            &["answer", "at", "from", "of", "part"],
        ),
        "list_subs" => json!({"anyOf": [obj(
            json!({
                "feature": t("string"),
                "kind": described(t("string"), "solid, sheet, wire or points"),
                "faces": arr(sub_row(&["index", "name", "display", "surface"])),
                "edges": arr(sub_row(&["index", "name", "display", "curve"])),
                "vertices": arr(sub_row(&["index", "name", "display", "position"])),
            }),
            &["feature", "faces", "edges", "vertices"],
        ), obj(
            json!({
                "feature": t("string"),
                "kind": {"const": "view"},
                "edges": arr(drawn_row()),
                "threads": arr(drawn_row()),
                "axes": arr(drawn_row()),
            }),
            &["feature", "kind", "edges", "threads", "axes"],
        )]}),
        "find_subs" => obj(
            json!({
                "feature": described(t("string"), "The solid searched, when it was one; of several every row names its own"),
                "count": described(t("integer"), "How many match, before 'limit'"),
                "matches": arr(json!({"anyOf": [
                    sub_row(&["kind", "index", "name", "display", "description"]),
                    drawn_row(),
                ]})),
            }),
            &["count", "matches"],
        ),
        "abilities" | "get_document_text" | "get_format_spec" | "get_journal" | "render" => text(),
        // Its answers are those of the tool it runs.
        "call_tool" => obj(json!({}), &[]),
        "tool_sets" => obj(
            json!({
                "sets": described(arr(any()), "Every set: set, what, tools, on"),
                "on": described(arr(t("string")), "The sets that are on now"),
                "tools": described(arr(any()), "The definitions of the tools asked for"),
                "note": t("string"),
            }),
            &[],
        ),
        "get_tool_help" => json!({"anyOf": [
            obj(json!({"sections": arr(obj(json!({"section": t("string"), "count": t("integer"), "tools": arr(any())}), &["section"]))}), &["sections"]),
            obj(json!({"command": t("string"), "name": t("string"), "summary": t("string")}), &["command", "name", "summary"]),
        ]}),
        "set_ribbon_pin" => obj(
            json!({"group": t("string"), "pinned": arr(t("string")), "small": arr(t("string"))}),
            &["group", "pinned", "small"],
        ),
        "set_toolbar_layout" => obj(
            json!({"docks": arr(obj(json!({"dock": t("string"), "shown": t("boolean")}), &["dock"]))}),
            &["docks"],
        ),
        "interface_settings" => obj(
            json!({"settings": arr(obj(
                json!({"key": t("string"), "page": t("string"), "name": t("string"), "value": any(), "default": any()}),
                &["key", "page", "value", "default"],
            ))}),
            &["settings"],
        ),
        "customize_layout" => obj(
            json!({
                "toolbars": arr(any()),
                "tabs": arr(any()),
                "macros": arr(any()),
                "unknown_commands": arr(t("string")),
                "layout": t("string"),
                "added": t("string"),
            }),
            &["toolbars", "tabs", "macros", "unknown_commands", "layout"],
        ),
        "macros" => obj(
            json!({
                "macros": arr(any()),
                "in_part": arr(any()),
                "text": t("string"),
                "text_before": t("string"),
                "added": t("string"),
            }),
            &["macros", "in_part"],
        ),
        "plugins" => obj(json!({"plugins": arr(any()), "note": any()}), &["plugins"]),
        "try_variants" => obj(
            json!({"variants": arr(any()), "stopped": t("boolean")}),
            &["variants", "stopped"],
        ),
        "program_window" => obj(
            json!({"window": any(), "tree_filter": any(), "canvas": any()}),
            &["window", "tree_filter", "canvas"],
        ),
        "recent_files" => obj(
            json!({
                "files": arr(obj(
                    json!({"name": t("string"), "location": t("string")}),
                    &["name", "location"],
                )),
                "out_of_reach": t("integer"),
            }),
            &["files", "out_of_reach"],
        ),
        "ready_graphs" => json!({"anyOf": [
            obj(json!({"graphs": arr(any())}), &["graphs"]),
            summary(),
        ]}),
        "messages" => obj(
            json!({"messages": arr(obj(
                json!({
                    "number": t("integer"), "kind": t("string"), "text": t("string"),
                    "document": any(), "document_name": t("string"), "command": any(),
                    "item": any(), "at": any(), "count": t("integer"),
                    "read_by_person": t("boolean"),
                }),
                &["number", "kind", "text", "count"],
            ))}),
            &["messages"],
        ),
        "problem_report" => json!({"anyOf": [
            obj(json!({"report": any(), "site": any(), "support": any()}), &["report", "site"]),
            summary(),
        ]}),
        "set_ribbon_visibility" => obj(
            json!({"groups": arr(obj(json!({"group": t("string"), "shown": t("boolean")}), &["group", "shown"]))}),
            &["groups"],
        ),
        "get_settings" | "import_settings" => obj(
            json!({"settings": arr(setting()), "note": t("string")}),
            &["settings"],
        ),
        "set_setting" => setting(),
        "import_shortcuts" => obj(
            json!({
                "applied": t("boolean"),
                "changes": arr(obj(
                    json!({"command": t("string"), "before": t("string"), "after": t("string")}),
                    &["command", "before", "after"],
                )),
                "not_used": arr(obj(
                    json!({"command": t("string"), "shortcut": t("string"), "why": t("string")}),
                    &["command", "shortcut", "why"],
                )),
            }),
            &["applied", "changes", "not_used"],
        ),
        "export_settings" | "export_shortcuts" => obj(json!({"text": t("string")}), &["text"]),
        "get_shortcuts" | "set_shortcut" | "clear_shortcut" | "reset_shortcuts" => shortcuts(),
        "list_parameters" => obj(
            json!({
                "parameters": arr(obj(
                    json!({
                        "name": t("string"),
                        "kind": t("string"),
                        "value": any(),
                        "text": t("string"),
                        "user": t("boolean"),
                        "formula": t("string"),
                    }),
                    &["name", "kind", "value", "user"],
                )),
            }),
            &["parameters"],
        ),
        "graph_read" | "study_map" => json!({"type": "object"}),
        "artisan_read" => json!({"anyOf": [
            obj(json!({"nodes": arr(any())}), &["nodes"]),
            obj(
                json!({"folder": t("string"), "library": arr(any()), "problems": arr(any())}),
                &["library"],
            ),
            obj(
                json!({
                    "graph": any(),
                    "states": arr(any()),
                    "numbers": arr(any()),
                    "points": arr(any()),
                    "error": any(),
                }),
                &["graph", "states", "numbers", "points"],
            ),
        ]}),
        "pick_point" => {
            let hit = obj(
                json!({
                    "feature": t("string"),
                    "point": arr(any()),
                    "kind": t("string"),
                    "index": t("integer"),
                    "name": t("string"),
                    "display": t("string"),
                }),
                &["feature", "point"],
            );
            obj(
                json!({
                    "count": t("integer"),
                    "hits": arr(hit.clone()),
                    "clicked": hit,
                    "filled_cut": described(t("boolean"), "The section is filled there: the hits lie behind the cut"),
                    "reading": described(t("string"), "The value of the open draft or curvature analysis there"),
                    "prompt": t("string"),
                    "error": t("string"),
                }),
                &["count", "hits"],
            )
        }
        crate::SCREENSHOT_TOOL | "render_shaded" => obj(
            json!({
                "media_type": t("string"),
                "width": t("integer"),
                "height": t("integer"),
                "bytes": t("integer"),
                "wrote": described(t("string"), "The file the picture went to, instead of an answer with it"),
            }),
            &["bytes"],
        ),
        crate::tools::RUNNING_WORK => obj(
            json!({
                "busy": t("boolean"),
                "running": {"type": ["object", "null"]},
                "last_call": {"type": ["object", "null"]},
                "answer": described(json!({}), "What the last call answered, if it came too late for who made it"),
                "doing": described(t("string"), "What is worked on, in the words the window shows"),
                "found": described(arr(t("string")), "What a running clash check found so far: how many pairs, and the last of them"),
                "seconds": described(json!({"type": ["integer", "null"]}), "For how long"),
                "percent": described(t("integer"), "How much is done; missing where the whole is not known"),
                "note": t("string"),
            }),
            &["busy", "running", "last_call"],
        ),
        crate::tools::STOP_CALLS => obj(
            json!({
                "stopping": t("integer"),
                "running": {"type": ["object", "null"]},
                "running_stops": t("boolean"),
                "note": t("string"),
            }),
            &["stopping", "running", "running_stops"],
        ),
        _ => summary(),
    }
}

/// The `outputSchema` of tool `name`: its answer, or the answer that the
/// call is still running (through an application window that answers in a
/// limited time).
pub fn output_schema(name: &str) -> Value {
    json!({"type": "object", "anyOf": [main_schema(name), still_running()]})
}

// ---- structured content -------------------------------------------------------

/// The `structuredContent` of a result of tool `name` with `text`: the
/// answer itself when it is JSON (a list wrapped in an object), the text
/// with its media type for the tools that answer text. `None` for a plain
/// error message, which has no structure.
pub fn structured(name: &str, text: &str, is_error: bool) -> Option<Value> {
    let parsed = serde_json::from_str::<Value>(text).ok();
    if let Some(v) = parsed.as_ref().filter(|v| v.is_object()) {
        // A text answer that happens to be JSON (the format's schema) is
        // still a text answer; a still-running answer is the same for all.
        if text_media_type(name, text).is_none() || v.get("still_running").is_some() {
            return Some(v.clone());
        }
    }
    if is_error {
        return None;
    }
    if let Some(media_type) = text_media_type(name, text) {
        return Some(json!({"media_type": media_type, "text": text}));
    }
    None
}

pub(crate) fn text_media_type(name: &str, text: &str) -> Option<&'static str> {
    Some(match name {
        "abilities" => "text/markdown",
        "get_document_text" => kangal_core::format::MEDIA_TYPE,
        "get_format_spec" if text.trim_start().starts_with('{') => "application/schema+json",
        "get_format_spec" => "text/markdown",
        "get_journal" => "text/plain",
        "render" => "image/svg+xml",
        _ => return None,
    })
}

/// The structured content of a screenshot: what it is and its size.
pub fn screenshot_structured(png: &[u8]) -> Value {
    // The IHDR chunk follows the 8-byte signature: length, type, width, height.
    let be = |at: usize| {
        png.get(at..at + 4)
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .unwrap_or(0)
    };
    json!({"media_type": "image/png", "width": be(16), "height": be(20), "bytes": png.len()})
}

/// A tool result that is a picture (a PNG).
pub fn picture_result(png: &[u8]) -> Value {
    let data = crate::base64::encode(png);
    json!({
        "content": [{"type": "image", "data": data, "mimeType": "image/png"}],
        "structuredContent": screenshot_structured(png),
        "isError": false,
    })
}

/// A tool result: the text content and, for a client that has the schemas
/// (`with_structured`), the structured content when there is one.
pub fn tool_result(name: &str, text: &str, is_error: bool, with_structured: bool) -> Value {
    let mut result = json!({"content": [{"type": "text", "text": text}], "isError": is_error});
    if let Some(v) = structured(name, text, is_error).filter(|_| with_structured) {
        result["structuredContent"] = v;
    }
    result
}

/// `text` as a content of its own beside the answer.
pub(crate) fn add_text(result: &mut Value, text: &str) {
    if let Some(content) = result["content"].as_array_mut() {
        content.push(json!({"type": "text", "text": text}));
    }
}

/// How a text that was cut is read on, beside it.
pub(crate) fn add_note(result: &mut Value, note: &str) {
    add_text(result, note);
    if let Some(v) = result.get_mut("structuredContent") {
        v["note"] = json!(note);
    }
}

// ---- validation ---------------------------------------------------------------

/// Checks `value` against `schema` (the subset the output schemas use:
/// type, properties, required, items, minItems, maxItems, enum, const,
/// anyOf). The error names the path of the first mismatch.
pub fn validate(value: &Value, schema: &Value) -> Result<(), String> {
    check(value, schema, "$")
}

fn type_matches(value: &Value, ty: &str) -> bool {
    match ty {
        "object" => value.is_object(),
        "array" => value.is_array(),
        "string" => value.is_string(),
        "boolean" => value.is_boolean(),
        "null" => value.is_null(),
        "number" => value.is_number(),
        "integer" => {
            value.is_i64() || value.is_u64() || value.as_f64().is_some_and(|f| f.fract() == 0.0)
        }
        _ => false,
    }
}

fn check(value: &Value, schema: &Value, path: &str) -> Result<(), String> {
    match schema.get("type") {
        Some(Value::String(ty)) if !type_matches(value, ty) => {
            return Err(format!("{path}: {value} is not of type {ty}"));
        }
        Some(Value::Array(types))
            if !types
                .iter()
                .any(|ty| type_matches(value, ty.as_str().unwrap_or("?"))) =>
        {
            return Err(format!("{path}: {value} is none of the types {types:?}"));
        }
        _ => {}
    }
    if let Some(c) = schema.get("const") {
        if c != value {
            return Err(format!("{path}: {value} is not {c}"));
        }
    }
    if let Some(Value::Array(options)) = schema.get("enum") {
        if !options.contains(value) {
            return Err(format!("{path}: {value} is not one of {options:?}"));
        }
    }
    if let Some(Value::Array(branches)) = schema.get("anyOf") {
        let errors: Vec<String> = branches
            .iter()
            .filter_map(|b| check(value, b, path).err())
            .collect();
        if errors.len() == branches.len() {
            return Err(format!(
                "{path}: matches no alternative ({})",
                errors.join(" | ")
            ));
        }
    }
    if let Value::Object(map) = value {
        if let Some(Value::Array(required)) = schema.get("required") {
            for key in required.iter().filter_map(Value::as_str) {
                if !map.contains_key(key) {
                    return Err(format!("{path}: '{key}' is missing"));
                }
            }
        }
        if let Some(Value::Object(properties)) = schema.get("properties") {
            for (key, sub) in properties {
                if let Some(v) = map.get(key) {
                    check(v, sub, &format!("{path}.{key}"))?;
                }
            }
        }
    }
    if let Value::Array(items) = value {
        let len = items.len() as u64;
        if schema
            .get("minItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| len < m)
        {
            return Err(format!("{path}: too few items ({len})"));
        }
        if schema
            .get("maxItems")
            .and_then(Value::as_u64)
            .is_some_and(|m| len > m)
        {
            return Err(format!("{path}: too many items ({len})"));
        }
        if let Some(sub) = schema.get("items") {
            for (i, v) in items.iter().enumerate() {
                check(v, sub, &format!("{path}[{i}]"))?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_validator_finds_wrong_types_missing_fields_and_no_matching_alternative() {
        let s = obj(
            json!({"a": arr(t("integer")), "b": or_null("string")}),
            &["a"],
        );
        assert!(validate(&json!({"a": [1, 2], "b": null}), &s).is_ok());
        assert!(validate(&json!({"a": [1.5]}), &s)
            .unwrap_err()
            .contains("$.a[0]"));
        assert!(validate(&json!({"b": "x"}), &s)
            .unwrap_err()
            .contains("'a' is missing"));
        let either = json!({"anyOf": [s, still_running()]});
        assert!(validate(
            &json!({"still_running": true, "tool": "x", "note": ""}),
            &either
        )
        .is_ok());
        assert!(validate(&json!({"c": 1}), &either).is_err());
    }

    #[test]
    fn structured_content_is_the_json_answer_or_the_text_with_its_media_type() {
        assert_eq!(
            structured("get_state", r#"{"a":1}"#, false),
            Some(json!({"a": 1}))
        );
        assert_eq!(structured("ok", "no dialog", true), None);
        let schema = structured("get_format_spec", r#"{"$schema":"x"}"#, false).unwrap();
        assert_eq!(schema["media_type"], "application/schema+json");
        assert_eq!(
            structured("render", "<svg/>", false).unwrap()["media_type"],
            "image/svg+xml"
        );
    }
}
