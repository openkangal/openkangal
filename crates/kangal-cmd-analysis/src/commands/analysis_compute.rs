// SPDX-License-Identifier: AGPL-3.0-or-later
//! Compute (docs/design/analysis-document.md, "Compute"): lists what is
//! missing or doubtful and computes one study or all that are complete
//! with its OK, which front ends run as a long operation with Cancel.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use crate::analysis::{Analysis, ItemId, Study};
use crate::analysis_bodies::is_structure;
use crate::analysis_case::size_of;
use crate::analysis_made_of::status_text;
use crate::analysis_rules::{changes, groups_of, taken, taken_by_themselves, Change};
use crate::analysis_run::{computable, compute, foretold, take_found};
use crate::analysis_source::Source;
use crate::analysis_state::{current_fields, stamp, status, Status};
use crate::apart::put_into_list;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::doubts::{self, Mend, Shapes, Words};
use crate::forms::told_first;
use crate::i18n::{tr, Lang};
use crate::options::computing::threads;
use crate::study_map::Page;
use crate::told_before::{self, Foretold};
use crate::units::{NumberFormat, Quantity};
use kangal_kernel::interrupt;

/// Removes the conditions that the chosen studies cannot take.
const TAKE_OUT: &str = "f_ana_take_out";
/// Makes a Thin Part study of one with a sheet, with what holds and loads it.
const AS_THIN: &str = "f_ana_as_thin";
/// The same of a drop or an impact.
const AS_THIN_BLOW: &str = "f_ana_as_thin_blow";
/// Gives the face groups what their rules find now.
const TAKE_FOUND: &str = "f_ana_take_found";

/// OK puts the studies into the run list and does not wait for them.
const IN_LIST: &str = "f_ana_in_list";

/// Bonds the connections the chosen studies refuse since they are not.
const BOND: &str = "f_ana_bond_all";

const NOTES: &str = "f_ana_notes";
/// Opens the window that mends the chosen note.
const MEND: &str = "f_ana_mend";
const TOLD: &str = "f_ana_told";

/// What is known of a study before it is computed.
#[derive(Clone, Default)]
struct Cost {
    /// By its kind itself, in words.
    own: Option<String>,
    foretold: Option<Foretold>,
}

/// Compute.
#[derive(Default)]
pub struct Compute {
    cases: Cases,
    /// All the studies, not the chosen one.
    all: bool,
    /// The studies OK computes: complete ones.
    ready: Vec<ItemId>,
    /// Where the solution stands, and the element size it will use.
    status: String,
    size: Option<f64>,
    format: NumberFormat,
    /// What is missing, then what is doubtful, in words, with what mends it.
    notes: Vec<(String, Option<Mend>)>,
    /// The note chosen.
    marked: Option<usize>,
    /// The memory and the time it will take, in words.
    told: Option<String>,
    shapes: Shapes,
    /// What a study will cost: worked out once for each stamp, since it takes
    /// a moment.
    costs: Vec<(String, Cost)>,
    /// A group the chosen studies stand on would find other faces now.
    group_changed: bool,
    /// The restraints and loads the chosen studies cannot take.
    not_taken: Vec<ItemId>,
    /// The connections the chosen studies take only bonded.
    to_bond: Vec<ItemId>,
    of_all: String,
    /// They are computed beside the work.
    in_list: bool,
}

impl Compute {
    /// What `study` will cost, in words; none: still to be worked out.
    fn cost(&mut self, cx: &Cx, a: &Analysis, study: &Study, source: &Source) -> Option<Cost> {
        let now = stamp(a, study, source);
        if let Some(known) = self.costs.iter().find(|c| c.0 == now) {
            return Some(known.1.clone());
        }
        if self.shapes.only_known {
            return None;
        }
        let cost = Cost {
            own: foretold(a, study, source),
            foretold: told_before::foretell(
                a,
                study,
                &cx.analysis,
                &cx.options,
                &cx.runs.list().past,
                threads(),
            ),
        };
        // One cut short says nothing.
        if interrupt::stopped() {
            return None;
        }
        self.costs.push((now, cost.clone()));
        Some(cost)
    }

    /// What mends the note chosen.
    fn mend(&self) -> Option<Mend> {
        self.notes.get(self.marked?)?.1
    }

    /// The study a Thin Part study is offered for: that of the note chosen,
    /// without a choice the first with a sheet in it.
    fn sheet(&self) -> Option<Mend> {
        let all = self.notes.iter().filter_map(|n| n.1);
        let own = match self.marked {
            Some(_) => self.mend(),
            None => all.into_iter().find(Mend::is_as_thin),
        };
        own.filter(Mend::is_as_thin)
    }

    /// The studies chosen.
    fn chosen<'a>(&self, a: &'a Analysis) -> Vec<&'a Study> {
        let chosen = |s: &&Study| self.all || self.cases.chosen() == Some(s.id);
        a.studies.iter().filter(chosen).collect()
    }

    /// Reads all, and works out what is not known yet.
    ///
    /// Decision: that is done in `sync` only. On a part with blades it takes
    /// seconds; there the window has it done beside itself and says "counting...",
    /// as the Mesh dialog does, and OK does not wait for it.
    fn follow(&mut self, cx: &Cx) {
        self.read(cx, true);
        if self.shapes.open && !interrupt::stopped() {
            self.read(cx, false);
        }
    }

    /// `only_known`: what takes long is left open.
    fn read(&mut self, cx: &Cx, only_known: bool) {
        self.shapes.only_known = only_known;
        self.shapes.open = false;
        let Some(a) = cx.doc.analysis() else { return };
        // As it will be when OK has given the groups that take what they
        // find by themselves their faces.
        let own = cx.analysis.source.as_ref();
        let own = own.and_then(|s| taken_by_themselves(a, s));
        let a = own.as_ref().unwrap_or(a);
        self.cases.follow(cx, |_| true);
        self.format = cx.options.reading_format();
        let lang = cx.options.language;
        let sources = &cx.analysis;
        let chosen = self.chosen(a);
        let several = a.studies.len() > 1;
        // What goes into the chosen ones is computed first where it changed.
        let ids: Vec<ItemId> = chosen.iter().map(|s| s.id).collect();
        let ids = a.with_inputs(&ids);
        self.ready = computable(a, &ids, sources);
        // Those that only go into the chosen ones are of no use alone.
        if !chosen.iter().any(|s| self.ready.contains(&s.id)) {
            self.ready.clear();
        }
        // The note chosen is still chosen when others come before it.
        let marked = self.marked.and_then(|i| self.notes.get(i));
        let marked = marked.map(|n| n.0.clone());
        self.notes.clear();
        self.group_changed = sources.source.as_ref().is_some_and(|source| {
            let mut changes = changes(a, source).into_iter();
            let used = |c: &Change| chosen.iter().any(|s| groups_of(a, s).contains(&c.group));
            changes.any(|c| c.can_be_taken(a) && used(&c))
        });
        self.not_taken = (chosen.iter())
            .flat_map(|s| s.not_taken().map(|i| i.id))
            .collect();
        self.to_bond = (sources.source.iter())
            .flat_map(|source| {
                chosen
                    .iter()
                    .flat_map(move |s| told_first::to_bond(a, s, source))
            })
            .collect();
        self.to_bond.sort_unstable();
        self.to_bond.dedup();
        let f = self.format;
        let words = Words { lang, f: &f };
        let mut foretold = Vec::new();
        for study in &chosen {
            // What is computed before it in the same run is not missing.
            let ready = self.ready.contains(&study.id);
            let source = sources.source.as_ref();
            let cost = source.filter(|_| ready).map(|s| self.cost(cx, a, study, s));
            let open = matches!(cost, Some(None));
            let cost = cost.flatten().unwrap_or_default();
            foretold.extend(cost.foretold);
            let doubts = doubts::of(a, study, sources, words, &mut self.shapes, ready);
            self.shapes.open |= open;
            let told = cost.own.into_iter().map(|text| (text, None));
            let rows = told.chain(doubts.into_iter().map(|d| (d.text, d.mend)));
            self.notes.extend(rows.map(|(t, mend)| match several {
                true => (format!("{}: {t}", study.name), mend),
                false => (t, mend),
            }));
        }
        self.told = match self.shapes.open {
            true => Some(tr(lang, "ana_estimate_counting").to_owned()),
            false => told_before::together(&foretold, chosen.len(), &cx.options),
        };
        // What looked wrong when the connections were found.
        if is_structure(a) {
            let found = sources.doubts.iter().cloned();
            self.notes.extend(found.map(|t| (t, None)));
        }
        self.marked = marked.and_then(|m| self.notes.iter().position(|n| n.0 == m));
        let count = |all: &[&Study]| all.iter().filter(|s| self.ready.contains(&s.id)).count();
        self.status = match chosen.as_slice() {
            [one] => match status(a, one, sources) {
                now if now.waits() && self.ready.contains(&one.id) => now.text(lang),
                Status::Incomplete(_) => tr(lang, "ana_incomplete").to_owned(),
                now => {
                    let f = cx.options.reading_format();
                    status_text(a, one, sources, &now, lang, &f)
                }
            },
            all => {
                let ready = tr(lang, "ana_ready_of")
                    .replacen("{}", &count(all).to_string(), 1)
                    .replacen("{}", &all.len().to_string(), 1);
                // Why one failed comes before all that is only to be known.
                let failed = all.iter().filter_map(|s| match status(a, s, sources) {
                    now @ Status::Failed(_) => Some(format!("{}: {}", s.name, now.text(lang))),
                    _ => None,
                });
                let lines: Vec<String> = failed.chain([ready]).collect();
                lines.join("; ")
            }
        };
        let mesh = chosen.first().map(|s| a.mesh_of(s));
        let solid = mesh.and_then(|m| sources.source.as_ref()?.solid(m.body));
        self.size = mesh.zip(solid).map(|(m, s)| size_of(m, s));
    }
}

impl Command for Compute {
    fn id(&self) -> &'static str {
        "ana_compute"
    }

    fn prompt(&self) -> &'static str {
        if self.ready.is_empty() {
            "prompt_ana_incomplete"
        } else {
            "prompt_ana_compute"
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
        cx.doc.analysis().ok_or("err_ana_only")?;
        self.cases = Cases::of(cx, |_| true);
        self.all = true;
        if let Some(id) = cx.analysis.compute.take() {
            self.all = false;
            self.cases.choose(id);
        }
        self.of_all = tr(cx.options.language, "ana_all_cases").to_owned();
        self.read(cx, true);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.follow(cx);
    }

    fn acts_without_sync(&self) -> bool {
        true
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_all_field(self.all, &mut out);
        out.push(Field {
            key: "f_ana_status",
            value: FieldValue::Text,
        });
        if self.size.is_some() {
            out.push(Field {
                key: "f_ana_mesh_size",
                value: FieldValue::Text,
            });
        }
        if self.told.is_some() {
            out.push(Field {
                key: TOLD,
                value: FieldValue::Text,
            });
        }
        if !self.notes.is_empty() {
            out.push(Field {
                key: NOTES,
                value: FieldValue::List {
                    rows: self.notes.len(),
                    selected: self.marked,
                },
            });
        }
        let opens = |m: Mend| !m.is_as_thin();
        if self.notes.iter().any(|n| n.1.is_some_and(opens)) {
            out.push(Field {
                key: MEND,
                value: FieldValue::Button {
                    enabled: self.mend().is_some_and(opens),
                },
            });
        }
        out.push(Field {
            key: IN_LIST,
            value: FieldValue::Bool(self.in_list),
        });
        if !self.not_taken.is_empty() {
            out.push(Field {
                key: TAKE_OUT,
                value: FieldValue::Button { enabled: true },
            });
        }
        if !self.to_bond.is_empty() {
            out.push(Field {
                key: BOND,
                value: FieldValue::Button { enabled: true },
            });
        }
        if self.group_changed {
            out.push(Field {
                key: TAKE_FOUND,
                value: FieldValue::Button { enabled: true },
            });
        }
        if let Some(mend) = self.sheet() {
            out.push(Field {
                key: match mend {
                    Mend::AsThinBlow(_) => AS_THIN_BLOW,
                    _ => AS_THIN,
                },
                value: FieldValue::Button { enabled: true },
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (IN_LIST, FieldValue::Bool(on)) = (key, value) {
            self.in_list = on;
        }
    }

    /// Taking out and making a Thin Part study are an undo step of their own;
    /// the window opens again without them, or on the new study.
    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let mend = match key {
            MEND => self.mend().filter(|m| !m.is_as_thin()),
            AS_THIN => self.sheet().filter(|m| matches!(m, Mend::AsThin(_))),
            AS_THIN_BLOW => (self.sheet()).filter(|m| matches!(m, Mend::AsThinBlow(_))),
            _ => None,
        };
        if let Some(mend) = mend {
            // The window opened works on the study that was looked at.
            if !self.all {
                cx.analysis.current = self.cases.chosen();
            }
            mend.follow(cx)?;
            return Ok(Flow::Finish);
        }
        if key == TAKE_FOUND && self.group_changed {
            let a = cx.doc.analysis().ok_or("err_ana_only")?;
            let source = cx.analysis.source.as_ref().ok_or("err_ana_no_part")?;
            if let Some(next) = taken(a, source, |_| true) {
                super::analysis_setup::write(cx, next);
            }
            cx.analysis.compute = self.cases.chosen().filter(|_| !self.all);
            cx.follow_up = Some("ana_compute");
            return Ok(Flow::Finish);
        }
        if key == BOND && !self.to_bond.is_empty() {
            let a = cx.doc.analysis().ok_or("err_ana_only")?;
            let next = told_first::bonded(a, &self.to_bond);
            super::analysis_setup::write(cx, next);
            cx.analysis.compute = self.cases.chosen().filter(|_| !self.all);
            cx.follow_up = Some("ana_compute");
            return Ok(Flow::Finish);
        }
        if key != TAKE_OUT || self.not_taken.is_empty() {
            return Ok(Flow::Continue);
        }
        let mut next = cx.doc.analysis().ok_or("err_ana_only")?.clone();
        next.remove(&self.not_taken);
        super::analysis_setup::write(cx, next);
        cx.analysis.compute = self.cases.chosen().filter(|_| !self.all);
        cx.follow_up = Some("ana_compute");
        Ok(Flow::Finish)
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match (key, self.size) {
            ("f_ana_status", _) => self.status.clone(),
            (TOLD, _) => self.told.clone().unwrap_or_default(),
            ("f_ana_mesh_size", Some(size)) => self.format.result(Quantity::Length, size),
            _ => String::new(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == CASES {
            let mut rows = vec![text_row(self.of_all.clone())];
            rows.extend(self.cases.rows());
            return rows;
        }
        let notes = self.notes.iter().map(|n| n.0.clone());
        notes.map(text_row).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == NOTES {
            self.marked = row;
            return;
        }
        let (CASES, Some(row)) = (key, row) else {
            return;
        };
        self.marked = None;
        self.all = row == 0;
        self.cases.select(row.checked_sub(1));
        self.read(cx, true);
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(if self.ready.is_empty() {
            Err("err_ana_incomplete")
        } else {
            Ok(())
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        take_found(cx);
        if self.in_list && !self.ready.is_empty() {
            put_into_list(cx, &self.ready);
            return Ok(Flow::Finish);
        }
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        // Nothing changed since: a solution is shown as it is, unless its
        // fields are gone (the results file was not there).
        let old = |id: &&ItemId| {
            let study = a.study(**id);
            study.is_none_or(|s| current_fields(a, s, &cx.analysis).is_none())
        };
        let to_do: Vec<ItemId> = self.ready.iter().filter(old).copied().collect();
        if !to_do.is_empty() || self.ready.is_empty() {
            let done = compute(cx, &to_do);
            self.read(cx, true);
            let failed = done?;
            if !failed.is_empty() {
                cx.note = Some(("ana_note_failed", failed.join(", ")));
            }
            crate::analysis_report::by_itself(cx);
        }
        if !self.all {
            cx.analysis.current = self.cases.chosen();
        }
        // The study map shows what came out on its cards.
        if cx.analysis.page == Page::Study {
            cx.follow_up = Some("ana_results");
        }
        Ok(Flow::Finish)
    }
}
