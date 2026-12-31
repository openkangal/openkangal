// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mend Lost Picks (docs/design/naming.md, "Lost picks, mended"): every pick
//! that finds nothing after the last update, a shadow where it lay, what it
//! could be now, and one OK for all of them.

use super::feature::{self, Outcome};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Overlay, Pick, Request, RowSign, SelFilter,
    SelItem,
};
use crate::doc::{FeatureId, Reference};
use crate::i18n::{tr, Lang};
use crate::lost_picks::{lost_picks, LostPick};
use crate::matching::{Verdict, SURE};
use crate::naming::{Seen, SeenKind, SubName};
use crate::transformation::pick_of;
use glam::DVec3;
use std::f64::consts::TAU;

const LOST: &str = "f_mend_lost";
const NEW: &str = "f_mend_new";
const NEAR: &str = "f_mend_near";
const SAYS: &str = "f_mend_says";
const CARE: &str = "f_mend_care";
const NOTE: &str = "f_mend_state";

const CARES: &[&str] = &["mend_normal", "mend_careful", "mend_bold"];
/// How clear a proposal must be for each of them.
const SURES: [f64; 3] = [SURE, 12.0, 5.0];

pub struct MendPicks {
    lost: Vec<LostPick>,
    /// What a person chose for a lost pick; `None`: it is left as it is.
    chosen: Vec<(SubName, Option<SubName>)>,
    /// The row whose new element the next pick gives.
    row: usize,
    care: usize,
    /// The new element of the row, and all it could be, as boxes show them.
    filled: Option<Pick>,
    near: Vec<Pick>,
    refused: Option<&'static str>,
    /// The features that OK changes.
    outcome: Outcome<Vec<FeatureId>>,
}

impl MendPicks {
    pub fn new() -> Self {
        MendPicks {
            lost: Vec::new(),
            chosen: Vec::new(),
            row: 0,
            care: 0,
            filled: None,
            near: Vec::new(),
            refused: None,
            outcome: Outcome::Missing("err_mend_nothing"),
        }
    }

    /// What takes the place of a lost pick: what was chosen, else what is
    /// proposed.
    fn new_for<'a>(&'a self, lost: &'a LostPick) -> Option<&'a SubName> {
        match self.chosen.iter().find(|c| c.0 == lost.name) {
            Some((_, new)) => new.as_ref(),
            None => lost.proposed(),
        }
    }

    fn choose(&mut self, new: Option<SubName>) {
        let Some(lost) = self.lost.get(self.row) else {
            return;
        };
        let old = lost.name.clone();
        self.chosen.retain(|c| c.0 != old);
        self.chosen.push((old, new));
    }

    fn pairs(&self) -> Vec<(SubName, SubName)> {
        let pair = |l: &LostPick| Some((l.name.clone(), self.new_for(l)?.clone()));
        self.lost.iter().filter_map(pair).collect()
    }

    fn compute(&self, cx: &Cx) -> Outcome<Vec<FeatureId>> {
        let pairs = self.pairs();
        if pairs.is_empty() {
            return Outcome::Missing("err_mend_nothing");
        }
        Outcome::of(cx.doc.without_history().mend_picks(&pairs))
    }

    /// The first row after the selected one that has no new element yet.
    fn next_open(&self) -> Option<usize> {
        let many = self.lost.len();
        let mut rows = (1..many).map(|k| (self.row + k) % many);
        rows.find(|&row| self.new_for(&self.lost[row]).is_none())
    }
}

/// The outline by which a lost element is shown where it lay.
fn shadow(seen: &Seen) -> Vec<[DVec3; 2]> {
    let (at, dir) = (DVec3::from_array(seen.at), DVec3::from_array(seen.dir));
    let ring = |radius: f64| -> Vec<[DVec3; 2]> {
        let (x, y) = dir.any_orthonormal_pair();
        let point = |k: u32| {
            let a = TAU * f64::from(k) / 24.0;
            at + radius * (a.cos() * x + a.sin() * y)
        };
        (0..24).map(|k| [point(k), point(k + 1)]).collect()
    };
    match seen.kind {
        SeenKind::Line => vec![[at - 0.5 * seen.size * dir, at + 0.5 * seen.size * dir]],
        SeenKind::Corner => Vec::new(),
        _ if dir == DVec3::ZERO => Vec::new(),
        SeenKind::Plane => ring(seen.size / TAU),
        _ => ring(seen.radius.abs()),
    }
}

impl Command for MendPicks {
    fn id(&self) -> &'static str {
        "mend_picks"
    }

    fn prompt(&self) -> &'static str {
        "prompt_mend"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Geometry),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        match lost_picks(&cx.doc, &cx.build, SURE).is_empty() {
            true => Err("err_mend_none"),
            false => Ok(Flow::Continue),
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.outcome.ready().map(|_| ()))
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![Field {
            key: LOST,
            value: FieldValue::List {
                rows: self.lost.len(),
                selected: (self.row < self.lost.len()).then_some(self.row),
            },
        }];
        if let Some(lost) = self.lost.get(self.row) {
            rows.push(Field {
                key: SAYS,
                value: FieldValue::Text,
            });
            rows.push(Field {
                key: NEW,
                value: FieldValue::Slot {
                    filled: self.filled,
                    active: true,
                },
            });
            if self.near.len() > 1 {
                let new = self.new_for(lost);
                rows.push(Field {
                    key: NEAR,
                    value: FieldValue::List {
                        rows: self.near.len(),
                        selected: lost.near.iter().position(|n| Some(n) == new),
                    },
                });
            }
        }
        rows.push(Field {
            key: CARE,
            value: FieldValue::Choice {
                options: CARES,
                selected: self.care,
            },
        });
        rows.extend(feature::note_row(NOTE, self.outcome.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != SAYS {
            return feature::note_text(key, NOTE, self.outcome.failure(), lang);
        }
        let Some(lost) = self.lost.get(self.row) else {
            return String::new();
        };
        let says = match (self.new_for(lost).is_some(), lost.verdict) {
            (true, _) if self.chosen.iter().any(|c| c.0 == lost.name) => "mend_says_chosen",
            (true, _) => "mend_says_propose",
            (false, _) if lost.seen.is_none() => "mend_says_unknown",
            (false, Verdict::Gone) => "mend_says_gone",
            (false, _) => "mend_says_ask",
        };
        tr(lang, says).to_owned()
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let row = |key, items| ListRow {
            key,
            items,
            text: None,
        };
        match key {
            LOST => (self.lost.iter())
                .map(|lost| {
                    let label = match lost.name {
                        SubName::Face(_) => "mend_face",
                        SubName::Edge(_) => "mend_edge",
                        SubName::Vertex(_) => "mend_corner",
                    };
                    row(
                        label,
                        lost.users.iter().map(|&f| Pick::Feature(f)).collect(),
                    )
                })
                .collect(),
            NEAR => (self.near.iter())
                .map(|&pick| row("mend_like", vec![pick]))
                .collect(),
            _ => Vec::new(),
        }
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let lost = self.lost.get(row).filter(|_| key == LOST)?;
        Some(match (self.new_for(lost).is_some(), lost.verdict) {
            (true, _) => RowSign::Good,
            (false, Verdict::Gone) => RowSign::Bad,
            (false, _) => RowSign::Warning,
        })
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (LOST, Some(row)) if row < self.lost.len() => self.row = row,
            (NEAR, Some(row)) => {
                let near = self.lost.get(self.row).and_then(|l| l.near.get(row));
                if let Some(new) = near.cloned() {
                    self.choose(Some(new));
                }
            }
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (CARE, FieldValue::Choice { selected, .. }) if selected < CARES.len() => {
                self.care = selected;
            }
            // Emptied: this one is left as it is.
            (NEW, FieldValue::Slot { filled: None, .. }) if self.filled.is_some() => {
                self.choose(None);
            }
            _ => {}
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        let held = self.lost.get(self.row).map(|l| l.name.clone());
        self.lost = lost_picks(&cx.doc, &cx.build, SURES[self.care]);
        let row = held.and_then(|name| self.lost.iter().position(|l| l.name == name));
        self.row = row.unwrap_or(0);
        let shown = |name: &SubName| pick_of(cx, &Reference::Sub(name.clone()));
        let lost = self.lost.get(self.row);
        let filled = lost.and_then(|l| self.new_for(l)).map(shown);
        let near = lost.map(|l| l.near.iter().map(shown).collect());
        (self.filled, self.near) = (filled, near.unwrap_or_default());
        self.outcome = self.compute(cx);
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        // What was selected before the command says nothing of a lost one.
        let Some(lost) = self.lost.get(self.row) else {
            return Flow::Continue;
        };
        match item {
            SelItem::Sub { name, .. }
                if std::mem::discriminant(name) == std::mem::discriminant(&lost.name) =>
            {
                self.choose(Some(name.clone()));
                if let Some(row) = self.next_open() {
                    self.row = row;
                }
            }
            _ => self.refused = Some("err_mend_kind"),
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    /// Every lost element where it lay, that of the row with a line to its
    /// new place.
    fn overlay(&self) -> Overlay {
        let mut o = Overlay::default();
        for (row, lost) in self.lost.iter().enumerate() {
            let Some(seen) = &lost.seen else {
                continue;
            };
            let at = DVec3::from_array(seen.at);
            o.points.push(at);
            o.curves.extend(shadow(seen));
            let new = self.new_for(lost).and_then(|n| n.seen());
            if let Some(new) = new.filter(|_| row == self.row) {
                let to = DVec3::from_array(new.at);
                if to.distance(at) > 1e-3 {
                    o.lines.push([at, to]);
                }
            }
        }
        o
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome = self.compute(cx);
        self.outcome.ready()?;
        let mut trial = cx.doc.without_history();
        trial.mend_picks(&self.pairs()).map_err(|e| e.key)?;
        cx.doc.checkpoint();
        cx.doc.state = trial.state;
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}
