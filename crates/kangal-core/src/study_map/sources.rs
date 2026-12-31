// SPDX-License-Identifier: AGPL-3.0-or-later
//! What studies are computed on, for the study map
//! (docs/design/study-map.md, "Source cards"): the things there are to lead
//! to a study, the cards that stand on the map with them, and what could go
//! into an open input.

use super::steps::Step;
use super::MapEdit;
use crate::analysis::{item, Analysis, Base, ItemId, Shared, Study};
use crate::analysis_bodies::is_structure;
use crate::i18n::tr;
use crate::session::Session;
use kangal_artisan::place::is_on_canvas;

/// One thing studies are computed on.
#[derive(Clone, Debug, PartialEq)]
pub struct Source {
    pub base: Base,
    /// The step of a study it goes into.
    pub step: Step,
    pub name: &'static str,
    /// What it is: `Bracket`, `S355`, `5 mm`.
    pub text: String,
    /// The studies its wires lead to, from the card it stands on.
    pub studies: Vec<ItemId>,
}

/// A source card on the map.
#[derive(Clone, Debug, PartialEq)]
pub struct SourceCard {
    /// None: what studies use and no card that was put on the map has.
    pub id: Option<ItemId>,
    pub place: Option<[f64; 2]>,
    pub rows: Vec<Source>,
}

/// Something that can go into an input.
#[derive(Clone, Debug, PartialEq)]
pub struct Offer {
    pub name: String,
    pub edit: MapEdit,
}

/// The step of a study that `what` is the input of.
pub fn step_for(what: Shared) -> Step {
    match what {
        Shared::Geometry => Step::Geometry,
        Shared::Material => Step::Material,
        Shared::Mesh => Step::Mesh,
    }
}

impl Session {
    /// All there is to compute on, for the list beside the map; none before
    /// it is chosen what is analysed.
    pub fn map_sources(&self) -> Vec<Source> {
        let a = self.cx.doc.analysis().filter(|a| a.document.is_some());
        a.map_or_else(Vec::new, |a| {
            let all = a.bases().into_iter();
            all.map(|b| self.source(a, b, Vec::new())).collect()
        })
    }

    fn source(&self, a: &Analysis, base: Base, studies: Vec<ItemId>) -> Source {
        let step = step_for(base.what());
        Source {
            base,
            step,
            name: tr(self.lang, step.key()),
            text: self.source_text(a, base),
            studies,
        }
    }

    fn source_text(&self, a: &Analysis, base: Base) -> String {
        match base {
            Base::Geometry => self.geometry_text(a),
            Base::Material(None) => {
                let text = self.material_text(a, &a.blank_study());
                match is_structure(a) {
                    true => text,
                    false => tr(self.lang, "map_of_part").replace("{}", &text),
                }
            }
            Base::Material(Some(id)) => {
                let own = a.materials.iter().find(|m| m.id == id);
                own.map_or_else(String::new, |m| m.material.name.clone())
            }
            Base::Mesh(id) => {
                let mesh = a.meshes.iter().find(|m| m.id == id);
                let text = mesh.map_or_else(String::new, |m| self.mesh_text(m));
                // With several their numbers tell them apart.
                let number = mesh.and_then(|m| m.name.rsplit_once('.'));
                match number.filter(|_| a.meshes.len() > 1) {
                    Some((_, n)) => format!("{n}: {text}"),
                    None => text,
                }
            }
        }
    }

    /// The cards on the map with the wires that leave them.
    pub(super) fn source_cards(&self, a: &Analysis) -> Vec<SourceCard> {
        // Every wire: the card it leaves, what it carries and to whom.
        let of = |s: &Study| {
            let led = Shared::ALL.into_iter().filter_map(|w| a.led_from(s, w));
            led.map(|(card, base)| (card, base, s.id))
                .collect::<Vec<_>>()
        };
        let wires: Vec<_> = a.studies.iter().flat_map(of).collect();
        let to = |card: Option<ItemId>, base: Base| -> Vec<ItemId> {
            let own = wires.iter().filter(|w| (w.0, w.1) == (card, base));
            own.map(|w| w.2).collect()
        };
        let mut out: Vec<SourceCard> = Vec::new();
        let rest: Vec<Source> = (a.bases().into_iter())
            .map(|b| self.source(a, b, to(None, b)))
            .filter(|s| !s.studies.is_empty())
            .collect();
        if !rest.is_empty() {
            out.push(SourceCard {
                id: None,
                place: None,
                rows: rest,
            });
        }
        out.extend(a.sources.iter().map(|card| {
            let id = Some(card.id);
            let rows = card.rows.iter();
            SourceCard {
                id,
                place: card.place.filter(|at| is_on_canvas(*at)),
                rows: rows
                    .map(|r| self.source(a, r.what, to(id, r.what)))
                    .collect(),
            }
        }));
        out
    }

    /// What could go into the input at `step` of study `id`: each choice is
    /// an edit of the map.
    pub fn offers(&self, id: ItemId, step: Step) -> Vec<Offer> {
        let Some(a) = self.cx.doc.analysis() else {
            return Vec::new();
        };
        if step == Step::Inputs {
            return self.result_offers(a, id);
        }
        let to = |s: &Source| MapEdit::Connect {
            bases: vec![s.base],
            card: None,
            to: id,
        };
        let fitting = self.map_sources().into_iter().filter(|s| s.step == step);
        let mut out: Vec<Offer> = fitting
            .map(|s| Offer {
                name: format!("{}: {}", s.name, s.text),
                edit: to(&s),
            })
            .collect();
        if step == Step::Mesh && !out.is_empty() {
            out.push(Offer {
                name: tr(self.lang, "map_own_mesh").to_owned(),
                edit: MapEdit::Own {
                    what: Shared::Mesh,
                    to: id,
                },
            });
        }
        out
    }

    fn result_offers(&self, a: &Analysis, to: ItemId) -> Vec<Offer> {
        let of = |from: &Study| {
            let feeds = a.joins(from.id, to).unwrap_or_default().into_iter();
            let offer = |f: &'static crate::analysis::Feed| Offer {
                name: tr(self.lang, "ana_of")
                    .replacen("{}", tr(self.lang, f.name), 1)
                    .replacen("{}", &from.name, 1),
                edit: MapEdit::Join {
                    from: from.id,
                    to,
                    what: f.what,
                },
            };
            feeds.map(offer).collect::<Vec<_>>()
        };
        a.studies.iter().flat_map(of).collect()
    }

    /// Opens the dialog of `base`.
    pub fn open_source(&mut self, base: Base) -> bool {
        match base {
            Base::Geometry => self.run("ana_part"),
            Base::Mesh(id) => {
                self.click(item(id), false);
                self.run("ana_edit")
            }
            Base::Material(_) => {
                let a = self.cx.doc.analysis();
                let mut studies = a.into_iter().flat_map(|a| &a.studies);
                let user = studies.find(|s| s.base(Shared::Material) == Some(base));
                let user = user.map(|s| s.id);
                user.is_some_and(|id| self.open_step(id, Step::Material))
            }
        }
    }

    /// The inputs of study `id` that nothing goes into yet: what it is
    /// computed on, and results it cannot do without.
    pub fn open_inputs(&self, id: ItemId) -> Vec<Step> {
        let study = self.cx.doc.analysis().and_then(|a| a.study(id));
        study.map_or_else(Vec::new, |s| {
            let bases = s.open_inputs().map(step_for);
            bases
                .chain(lacks_result(s).then_some(Step::Inputs))
                .collect()
        })
    }
}

/// Does `study` need a result it does not have?
pub(super) fn lacks_result(study: &Study) -> bool {
    let mut feeds = study.kind.about().feeds.iter();
    feeds.any(|f| f.needed.is_some() && study.input(f.what).is_none())
}
