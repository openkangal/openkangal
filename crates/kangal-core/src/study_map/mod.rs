// SPDX-License-Identifier: AGPL-3.0-or-later
//! The study map (docs/design/study-map.md): the studies of an analysis as
//! cards with their steps, and what goes from one into another. Read from
//! the document each time; it keeps nothing of its own. What is done on it
//! is in `edits.rs`, which of the two pages is shown in `page.rs`.

mod edits;
mod figures;
pub mod layout;
mod page;
mod picture;
mod sources;
mod steps;

pub use edits::MapEdit;
pub use page::Page;
pub use picture::{CardPicture, SIZE as PICTURE_SIZE};
pub use sources::{step_for, Offer, Source, SourceCard};
pub use steps::{Step, StepRow, StepState, Wired};

use crate::analysis::{Analysis, Family, ItemId, Study, StudyKind};
use crate::analysis_state::{self as state, Status};
use crate::i18n::tr;
use crate::session::Session;
use kangal_artisan::place::is_on_canvas;

/// A kind of study to choose.
#[derive(Clone, Debug, PartialEq)]
pub struct KindRow {
    pub kind: StudyKind,
    pub family: Family,
    /// The icon: a command's id.
    pub icon: &'static str,
    pub name: &'static str,
    /// What it answers, as a question.
    pub question: &'static str,
}

/// A study.
#[derive(Clone, Debug, PartialEq)]
pub struct Card {
    pub id: ItemId,
    pub name: String,
    pub icon: &'static str,
    /// Where it was put; absent: it is laid out by its links.
    pub place: Option<[f64; 2]>,
    /// The commands work on it.
    pub current: bool,
    pub steps: Vec<StepRow>,
    /// What stands in the way, the first reason, and the step it is about.
    pub reason: Option<(Step, String)>,
    /// Compute has something to do for it and can.
    pub computable: bool,
    /// Its key figures, while its solution holds.
    pub figures: Vec<String>,
}

/// A result that goes from one study into another.
#[derive(Clone, Debug, PartialEq)]
pub struct Wire {
    pub from: ItemId,
    pub to: ItemId,
    /// Its name in files.
    pub what: &'static str,
    /// The same in words.
    pub name: &'static str,
    /// The result is there and holds.
    pub ready: bool,
    /// It comes back into a study it was made with, until both agree.
    pub back: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct StudyMap {
    pub cards: Vec<Card>,
    /// What the studies are computed on, with the wires from there.
    pub sources: Vec<SourceCard>,
    pub wires: Vec<Wire>,
}

/// So many figures stand on a card.
const FIGURES: usize = 2;

impl Session {
    /// The kinds of study there are, family by family.
    pub fn study_kinds(&self) -> Vec<KindRow> {
        let t = |key| tr(self.lang, key);
        let of = |kind: StudyKind| {
            let about = kind.about();
            KindRow {
                kind,
                family: about.family,
                icon: about.command,
                name: t(about.command),
                question: t(about.question),
            }
        };
        let mut all: Vec<KindRow> = StudyKind::all_new().map(of).collect();
        all.sort_by_key(|k| k.family);
        all
    }

    /// The studies and their wires; empty in another document.
    pub fn study_map(&self) -> StudyMap {
        let Some(a) = self.cx.doc.analysis() else {
            return StudyMap::default();
        };
        StudyMap {
            cards: a.studies.iter().map(|s| self.card(a, s)).collect(),
            sources: self.source_cards(a),
            wires: self.wires(a),
        }
    }

    fn card(&self, a: &Analysis, study: &Study) -> Card {
        let sources = &self.cx.analysis;
        let status = state::status(a, study, sources);
        let mut card = Card {
            id: study.id,
            name: study.name.clone(),
            icon: study.kind.command(),
            // One off the map, in a file from elsewhere, counts as none.
            place: study.place.filter(|at| is_on_canvas(*at)),
            current: self.current_study() == Some(study.id),
            steps: self.steps(a, study, &status),
            reason: None,
            computable: self.can_compute(a, study, &status),
            figures: Vec::new(),
        };
        card.reason = match &status {
            // What the user has to mend before what only waits.
            Status::Incomplete(missing) => (missing.iter())
                .min_by_key(|m| steps::waits_for(m).is_some())
                .map(|m| (steps::step_of(study, m), self.reason(m))),
            Status::Failed(why) => Some((Step::Solution, why.clone())),
            _ => None,
        };
        if status == Status::UpToDate {
            card.figures = self.figures(a, study);
        }
        card
    }

    /// Is it, or is all that goes into it, complete and not up to date?
    fn can_compute(&self, a: &Analysis, study: &Study, status: &Status) -> bool {
        match status {
            Status::OutOfDate { .. } | Status::Failed(_) => true,
            Status::UpToDate => false,
            waiting if waiting.waits() => (study.inputs.iter())
                .filter_map(|i| a.study(i.from))
                .all(|from| {
                    let own = state::status(a, from, &self.cx.analysis);
                    own == Status::UpToDate || self.can_compute(a, from, &own)
                }),
            _ => false,
        }
    }

    fn wires(&self, a: &Analysis) -> Vec<Wire> {
        let mut out = Vec::new();
        for study in &a.studies {
            for input in &study.inputs {
                let (Some(from), Some(feed)) = (a.study(input.from), study.feed_of(input)) else {
                    continue;
                };
                let what = feed.what;
                // One line, also when it goes to several bearings.
                let same = |w: &Wire| (w.from, w.to) == (from.id, study.id) && w.what == what;
                if out.iter().any(same) {
                    continue;
                }
                let status = state::status(a, from, &self.cx.analysis);
                out.push(Wire {
                    from: from.id,
                    to: study.id,
                    what,
                    name: tr(self.lang, feed.name),
                    ready: status == Status::UpToDate,
                    back: false,
                });
            }
            for b in &study.back {
                let feeds = study.kind.about().feeds.iter();
                let feed = feeds.clone().find(|f| f.what == b.what);
                let (Some(from), Some(feed)) = (a.study(b.from), feed) else {
                    continue;
                };
                let status = state::status(a, from, &self.cx.analysis);
                out.push(Wire {
                    from: from.id,
                    to: study.id,
                    what: feed.what,
                    name: tr(self.lang, "ana_back_wire"),
                    ready: status == Status::UpToDate,
                    back: true,
                });
            }
        }
        out
    }
}
