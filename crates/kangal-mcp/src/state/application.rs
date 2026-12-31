// SPDX-License-Identifier: AGPL-3.0-or-later
//! The application around the model: ribbon, toolbars, state, commands,
//! shortcuts and search.

use super::*;

/// The ribbon groups of the current workbench and whether the user shows
/// them (`Tools` menu), with their families; `set_ribbon_visibility` changes it.
pub fn ribbon_json(s: &Session) -> Value {
    let groups: Vec<Value> = s
        .ribbon_entries()
        .into_iter()
        .map(|e| {
            json!({
                "group": e.group,
                "name": tr(s.lang, e.group),
                "shown": e.shown,
                "protected": e.protected,
                "families": e.families.iter().map(|(f, shown)| json!({
                    "family": f, "name": tr(s.lang, f), "shown": shown,
                })).collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({"groups": groups})
}

/// The docks of the current workbench with their toolbars in order (View >
/// Toolbars, dragging); `set_toolbar_layout` changes it.
pub fn toolbars_json(s: &Session) -> Value {
    let docks: Vec<Value> = s
        .toolbar_docks()
        .into_iter()
        .map(|d| {
            let toolbars: Vec<Value> = d
                .toolbars
                .iter()
                .map(|t| {
                    let mut v = json!({
                        "toolbar": t.toolbar.name,
                        "name": tr(s.lang, t.toolbar.name),
                        "shown": t.shown,
                    });
                    if d.dock == kangal_core::toolbar_layout::Dock::Floating {
                        v["x"] = json!(t.at[0]);
                        v["y"] = json!(t.at[1]);
                    }
                    v
                })
                .collect();
            json!({
                "dock": d.dock.key(),
                "name": tr(s.lang, d.dock.label()),
                "shown": d.shown,
                "can_hide": d.dock.hideable(),
                "toolbars": toolbars,
            })
        })
        .collect();
    json!({"docks": docks})
}

/// The units the document keeps and those the window shows; the numbers of
/// this interface stay mm and degrees.
fn units_json(s: &Session) -> Value {
    let shown = s.number_format();
    json!({
        "document": s.cx.doc.units().map(|u| u.name()),
        "length": shown.length.name(),
        "angle": shown.angle.name(),
    })
}

/// Everything a front end reads, in one object.
pub fn state_json(s: &Session) -> Value {
    let request = s.request();
    let active = s.active_id();
    let mut state = json!({
        "version": kangal_core::version::NUMBER,
        // AGPL-3.0 section 13: where the running program's source is.
        "license": crate::LICENSE,
        "source": crate::SOURCE_URL,
        // What an agent files as a bug report: the text and the page to file it on.
        "problem_report": {
            "url": match s.site_live() {
                true => s.site_page(kangal_core::site::pages::REPORT),
                false => kangal_core::version::ISSUES_NEW_URL.to_owned(),
            },
            "text": kangal_core::version::problem_report(),
        },
        "prompt": s.prompt(),
        "workbench": workbench_key(s.cx.workbench),
        // The ribbon tab shown (of a workbench of several tabs), the tabs,
        // and the Start menu row shown and every row: switch_workbench
        // takes a row or a tab.
        "ribbon_tab": s.ribbon_tab(),
        "ribbon_tabs": s.ribbon_tabs(),
        "start_row": s.start_shown().map(|e| e.name),
        "start_rows": kangal_core::start_rows::start_entries()
            .map(|e| {
                let row = s.start_row(e);
                json!({
                    "name": e.name,
                    "label": tr(s.lang, e.name),
                    "workbench": workbench_key(e.workbench),
                    "tab": e.tab,
                    "current": row.current,
                    "enabled": row.enabled,
                    "note": row.note.map(|k| tr(s.lang, k)),
                })
            })
            .collect::<Vec<_>>(),
        "visible_space": if s.space_swapped() { "hidden" } else { "shown" },
        "active_command": active.map(|id| json!({
            "id": id,
            "name": tr(s.lang, id),
            "editing": s.editing().map(|f| feature_name(s, f)),
            "waits_for": {
                "selection": request.pick.map(filter_name),
                "point": request.point,
                "dialog": request.dialog,
                "area": s.wants_area(),
            },
        })),
        "sticky_command": s.sticky(),
        // A command whose dialog waits for the sketch being edited to be
        // finished (Hole's Positioning Sketch); Finish Sketch brings it back.
        "parked_command": s.parked_id().map(|id| json!({
            "id": id,
            "name": tr(s.lang, id),
        })),
        "dialog": dialog_json(s),
        "tool_settings": tool_settings_json(s),
        "selection": s.cx.selection.iter().map(|i| item_json(s, i)).collect::<Vec<_>>(),
        "messages": messages_json(s),
        "document": {
            "name": s.cx.doc.state.name,
            "location": s.location,
            "id": s.cx.doc.meta.id,
            // The product a part is edited in; activate it to go back.
            "in_product": s.context_name(),
            "format": {
                "name": kangal_core::format::FORMAT_NAME,
                "version": kangal_core::doc::FORMAT_VERSION,
                "media_type": kangal_core::format::MEDIA_TYPE,
            },
            "modified": s.cx.doc.is_modified(),
            "can_undo": s.cx.doc.can_undo(),
            "can_redo": s.cx.doc.can_redo(),
        },
        "ribbon": ribbon_json(s),
        "toolbars": toolbars_json(s),
        "tree": tree_json(s),
        "parameters": parameters_json(s),
        "bodies": bodies_json(s),
        "geometrical_sets": sets_json(s),
        "in_work_object": s.cx.doc.in_work_object().map(|b| feature_name(s, b)),
        "solids": shapes_of(s, BodyKind::Solid).map(|sh| solid_json(s, sh)).collect::<Vec<_>>(),
        // Results that are not solids (surfaces S0): an Extract's sheet,
        // wire or points, each under the feature that made it.
        "sheets": shapes_of(s, BodyKind::Sheet).map(|sh| sheet_json(s, sh)).collect::<Vec<_>>(),
        "wires": shapes_of(s, BodyKind::Wire).map(|sh| wire_json(s, sh)).collect::<Vec<_>>(),
        "points": shapes_of(s, BodyKind::Point).map(|sh| points_json(s, sh)).collect::<Vec<_>>(),
        // Mesh results (Generative Texture, imported and baked meshes):
        // no B-rep, so in none of the lists above.
        "meshes": s.cx.build.shapes.iter().filter(|sh| sh.is_mesh()).map(|sh| mesh_json(s, sh)).collect::<Vec<_>>(),
        // Features that failed to update, with the reason (features.md §14).
        "failed_features": failed_features_json(s),
        // Features made with a warning: their result is kept (stale
        // edits, an option left out), so they are not failed.
        "warned_features": warned_features_json(s),
        // Features the update did not reach after a failure (CF-34).
        "not_updated_features": s
            .not_updated_features()
            .iter()
            .map(|&f| feature_name(s, f))
            .collect::<Vec<_>>(),
        // Features run by the session's updates so far (taken from the cache:
        // not counted), and the updates themselves (cumulative, T14-c).
        // The last update's timings, the slowest features first, and the
        // last file open's (docs/design/diagnostics.md).
        "update": {
            "feature_runs": s.update_runs(),
            "updates": s.update_count(),
            // Shown as an earlier version of the program made them;
            // compute_again makes them anew.
            "made_by_earlier_version": s.made_earlier(),
            // Why the geometry kept with the file, or some of it, was not
            // used but computed.
            "kept_geometry_refused": s.kept_refused(),
            "last": kangal_core::diag::timings_json(&s.cx.doc, s.update_timings(), kangal_core::diag::SLOWEST),
            "file_open": s.open_timing().map(|t| kangal_core::diag::open_json(&t)),
        },
        // Manual update (features.md §14): something waits for the command
        // update, and the features marked to update, in tree order.
        "needs_update": s.needs_update(),
        "measures": kept_measures_json(s),
        "to_update": s.to_update().iter().map(|&f| feature_name(s, f)).collect::<Vec<_>>(),
    });
    // Beside the literal: `json!` goes only so deep.
    state["part_notes"] = super::part_notes::part_notes_json(s);
    state["language"] = json!(match s.lang {
        kangal_core::i18n::Lang::En => "en",
        kangal_core::i18n::Lang::Tr => "tr",
    });
    state["version_name"] = json!(kangal_core::version::display_name());
    state["file_format"] = json!(kangal_core::version::file_format());
    // Materials (materials.md): the part's, the bodies' own,
    // and the user's library beside the built-in catalogue (outside the
    // json! above: its recursion limit).
    state["materials"] = materials_json(s);
    state["units"] = units_json(s);
    if let Some(preview) = &s.preview {
        // A dress-up keeps the exact solid it previews (the one OK
        // commits): its volume is exact like a committed solid's (T10-r).
        // Other previews are a mesh only, 64 segments per turn of a curved
        // face: the chords cut about 0.16 % off the volume a cylindrical
        // face bounds (a boss is short by that much, a hole's material is
        // over by it).
        let exact = s
            .preview_solid()
            .filter(|solid| !kangal_commands::mass::measures_slowly(solid))
            .and_then(kangal_core::measure::solid_properties)
            .filter(|p| p.exact)
            .map(|p| p.volume);
        state["preview"] = json!({
            "volume": num(exact.unwrap_or_else(|| preview.volume())),
            "volume_approximate": exact.is_none(),
            "bbox": bbox(match s.preview_solid() {
                Some(solid) => kangal_core::body::extents(solid),
                None => preview.bounds(),
            })
        });
    }
    if !s.live_fields().is_empty() {
        state["value_fields"] = value_fields_json(s);
    }
    if let Some(analysis) = super::analysis::analysis_json(s) {
        state["analysis"] = analysis;
    }
    if let Some(drawing) = super::drawing::drawing_json(s) {
        state["drawing"] = drawing;
    }
    let overlay = s.overlay();
    if !overlay.is_empty() {
        // What the running command draws over the view (Measure Between: the
        // closest points joined by a line, with the distance).
        state["overlay"] = json!({
            "points": overlay.points.iter().map(|p| v3(*p)).collect::<Vec<_>>(),
            "lines": overlay.lines.iter().map(|l| json!([v3(l[0]), v3(l[1])])).collect::<Vec<_>>(),
            "labels": overlay.labels.iter().map(|(at, text)| json!({"at": v3(*at), "text": text})).collect::<Vec<_>>(),
            // A cosmetic curve (a Thread/Tap's helix): its segment count
            // only, the geometry is in the feature's tree row.
            "curve_segments": overlay.curves.len(),
            // Points the command takes clicks on (click_handle by index).
            "handles": overlay.handles.iter().map(|p| v3(*p)).collect::<Vec<_>>(),
            // A surface analysis's shaded triangles and coloured segments:
            // counts only, the values are the dialog's readings.
            "shaded_triangles": overlay.shaded.len(),
            "coloured_segments": overlay.coloured.len(),
        });
        // The colour scale of a result: the value at each border of a
        // colour, from the smallest up.
        if let Some(l) = &overlay.legend {
            state["overlay"]["legend"] = json!({"title": l.title, "labels": l.labels});
        }
    }
    let grips = s.grips();
    if !grips.is_empty() {
        // The arrows of the running command, each with the row it sets.
        state["grips"] = grips.iter().map(grip_json).collect();
    }
    let rubber = s.rubber();
    if !rubber.is_empty() {
        state["rubber_band"] = rubber.iter().map(entity_json).collect();
    }
    if let Some((kind, at)) = s.dimension_preview() {
        let (value, unit) = shown_value(&kind).unwrap_or((0.0, "mm"));
        state["dimension_preview"] = json!({
            "kind": constraint_kind_name(&kind), "value": num(value), "unit": unit, "at": v2(at)
        });
    }
    if let Some(id) = s.cx.active_sketch {
        if let Some(sketch) = s.cx.doc.sketch(id) {
            state["sketch"] = sketch_json(s, id, sketch);
            state["sketch"]["grid"] = json!({
                "display": s.cx.grid.display,
                "snap_to_point": s.cx.grid.snap,
                "primary_spacing": num(s.cx.grid.primary),
                "graduations": s.cx.grid.graduations,
                "snap_step": num(s.cx.grid.step()),
            });
        }
    }
    if let Some(d) = s.update_diagnosis() {
        // The Update Diagnosis window (Tools > Update Diagnosis); the
        // update_diagnosis tool answers it.
        state["update_diagnosis"] = json!({
            "rows": s.diagnosis_rows().iter().map(|r| json!({
                "feature": r.name,
                "reason": r.reason,
                "editable": r.editable,
                "deletable": r.deletable,
                "deactivatable": r.deactivatable,
                "isolatable": r.isolatable,
                // A warning, not a failure: the result is kept.
                "warning": r.warning,
            })).collect::<Vec<_>>(),
            "selected": d.rows.get(d.selected).map(|&f| feature_name(s, f)),
        });
    }
    if let Some(pc) = s.parents_children() {
        // The Parents/Children window (tree context menu); the
        // parents_children tool recentres and closes it.
        state["parents_children"] = json!({
            "feature": feature_name(s, pc.center),
            "parents": pc.parents.iter().map(|&p| feature_name(s, p)).collect::<Vec<_>>(),
            "children": pc.children.iter().map(|&c| feature_name(s, c)).collect::<Vec<_>>(),
        });
    }
    if s.quit {
        state["quit_requested"] = json!(true);
    }
    state
}

/// The features that failed to update, in tree order, with the reason in
/// the session's language.
pub fn failed_features_json(s: &Session) -> Value {
    s.failed_features()
        .into_iter()
        .map(|id| {
            let reason = s.cx.build.error_text(s.lang, id);
            let mut row = json!({"feature": feature_name(s, id), "reason": reason});
            let faces = crate::names::faces_in_text(s, reason.as_deref().unwrap_or_default());
            if !faces.is_empty() {
                row["faces"] = json!(faces);
            }
            row
        })
        .collect()
}

/// The features made with a warning in the last update, in tree order,
/// with the warning in the session's language.
pub fn warned_features_json(s: &Session) -> Value {
    s.warned_features()
        .into_iter()
        .map(|id| {
            let reason = s.cx.build.error_text(s.lang, id);
            json!({"feature": feature_name(s, id), "reason": reason})
        })
        .collect()
}

/// What is known of a command beside whether it can run now; `null` where
/// it does not apply.
pub fn command_json(s: &Session, c: &kangal_core::workbench::CommandInfo) -> Value {
    let group = kangal_core::ribbon::group_of(c.id);
    let family = kangal_core::workbench::family_of(c.id);
    json!({
        "id": c.id,
        "name": tr(s.lang, c.id),
        "workbench": c.workbench.map(workbench_key),
        "checked": s.checked(c.id),
        "shortcut": s.shortcut_label(c.id),
        // The ribbon group it is in and whether it is shown large there.
        "ribbon_group": group.map(|g| g.name),
        // Whether the item it belongs to (the command, or its family) is large.
        "pinned": group.map(|g| s.ribbon.is_pinned(g, c.id)),
        // Where it is shown there: "large", "small" or "menu".
        "ribbon_size": group.map(|g| s.ribbon.pin_of(g, c.id).key()),
        // The family it belongs to and the command that family's button runs.
        "family": family.map(|f| f.name),
        "family_current": family.map(|f| s.ribbon.current(f)),
    })
}

/// Every command with its keyboard shortcuts (`get_shortcuts`), those that
/// have one first.
pub fn shortcuts_json(s: &Session) -> Value {
    let texts = |l: Vec<kangal_core::shortcuts::Shortcut>| -> Vec<String> {
        l.iter().map(|x| x.to_string()).collect()
    };
    let mut listed: Vec<_> = commands()
        .iter()
        .filter(|c| !kangal_core::workbench::tool_options().contains(&c.id))
        .collect();
    let bindings = s.shortcut_bindings();
    listed.sort_by_key(|c| bindings.of(c.id).is_empty() && !bindings.is_changed(c.id));
    let rows: Vec<Value> = listed
        .into_iter()
        .map(|c| {
            json!({
                "id": c.id,
                "name": tr(s.lang, c.id),
                "shortcuts": texts(bindings.of(c.id)),
                "default": texts(kangal_core::shortcuts::defaults(c.id)),
                "changed": bindings.is_changed(c.id),
            })
        })
        .collect();
    json!({
        "commands": rows,
        "reserved": ["Esc", "Enter", "Tab", "F2", "Ctrl+K", "M"],
    })
}

/// The commands that can run in the current workbench.
fn here(s: &Session) -> impl Iterator<Item = &'static str> + '_ {
    let fits = |w: Option<WorkbenchId>| w.is_none_or(|w| w == s.cx.workbench);
    let all = commands().iter().filter(move |c| fits(c.workbench));
    all.filter(|c| !c.tool_option).map(|c| c.id)
}

/// The command of the current workbench that has the name of `id`: Chamfer
/// is one tool of a sketch and another one of a solid.
fn namesake(s: &Session, id: &str) -> String {
    let name = tr(s.lang, id);
    let other = here(s).find(|c| *c != id && tr(s.lang, c) == name);
    other.map_or_else(String::new, |c| format!(", where {name} is '{c}'"))
}

/// The commands of the current workbench whose id or name holds the words of
/// `id`, the shortest first.
fn suggestions(s: &Session, id: &str) -> String {
    const MOST: usize = 6;
    let words: Vec<String> = (id.to_lowercase().split(|c: char| !c.is_alphanumeric()))
        .filter(|w| w.len() > 2)
        .map(str::to_owned)
        .collect();
    let holds = |c: &&str| {
        let text = format!("{c} {}", tr(s.lang, c)).to_lowercase();
        words.iter().all(|w| text.contains(w))
    };
    let mut found: Vec<&str> = match words.is_empty() {
        true => Vec::new(),
        false => here(s).filter(holds).collect(),
    };
    found.sort_by_key(|c| c.len());
    found.truncate(MOST);
    match found.is_empty() {
        true => String::new(),
        false => format!("did you mean {}? ", found.join(", ")),
    }
}

/// Why `run_command` refused `id`.
pub fn refusal(s: &Session, id: &str) -> String {
    // An old id that is still accepted (`workbench::aliases`) is refused for
    // the reasons of the command that replaced it.
    let id = kangal_core::workbench::aliases()
        .iter()
        .find(|a| a.0 == id)
        .map_or(id, |a| a.1);
    match command_info(id) {
        None => format!(
            "unknown command '{id}'; {}list_commands gives the valid ids",
            suggestions(s, id)
        ),
        Some(info) if info.workbench.is_some_and(|w| w != s.cx.workbench) => format!(
            "'{id}' belongs to the {} workbench; the current one is {}{}",
            workbench_key(info.workbench.unwrap_or(s.cx.workbench)),
            workbench_key(s.cx.workbench),
            namesake(s, id)
        ),
        Some(_) if !s.enabled(id) => match s.disabled_reason(id) {
            Some(why) => format!("'{id}' is not available now: {}", tr(s.lang, why)),
            None => format!(
                "'{id}' is not available now: what it works on is not there, for example a \
                 selection, a result that is up to date, or a step to undo"
            ),
        },
        Some(_) => format!("'{id}' cannot run now (for example: no plane to look normal to)"),
    }
}

/// An arrow of the running command: the row, the value as it reads, where its
/// head stands and the way it moves (unit), and what it reaches.
fn grip_json(g: &kangal_core::session::ShownGrip) -> Value {
    use kangal_core::grip::Way;
    let grip = &g.grip;
    let mut v = json!({
        "field": grip.field,
        "value": g.text,
        "head": v3(grip.head(g.value)),
        "direction": v3(grip.heading(g.value)),
        "kind": match grip.way {
            Way::Line { .. } => "line",
            Way::Circle { .. } => "circle",
            Way::Flip { .. } => "flip",
        },
    });
    if g.driven {
        v["driven"] = json!(true);
    }
    v
}
