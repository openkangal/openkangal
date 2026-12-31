// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of a dialog (`FieldValue::List`): rows to choose from, or a
//! table when the command names its columns (`Session::list_columns`).

use super::row_sign::row_sign;
use super::wide_table::wide_table;
use eframe::egui;
use kangal_core::command::{Picture, RowSign};
use kangal_core::session::Session;
use std::sync::{Arc, Weak};

/// The height of a list's box: about ten rows before it scrolls.
const LIST_HEIGHT: f32 = 230.0;
/// The least width of a list.
const LIST_WIDTH: f32 = 320.0;
/// The side of the pictures of a list that has some, points.
const PICTURE: f32 = 36.0;

/// Draws `rows` rows of list `key`, a table at most `room` wide; the row
/// clicked, if one was.
pub(crate) fn list_cell(
    ui: &mut egui::Ui,
    session: &Session,
    key: &'static str,
    rows: usize,
    selected: Option<usize>,
    room: f32,
) -> Option<usize> {
    let columns: Vec<String> = (session.list_columns(key).iter())
        .map(|c| session.said(c))
        .collect();
    let texts: Vec<String> = (session.list_rows(key).iter().take(rows))
        // A row of names keeps their points (`Pressure.1`, a plate called 2.5).
        .map(|r| match r.items.is_empty() {
            true => session.said(&session.list_row_text(r)),
            false => session.list_row_text(r),
        })
        .collect();
    let pictures = textures(ui, &session.list_pictures(key));
    // Without any sign the rows take no room for one.
    let signs: Vec<Option<RowSign>> = (0..texts.len())
        .map(|i| session.list_sign(key, i))
        .collect();
    let signs = signs.iter().any(Option::is_some).then_some(signs);
    // As tall as its rows (one when empty), up to about ten before it scrolls.
    let line = ui.spacing().interact_size.y;
    let tall = if pictures.is_empty() {
        line
    } else {
        line.max(PICTURE)
    };
    let row = tall + ui.spacing().item_spacing.y;
    let lines = rows.max(1) + usize::from(!columns.is_empty());
    let height = (lines as f32 * row).min(LIST_HEIGHT);
    let area = |area: egui::ScrollArea| area.max_height(height).min_scrolled_height(height);
    let rows = |ui: &mut egui::Ui| {
        ui.set_min_width(LIST_WIDTH);
        ui.set_min_height(row.min(height));
        if !pictures.is_empty() {
            pictured(ui, &pictures, &texts, selected)
        } else if columns.is_empty() {
            plain(ui, &texts, signs.as_deref(), selected)
        } else {
            ui.vertical(|ui| table(ui, key, &columns, &texts, signs.as_deref(), selected))
                .inner
        }
    };
    if !columns.is_empty() {
        return wide_table(ui, key, room, area(egui::ScrollArea::both()), rows);
    }
    let plain = area(egui::ScrollArea::vertical()).id_salt(key);
    plain.show(ui, rows).inner
}

/// A cell to click, after the sign of its row when the list has some.
fn first_cell(
    ui: &mut egui::Ui,
    signs: Option<&[Option<RowSign>]>,
    row: usize,
    chosen: bool,
    text: &str,
) -> egui::Response {
    let Some(signs) = signs else {
        return ui.selectable_label(chosen, text);
    };
    ui.horizontal(|ui| {
        row_sign(ui, signs[row]);
        ui.selectable_label(chosen, text)
    })
    .inner
}

fn plain(
    ui: &mut egui::Ui,
    texts: &[String],
    signs: Option<&[Option<RowSign>]>,
    selected: Option<usize>,
) -> Option<usize> {
    let mut clicked = None;
    ui.vertical(|ui| {
        for (i, text) in texts.iter().enumerate() {
            if first_cell(ui, signs, i, selected == Some(i), text).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// A picture on the screen, and whose it is: while that is known its place
/// in memory goes to no other.
type Loaded = (Weak<Picture>, egui::TextureHandle);

/// The pictures as the screen draws them. Each is loaded once and kept by its
/// place in memory, for the pictures are kept too. They lie with the window's
/// own state and go with it. Those that show nothing yet share one.
fn textures(ui: &egui::Ui, pictures: &[Arc<Picture>]) -> Vec<egui::TextureHandle> {
    let load = |p: &Arc<Picture>| {
        let own = if p.side == 0 {
            0
        } else {
            Arc::as_ptr(p) as usize
        };
        let id = egui::Id::unique(("list_picture", own));
        if let Some((_, t)) = ui.data(|d| d.get_temp::<Loaded>(id)) {
            return t;
        }
        let image = egui::ColorImage::from_rgba_unmultiplied([p.side; 2], &p.rgba);
        let texture = ui
            .ctx()
            .load_texture("list_picture", image, egui::TextureOptions::LINEAR);
        let kept: Loaded = (Arc::downgrade(p), texture.clone());
        ui.data_mut(|d| d.insert_temp(id, kept));
        texture
    };
    pictures.iter().map(load).collect()
}

fn pictured(
    ui: &mut egui::Ui,
    pictures: &[egui::TextureHandle],
    texts: &[String],
    selected: Option<usize>,
) -> Option<usize> {
    let mut clicked = None;
    ui.vertical(|ui| {
        for (i, (picture, text)) in pictures.iter().zip(texts).enumerate() {
            let image = egui::Image::new((picture.id(), egui::Vec2::splat(PICTURE)));
            let row = egui::Button::image_and_text(image, text)
                .selected(selected == Some(i))
                .frame_when_inactive(selected == Some(i));
            if ui.add(row).clicked() {
                clicked = Some(i);
            }
        }
    });
    clicked
}

/// The first column on the left, the others (numbers) on the right.
fn table(
    ui: &mut egui::Ui,
    key: &'static str,
    columns: &[String],
    texts: &[String],
    signs: Option<&[Option<RowSign>]>,
    selected: Option<usize>,
) -> Option<usize> {
    let mut clicked = None;
    let right = egui::Layout::right_to_left(egui::Align::Center);
    // Without the number of columns: the last one would fill the width there
    // is, which has no end where the table scrolls.
    egui::Grid::new(("table", key))
        .spacing([10.0, 2.0])
        .striped(true)
        .show(ui, |ui| {
            for (i, name) in columns.iter().enumerate() {
                let name = egui::RichText::new(name).strong();
                if i == 0 {
                    ui.label(name);
                } else {
                    ui.with_layout(right, |ui| ui.label(name));
                }
            }
            ui.end_row();
            for (i, text) in texts.iter().enumerate() {
                let chosen = selected == Some(i);
                for (k, cell) in text.split('\t').enumerate() {
                    let resp = if k == 0 {
                        first_cell(ui, signs, i, chosen, cell)
                    } else {
                        ui.with_layout(right, |ui| ui.selectable_label(chosen, cell))
                            .inner
                    };
                    if resp.clicked() {
                        clicked = Some(i);
                    }
                }
                ui.end_row();
            }
        });
    clicked
}
