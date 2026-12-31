// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the end of a drag on the map asks for.

use super::layout::{source_key, source_size};
use super::source::{card_id, moving};
use super::wires::Output;
use super::{Asked, Drag, Read};
use crate::app::node_canvas::BoxId;
use crate::app::App;
use eframe::egui::{Pos2, Rect};
use kangal_core::analysis::{Base, ItemId};
use kangal_core::i18n::tr;
use kangal_core::study_map::{step_for, MapEdit, Step, Wired};
use std::collections::BTreeMap;

fn rounded(p: Pos2) -> [f64; 2] {
    [f64::from(p.x.round()), f64::from(p.y.round())]
}

impl App {
    /// `drag` was let go at `p`; `boxes` are the cards on screen.
    pub(super) fn dropped(
        &mut self,
        drag: Drag,
        p: Pos2,
        read: &Read,
        boxes: &BTreeMap<BoxId, Rect>,
        now: f64,
        asked: &mut Vec<Asked>,
    ) {
        let map = &read.map;
        let is_study = |id: BoxId| map.cards.iter().any(|c| c.id == id);
        let mut under = boxes.iter().filter(|(_, r)| r.contains(p));
        let study = under.find(|u| is_study(*u.0)).map(|u| *u.0);
        let on_map = self.study_map.rect.is_some_and(|r| r.contains(p));
        let at = self.study_map.cam.to_graph(p);
        match drag {
            Drag::None => {}
            Drag::Card(id, by) => {
                let to = rounded(read.place(id) + by);
                let source = map.sources.iter().find(|s| source_key(s) == id);
                let edit = source.map(|s| moving(s, to));
                let edit = edit.unwrap_or(MapEdit::Move(vec![(id, to)]));
                asked.push(Asked::Edit(edit));
            }
            Drag::Kind(kind) if on_map => {
                let at = study.is_none().then_some(rounded(at));
                let after = study;
                asked.push(Asked::Edit(MapEdit::Add { kind, after, at }));
            }
            Drag::Sources(rows) if on_map => {
                let card = None;
                asked.push(Asked::Edit(match study {
                    Some(to) => MapEdit::Connect {
                        bases: rows,
                        card,
                        to,
                    },
                    None => {
                        let middle = 0.5 * source_size(rows.len()).x;
                        let at = rounded(at - eframe::egui::vec2(middle, 0.0));
                        MapEdit::Place { rows, at }
                    }
                }));
            }
            Drag::Kind(_) | Drag::Sources(_) => {}
            Drag::Wire { from, .. } => {
                if let Some(to) = study {
                    self.wired(from, to, p, now, asked);
                }
            }
        }
    }

    /// A wire from `from` was let go on study `to`.
    fn wired(&mut self, from: Output, to: ItemId, p: Pos2, now: f64, asked: &mut Vec<Asked>) {
        let from = match from {
            Output::Source(key, base) => {
                asked.push(Asked::Edit(MapEdit::Connect {
                    bases: vec![base],
                    card: card_id(key),
                    to,
                }));
                return;
            }
            Output::Result(from) if from == to => return,
            Output::Result(from) => from,
        };
        let joins = match self.session.cx.doc.analysis() {
            Some(a) => a.joins(from, to),
            None => return,
        };
        let edit = |what| Asked::Edit(MapEdit::Join { from, to, what });
        let lang = self.session.lang;
        match joins {
            Err(why) => self.study_map.message = Some((tr(lang, why).to_owned(), now)),
            Ok(one) if one.len() == 1 => asked.push(edit(one[0].what)),
            Ok(several) => {
                let of = |f: &&kangal_core::analysis::Feed| (edit(f.what), tr(lang, f.name).into());
                self.study_map.choice = Some((several.iter().map(of).collect(), p));
            }
        }
    }

    /// The input of study `to` that takes the wire being drawn, if one does.
    pub(super) fn takes_wire(&self, to: ItemId) -> Option<Step> {
        let Drag::Wire { from, .. } = &self.study_map.drag else {
            return None;
        };
        let a = self.session.cx.doc.analysis()?;
        match from {
            Output::Source(_, base) => {
                let what = Base::what(*base);
                a.study(to)?.reads(what).then_some(step_for(what))
            }
            Output::Result(from) => a.joins(*from, to).is_ok().then_some(Step::Inputs),
        }
    }

    /// What could go into the input at `step` of study `id`, as a list at
    /// `p`; its dialog when there is nothing to list.
    pub(super) fn offer(&mut self, id: ItemId, step: Step, p: Pos2) {
        let offers = self.session.offers(id, step);
        if offers.is_empty() {
            self.session.open_step(id, step);
            return;
        }
        let own = tr(self.session.lang, "map_other").to_owned();
        let offers = offers.into_iter().map(|o| (Asked::Edit(o.edit), o.name));
        let all = offers.chain([(Asked::Step(id, step), own)]).collect();
        self.study_map.choice = Some((all, p));
    }
}

/// Is a click on a row a question of what goes in?
pub(super) fn is_open(input: Option<Wired>) -> bool {
    input == Some(Wired::Open)
}
