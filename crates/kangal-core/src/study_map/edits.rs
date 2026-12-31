// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is done on the study map; each is one undo step, and what cannot be
//! done says why (`kangal_model::analysis::join`).

use super::steps::Step;
use crate::analysis::{Analysis, Base, ItemId, Shared, StudyKind};
use crate::session::Session;
use kangal_artisan::place::is_on_canvas;

#[derive(Clone, Debug, PartialEq)]
pub enum MapEdit {
    /// A new study, put at a place of the map. Nothing goes into it, unless
    /// it goes on from study `after`.
    Add {
        kind: StudyKind,
        after: Option<ItemId>,
        at: Option<[f64; 2]>,
    },
    /// A source card with `rows` is put on the map.
    Place { rows: Vec<Base>, at: [f64; 2] },
    /// Study `to` is computed on `bases`, as far as its kind needs them;
    /// `card`: their wires leave this one.
    Connect {
        bases: Vec<Base>,
        card: Option<ItemId>,
        to: ItemId,
    },
    /// These inputs of studies are open from now on.
    Disconnect(Vec<(Shared, ItemId)>),
    /// Study `to` gets a mesh or material of its own, a copy of what it has.
    Own { what: Shared, to: ItemId },
    /// Result `what` of a study goes into another one.
    Join {
        from: ItemId,
        to: ItemId,
        what: &'static str,
    },
    Part {
        from: ItemId,
        to: ItemId,
        what: &'static str,
    },
    /// Studies and source cards.
    Move(Vec<(ItemId, [f64; 2])>),
    /// A study, or a source card with its wires.
    Remove(ItemId),
}

const OFF: &str = "err_ana_map_place";

fn move_to(a: &mut Analysis, id: ItemId, at: [f64; 2]) {
    if let Some(study) = a.study_mut(id) {
        study.place = Some(at);
    }
    if let Some(card) = a.sources.iter_mut().find(|c| c.id == id) {
        card.place = Some(at);
    }
}

/// `edit` done to `a`: the study it made, if it made one.
fn apply(a: &mut Analysis, edit: &MapEdit) -> Result<Option<ItemId>, &'static str> {
    match edit {
        MapEdit::Add { at: Some(at), .. } | MapEdit::Place { at, .. } if !is_on_canvas(*at) => {
            return Err(OFF)
        }
        MapEdit::Add { kind, after, at } => {
            let id = a.new_study(*kind, *after)?;
            if let Some(study) = a.study_mut(id) {
                study.place = *at;
            }
            return Ok(Some(id));
        }
        MapEdit::Place { rows, at } => {
            a.place_source(rows, *at)?;
        }
        MapEdit::Connect { bases, card, to } => {
            let needs = |a: &Analysis, b: &Base| a.study(*to).is_some_and(|s| s.reads(b.what()));
            for (n, base) in bases.iter().enumerate() {
                // Of several at once those it needs are taken, the first of
                // two meshes.
                let is_twice = bases[..n].iter().any(|b| b.what() == base.what());
                if bases.len() > 1 && (is_twice || !needs(a, base)) {
                    continue;
                }
                a.connect(*base, *to)?;
                if let Some(card) = card {
                    a.lead_from(*card, *base, *to);
                }
            }
        }
        MapEdit::Disconnect(inputs) => {
            for (what, id) in inputs {
                a.disconnect(*what, *id)?;
            }
        }
        MapEdit::Own { what, to } => a.own(*what, *to)?,
        MapEdit::Join { from, to, what } => a.join(*from, *to, what)?,
        MapEdit::Part { from, to, what } => a.part(*from, *to, what),
        MapEdit::Move(places) => {
            if places.iter().any(|(_, at)| !is_on_canvas(*at)) {
                return Err(OFF);
            }
            for (id, at) in places {
                move_to(a, *id, *at);
            }
        }
        MapEdit::Remove(id) if a.sources.iter().any(|c| c.id == *id) => a.remove_source(*id)?,
        MapEdit::Remove(id) => {
            if !a.remove(&[*id]) {
                return Err("err_ana_study_needed");
            }
        }
    }
    a.links_hold().map(|()| None)
}

impl Session {
    /// Does `edit`. The study it made, or why it cannot be done (a text
    /// key).
    pub fn map_edit(&mut self, edit: &MapEdit) -> Result<Option<ItemId>, &'static str> {
        if let Some(why) = self.cx.read_only {
            return Err(why);
        }
        let old = self.cx.doc.analysis().ok_or("err_ana_only")?;
        let mut next = old.clone();
        let made = apply(&mut next, edit)?;
        if *old == next {
            return Ok(made);
        }
        self.cancel();
        self.cx.doc.checkpoint();
        if let Some(a) = self.cx.doc.analysis_mut() {
            *a = next;
        }
        if made.is_some() {
            self.cx.analysis.current = made;
        }
        self.refresh();
        Ok(made)
    }

    /// Opens what step `step` of study `id` is done with.
    pub fn open_step(&mut self, id: ItemId, step: Step) -> bool {
        if !self.choose_study(id) {
            return false;
        }
        let study = self.cx.doc.analysis().and_then(|a| a.study(id));
        let Some(study) = study else { return false };
        let nothing = match step {
            Step::Supports => study.restraints.is_empty(),
            _ => study.loads.is_empty(),
        };
        match step {
            Step::Geometry => self.run("ana_part"),
            Step::Material => self.run("ana_material"),
            Step::Mesh => self.run("ana_mesh"),
            Step::Results => self.run("ana_results"),
            Step::Solution => self.compute_studies(Some(id)),
            // The dialog of the study has its links and settings.
            Step::Inputs | Step::Shaking => self.edit_study(id),
            Step::Supports | Step::Loads if nothing => {
                let command = match step {
                    Step::Supports => first_support(study.kind),
                    _ => first_load(study.kind),
                };
                self.open_study(id) && command.is_some_and(|c| self.run(c))
            }
            Step::Connections => {
                let opened = self.open_study(id);
                self.cx.show_connections();
                opened
            }
            Step::Supports | Step::Loads => self.open_study(id),
        }
    }

    /// The dialog of study `id`: its name, settings and links.
    pub fn edit_study(&mut self, id: ItemId) -> bool {
        if !self.choose_study(id) {
            return false;
        }
        self.click(crate::analysis::item(id), false);
        self.run("ana_edit")
    }

    /// Compute with study `id` chosen, or all of them; its OK does it.
    pub fn compute_studies(&mut self, id: Option<ItemId>) -> bool {
        if id.is_some_and(|id| !self.choose_study(id)) {
            return false;
        }
        self.cx.analysis.compute = id;
        self.run("ana_compute")
    }
}

/// The command that adds the usual support of a study of `kind`.
fn first_support(kind: StudyKind) -> Option<&'static str> {
    use crate::analysis::Restraint;
    let bearing = Restraint::ShaftBearing {
        stiffness: 0.0,
        damping: 0.0,
        faster: None,
        uneven: None,
    };
    let takes = kind.about().restraints;
    let usual = [Restraint::Clamp, bearing];
    usual.iter().find(|r| takes(r)).map(|r| r.command())
}

/// The command that adds the usual load of a study of `kind`.
fn first_load(kind: StudyKind) -> Option<&'static str> {
    use crate::analysis::{Load, LOAD_EVENT};
    if kind.takes_events() {
        return Some(LOAD_EVENT.command);
    }
    let Some(takes) = kind.about().loads else {
        return kind.form_loads().next();
    };
    let usual = [
        Load::DistributedForce([0.0; 3]),
        Load::FixedTemperature(0.0),
    ];
    usual.iter().find(|l| takes(l)).map(|l| l.command())
}
