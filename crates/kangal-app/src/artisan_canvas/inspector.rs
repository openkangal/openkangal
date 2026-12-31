// SPDX-License-Identifier: AGPL-3.0-or-later
//! The inspector beside the canvas: the selected node's options, the
//! values typed into its inputs, input flags, matching, its outputs with
//! their previews and publishing. It returns edits; the canvas reports
//! them to the session (`Session::artisan_edit`).

use super::choices::choice_row;
use super::home::{block, Home};
use super::view::{access_name, type_colour};
use eframe::egui::{self, RichText};
use kangal_core::artisan::engine::angle::{self, AngleUnit};
use kangal_core::artisan::engine::node::{Matching, OptionSpec, PortSpec};
use kangal_core::artisan::engine::{
    GraphDoc, Node, NodeId, NodeState, OutputKind, PortRef, Value, ValueType,
};
use kangal_core::artisan::{ArtisanEdit, PARAMETER};
use kangal_core::artisan_report::{short_value, Choice, GraphReport};
use kangal_core::design_loop::engine::Feedback;
use kangal_core::i18n::{tr, Lang};
use kangal_core::session::Session;
use kangal_core::session_catalogue::item_choices;
use std::collections::{BTreeSet, HashMap};

/// Text being typed into the inspector's fields, by field.
#[derive(Debug, Default)]
pub(super) struct Buffers {
    /// Publish names typed for outputs, by field.
    text: HashMap<String, String>,
    /// The text of the value field being typed into, while it has the
    /// keyboard.
    typing: HashMap<String, String>,
    /// A catalogue whose table is to open.
    pub(super) table: Option<NodeId>,
    /// A block whose macro is to open.
    pub(super) script: Option<NodeId>,
}

/// What a field is called for who cannot see it. A label named here has to be
/// drawn in the same frame: a screen reader follows it.
pub(super) enum Named {
    By(egui::Id),
    As(String),
}

impl From<egui::Id> for Named {
    fn from(label: egui::Id) -> Named {
        Named::By(label)
    }
}

impl From<&str> for Named {
    fn from(name: &str) -> Named {
        Named::As(name.to_owned())
    }
}

/// A one-line text field that shows `current` while it is not being typed
/// into, and gives the typed text once when the typing ends (Enter, Tab or
/// a click elsewhere) and changed it. Esc drops what was typed.
///
/// The typed text lives in `bufs` only while the field has the keyboard and
/// is taken out when it is handed over: egui reports `lost_focus` on two
/// frames, and the second one must not hand over anything (it once handed
/// the old value back, undoing the edit).
pub(super) fn text_cell(
    ui: &mut egui::Ui,
    bufs: &mut Buffers,
    key: String,
    current: &str,
    label: impl Into<Named>,
) -> Option<String> {
    text_cell_of(ui, bufs, key, current, label, false)
}

/// The same; `many` lines are typed with Enter between them.
fn text_cell_of(
    ui: &mut egui::Ui,
    bufs: &mut Buffers,
    key: String,
    current: &str,
    label: impl Into<Named>,
    many: bool,
) -> Option<String> {
    let id = egui::Id::unique(("artisan_cell", &key));
    let mut text = match bufs.typing.get(&key) {
        Some(t) if ui.memory(|m| m.has_focus(id)) => t.clone(),
        _ => current.to_owned(),
    };
    let edit = match many {
        true => egui::TextEdit::multiline(&mut text)
            .code_editor()
            .desired_rows(8),
        false => egui::TextEdit::singleline(&mut text),
    };
    let resp = ui.add(edit.id(id).desired_width(f32::INFINITY));
    let resp = match label.into() {
        Named::By(label) => resp.labelled_by(label),
        Named::As(name) => resp.accessible_name(name),
    };
    if resp.has_focus() {
        bufs.typing.insert(key, text);
        return None;
    }
    let typed = bufs.typing.remove(&key)?;
    let esc = ui.input(|i| i.key_pressed(egui::Key::Escape));
    (resp.lost_focus() && !esc && typed != current).then_some(typed)
}

/// A port's colour dot before its name.
fn dot(ui: &mut egui::Ui, colour: egui::Color32) {
    let (r, _) = ui.allocate_exact_size(egui::vec2(10.0, 10.0), egui::Sense::hover());
    ui.painter().circle_filled(r.center(), 4.5, colour);
}

/// Values written for a field: `;` between values (points have commas).
fn values_text(values: &[Value]) -> String {
    values
        .iter()
        .map(|v| match v {
            Value::Point(p) | Value::Vector(p) => format!("{}, {}, {}", p.x, p.y, p.z),
            other => other.to_string(),
        })
        .collect::<Vec<_>>()
        .join("; ")
}

/// The unit of an angle for the line of its port.
fn unit_text(unit: Option<AngleUnit>) -> String {
    unit.map_or_else(String::new, |u| format!(", {}", u.short()))
}

/// The angles in the field of a port in radians, in degrees.
fn in_degrees(p: &PortSpec, values: &[Value]) -> Option<String> {
    let unit = p.angle().filter(|u| *u == AngleUnit::Radians)?;
    let all = values.iter().filter_map(Value::as_number);
    let all: Vec<String> = all
        .map(|v| short_value(&Value::Number(unit.in_degrees(v))))
        .collect();
    (!all.is_empty()).then(|| all.join("; "))
}

/// Values read from a field for a port of type `ty` with this description; an
/// empty text clears the input. A value that does not read is an error that
/// names it.
fn parse_values(text: &str, ty: ValueType, summary: &str) -> Result<Vec<Value>, String> {
    if text.trim().is_empty() {
        return Ok(Vec::new());
    }
    text.split(';')
        .map(|t| {
            let t = t.trim();
            match ty {
                ValueType::Any | ValueType::Text => Ok(Value::Text(t.to_owned())),
                _ => angle::read(&Value::Text(t.to_owned()), ty, summary),
            }
        })
        .collect()
}

/// The option value written for its field.
fn option_text(v: &Value) -> String {
    match v {
        Value::Text(t) => t.clone(),
        other => short_value(other),
    }
}

/// What the setting `option` of `node` can be set to.
fn choices(session: &Session, home: Home, node: &Node, option: &str) -> Vec<Choice> {
    match home {
        Home::Design(_) => session.design_graph_choices(node, option),
        Home::Diagram(_) => Vec::new(),
        Home::Part(_) => item_choices(node, option),
    }
}

/// The inspector of `selected`. `publish_name` holds the names typed for
/// new published outputs. Returns the edits made and errors to show.
#[allow(clippy::too_many_arguments)]
pub(super) fn show(
    ui: &mut egui::Ui,
    session: &Session,
    home: Home,
    graph: &GraphDoc,
    feedback: &[Feedback],
    report: Option<&GraphReport>,
    selected: &BTreeSet<NodeId>,
    bufs: &mut Buffers,
    edits: &mut Vec<ArtisanEdit>,
    errors: &mut Vec<String>,
) {
    let lang = session.lang;
    ui.heading(tr(lang, "ac_inspector"));
    ui.separator();
    if selected.len() > 1 {
        ui.label(tr(lang, "ac_n_selected").replacen("{}", &selected.len().to_string(), 1));
        if ui.button(tr(lang, "ac_delete")).clicked() {
            edits.extend(
                selected
                    .iter()
                    .map(|n| ArtisanEdit::RemoveNode { node: *n }),
            );
        }
        return;
    }
    let Some(node) = selected.iter().next().and_then(|id| graph.graph.node(*id)) else {
        return;
    };
    egui::ScrollArea::vertical()
        .id_salt("artisan_inspector")
        .auto_shrink([false, false])
        .show(ui, |ui| {
            node_ui(
                ui, session, home, graph, feedback, report, node, bufs, edits, errors,
            );
            published(ui, lang, graph, edits);
        });
}

#[allow(clippy::too_many_arguments)]
fn node_ui(
    ui: &mut egui::Ui,
    session: &Session,
    home: Home,
    graph: &GraphDoc,
    feedback: &[Feedback],
    report: Option<&GraphReport>,
    node: &Node,
    bufs: &mut Buffers,
    edits: &mut Vec<ArtisanEdit>,
    errors: &mut Vec<String>,
) {
    let lang = session.lang;
    let Some(def) = block(node) else {
        ui.colored_label(
            crate::tree_icons::failed_text(ui.visuals().dark_mode),
            tr(lang, "ac_missing_type").replacen("{}", &node.ty, 1),
        );
        if ui.button(tr(lang, "ac_delete")).clicked() {
            edits.push(ArtisanEdit::RemoveNode { node: node.id });
        }
        return;
    };
    ui.label(RichText::new(def.title).strong());
    ui.weak(format!("{}  #{}", def.id, node.id));
    ui.label(def.summary);
    if let Some(r) = report.and_then(|r| r.node(node.id)) {
        if let Some(text) = super::view::state_text(r) {
            // Text in the theme's warning and error colours; the node's border
            // and badge keep the bright ones.
            let dark = ui.visuals().dark_mode;
            let colour = match r.state {
                NodeState::Error(_) => crate::tree_icons::failed_text(dark),
                _ => crate::tree_icons::warned_text(dark),
            };
            ui.colored_label(colour, text);
        }
    }
    if ui.button(tr(lang, "ac_delete")).clicked() {
        edits.push(ArtisanEdit::RemoveNode { node: node.id });
    }
    if super::catalogue_ui::has_table(node) && ui.button(tr(lang, "cat_open")).clicked() {
        bufs.table = Some(node.id);
    }
    if super::macro_ui::has_macro(node) && ui.button(tr(lang, "mac_open")).clicked() {
        bufs.script = Some(node.id);
    }

    // A slider node: its value on a slider over its drag range.
    if node.ty == super::faces::SLIDER {
        let num = |name: &str, default: f64| {
            node.options
                .get(name)
                .and_then(Value::as_number)
                .unwrap_or(default)
        };
        let (lo, hi) = (num("soft_min", 0.0), num("soft_max", 10.0));
        let integer = matches!(node.options.get("integer"), Some(Value::Bool(true)));
        let mut v = node
            .constants
            .get("value")
            .and_then(|v| v.first())
            .and_then(Value::as_number)
            .unwrap_or(0.0);
        let before = v;
        let mut slider = egui::Slider::new(&mut v, lo.min(hi)..=lo.max(hi));
        if integer {
            slider = slider.step_by(1.0);
        }
        ui.add(slider);
        if v != before {
            edits.push(ArtisanEdit::SetConstant {
                node: node.id,
                port: "value".into(),
                values: vec![Value::Number(v)],
            });
        }
    }

    if !def.options.is_empty() {
        ui.separator();
        ui.label(RichText::new(tr(lang, "ac_options")).strong());
        egui::Grid::new(("artisan_options", node.id))
            .num_columns(2)
            .show(ui, |ui| {
                let kept = |o: &&OptionSpec| !kangal_core::artisan_blocks::is_inner_option(o.name);
                // Only a design graph has a search.
                let here = |o: &&OptionSpec| {
                    home.is_design() || o.name != kangal_core::item::block::SEARCH
                };
                for o in def.options.iter().filter(kept).filter(here) {
                    let name = format!("{}{}", o.name, unit_text(o.angle()));
                    let label = ui.label(name).on_hover_text(o.summary).id;
                    let value = node.options.get(o.name).unwrap_or(&o.default);
                    match value {
                        Value::Bool(b) => {
                            let mut b = *b;
                            if ui.checkbox(&mut b, "").changed() {
                                edits.push(ArtisanEdit::SetOption {
                                    node: node.id,
                                    name: o.name.into(),
                                    value: Value::Bool(b),
                                });
                            }
                        }
                        v if !choices(session, home, node, o.name).is_empty() => {
                            let all = choices(session, home, node, o.name);
                            let new = choice_row(ui, lang, node, o.name, v, &all, label);
                            edits.extend(new.map(|value| ArtisanEdit::SetOption {
                                node: node.id,
                                name: o.name.into(),
                                value,
                            }));
                        }
                        v => {
                            // A part parameter shows the parameter's name.
                            let current = if node.ty == PARAMETER && o.name == "parameter" {
                                kangal_core::artisan::parameter_of(node)
                                    .map(|r| session.cx.doc.param_label(&r))
                                    .unwrap_or_default()
                            } else {
                                option_text(v)
                            };
                            let key = format!("o:{}:{}", node.id, o.name);
                            // The text of a model has lines.
                            let many = o.name == kangal_core::diagram::LONG_TEXT;
                            if let Some(t) = text_cell_of(ui, bufs, key, &current, label, many) {
                                let value = match o.default.ty() {
                                    ValueType::Text => Ok(Value::Text(t)),
                                    _ => o.read(&Value::Text(t)),
                                };
                                match value {
                                    Ok(value) => edits.push(ArtisanEdit::SetOption {
                                        node: node.id,
                                        name: o.name.into(),
                                        value,
                                    }),
                                    Err(e) => errors.push(e),
                                }
                            }
                        }
                    }
                    ui.end_row();
                    let hints = report.and_then(|r| r.node(node.id));
                    let hints = hints.map_or(&[][..], |r| &r.hints).iter();
                    for (_, hint) in hints.filter(|h| h.0 == o.name) {
                        ui.label("");
                        ui.weak(hint);
                        ui.end_row();
                    }
                }
            });
    }

    if !def.inputs.is_empty() {
        ui.separator();
        ui.label(RichText::new(tr(lang, "ac_inputs")).strong());
        for p in &def.inputs {
            let is_own = |to: &PortRef| to.node == node.id && to.port == p.name;
            let wires = graph.graph.wires.iter().filter(|w| is_own(&w.to));
            let mut wired: Vec<&PortRef> = wires.map(|w| &w.from).collect();
            let back = feedback.iter().find(|f| is_own(&f.to));
            wired.extend(back.map(|f| &f.from));
            let label = ui
                .horizontal(|ui| {
                    let colour = crate::ink::line(type_colour(p.ty), ui.visuals());
                    dot(ui, colour);
                    let label = ui
                        .label(RichText::new(p.name).strong())
                        .on_hover_text(p.summary)
                        .id;
                    let unit = unit_text(p.angle());
                    ui.weak(format!("{} {}{unit}", p.ty.name(), access_name(p.access)));
                    label
                })
                .inner;
            if wired.is_empty() {
                let typed = node.constants.get(p.name).map(Vec::as_slice);
                let values = typed.unwrap_or_else(|| p.default.as_slice());
                let current = values_text(values);
                let key = format!("c:{}:{}", node.id, p.name);
                if let Some(t) = text_cell(ui, bufs, key, &current, label) {
                    match parse_values(&t, p.ty, p.summary) {
                        Ok(values) => edits.push(ArtisanEdit::SetConstant {
                            node: node.id,
                            port: p.name.into(),
                            values,
                        }),
                        Err(e) => errors.push(format!("{}: {e}", p.name)),
                    }
                }
                if let Some(degrees) = in_degrees(p, values) {
                    ui.weak(tr(lang, "ac_in_degrees").replacen("{}", &degrees, 1))
                        .on_hover_text(tr(lang, "ac_in_degrees_tip"));
                }
            } else {
                let from: Vec<String> = wired
                    .iter()
                    .map(|f| {
                        let title = graph
                            .graph
                            .node(f.node)
                            .and_then(block)
                            .map_or("?", |d| d.title);
                        format!("{title} #{}.{}", f.node, f.port)
                    })
                    .collect();
                ui.weak(format!("{}: {}", tr(lang, "ac_wired"), from.join(", ")));
                if let Some(f) = back {
                    ui.weak(tr(lang, "graph_from_before"));
                    let start = values_text(&f.start);
                    ui.weak(format!("{}: {start}", tr(lang, "graph_offer_start")));
                }
            }
            // Flags of the input.
            let flags = node.flags.get(p.name).copied().unwrap_or_default();
            let mut f = flags;
            ui.horizontal(|ui| {
                ui.toggle_value(&mut f.graft, tr(lang, "ac_graft"));
                ui.toggle_value(&mut f.flatten, tr(lang, "ac_flatten"));
                ui.toggle_value(&mut f.simplify, tr(lang, "ac_simplify"));
                ui.toggle_value(&mut f.reverse, tr(lang, "ac_reverse"));
            });
            if f != flags {
                edits.push(ArtisanEdit::SetFlags {
                    node: node.id,
                    port: p.name.into(),
                    flags: f,
                });
            }
        }
        if def.inputs.len() > 1 {
            ui.separator();
            ui.label(RichText::new(tr(lang, "ac_matching")).strong());
            let mut m = node.matching;
            let mut by_order = node.by_order;
            ui.horizontal_wrapped(|ui| {
                for (value, key) in [
                    (Matching::Longest, "ac_match_longest"),
                    (Matching::Shortest, "ac_match_shortest"),
                    (Matching::Cross, "ac_match_cross"),
                ] {
                    ui.radio_value(&mut m, value, tr(lang, key));
                }
            });
            ui.checkbox(&mut by_order, tr(lang, "ac_by_order"));
            if m != node.matching || by_order != node.by_order {
                edits.push(ArtisanEdit::SetMatching {
                    node: node.id,
                    matching: m,
                    by_order,
                });
            }
        }
    }

    if !def.outputs.is_empty() {
        ui.separator();
        ui.label(RichText::new(tr(lang, "ac_outputs")).strong());
        for p in &def.outputs {
            let port = PortRef::new(node.id, p.name);
            ui.horizontal(|ui| {
                let colour = crate::ink::line(type_colour(p.ty), ui.visuals());
                dot(ui, colour);
                ui.label(RichText::new(p.name).strong())
                    .on_hover_text(p.summary);
                let unit = unit_text(p.angle());
                ui.weak(format!("{} {}{unit}", p.ty.name(), access_name(p.access)));
            });
            if let Some(pre) = report.and_then(|r| r.output(&port)) {
                ui.weak(pre.line());
            }
            let published: Vec<_> = graph
                .graph
                .outputs
                .iter()
                .filter(|o| o.from == port)
                .collect();
            for o in &published {
                ui.horizontal(|ui| {
                    ui.label(tr(lang, "ac_published_as").replacen("{}", &o.name, 1));
                    if ui.small_button(tr(lang, "ac_unpublish")).clicked() {
                        edits.push(ArtisanEdit::Unpublish {
                            name: o.name.clone(),
                        });
                    }
                });
            }
            // A design graph hands its values to no part.
            if published.is_empty() && !home.is_design() {
                let key = format!("p:{}:{}", node.id, p.name);
                let default = unique_name(graph, p.name);
                let name = bufs.text.entry(key.clone()).or_insert(default).clone();
                ui.horizontal(|ui| {
                    let mut typed = name.clone();
                    ui.add(
                        egui::TextEdit::singleline(&mut typed)
                            .id(egui::Id::unique(("artisan_publish", &key)))
                            .desired_width(90.0),
                    );
                    let kinds: &[(OutputKind, &str)] = match p.ty {
                        ValueType::Point | ValueType::Vector | ValueType::Plane => {
                            &[(OutputKind::Point, "ac_publish_point")]
                        }
                        ValueType::Number | ValueType::Integer | ValueType::Bool => {
                            &[(OutputKind::Number, "ac_publish_number")]
                        }
                        _ => &[
                            (OutputKind::Number, "ac_publish_number"),
                            (OutputKind::Point, "ac_publish_point"),
                        ],
                    };
                    for (kind, label) in kinds {
                        let text = format!("{} {}", tr(lang, "ac_publish"), tr(lang, label));
                        if ui
                            .button(text)
                            .on_hover_text(tr(lang, "ac_publish_tip"))
                            .clicked()
                        {
                            edits.push(ArtisanEdit::Publish {
                                name: typed.trim().to_owned(),
                                kind: *kind,
                                from: port.clone(),
                            });
                        }
                    }
                    bufs.text.insert(key.clone(), typed);
                });
            }
        }
    }

    // A value viewer lists its data here in full (up to its limit).
    if def.id == kangal_core::artisan::engine::nodes::VIEWER {
        ui.separator();
        let listing = report
            .and_then(|r| r.node(node.id))
            .map(|r| r.listing.as_slice())
            .unwrap_or_default();
        if listing.is_empty() {
            ui.weak(tr(lang, "ac_viewer_empty"));
        } else {
            egui::ScrollArea::vertical()
                .id_salt(("artisan_viewer", node.id.0))
                .max_height(320.0)
                .show(ui, |ui| {
                    for line in listing {
                        ui.label(RichText::new(line).monospace());
                    }
                });
        }
    }
}

/// `base`, or `base2`, `base3`... the first name no output has.
pub(super) fn unique_name(graph: &GraphDoc, base: &str) -> String {
    let taken = |n: &str| {
        graph
            .graph
            .outputs
            .iter()
            .any(|o| o.name.eq_ignore_ascii_case(n))
    };
    if !taken(base) {
        return base.to_owned();
    }
    (2..)
        .map(|k| format!("{base}{k}"))
        .find(|n| !taken(n))
        .unwrap_or_else(|| base.to_owned())
}

/// The graph's published outputs, each with Unpublish.
fn published(ui: &mut egui::Ui, lang: Lang, graph: &GraphDoc, edits: &mut Vec<ArtisanEdit>) {
    if graph.graph.outputs.is_empty() {
        return;
    }
    ui.separator();
    ui.label(RichText::new(tr(lang, "ac_published")).strong());
    for o in &graph.graph.outputs {
        ui.horizontal(|ui| {
            let kind = match o.kind {
                OutputKind::Number => "number",
                OutputKind::Point => "point",
            };
            ui.label(format!(
                "{} ({kind}) <- #{}.{}",
                o.name, o.from.node, o.from.port
            ));
            if ui.small_button(tr(lang, "ac_unpublish")).clicked() {
                edits.push(ArtisanEdit::Unpublish {
                    name: o.name.clone(),
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::artisan::engine::Registry;

    #[test]
    fn an_angle_is_typed_in_degrees_and_told_in_both() {
        let sine = Registry::standard();
        let p = sine.get("math.sin@1").expect("the sine").inputs[0].clone();
        assert_eq!(unit_text(p.angle()), ", rad");
        let turn = parse_values("180 deg; 90\u{b0}", p.ty, p.summary).unwrap();
        assert_eq!(in_degrees(&p, &turn).as_deref(), Some("180; 90"));
        // What a number without a unit comes to is seen beside it.
        let bare = parse_values("360", p.ty, p.summary).unwrap();
        assert_eq!(bare, [Value::Number(360.0)]);
        assert_eq!(in_degrees(&p, &bare).as_deref(), Some("20626.4806"));
    }

    #[test]
    fn typed_values_read_by_the_port_type() {
        let parse_values = |text, ty| parse_values(text, ty, "The number.");
        assert_eq!(
            parse_values("1; 2.5", ValueType::Number).unwrap(),
            [Value::Number(1.0), Value::Number(2.5)]
        );
        assert!(parse_values("", ValueType::Number).unwrap().is_empty());
        assert!(parse_values("abc", ValueType::Number).is_err());
        assert!(matches!(
            parse_values("1, 2, 3", ValueType::Point).unwrap()[0],
            Value::Point(_)
        ));
        assert_eq!(
            values_text(&parse_values("1; 2", ValueType::Number).unwrap()),
            "1; 2"
        );
    }
}
