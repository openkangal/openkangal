// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window Save to Library (docs/design/artisan-core.md §19): name, group,
//! note and picture of a block, and whether it is a new version of one that
//! is there.

use super::library_ui::{folder_row, picture};
use super::*;
use kangal_core::artisan_cluster::Definition;
use kangal_core::block_library::{usual_picture, Library, NewBlock};

/// The open window.
#[derive(Debug)]
pub(super) struct Saving {
    block: NewBlock,
    /// Its name is that of a block of the library: it becomes a new version
    /// of that one.
    is_version: bool,
    folder: Option<String>,
}

/// The types of the blocks in `f`, whose pictures it may have.
fn types(f: &Fragment) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut push = |ty: &String| {
        if !out.contains(ty) {
            out.push(ty.clone());
        }
    };
    for n in &f.nodes {
        match Definition::of(n) {
            Some(d) => d.blocks.nodes.iter().for_each(|n| push(&n.ty)),
            None => push(&n.ty),
        }
    }
    out
}

fn title(ty: &str) -> String {
    let def = kangal_core::artisan::registry().get(ty);
    def.map_or_else(|| ty.to_owned(), |d| d.title.to_owned())
}

/// The block of the library called `name`: its id and version.
fn there(library: &Library, name: &str) -> Option<(String, u32)> {
    let found = library
        .find(name.trim())
        .filter(|_| !name.trim().is_empty());
    found.map(|b| (b.about.id.clone(), b.about.version))
}

impl Saving {
    /// Of the blocks `f`, called `name`. One linked to the library keeps what
    /// is said of it there.
    pub(super) fn new(session: &Session, name: String, f: Fragment) -> Saving {
        let link = match f.nodes.as_slice() {
            [one] => Definition::of(one).and_then(|d| d.link.clone()),
            _ => None,
        };
        let own = link.and_then(|l| session.block_library().get(&l.id));
        let about = own.map(|b| b.about.clone()).unwrap_or_default();
        Saving {
            is_version: own.is_some(),
            folder: None,
            block: NewBlock {
                name: if own.is_some() { about.name } else { name },
                group: about.group,
                note: about.note,
                picture: about.picture,
                blocks: f,
                replaces: None,
            },
        }
    }

    /// The rows of the window; true: Save was pressed.
    fn show(&mut self, ui: &mut egui::Ui, session: &mut Session) -> bool {
        let lang = session.lang;
        let line = |ui: &mut egui::Ui, key: &str, text: &mut String| {
            let label = ui.label(tr(lang, key)).id;
            ui.add(egui::TextEdit::singleline(text).desired_width(220.0))
                .labelled_by(label);
            ui.end_row();
        };
        let block = &mut self.block;
        let mut groups: Vec<String> = Vec::new();
        for b in session.block_library().blocks() {
            if !b.about.group.is_empty() && !groups.contains(&b.about.group) {
                groups.push(b.about.group.clone());
            }
        }
        egui::Grid::new("artisan_save")
            .num_columns(2)
            .show(ui, |ui| {
                line(ui, "al_name", &mut block.name);
                line(ui, "al_group", &mut block.group);
                if !groups.is_empty() {
                    ui.label("");
                    ui.horizontal_wrapped(|ui| {
                        for g in groups {
                            if ui.small_button(&g).clicked() {
                                block.group = g;
                            }
                        }
                    });
                    ui.end_row();
                }
                line(ui, "al_note", &mut block.note);
                ui.label(tr(lang, "al_picture"));
                pictures(ui, block);
                ui.end_row();
            });
        if session.cx.block_library_folder().is_empty() {
            ui.label(tr(lang, "al_no_folder"));
            folder_row(ui, session, &mut self.folder);
        }
        let own = there(session.block_library(), &self.block.name);
        if let Some((_, version)) = &own {
            let next = (version + 1).to_string();
            let text = tr(lang, "al_new_version").replacen("{}", &next, 1);
            ui.checkbox(&mut self.is_version, text);
        }
        self.block.replaces = own.filter(|_| self.is_version);
        ui.separator();
        ui.button(tr(lang, "al_save")).clicked()
    }
}

/// The picture: one of the blocks inside.
fn pictures(ui: &mut egui::Ui, block: &mut NewBlock) {
    let usual = usual_picture(&block.blocks).to_owned();
    let now = match block.picture.as_str() {
        "" => usual,
        own => own.to_owned(),
    };
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(egui::Vec2::splat(22.0), Sense::hover());
        picture(ui, &now, &block.name, rect);
        egui::ComboBox::from_id_salt("artisan_picture")
            .selected_text(title(&now))
            .show_ui(ui, |ui| {
                for ty in types(&block.blocks) {
                    if ui.selectable_label(ty == now, title(&ty)).clicked() {
                        block.picture = ty;
                    }
                }
            });
    });
}

impl ArtisanCanvas {
    /// The window, while it is open.
    pub(super) fn show_saving(&mut self, ui: &egui::Ui, session: &mut Session, now: f64) {
        if let Some((name, blocks)) = self.to_library.take() {
            // Others may have saved to it meanwhile.
            session.want_block_library(true);
            self.saving = Some(Saving::new(session, name, blocks));
        }
        let Some(saving) = &mut self.saving else {
            return;
        };
        let (mut open, mut save) = (true, false);
        egui::Window::new(tr(session.lang, "al_save_title"))
            .id(egui::Id::unique("artisan_save"))
            .open(&mut open)
            .resizable(false)
            .collapsible(false)
            .default_pos(self.rect.left_top() + egui::vec2(60.0, 60.0))
            .show(ui.ctx(), |ui| save = saving.show(ui, session));
        if save {
            match session.save_to_library(saving.block.clone()) {
                Ok(()) => open = false,
                Err(why) => self.message = Some((why, now)),
            }
        }
        if !open {
            self.saving = None;
        }
    }
}
