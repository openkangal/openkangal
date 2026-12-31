// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's own blocks beside the canvas (docs/design/artisan-core.md §19):
//! by group, with picture and name, dragged onto it. What is chosen there is
//! pasted, as a copy or linked to the library.

use super::*;
use eframe::egui::RichText;
use kangal_core::artisan_blocks::blocks;
use kangal_core::block_library::{Library, LibraryBlock, Linked};
use kangal_core::options::table::{BLOCKS_FOLDER, LINK_BLOCKS};
use kangal_core::options::RowValue;

const ROW: f32 = 26.0;
const PICTURE: f32 = 20.0;

/// What the drawer remembers.
#[derive(Debug, Default)]
pub(super) struct Drawer {
    pub open: bool,
    words: String,
    /// The folder being typed.
    folder: Option<String>,
    /// The id of the block being dragged to the canvas.
    carried: Option<String>,
}

/// Draws the picture of blocks of type `ty`: that of the command which
/// places one.
pub(super) fn picture(ui: &egui::Ui, ty: &str, name: &str, rect: Rect) {
    let command = blocks()
        .find(|b| b.node == ty)
        .map_or("artisan_create", |b| b.command);
    let colour = ui.visuals().text_color();
    crate::app::command_icon::paint(ui, command, name, rect, colour, true);
}

/// How a linked cluster stands to its library, for the line over it.
fn said(l: &Linked, lang: Lang) -> String {
    let version = l.version.to_string();
    let mut out = tr(lang, "al_version").replacen("{}", &version, 1);
    let mut add = |text: String| {
        out.push_str(", ");
        out.push_str(&text);
    };
    if let Some(other) = l.other {
        add(tr(lang, "al_other").replacen("{}", &other.to_string(), 1));
    }
    if l.changed_here {
        add(tr(lang, "al_changed_here").to_owned());
    }
    if l.is_gone {
        add(tr(lang, "al_gone").to_owned());
    }
    out
}

/// A line to type the folder of the library in; true when it was set.
pub(super) fn folder_row(
    ui: &mut egui::Ui,
    session: &mut Session,
    typing: &mut Option<String>,
) -> bool {
    let lang = session.lang;
    let now = session.cx.options.text(&BLOCKS_FOLDER);
    let mut text = typing.clone().unwrap_or_else(|| now.clone());
    let label = ui.label(tr(lang, "o_blocks_folder")).id;
    let line = egui::TextEdit::singleline(&mut text).desired_width(f32::INFINITY);
    let line = ui.add(line).labelled_by(label);
    if line.changed() {
        *typing = Some(text.clone());
    }
    if !line.lost_focus() || typing.take().is_none() || text == now {
        return false;
    }
    let value = RowValue::Text(text.trim().to_owned());
    session.cx.options.set(&BLOCKS_FOLDER, &value).is_ok()
}

/// A block of the library: its row, to drag or to double-click.
fn row(ui: &mut egui::Ui, lang: Lang, b: &LibraryBlock) -> egui::Response {
    let size = egui::vec2(ui.available_width(), ROW);
    let (rect, resp) = ui.allocate_exact_size(size, Sense::click_and_drag());
    let name = &b.about.name;
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    if resp.hovered() {
        let fill = ui.visuals().widgets.hovered.bg_fill;
        ui.painter().rect_filled(rect, 3.0, fill);
    }
    let at = rect.left_center() + egui::vec2(4.0 + PICTURE / 2.0, 0.0);
    let place = Rect::from_center_size(at, egui::Vec2::splat(PICTURE));
    picture(ui, b.picture(), name, place);
    let painter = ui.painter().with_clip_rect(rect);
    painter.text(
        place.right_center() + egui::vec2(6.0, 0.0),
        egui::Align2::LEFT_CENTER,
        name,
        egui::FontId::proportional(13.0),
        ui.visuals().text_color(),
    );
    let version = b.about.version.to_string();
    let mut tip = tr(lang, "al_version").replacen("{}", &version, 1);
    for line in [&b.about.note, &b.location] {
        if !line.is_empty() {
            tip = format!("{tip}\n{line}");
        }
    }
    resp.on_hover_text(tip)
}

/// Do all `words` stand in what is said of `b`?
fn fits(b: &LibraryBlock, words: &str) -> bool {
    let a = &b.about;
    let all = format!("{} {} {}", a.name, a.group, a.note).to_lowercase();
    words.split_whitespace().all(|w| all.contains(w))
}

/// The blocks for a graph of `home` that `words` name.
pub(super) fn found<'a>(
    library: &'a Library,
    home: Home,
    words: &str,
) -> impl Iterator<Item = &'a Arc<LibraryBlock>> {
    let words = words.to_lowercase();
    let reg = home.registry();
    let blocks = library.blocks().iter();
    blocks.filter(move |b| b.fits(reg) && fits(b, &words))
}

impl ArtisanCanvas {
    /// The drawer at the left of the canvas, while it is open.
    pub(super) fn library(&mut self, ui: &mut egui::Ui, session: &mut Session, home: Home) {
        session.want_block_library(false);
        if !self.drawer.open {
            return;
        }
        egui::Panel::left("artisan_library")
            .resizable(true)
            .default_size(190.0)
            .min_size(140.0)
            .show(ui, |ui| self.library_rows(ui, session, home));
    }

    fn library_rows(&mut self, ui: &mut egui::Ui, session: &mut Session, home: Home) {
        let lang = session.lang;
        ui.horizontal(|ui| {
            ui.strong(tr(lang, "al_title"));
            let again = ui.small_button(tr(lang, "al_again"));
            if again.on_hover_text(tr(lang, "al_again_tip")).clicked() {
                session.want_block_library(true);
            }
        });
        let has_folder = !session.cx.block_library_folder().is_empty();
        if !kangal_core::platform::file_backup() {
            ui.label(tr(lang, "al_browser"));
            return;
        }
        if !has_folder {
            ui.label(tr(lang, "al_no_folder"));
        }
        let shows_folder = !has_folder || self.drawer.folder.is_some();
        if shows_folder && folder_row(ui, session, &mut self.drawer.folder) {
            session.want_block_library(true);
        }
        let hint = tr(lang, "graph_search");
        let line = egui::TextEdit::singleline(&mut self.drawer.words).hint_text(hint);
        ui.add(line.desired_width(f32::INFINITY));
        if !home.is_design() {
            let mut linked = session.cx.options.flag(&LINK_BLOCKS);
            let link = ui.checkbox(&mut linked, tr(lang, "al_link"));
            if link.on_hover_text(tr(lang, "al_link_tip")).changed() {
                // A flag is refused by no row.
                let _ = session
                    .cx
                    .options
                    .set(&LINK_BLOCKS, &RowValue::Flag(linked));
            }
        }
        ui.separator();
        let library = session.block_library().clone();
        let mut placed = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            let mut group: Option<&str> = None;
            let mut none = true;
            for b in found(&library, home, &self.drawer.words) {
                if group != Some(&*b.about.group) {
                    group = Some(&*b.about.group);
                    if !b.about.group.is_empty() {
                        ui.label(RichText::new(&b.about.group).strong());
                    }
                }
                none = false;
                let row = row(ui, lang, b);
                if row.drag_started() {
                    self.drawer.carried = Some(b.about.id.clone());
                }
                if row.double_clicked() {
                    placed = Some(b.about.id.clone());
                }
            }
            if none && has_folder {
                ui.weak(tr(lang, "al_empty"));
            }
            for p in &library.problems {
                ui.weak(p);
            }
        });
        if let Some(id) = placed {
            self.to_place = Some((id, self.cam.to_graph(self.rect.center())));
        }
    }

    /// A block carried from the drawer: its name at the pointer, and where it
    /// was let go.
    pub(super) fn carry(&mut self, ui: &egui::Ui, session: &Session) {
        let Some(id) = self.drawer.carried.clone() else {
            return;
        };
        let (at, down) = ui.input(|i| (i.pointer.latest_pos(), i.pointer.primary_down()));
        let Some(at) = at else {
            self.drawer.carried = None;
            return;
        };
        if let (true, Some(b)) = (down, session.block_library().get(&id)) {
            egui::Area::new(egui::Id::unique("artisan_carried"))
                .order(egui::Order::Tooltip)
                .interactable(false)
                .fixed_pos(at + egui::vec2(12.0, 8.0))
                .show(ui.ctx(), |ui| {
                    egui::Frame::popup(ui.style()).show(ui, |ui| ui.label(&b.about.name));
                });
            return;
        }
        self.drawer.carried = None;
        if self.rect.contains(at) {
            self.to_place = Some((id, self.cam.to_graph(at)));
        }
    }

    /// The edit that puts a block of the library where it was let go.
    pub(super) fn placed(&mut self, session: &Session, now: f64) -> Option<Vec<ArtisanEdit>> {
        let (id, at) = self.to_place.take()?;
        let own = session.block_library().get(&id);
        let can = own.is_some_and(|b| b.cluster.is_some()) && !self.is_design();
        let linked = can && session.cx.options.flag(&LINK_BLOCKS);
        match session.library_fragment(&id, linked) {
            Ok(fragment) => {
                let [x, y] = fragment.corner().unwrap_or_default();
                let offset = [(at.x - x).round(), (at.y - y).round()];
                Some(vec![ArtisanEdit::Paste { fragment, offset }])
            }
            Err(why) => {
                self.message = Some((why, now));
                None
            }
        }
    }

    /// Writes over each linked cluster how it stands to the library.
    pub(super) fn mark_links(&mut self, session: &Session, graph: &GraphDoc) {
        let library = session.block_library();
        let Some(c) = &mut self.report else {
            return;
        };
        if c.marked == Some(library.revision()) {
            return;
        }
        c.marked = Some(library.revision());
        for r in &mut c.report.nodes {
            let node = graph.graph.node(r.node).filter(|n| within::is_cluster(n));
            if let Some(n) = node {
                r.caption = Linked::of(n, library).map(|l| said(&l, session.lang));
            }
        }
    }
}
