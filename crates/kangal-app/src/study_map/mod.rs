// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study map (docs/design/study-map.md): the first page of an analysis,
//! instead of the 3D view. The kinds of study stand at the left, the studies
//! as cards on a canvas, their results on wires between them. What there is
//! and what an edit does comes from the session (`kangal_core::study_map`);
//! here is where things are, what is dragged and how it looks.

mod canvas;
mod card;
mod drop;
mod kinds;
mod layout;
mod names;
mod pictures;
mod source;
mod wires;

use super::long_ops::Kind as Long;
use super::node_canvas::{BoxId, Camera};
use super::App;
use eframe::egui::{self, Pos2, Rect, Vec2};
use kangal_core::analysis::{Base, ItemId, StudyKind};
use kangal_core::i18n::tr;
use kangal_core::study_map::layout::arrangement;
use kangal_core::study_map::{KindRow, MapEdit, Source, Step, StudyMap};

/// How long a refusal stays on the map, s.
const MESSAGE_SECONDS: f64 = 8.0;

/// What is chosen on the map.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Chosen {
    /// A study or a source card.
    Card(BoxId),
    Wire {
        from: wires::Output,
        to: ItemId,
        what: wires::Carried,
    },
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Drag {
    #[default]
    None,
    /// A card, and how far it has gone in units of the map.
    Card(BoxId, Vec2),
    /// A wire, drawn from `start` in units of the map: its dot, or where a
    /// wire was taken hold of.
    Wire { from: wires::Output, start: Pos2 },
    /// What studies are computed on, from the list.
    Sources(Vec<Base>),
    /// A kind from the list.
    Kind(StudyKind),
}

/// What the user asked for; done once everything is drawn.
#[derive(Clone, Debug, PartialEq)]
enum Asked {
    Edit(MapEdit),
    Open(ItemId),
    Step(ItemId, Step),
    /// What could go into an open input, listed at a place on screen.
    Offer(ItemId, Step, Pos2),
    /// The dialog of something studies are computed on.
    Source(Base),
    /// The dialog of a study.
    Settings(ItemId),
    /// The commands are to work on this study.
    Choose(ItemId),
    /// One study with what goes into it, or all.
    Compute(Option<ItemId>),
}

/// What the map was read from: the document, its state and the language.
#[derive(Clone, Debug, PartialEq)]
struct Key {
    document: String,
    state: (u64, u64),
    lang: kangal_core::i18n::Lang,
}

/// The map as last read; reading compares the stamps of all solutions.
struct Read {
    key: Key,
    map: StudyMap,
    /// Where all stands on it.
    places: layout::Places,
    kinds: Vec<KindRow>,
    /// All there is to compute on.
    sources: Vec<Source>,
}

impl Read {
    /// All there is on the map.
    fn bounds(&self) -> Option<Rect> {
        self.places.values().copied().reduce(Rect::union)
    }

    /// The upper left corner of box `id`.
    fn place(&self, id: BoxId) -> Pos2 {
        self.places.get(&id).map_or(Pos2::ZERO, |r| r.min)
    }
}

#[derive(Default)]
pub(crate) struct MapView {
    pub(super) cam: Camera,
    fit_asked: bool,
    read: Option<Read>,
    /// Where the canvas is on screen.
    pub(super) rect: Option<Rect>,
    drag: Drag,
    chosen: Option<Chosen>,
    /// The cards that came or moved by themselves, until they were brought
    /// into sight.
    new: Vec<BoxId>,
    wires: wires::Wires,
    /// What the menu of a wire can cut: all branches where it was opened.
    cuts: Vec<wires::Line>,
    /// What the kinds at the left are searched for.
    pub(super) search: String,
    pub(super) message: Option<(String, f64)>,
    /// Several things fit where a wire was dropped or an input was clicked:
    /// which one?
    choice: Option<(Vec<(Asked, String)>, Pos2)>,
    pub(super) pictures: pictures::Pictures,
}

impl MapView {
    /// The map goes on in another window: nothing drawn in the one before
    /// is there, and its clock starts anew.
    pub(super) fn leave_window(&mut self) {
        self.pictures.clear();
        self.message = None;
    }

    /// The way of what goes into study `to` on screen: `geometry`,
    /// `material`, `mesh`, or a result by its name in files.
    #[cfg(test)]
    pub(super) fn way(&self, to: ItemId, what: &'static str) -> Option<Vec<Pos2>> {
        use kangal_core::analysis::Shared;
        use wires::Carried;
        let carried = match what {
            "geometry" => Carried::Base(Shared::Geometry),
            "material" => Carried::Base(Shared::Material),
            "mesh" => Carried::Base(Shared::Mesh),
            result => Carried::Result(result),
        };
        self.wires.line_to(to, carried, &self.cam)
    }
}

impl App {
    /// The page, in the place of the 3D view.
    pub(super) fn study_map_page(&mut self, ui: &mut egui::Ui) {
        self.read_study_map();
        let mut asked = Vec::new();
        self.map_header(ui, &mut asked);
        self.kinds_panel(ui, &mut asked);
        self.map_canvas(ui, &mut asked);
        let now = ui.input(|i| i.time);
        for a in asked {
            self.do_on_map(a, now);
        }
    }

    /// The pictures of an analysis that is no longer in front go: it may be
    /// closed, and is drawn anew when it is back.
    pub(super) fn drop_old_map_pictures(&mut self) {
        let document = &self.session.cx.doc.meta.id;
        self.study_map.pictures.keep_document(document);
    }

    fn read_study_map(&mut self) {
        let s = &self.session;
        let key = Key {
            document: s.cx.doc.meta.id.clone(),
            state: (s.serial(), s.generation),
            lang: s.lang,
        };
        let old = self.study_map.read.as_ref().map(|r| &r.key);
        if old == Some(&key) {
            return;
        }
        // Another analysis is seen as a whole first.
        if old.map(|k| &k.document) != Some(&key.document) {
            self.study_map.fit_asked = true;
            self.study_map.chosen = None;
        }
        let map = s.study_map();
        let places = layout::places(&map);
        let old = self.study_map.read.as_ref();
        let source = old.and_then(|r| layout::moved_source(&r.places, &places));
        self.study_map.new.extend(source);
        let there = |id: ItemId| map.cards.iter().any(|c| c.id == id);
        self.study_map.pictures.keep_studies(there);
        self.study_map.read = Some(Read {
            key,
            map,
            places,
            kinds: s.study_kinds(),
            sources: s.map_sources(),
        });
    }

    fn map_header(&mut self, ui: &mut egui::Ui, asked: &mut Vec<Asked>) {
        let lang = self.session.lang;
        let map = self.study_map.read.as_ref().map(|r| &r.map);
        let computable = map.is_some_and(|m| m.cards.iter().any(|c| c.computable));
        let mut arrange = false;
        egui::Panel::top("study_map_header").show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.strong(&self.session.cx.doc.state.name);
                ui.weak(tr(lang, "map_hint"));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button(tr(lang, "map_fit")).clicked() {
                        self.study_map.fit_asked = true;
                    }
                    arrange = ui.button(tr(lang, "map_arrange")).clicked();
                    let all = egui::Button::new(tr(lang, "map_compute_all"));
                    let all = ui.add_enabled(computable, all);
                    let all = all.on_disabled_hover_text(tr(lang, "map_nothing_to_compute"));
                    if all.clicked() {
                        asked.push(Asked::Compute(None));
                    }
                });
            });
        });
        if let Some(read) = self.study_map.read.as_ref().filter(|_| arrange) {
            asked.push(Asked::Edit(arrangement(&read.map)));
            self.study_map.fit_asked = true;
        }
    }

    fn do_on_map(&mut self, asked: Asked, now: f64) {
        match asked {
            Asked::Edit(edit) => match self.session.map_edit(&edit) {
                Ok(made) => {
                    if let Some(id) = made {
                        self.study_map.chosen = Some(Chosen::Card(id));
                        self.study_map.new.push(id);
                    }
                }
                Err(why) => {
                    let text = tr(self.session.lang, why).to_owned();
                    self.study_map.message = Some((text, now));
                }
            },
            Asked::Open(id) => {
                self.session.open_study(id);
            }
            Asked::Step(id, Step::Solution) => self.compute_on_map(Some(id)),
            Asked::Step(id, step) => {
                self.session.open_step(id, step);
            }
            Asked::Offer(id, step, at) => self.offer(id, step, at),
            Asked::Source(base) => {
                if !self.session.open_source(base) {
                    let text = tr(self.session.lang, "map_source_unused").to_owned();
                    self.study_map.message = Some((text, now));
                }
            }
            Asked::Choose(id) => {
                self.session.choose_study(id);
            }
            Asked::Settings(id) => {
                self.session.edit_study(id);
            }
            Asked::Compute(id) => self.compute_on_map(id),
        }
    }

    /// Computes at once; what cannot be computed leaves the dialog open,
    /// which says why.
    fn compute_on_map(&mut self, id: Option<ItemId>) {
        let started = self.session.compute_studies(id);
        if started && self.session.ok_ready() == Some(Ok(())) {
            self.long(Long::Update, |ws| ws.ok());
        }
    }
}
