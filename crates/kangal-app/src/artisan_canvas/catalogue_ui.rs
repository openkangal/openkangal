// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of a catalogue (docs/design/market-items.md): its items and
//! their properties as a table to type in, to paste into, and to read from
//! a file. Every change is an `ArtisanEdit::Catalogue`.

use super::inspector::{text_cell, Buffers};
use super::*;
use eframe::egui::RichText;
use kangal_core::artisan::engine::Node;
use kangal_core::item::block::CATALOGUE;
use kangal_core::item::read::{changes, from_text};
use kangal_core::item::{of_node, Catalogue, CatalogueEdit, Column, Kind, Role};
use kangal_core::session_catalogue::Block;

const CELL: f32 = 110.0;
const NAME: f32 = 130.0;
const ROW: f32 = 24.0;
/// The room of the button that takes an item out.
const OUT: f32 = 24.0;

/// The open window: what is typed in it.
#[derive(Debug)]
pub(super) struct Table {
    node: NodeId,
    bufs: Buffers,
    /// The new item, the new column, the pasted table, words to look for.
    item: String,
    column: String,
    pasted: Option<Pasted>,
    words: String,
}

/// A table on its way in, and what came of reading it as it is.
#[derive(Debug, Default)]
struct Pasted {
    text: String,
    /// What it holds and changes, or why it is none.
    said: Option<Result<Vec<String>, String>>,
}

impl Pasted {
    fn read(&mut self, lang: Lang, c: &Catalogue) {
        self.said = (!self.text.trim().is_empty()).then(|| {
            let new = from_text(&self.text)?;
            let size = tr(lang, "cat_size").replacen("{}", &new.items.len().to_string(), 1);
            let mut said = vec![size.replacen("{}", &new.columns.len().to_string(), 1)];
            if !c.items.is_empty() {
                said.push(changes(c, &new));
            }
            Ok(said)
        });
    }
}

impl Table {
    fn new(node: NodeId) -> Table {
        Table {
            node,
            bufs: Buffers::default(),
            item: String::new(),
            column: String::new(),
            pasted: None,
            words: String::new(),
        }
    }
}

/// What the window asks of the session.
#[derive(Clone, Copy)]
enum Ask {
    Choose,
    Again,
    Save,
}

/// Whether `node` has a table to open.
pub(super) fn has_table(node: &Node) -> bool {
    node.ty == CATALOGUE
}

fn typed(ui: &mut egui::Ui, text: &mut String, hint: &str, width: f32) {
    let line = egui::TextEdit::singleline(text).hint_text(hint);
    // The hint goes away with the first letter; the name stays.
    ui.add(line.desired_width(width)).accessible_name(hint);
}

/// A line for a new name with its button; the name when it is made.
fn adder(ui: &mut egui::Ui, text: &mut String, hint: &str, button: &str) -> Option<String> {
    typed(ui, text, hint, 130.0);
    let ready = !text.trim().is_empty();
    let button = ui.add_enabled(ready, egui::Button::new(button));
    button.clicked().then(|| std::mem::take(text))
}

impl ArtisanCanvas {
    /// Opens the table of `node`.
    pub(super) fn open_catalogue(&mut self, node: NodeId) {
        self.catalogue = Some(Table::new(node));
    }

    /// The window, while it is open.
    pub(super) fn show_catalogue(
        &mut self,
        ui: &egui::Ui,
        session: &mut Session,
        home: Home,
        graph: &GraphDoc,
        batches: &mut Vec<Vec<ArtisanEdit>>,
    ) {
        if let Some(node) = self.bufs.table.take() {
            self.open_catalogue(node);
        }
        let Some(table) = &mut self.catalogue else {
            return;
        };
        let node = table.node;
        let own = graph.graph.node(node).filter(|n| has_table(n));
        let Some(own) = own else {
            self.catalogue = None;
            return;
        };
        let lang = session.lang;
        let (mut open, mut ask) = (true, None);
        let mut edits: Vec<CatalogueEdit> = Vec::new();
        egui::Window::new(tr(lang, "cat_title"))
            .id(egui::Id::unique("artisan_catalogue"))
            .open(&mut open)
            .default_size([720.0, 420.0])
            .default_pos(self.rect.left_top() + egui::vec2(40.0, 40.0))
            .show(ui.ctx(), |ui| match of_node(own) {
                Ok(c) => {
                    ask = head(ui, lang, &c, table, &mut edits);
                    ui.separator();
                    if table.pasted.is_some() {
                        paste(ui, lang, &c, table, &mut edits);
                    } else {
                        cells(ui, lang, &c, table, &mut edits);
                    }
                }
                Err(why) => {
                    ui.label(why);
                }
            });
        let edit = |change| vec![ArtisanEdit::Catalogue { node, change }];
        batches.extend(edits.into_iter().map(edit));
        if !open {
            self.catalogue = None;
        }
        let block = Block {
            feature: home.feature(),
            inside: self.inside.clone(),
            node,
        };
        let done = match ask {
            None => Ok(()),
            Some(Ask::Choose) => {
                session.choose_catalogue_file(&block);
                Ok(())
            }
            Some(Ask::Again) => session.read_catalogue_again(&block),
            Some(Ask::Save) => session.save_catalogue(&block),
        };
        if let Err(why) = done {
            self.message = Some((why, ui.input(|i| i.time)));
        }
    }
}

/// The name of the catalogue, its file, and what adds to it.
fn head(
    ui: &mut egui::Ui,
    lang: Lang,
    c: &Catalogue,
    table: &mut Table,
    edits: &mut Vec<CatalogueEdit>,
) -> Option<Ask> {
    let mut ask = None;
    ui.horizontal(|ui| {
        let label = ui.label(tr(lang, "cat_name")).id;
        ui.allocate_ui(egui::vec2(180.0, ROW), |ui| {
            let name = text_cell(ui, &mut table.bufs, "name".into(), &c.name, label);
            edits.extend(name.map(|name| CatalogueEdit::Name { name }));
        });
        if ui.button(tr(lang, "cat_paste")).clicked() {
            table.pasted = match table.pasted {
                Some(_) => None,
                None => Some(Pasted::default()),
            };
        }
        let mut button = |key, tip, enabled, what| {
            let button = ui.add_enabled(enabled, egui::Button::new(tr(lang, key)));
            if button.on_hover_text(tr(lang, tip)).clicked() {
                ask = Some(what);
            }
        };
        button("cat_file", "cat_file_tip", true, Ask::Choose);
        let from_file = c.file.is_some();
        button("cat_again", "cat_again_tip", from_file, Ask::Again);
        let some = !c.items.is_empty();
        button("cat_save", "cat_save_tip", some, Ask::Save);
    });
    if let Some(file) = &c.file {
        ui.weak(tr(lang, "cat_from").replacen("{}", file, 1));
    }
    ui.horizontal(|ui| {
        let (hint, add) = (tr(lang, "cat_new_item"), tr(lang, "cat_add_item"));
        let item = adder(ui, &mut table.item, hint, add);
        edits.extend(item.map(|name| CatalogueEdit::AddItem { name }));
        let (hint, add) = (tr(lang, "cat_new_column"), tr(lang, "cat_add_column"));
        let column = adder(ui, &mut table.column, hint, add);
        edits.extend(column.map(|header| {
            let named = header.split('(').next().unwrap_or_default();
            let role = Role::of_name(named);
            let kind = role.map_or(Kind::Number, Role::kind);
            CatalogueEdit::AddColumn { header, kind }
        }));
        typed(ui, &mut table.words, tr(lang, "graph_search"), 110.0);
    });
    ask
}

/// A table is pasted here: what it changes is said before it is used.
fn paste(
    ui: &mut egui::Ui,
    lang: Lang,
    c: &Catalogue,
    table: &mut Table,
    edits: &mut Vec<CatalogueEdit>,
) {
    let Some(pasted) = &mut table.pasted else {
        return;
    };
    ui.label(tr(lang, "cat_paste_tip"));
    let area = egui::ScrollArea::vertical()
        .id_salt("catalogue_paste")
        .max_height(220.0)
        .show(ui, |ui| {
            let area = egui::TextEdit::multiline(&mut pasted.text).code_editor();
            ui.add(area.desired_width(f32::INFINITY).desired_rows(10))
        });
    if area.inner.changed() {
        pasted.read(lang, c);
    }
    match &pasted.said {
        None => {}
        Some(Ok(lines)) => lines.iter().for_each(|line| {
            ui.label(line);
        }),
        Some(Err(why)) => {
            let dark = ui.visuals().dark_mode;
            ui.colored_label(crate::tree_icons::failed_text(dark), why);
        }
    }
    let ready = matches!(pasted.said, Some(Ok(_)));
    let (mut take, mut leave) = (false, false);
    ui.horizontal(|ui| {
        let button = egui::Button::new(tr(lang, "cat_use"));
        take = ui.add_enabled(ready, button).clicked();
        leave = ui.button(tr(lang, "cancel")).clicked();
    });
    if take {
        let text = std::mem::take(&mut pasted.text);
        edits.push(CatalogueEdit::Fill { text, file: None });
    }
    if take || leave {
        table.pasted = None;
    }
}

/// The head of a column: its name and unit, and what it is.
fn column_head(
    ui: &mut egui::Ui,
    lang: Lang,
    c: &Column,
    bufs: &mut Buffers,
    edits: &mut Vec<CatalogueEdit>,
) {
    let set = |header: String, kind, role| CatalogueEdit::SetColumn {
        column: c.name.clone(),
        header,
        kind,
        role,
    };
    let title = RichText::new(c.header()).strong();
    ui.menu_button(title, |ui| {
        let label = ui.label(tr(lang, "cat_header")).id;
        let key = format!("h:{}", c.name);
        let header = text_cell(ui, bufs, key, &c.header(), label);
        edits.extend(header.map(|h| set(h, c.kind, c.role)));
        for (kind, key) in [(Kind::Number, "cat_number"), (Kind::Text, "cat_text")] {
            if ui.radio(c.kind == kind, tr(lang, key)).clicked() && c.kind != kind {
                edits.push(set(c.header(), kind, c.role));
                ui.close();
            }
        }
        ui.separator();
        ui.label(tr(lang, "cat_role"));
        let roles = std::iter::once(None).chain(Role::ALL.into_iter().map(Some));
        for role in roles {
            let name = tr(lang, role.map_or("cat_role_none", role_key));
            if ui.radio(c.role == role, name).clicked() && c.role != role {
                edits.push(set(c.header(), role.map_or(c.kind, Role::kind), role));
                ui.close();
            }
        }
        ui.separator();
        if ui.button(tr(lang, "cat_remove_column")).clicked() {
            let column = c.name.clone();
            edits.push(CatalogueEdit::RemoveColumn { column });
            ui.close();
        }
    });
}

fn role_key(role: Role) -> &'static str {
    match role {
        Role::Maker => "cat_role_maker",
        Role::OrderNumber => "cat_role_order",
        Role::Mass => "cat_role_mass",
        Role::Price => "cat_role_price",
        Role::Source => "cat_role_source",
        Role::Date => "cat_role_date",
    }
}

/// The items whose name or a text of them has every word looked for.
fn shown_items(c: &Catalogue, words: &str) -> Vec<usize> {
    let words = words.to_lowercase();
    let words: Vec<&str> = words.split_whitespace().collect();
    let has = |i: &usize| {
        let cells = (0..c.columns.len()).filter_map(|k| Some(c.columns[k].written(c.cell(*i, k)?)));
        let all = std::iter::once(c.items[*i].name.clone()).chain(cells);
        let all = all.collect::<Vec<_>>().join(" ").to_lowercase();
        words.iter().all(|w| all.contains(w))
    };
    let items = 0..c.items.len();
    match words.is_empty() {
        true => items.collect(),
        false => items.filter(has).collect(),
    }
}

fn sized(ui: &mut egui::Ui, width: f32, add: impl FnOnce(&mut egui::Ui)) {
    let layout = egui::Layout::left_to_right(egui::Align::Center);
    ui.allocate_ui_with_layout(egui::vec2(width, ROW), layout, |ui| {
        ui.set_min_width(width);
        ui.set_max_width(width);
        add(ui);
    });
}

/// The items: only the rows in sight are drawn, there may be thousands.
fn cells(
    ui: &mut egui::Ui,
    lang: Lang,
    c: &Catalogue,
    table: &mut Table,
    edits: &mut Vec<CatalogueEdit>,
) {
    if c.items.is_empty() && c.columns.is_empty() {
        ui.weak(tr(lang, "cat_empty"));
        return;
    }
    let shown = shown_items(c, &table.words);
    let unknown = tr(lang, "cat_unknown");
    let bufs = &mut table.bufs;
    let wide = egui::ScrollArea::horizontal().id_salt("catalogue_wide");
    wide.auto_shrink([false, false]).show(ui, |ui| {
        ui.horizontal(|ui| {
            sized(ui, NAME, |ui| {
                ui.strong(tr(lang, "cat_item"));
            });
            for column in &c.columns {
                sized(ui, CELL, |ui| column_head(ui, lang, column, bufs, edits));
            }
        });
        let rows = egui::ScrollArea::vertical().id_salt("catalogue_rows");
        let rows = rows.auto_shrink([false, false]);
        rows.show_rows(ui, ROW, shown.len(), |ui, range| {
            for i in &shown[range] {
                ui.horizontal(|ui| item_row(ui, lang, c, *i, unknown, bufs, edits));
            }
        });
    });
}

fn item_row(
    ui: &mut egui::Ui,
    lang: Lang,
    c: &Catalogue,
    i: usize,
    unknown: &str,
    bufs: &mut Buffers,
    edits: &mut Vec<CatalogueEdit>,
) {
    let item = &c.items[i].name;
    sized(ui, NAME, |ui| {
        let name = text_cell(ui, bufs, format!("i:{item}"), item, item.as_str());
        edits.extend(name.map(|name| CatalogueEdit::RenameItem {
            item: item.clone(),
            name,
        }));
    });
    for (k, column) in c.columns.iter().enumerate() {
        let cell = c.cell(i, k);
        let written = cell.map_or_else(String::new, |v| column.written(v));
        sized(ui, CELL, |ui| {
            let key = format!("v:{item}:{}", column.name);
            let name = format!("{item}, {}", column.name);
            let value = text_cell(ui, bufs, key, &written, name.as_str());
            if cell.is_none() {
                let rect = ui.min_rect().expand(1.0);
                ui.interact(rect, ui.scope_id().with("unknown"), Sense::hover())
                    .on_hover_text(unknown);
            }
            edits.extend(value.map(|value| CatalogueEdit::SetCell {
                item: item.clone(),
                column: column.name.clone(),
                value,
            }));
        });
    }
    sized(ui, OUT, |ui| {
        let out = ui.small_button("x");
        let out = out.on_hover_text(tr(lang, "cat_remove_item"));
        if out.clicked() {
            edits.push(CatalogueEdit::RemoveItem { item: item.clone() });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn items_are_found_by_the_words_in_them() {
        let c = from_text("Name,Material,Bore (mm)\nG20,steel,8\nG30,brass,10\n").unwrap();
        assert_eq!(shown_items(&c, ""), [0, 1]);
        assert_eq!(shown_items(&c, "BRASS g3"), [1]);
        assert!(shown_items(&c, "brass g2").is_empty());
    }
}
