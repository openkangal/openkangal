// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find Connections (docs/design/analysis-bodies.md, "Finding"): what counts
//! as touching and what the faces found do. Find shows what came out and
//! what looks wrong; OK takes it over.

use super::analysis_cases::text_row;
use super::analysis_setup::{write, NO_ANALYSIS};
use crate::absent::Absent;
use crate::analysis::{Analysis, Behaviour};
use crate::analysis_connect::{find, Report, Wanted};
use crate::analysis_source::Source;
use crate::analysis_state::Warning;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};

const TOLERANCE: &str = "f_ana_find_tolerance";
const CONTACTS: &str = "f_ana_find_contacts";
const BOLTS: &str = "f_ana_find_bolts";
const BEHAVIOUR: &str = "f_ana_find_behaviour";
/// The button; a long operation (`progress::is_long_button`).
const FIND: &str = "f_ana_find";
const REPORT: &str = "f_ana_find_report";

/// What new contacts do: as proposed, or one of the behaviours of faces.
const BEHAVIOURS: &[&str] = &[
    "ana_as_proposed",
    "ana_bonded",
    "ana_sliding",
    "ana_touching",
    "ana_friction",
    "ana_rough",
];
const BOLTS_AS: &[&str] = &["ana_bolts_beams", "ana_bolts_solids"];

#[derive(Default)]
pub struct FindConnections {
    wanted: Wanted,
    /// What the settings gave, once found.
    found: Option<(Analysis, Report)>,
    lines: Vec<String>,
}

/// The words of a report, one line for each matter.
fn lines(lang: Lang, r: &Report) -> Vec<String> {
    let summary = tr(lang, "ana_found")
        .replacen("{}", &r.added.to_string(), 1)
        .replacen("{}", &r.kept.to_string(), 1);
    let gone = (r.gone.iter()).map(|n| tr(lang, "ana_found_gone").replacen("{}", n, 1));
    let mut out = vec![summary];
    out.extend(gone);
    out.extend(r.warnings.iter().cloned());
    out
}

/// The components of the product no connection is looked for at.
fn not_here(source: &Source) -> Vec<String> {
    let of = |a: &Absent| Warning::NotHere(a.text(Lang::En)).text(Lang::En);
    source.absent.iter().map(of).collect()
}

impl FindConnections {
    fn search(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let source = cx.analysis.source.as_ref().ok_or("err_ana_no_part")?;
        let lang = cx.options.language;
        crate::progress::computing(&cx.doc.state.name, tr(lang, "ana_find"));
        let report = find(&mut next, source, lang, &self.wanted)?;
        self.lines = lines(lang, &report);
        self.lines.extend(not_here(source));
        self.found = Some((next, report));
        Ok(())
    }
}

/// Finds with the usual settings when an analysis is made. What looks wrong
/// is kept for Compute; the note for the status bar says how much there is.
pub(crate) fn find_at_first(cx: &mut Cx) -> Result<(), &'static str> {
    let mut command = FindConnections::default();
    command.search(cx)?;
    command.take_over(cx);
    Ok(())
}

impl FindConnections {
    fn take_over(&mut self, cx: &mut Cx) {
        let Some((next, report)) = self.found.take() else {
            return;
        };
        cx.analysis.doubts = report.warnings.clone();
        let count = report.added + report.kept;
        let key = match count {
            1 => "ana_note_found_one",
            _ => "ana_note_found",
        };
        cx.note = Some((key, count.to_string()));
        write(cx, next);
    }
}

impl Command for FindConnections {
    fn id(&self) -> &'static str {
        "ana_find"
    }

    fn prompt(&self) -> &'static str {
        match self.found {
            Some(_) => "prompt_ana_found",
            None => "prompt_ana_find",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let a = cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        if a.bodies.len() < 2 {
            return Err("err_ana_one_body");
        }
        self.lines.clone_from(&cx.analysis.doubts);
        let source = cx.analysis.source.as_ref();
        self.lines.extend(source.into_iter().flat_map(not_here));
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let w = &self.wanted;
        let mut out = vec![
            Field {
                key: TOLERANCE,
                value: FieldValue::Length(w.tolerance),
            },
            Field {
                key: CONTACTS,
                value: FieldValue::Bool(w.contacts),
            },
            Field {
                key: BOLTS,
                value: FieldValue::Choice {
                    options: BOLTS_AS,
                    selected: usize::from(!w.beams),
                },
            },
            Field {
                key: FIND,
                value: FieldValue::Button { enabled: true },
            },
        ];
        if !self.lines.is_empty() {
            out.push(Field {
                key: REPORT,
                value: FieldValue::List {
                    rows: self.lines.len(),
                    selected: None,
                },
            });
        }
        out.push(more_heading());
        out.push(Field {
            key: BEHAVIOUR,
            value: FieldValue::Choice {
                options: BEHAVIOURS,
                selected: w.behaviour.map_or(0, |b| b.index() + 1),
            },
        });
        out
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        self.lines.iter().cloned().map(text_row).collect()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let w = &mut self.wanted;
        match (key, value) {
            (TOLERANCE, FieldValue::Length(t)) => w.tolerance = t,
            (CONTACTS, FieldValue::Bool(on)) => w.contacts = on,
            (BOLTS, FieldValue::Choice { selected, .. }) => w.beams = selected == 0,
            (BEHAVIOUR, FieldValue::Choice { selected, .. }) => {
                w.behaviour = selected.checked_sub(1).map(Behaviour::of_index);
            }
            _ => return,
        }
        // Another question: the last answer is no longer its answer.
        self.found = None;
        self.lines.clear();
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == FIND {
            self.search(cx)?;
        }
        Ok(Flow::Continue)
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        let good = self.wanted.tolerance.is_finite() && self.wanted.tolerance > 0.0;
        Some(if good {
            Ok(())
        } else {
            Err("err_ana_tolerance")
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.found.is_none() {
            self.search(cx)?;
        }
        self.take_over(cx);
        cx.show_connections();
        Ok(Flow::Finish)
    }
}
