// SPDX-License-Identifier: AGPL-3.0-or-later
//! The steps of a study on its card: how far each is and why not further.

use super::sources::{lacks_result, step_for};
use crate::analysis::{Analysis, ElementOrder, Held, MadeKind, MeshPart, ShakenBy, Shared, Study};
use crate::analysis_bodies::is_structure;
use crate::analysis_made_of::changes;
use crate::analysis_state::{self as state, Missing, Status};
use crate::i18n::tr;
use crate::session::Session;
use crate::units::Quantity;

/// In the order of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Step {
    Geometry,
    Material,
    Connections,
    Mesh,
    Supports,
    Loads,
    /// What shakes it, and how.
    Shaking,
    /// What comes from other studies.
    Inputs,
    Solution,
    Results,
}

impl Step {
    pub const ALL: [Step; 10] = [
        Step::Geometry,
        Step::Material,
        Step::Connections,
        Step::Mesh,
        Step::Supports,
        Step::Loads,
        Step::Shaking,
        Step::Inputs,
        Step::Solution,
        Step::Results,
    ];

    /// The text key of its name.
    pub fn key(self) -> &'static str {
        match self {
            Step::Geometry => "map_geometry",
            Step::Material => "map_material",
            Step::Connections => "map_connections",
            Step::Mesh => "map_mesh",
            Step::Supports => "map_supports",
            Step::Loads => "map_loads",
            Step::Shaking => "map_shaking",
            Step::Inputs => "map_inputs",
            Step::Solution => "map_solution",
            Step::Results => "map_results",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepState {
    /// Something has to be added or mended.
    Missing,
    /// It is right, and waits for another study to be computed.
    Waiting,
    /// It has what it needs, or can be computed.
    Ready,
    /// It was computed, and something changed since.
    OutOfDate,
    Failed,
    Done,
    /// Nothing to do here yet.
    Later,
}

#[derive(Clone, Debug, PartialEq)]
pub struct StepRow {
    pub step: Step,
    pub name: &'static str,
    /// What it is: `Bracket`, `S355`, `3`.
    pub text: String,
    pub state: StepState,
    /// Everything that is wrong with it.
    pub note: Option<String>,
    /// An input: a wire leads to it, or nothing does yet.
    pub input: Option<Wired>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wired {
    /// It cannot be computed without.
    Open,
    /// Nothing goes in, and nothing has to.
    Free,
    Connected,
}

/// Is `step` of `study` an input, and does something go into it?
fn wired(study: &Study, step: Step) -> Option<Wired> {
    let base = Shared::ALL.into_iter().find(|w| step_for(*w) == step);
    Some(match base {
        Some(what) if study.is_open(what) => Wired::Open,
        Some(_) => Wired::Connected,
        None if step != Step::Inputs => return None,
        None if lacks_result(study) => Wired::Open,
        None if study.inputs.is_empty() && study.back.is_empty() => Wired::Free,
        None => Wired::Connected,
    })
}

/// The step that mends `missing` in `study`.
pub(super) fn step_of(study: &Study, missing: &Missing) -> Step {
    match missing {
        Missing::Open(what) => step_for(*what),
        Missing::Part
        | Missing::PartNotFound(_)
        | Missing::PartNotUpdated(_)
        | Missing::Solid
        | Missing::SolidFailed(_)
        | Missing::Body(_)
        | Missing::NoBody => Step::Geometry,
        Missing::Material
        | Missing::MaterialOf(_)
        | Missing::OwnState(_)
        | Missing::PliesOwnState(_) => Step::Material,
        Missing::SizeBody(_) => Step::Mesh,
        Missing::BoltMoved(_) => Step::Connections,
        Missing::Restraint => Step::Supports,
        Missing::Load(_) => Step::Loads,
        // The table of a described kind stands beside what comes in.
        Missing::Shaking if study.kind.shaking().is_none() => Step::Inputs,
        Missing::Shaking => Step::Shaking,
        Missing::Feed(_) | Missing::Input(_) | Missing::Answer(_) => Step::Inputs,
        Missing::Face { item, .. }
        | Missing::Unsure { item, .. }
        | Missing::NotTaken(item)
        | Missing::LeftOut { item, .. } => {
            let has = |name: &str| name == item;
            if study.restraints.iter().any(|r| has(&r.name)) {
                Step::Supports
            } else if study.loads.iter().any(|l| has(&l.name)) {
                Step::Loads
            } else {
                // A local size of the mesh, or a connection.
                Step::Mesh
            }
        }
    }
}

/// The step at which a study gets what a solution was made of.
fn step_of_kind(what: MadeKind) -> Step {
    match what {
        MadeKind::Geometry => Step::Geometry,
        MadeKind::Material => Step::Material,
        MadeKind::Mesh => Step::Mesh,
        MadeKind::Restraint => Step::Supports,
        MadeKind::Load => Step::Loads,
        MadeKind::Connection => Step::Connections,
        MadeKind::Settings => Step::Solution,
        MadeKind::Input => Step::Inputs,
    }
}

/// The study whose result is missing, when that is all.
pub(super) fn waits_for(missing: &Missing) -> Option<&String> {
    match missing {
        Missing::Input(study) => Some(study),
        _ => None,
    }
}

/// The steps a study has: not all kinds are held, loaded or meshed.
fn has_step(a: &Analysis, study: &Study, step: Step) -> bool {
    let kind = study.kind.about();
    match step {
        Step::Geometry => study.reads(Shared::Geometry),
        Step::Material => study.reads(Shared::Material),
        Step::Mesh => study.reads(Shared::Mesh),
        Step::Connections => a.bodies.len() > 1 || !a.connections.is_empty(),
        Step::Supports => !matches!(kind.held, Held::ByInputs | Held::Not),
        // Loads that do nothing are not asked for.
        Step::Loads => (study.kind.has_loads() && study.loads_count()) || !study.loads.is_empty(),
        Step::Shaking => study.kind.shaking().is_some(),
        // What goes to one bearing or load is chosen there.
        Step::Inputs => kind.feeds.iter().any(|f| !f.is_placed()) || !study.inputs.is_empty(),
        _ => true,
    }
}

impl Session {
    /// `missing` as a card says it.
    pub(super) fn reason(&self, missing: &Missing) -> String {
        match waits_for(missing) {
            Some(study) => tr(self.lang, "map_waits").replace("{}", study),
            None => missing.text(self.lang),
        }
    }

    pub(super) fn steps(&self, a: &Analysis, study: &Study, status: &Status) -> Vec<StepRow> {
        let missing = match status {
            Status::Incomplete(m) => m.as_slice(),
            _ => &[],
        };
        let own = |step: &Step| has_step(a, study, *step);
        // What put its result out of date, at the step it came by.
        let source = self.cx.analysis.source.as_ref();
        let source = source.filter(|_| *status == Status::OutOfDate { computed: true });
        let changed = source.map_or_else(Vec::new, |s| {
            let format = self.cx.options.reading_format();
            changes(a, study, s, self.lang, &format)
        });
        let row = |step: Step| {
            let about = missing.iter().filter(|m| step_of(study, m) == step);
            let about: Vec<&Missing> = about.collect();
            let waits = !about.is_empty() && about.iter().all(|m| waits_for(m).is_some());
            let notes: Vec<String> = about.iter().map(|m| self.reason(m)).collect();
            let state = match step {
                Step::Solution => state_of(status),
                Step::Results if *status == Status::UpToDate => StepState::Done,
                Step::Results => StepState::Later,
                Step::Inputs if waits => StepState::Waiting,
                _ if !notes.is_empty() => StepState::Missing,
                _ if changed.iter().any(|c| step_of_kind(c.what) == step) => StepState::OutOfDate,
                _ => StepState::Done,
            };
            let note = match step {
                Step::Solution => Some(self.study_status_text(a, study, status)),
                _ if state == StepState::OutOfDate => {
                    let here = changed.iter().filter(|c| step_of_kind(c.what) == step);
                    let here: Vec<&str> = here.map(|c| c.text.as_str()).collect();
                    Some(tr(self.lang, "ana_status_changed_by").replace("{}", &here.join("; ")))
                }
                _ => (!notes.is_empty()).then(|| notes.join("; ")),
            };
            StepRow {
                step,
                name: tr(self.lang, step.key()),
                text: self.step_text(a, study, step),
                state,
                note,
                input: wired(study, step),
            }
        };
        Step::ALL.into_iter().filter(own).map(row).collect()
    }

    fn step_text(&self, a: &Analysis, study: &Study, step: Step) -> String {
        let count = |n: usize| match n {
            0 => tr(self.lang, "map_none").to_owned(),
            n => n.to_string(),
        };
        let has_some = step == Step::Inputs && !(study.inputs.is_empty() && study.back.is_empty());
        if wired(study, step) == Some(Wired::Open) && !has_some {
            return tr(self.lang, "map_not_connected").to_owned();
        }
        match step {
            Step::Geometry => self.geometry_text(a),
            Step::Material => self.material_text(a, study),
            Step::Connections => count(a.connections.iter().filter(|c| c.on).count()),
            Step::Mesh => self.mesh_text(a.mesh_of(study)),
            Step::Supports => count(study.restraints.len()),
            Step::Loads => count(study.loads.len()),
            Step::Shaking => (study.kind.shaking()).map_or_else(String::new, |s| {
                tr(self.lang, ShakenBy::KEYS[s.by.index()]).to_owned()
            }),
            Step::Inputs => {
                let back = study.back.iter().map(|b| b.from);
                let from = study.inputs.iter().map(|i| i.from).chain(back);
                let from = from.filter_map(|id| a.study(id));
                let mut names: Vec<&str> = from.map(|s| s.name.as_str()).collect();
                names.dedup();
                match names.is_empty() {
                    true => count(0),
                    false => names.join(", "),
                }
            }
            Step::Solution | Step::Results => String::new(),
        }
    }

    /// `Bracket`, `Pump, 12 bodies`.
    pub(super) fn geometry_text(&self, a: &Analysis) -> String {
        let Some(link) = &a.document else {
            return tr(self.lang, "map_none").to_owned();
        };
        match a.bodies.iter().filter(|b| b.on).count() {
            0 => link.name.clone(),
            n => tr(self.lang, "map_bodies")
                .replacen("{}", &link.name, 1)
                .replacen("{}", &n.to_string(), 1),
        }
    }

    pub(super) fn material_text(&self, a: &Analysis, study: &Study) -> String {
        let source = self.cx.analysis.source.as_ref();
        if is_structure(a) {
            return tr(self.lang, "map_by_body").to_owned();
        }
        let own = source.and_then(|s| state::material(a, study, s));
        let name = own.map(|m| m.name.clone());
        name.or_else(|| Some(a.material_of(study)?.name.clone()))
            .unwrap_or_else(|| tr(self.lang, "map_none").to_owned())
    }

    pub(super) fn mesh_text(&self, mesh: &MeshPart) -> String {
        let format = self.cx.options.reading_format();
        let size = mesh.size.map(|s| format.result(Quantity::Length, s));
        let size = size.unwrap_or_else(|| tr(self.lang, "map_mesh_auto").to_owned());
        match mesh.order {
            ElementOrder::Parabolic => size,
            ElementOrder::Linear => {
                format!("{size}, {}", tr(self.lang, "ana_order_linear"))
            }
        }
    }
}

fn state_of(status: &Status) -> StepState {
    match status {
        s if s.waits() => StepState::Ready,
        Status::Incomplete(_) => StepState::Later,
        Status::Failed(_) => StepState::Failed,
        Status::OutOfDate { computed: true } => StepState::OutOfDate,
        Status::OutOfDate { computed: false } => StepState::Ready,
        Status::UpToDate => StepState::Done,
    }
}
