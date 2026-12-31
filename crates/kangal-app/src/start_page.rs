// SPDX-License-Identifier: AGPL-3.0-or-later
//! The recent files under the logo while no document is open
//! (docs/design/interface-customize.md, "Documents"), and the readings the
//! user may add to the status bar. Files are listed only where the program
//! can open them again by their place, so not in a browser.

use super::App;
use eframe::egui::{self, Color32};
use kangal_core::i18n::tr;
use kangal_core::interface::recent::{RecentFile, PICTURE};
use kangal_core::session::document_units::{self, CHOICES, COMMAND};
use kangal_core::units::{settings, Quantity};
use std::collections::HashMap;

/// Can a file be opened again from its place?
const REOPENS: bool = cfg!(not(target_arch = "wasm32"));

/// The pictures as textures, by place, with what they were made from.
#[derive(Default)]
pub(super) struct Pictures(HashMap<String, (Vec<u8>, egui::TextureHandle)>);

impl Pictures {
    /// Only the files still listed keep theirs.
    fn keep(&mut self, files: &[RecentFile]) {
        let listed = |at: &String| files.iter().any(|f| f.location == *at);
        self.0.retain(|at, _| listed(at));
    }

    pub(super) fn of(&mut self, ctx: &egui::Context, file: &RecentFile) -> egui::TextureId {
        if let Some((made_from, texture)) = self.0.get(&file.location) {
            if *made_from == file.picture {
                return texture.id();
            }
        }
        let pixels = (file.picture.iter())
            .map(|g| match g {
                0 => Color32::TRANSPARENT,
                g => Color32::from_rgb((*g as f32 * 0.8) as u8, (*g as f32 * 0.88) as u8, *g),
            })
            .collect();
        let image = egui::ColorImage::new(PICTURE, pixels);
        let texture = ctx.load_texture("recent_file", image, Default::default());
        let id = texture.id();
        let kept = (file.picture.clone(), texture);
        self.0.insert(file.location.clone(), kept);
        id
    }
}

impl App {
    /// The document was stored at `location`: it leads the recent files.
    /// Called before the session hears of it, which may close the document.
    pub(super) fn note_stored(&mut self, location: &str) {
        if REOPENS {
            self.session.note_stored(location);
        }
    }

    /// The list, below the logo at `top`.
    pub(super) fn start_page(&mut self, ctx: &egui::Context, top: egui::Pos2) {
        let interface = self.session.interface();
        let files = interface.recent_files().to_vec();
        if !REOPENS || !interface.flag("start_page") || files.is_empty() {
            return;
        }
        let with_pictures = interface.flag("recent_pictures");
        self.pictures.keep(&files);
        let lang = self.session.lang;
        let view = self.viewport.rect();
        let mut open = None;
        let mut forget = None;
        egui::Area::new(egui::Id::unique("start_page"))
            .order(egui::Order::Background)
            .fixed_pos(top)
            .pivot(egui::Align2::CENTER_TOP)
            .constrain_to(view)
            .show(ctx, |ui| {
                ui.set_max_width((view.width() * 0.8).min(460.0));
                // The heading is written on the view; the buttons have a
                // ground of their own, the window's.
                let of_window = ui.visuals().clone();
                self.write_on_view(ui);
                ui.strong(tr(lang, "start_recent"));
                *ui.visuals_mut() = of_window;
                let room = (view.bottom() - top.y - 60.0).max(80.0);
                egui::ScrollArea::vertical()
                    .max_height(room)
                    .show(ui, |ui| {
                        for file in &files {
                            ui.horizontal(|ui| {
                                let resp = if with_pictures && !file.picture.is_empty() {
                                    let size =
                                        egui::vec2(PICTURE[0] as f32, PICTURE[1] as f32) / 2.0;
                                    let id = self.pictures.of(ctx, file);
                                    let image = egui::Image::new((id, size));
                                    ui.add(egui::Button::image_and_text(image, &file.name))
                                } else {
                                    ui.button(&file.name)
                                };
                                if resp.on_hover_text(&file.location).clicked() {
                                    open = Some(file.location.clone());
                                }
                                let label = tr(lang, "start_forget").replace("{}", &file.name);
                                let resp = ui.small_button("x");
                                resp.widget_info(|| {
                                    egui::WidgetInfo::labeled(egui::Role::Button, true, &label)
                                });
                                if resp.on_hover_text(&label).clicked() {
                                    forget = Some(file.location.clone());
                                }
                            });
                        }
                    });
            });
        if let Some(location) = open {
            match self.files.read(&location) {
                Some(text) => self.open_text(text, Some(location)),
                None => {
                    // Moved or deleted: said once, then off the list.
                    self.session.file_failed();
                    forget = Some(location);
                }
            }
        }
        if let Some(location) = forget {
            self.session.interface_mut().forget_file(&location);
        }
    }

    /// Units, selection filter and coordinates at the end of the status bar,
    /// those the user asked for.
    pub(super) fn status_readings(&mut self, ui: &mut egui::Ui) {
        // The units chosen for the document.
        let mut chosen = None;
        let mut signed = None;
        let interface = self.session.interface();
        let lang = self.session.lang;
        let format = self.session.number_format();
        if interface.flag("status_coordinates") && self.session.has_document() {
            let pos = ui.input(|i| i.pointer.hover_pos());
            let point = pos.and_then(|p| self.viewport.cursor_point(&self.session, p));
            if let Some(point) = point {
                let text: Vec<String> = (point.iter())
                    .map(|v| format.number(Quantity::Length, *v))
                    .collect();
                ui.separator();
                ui.label(text.join("  "));
            }
        }
        let kept = self.session.cx.doc.units();
        if interface.flag("status_units") || kept.is_some() {
            ui.separator();
            let units = [format.length.name(), format.angle.name()].join("  ");
            let units = match kept {
                Some(_) => tr(lang, "status_units_document").replace("{}", &units),
                None => units,
            };
            let free = self.session.has_document() && self.session.enabled(COMMAND);
            ui.add_enabled_ui(free, |ui| {
                let menu = ui.menu_button(units, |ui| {
                    for (i, key) in CHOICES.iter().enumerate() {
                        let on = document_units::place(kept) == i;
                        if ui.radio(on, tr(lang, key)).clicked() {
                            chosen = Some(document_units::at(i));
                            ui.close();
                        }
                    }
                    ui.separator();
                    ui.label(tr(lang, settings::SIGN.key));
                    let own = settings::sign(self.session.options());
                    for (i, key) in settings::SIGNS.iter().enumerate() {
                        if ui.radio(own == i, tr(lang, key)).clicked() {
                            signed = Some(i);
                            ui.close();
                        }
                    }
                });
                menu.response.on_hover_text(tr(lang, "status_units_hover"));
            });
        }
        if interface.flag("status_filter") {
            let kinds = [
                "filter_point",
                "filter_curve",
                "filter_surface",
                "filter_volume",
                "filter_feature",
                "filter_geometry",
            ];
            let on: Vec<&str> = (kinds.iter())
                .filter(|k| self.session.cx.filter.flag(k) == Some(true))
                .map(|k| tr(lang, k))
                .collect();
            let text = match on.len() == kinds.len() {
                true => tr(lang, "status_no_filter").to_owned(),
                false => on.join(", "),
            };
            ui.separator();
            ui.label(text);
        }
        if let Some(units) = chosen {
            self.session.choose_units(units);
        }
        if let Some(sign) = signed {
            self.session.choose_decimal_sign(sign);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_no_longer_listed_keeps_no_picture() {
        let file = |at: &str| RecentFile {
            location: at.to_owned(),
            name: at.to_owned(),
            picture: vec![17; PICTURE[0] * PICTURE[1]],
        };
        let files = [file("/a"), file("/b")];
        let ctx = egui::Context::default();
        let before = ctx.tex_manager().read().num_allocated();
        let mut pictures = Pictures::default();
        for f in &files {
            pictures.of(&ctx, f);
        }
        pictures.keep(&files[1..]);
        assert_eq!(pictures.0.len(), 1);
        assert_eq!(ctx.tex_manager().read().num_allocated(), before + 1);
    }
}
