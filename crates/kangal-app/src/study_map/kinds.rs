// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list at the left of the map: what studies are computed on, then the
//! kinds of study, each with its icon and the question it answers. The
//! families open and close as in the drawer Analysis; while something is
//! searched for, all that have a match are open.

use super::layout::{left_of, source_size, Places};
use super::{Asked, Drag};
use crate::app::analysis_drawer::{families, family_name, pressed};
use crate::app::App;
use crate::icons;
use eframe::egui::{self, vec2, Rect, Sense};
use kangal_core::analysis::Base;
use kangal_core::i18n::tr;
use kangal_core::study_map::{KindRow, MapEdit, Source, Step};

/// Where the number of the open family is kept while the program runs.
const OPEN: &str = "study_map_family_open";
const ICON: f32 = 26.0;
const HEIGHT: f32 = 46.0;
/// As large as the values on the cards.
const QUESTION: f32 = 13.0;

/// Has it every word of `search` in its name or its question?
fn is_found(kind: &KindRow, search: &str) -> bool {
    let text = format!("{} {}", kind.name, kind.question).to_lowercase();
    let search = search.to_lowercase();
    search.split_whitespace().all(|word| text.contains(word))
}

/// The things at the top of the list and what each puts on the map: first
/// all together.
fn source_rows(sources: &[Source], all: &str) -> Vec<(&'static str, String, Vec<Base>)> {
    let whole = sources.iter().map(|s| s.base).collect::<Vec<_>>();
    let whole = (!whole.is_empty()).then(|| ("ana_map", all.to_owned(), whole));
    let icon = |s: &Source| match s.step {
        Step::Material => "ana_material",
        Step::Mesh => "ana_mesh",
        _ => "ana_part",
    };
    let one = |s: &Source| (icon(s), format!("{}: {}", s.name, s.text), vec![s.base]);
    whole.into_iter().chain(sources.iter().map(one)).collect()
}

fn source_row(ui: &mut egui::Ui, icon: &str, text: &str) -> egui::Response {
    let size = vec2(ui.available_width(), 26.0);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, text));
    if resp.hovered() || resp.dragged() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    let middle = rect.left_center() + vec2(ICON * 0.5 + 4.0, 0.0);
    let place = Rect::from_center_size(middle, vec2(20.0, 20.0));
    let colour = ui.visuals().text_color();
    icons::paint(icon, ui.painter(), place, colour, true);
    let words = Rect::from_min_max(egui::pos2(place.right() + 11.0, rect.top()), rect.max);
    let centred = egui::Layout::left_to_right(egui::Align::Center);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(words).layout(centred));
    inner.add(egui::Label::new(text).selectable(false).truncate());
    resp
}

/// `rows` on a free place of the map.
fn put(places: &Places, rows: &[Base]) -> MapEdit {
    let at = left_of(places, source_size(rows.len())).min;
    MapEdit::Place {
        rows: rows.to_vec(),
        at: [f64::from(at.x.round()), f64::from(at.y.round())],
    }
}

fn kind_row(ui: &mut egui::Ui, kind: &KindRow) -> egui::Response {
    let size = vec2(ui.available_width(), HEIGHT);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let label = format!("{}: {}", kind.name, kind.question);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
    if resp.hovered() || resp.dragged() {
        let fill = ui.visuals().widgets.hovered.weak_bg_fill;
        ui.painter().rect_filled(rect, 4.0, fill);
    }
    let icon = Rect::from_center_size(
        rect.left_center() + vec2(ICON * 0.5 + 4.0, 0.0),
        vec2(ICON, ICON),
    );
    icons::paint(
        kind.icon,
        ui.painter(),
        icon,
        ui.visuals().text_color(),
        true,
    );
    let words = Rect::from_min_max(icon.right_top() + vec2(8.0, -7.0), rect.max);
    let mut inner = ui.new_child(egui::UiBuilder::new().max_rect(words));
    inner.spacing_mut().item_spacing.y = 0.0;
    inner.add(egui::Label::new(kind.name).selectable(false).truncate());
    let question = egui::RichText::new(kind.question).size(QUESTION).weak();
    inner.add(egui::Label::new(question).selectable(false).truncate());
    resp.on_hover_text(kind.question)
}

impl App {
    pub(super) fn kinds_panel(&mut self, ui: &mut egui::Ui, asked: &mut Vec<Asked>) {
        let lang = self.session.lang;
        let view = &mut self.study_map;
        let Some(read) = &view.read else { return };
        let kinds = &read.kinds;
        let sources = source_rows(&read.sources, tr(lang, "map_source_all"));
        let mut lead = None;
        let is_found = |k: &&KindRow| is_found(k, &view.search);
        let found: Vec<KindRow> = kinds.iter().filter(is_found).cloned().collect();
        let is_searched = !view.search.trim().is_empty();
        let mut dragged = None;
        let panel = egui::Panel::left("study_map_kinds").resizable(true);
        panel.default_size(320.0).min_size(180.0).show(ui, |ui| {
            let hint = tr(lang, "map_search");
            let search = egui::TextEdit::singleline(&mut view.search).hint_text(hint);
            ui.add(search.desired_width(f32::INFINITY));
            if !sources.is_empty() {
                ui.add_space(6.0);
                ui.strong(tr(lang, "map_source"));
            }
            for (icon, text, rows) in &sources {
                let resp = source_row(ui, icon, text);
                if resp.drag_started() {
                    lead = Some(rows.clone());
                }
                if resp.double_clicked() {
                    asked.push(Asked::Edit(put(&read.places, rows)));
                }
                resp.on_hover_text(tr(lang, "map_source_add"));
            }
            egui::ScrollArea::vertical().show(ui, |ui| {
                ui.add_space(6.0);
                let id = egui::Id::unique(OPEN);
                let open: Option<usize> = ui.data(|d| d.get_temp(id)).unwrap_or(Some(0));
                for (n, family) in families(&found).into_iter().enumerate() {
                    let kinds = &found[family];
                    let is_open = is_searched || open == Some(n);
                    let name = tr(lang, kinds[0].family.key());
                    if family_name(ui, name, ui.available_width(), is_open) && !is_searched {
                        ui.data_mut(|d| d.insert_temp(id, pressed(open, n)));
                    }
                    for kind in kinds.iter().filter(|_| is_open) {
                        let resp = kind_row(ui, kind);
                        if resp.drag_started() {
                            dragged = Some(kind.kind);
                        }
                        if resp.double_clicked() {
                            asked.push(Asked::Edit(MapEdit::Add {
                                kind: kind.kind,
                                after: None,
                                at: None,
                            }));
                        }
                    }
                }
                if found.is_empty() {
                    ui.weak(tr(lang, "map_not_found"));
                }
            });
        });
        if let Some(kind) = dragged {
            view.drag = Drag::Kind(kind);
        }
        if let Some(rows) = lead {
            view.drag = Drag::Sources(rows);
        }
    }
}
