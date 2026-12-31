// SPDX-License-Identifier: AGPL-3.0-or-later
//! Load Steps (docs/design/nonlinear-case.md, "Steps"): the table of a
//! nonlinear case. A row for each step; under it what the study can change, the
//! loads, the bolts and the restraints that move, and what can come and go, the
//! bodies, the joined faces and the restraints, each with what the chosen step
//! does with it.

use super::analysis_cases::{text_row, Cases, KEY as CASES};
use super::analysis_setup::{write, NO_ANALYSIS};
use crate::analysis::{
    asks_for_motion, Analysis, ItemId, LoadStep, StepCell, StepChange, Study, StudyKind, Way,
    MOST_KEPT, MOST_STEPS,
};
use crate::command::{number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Request};
use crate::i18n::{tr, Lang};

const STEPS: &str = "f_ana_load_steps";
const NAME: &str = "f_ana_step_name";
const HOURS: &str = "f_ana_step_hours";
const KEPT: &str = "f_ana_step_kept";
const ITEMS: &str = "f_ana_step_items";
const CHANGES: &str = "f_ana_step_changes";
const TIMES: &str = "f_ana_step_times";
const THERE: &str = "f_ana_step_there";
const OWN_WARMTH: &str = "f_ana_step_own_warmth";
const FREE_AT: &str = "f_ana_step_free_at";
const ADD: &str = "f_ana_step_add";
const REMOVE: &str = "f_ana_step_remove";
const EARLIER: &str = "f_ana_step_earlier";

/// The temperature a body comes with when nothing else is said, °C.
const WARM: f64 = 20.0;

/// What a step can change.
#[derive(Clone, Copy, Debug, PartialEq)]
enum What {
    /// A load or a bolt, or what other studies load it with.
    Item(ItemId),
    /// The displacements the restraints ask for.
    Moved,
    /// A body, which can come with a temperature of its own, or a connection
    /// or restraint: it comes and goes.
    There { item: ItemId, body: bool },
}

/// The name of an item; the last two have none of their own.
enum Called {
    Own(String),
    Text(&'static str),
}

#[derive(Default)]
pub struct LoadSteps {
    cases: Cases,
    steps: Vec<LoadStep>,
    row: usize,
    items: Vec<(What, Called)>,
    item: usize,
}

fn fits(s: &Study) -> bool {
    matches!(s.kind, StudyKind::Nonlinear(_))
}

fn number_after(steps: &[LoadStep]) -> String {
    let free = |n: &usize| {
        let name = format!("Step.{n}");
        !steps.iter().any(|s| s.name == name)
    };
    let n = (1..).find(free).unwrap_or(1);
    format!("Step.{n}")
}

/// What `study` has that a step can change.
fn items(cx: &Cx, a: &Analysis, study: &Study) -> Vec<(What, Called)> {
    let own = |id, name: &str| (What::Item(id), Called::Own(name.to_owned()));
    let loads = study.acting_loads().map(|l| own(l.id, &l.name));
    let bolts = a.bolts_tightened().map(|(id, name)| own(id, name));
    let mut out: Vec<_> = loads.chain(bolts).collect();
    let brought = cx.analysis.brought.get(&study.id);
    if !study.inputs.is_empty() || brought.is_some_and(|b| !b.is_empty()) {
        let given = What::Item(StepCell::GIVEN);
        out.push((given, Called::Text("ana_step_given")));
    }
    if asks_for_motion(study) {
        out.push((What::Moved, Called::Text("ana_step_moved")));
    }
    let there = |item, name: &str, body| {
        let what = What::There { item, body };
        (what, Called::Own(name.to_owned()))
    };
    let bodies = a.bodies.iter().filter(|b| b.on);
    if bodies.clone().count() > 1 {
        out.extend(bodies.map(|b| there(b.id, &b.name, true)));
    }
    out.extend(a.pairs_of_faces().map(|(id, name)| there(id, name, false)));
    // What holds from a point stays.
    let held = study.restraints.iter().filter(|r| !r.what.is_of_point());
    out.extend(held.map(|r| there(r.id, &r.name, false)));
    out
}

/// What a step does with something that comes and goes, for its row.
fn there_text(change: StepChange, lang: Lang) -> String {
    let said = tr(
        lang,
        if change.there {
            "ana_step_comes"
        } else {
            "ana_step_goes"
        },
    );
    match change.free_at {
        Some(t) => format!("{said}, {} \u{b0}C", number_text(t, 4)),
        None => said.to_owned(),
    }
}

fn value(step: &LoadStep, what: What) -> Option<f64> {
    match what {
        What::Item(id) => step.times(id),
        What::Moved => step.moved,
        What::There { .. } => None,
    }
}

impl LoadSteps {
    /// Takes over the chosen study as it is.
    fn load(&mut self, cx: &Cx) {
        let a = cx.doc.analysis();
        let study = a.and_then(|a| a.study(self.cases.chosen()?));
        let Some((a, study)) = a.zip(study) else {
            return;
        };
        self.steps = study.steps.clone();
        self.items = items(cx, a, study);
        (self.row, self.item) = (0, 0);
        if self.steps.is_empty() {
            // The first step loads it whole, as the case does without steps.
            let mut first = LoadStep::new(number_after(&[]));
            for (what, _) in &self.items {
                match what {
                    What::Item(id) if a.connection(*id).is_none() => first.set(*id, Some(1.0)),
                    What::Item(_) | What::There { .. } => {}
                    What::Moved => first.moved = Some(1.0),
                }
            }
            self.steps.push(first);
        }
    }

    /// Where `what` stands when the chosen step begins.
    fn before(&self, what: What) -> Option<f64> {
        let earlier = self.steps[..self.row.min(self.steps.len())].iter().rev();
        earlier.into_iter().find_map(|s| value(s, what))
    }

    fn change(&mut self, times: Option<f64>) {
        let what = self.items.get(self.item).map(|i| i.0);
        if let (Some(step), Some(what)) = (self.steps.get_mut(self.row), what) {
            match what {
                What::Item(id) => step.set(id, times),
                What::Moved => step.moved = times,
                What::There { .. } => {}
            }
        }
    }

    /// The chosen item when it is one that comes and goes, and what the chosen
    /// step does with it.
    fn coming(&self) -> Option<(ItemId, bool, Option<StepChange>)> {
        let What::There { item, body } = self.items.get(self.item)?.0 else {
            return None;
        };
        Some((item, body, self.steps.get(self.row)?.change(item)))
    }

    /// Is `item` there when the chosen step begins? `None`: no step before says.
    fn was_there(&self, item: ItemId) -> Option<bool> {
        let earlier = self.steps[..self.row.min(self.steps.len())].iter().rev();
        earlier
            .into_iter()
            .find_map(|s| Some(s.change(item)?.there))
    }

    fn set_coming(&mut self, key: &str, value: &FieldValue) {
        let Some((item, body, known)) = self.coming() else {
            return;
        };
        let was = self.was_there(item);
        let next = match (key, value, known) {
            // Something new in the table comes when it is a body, else it goes.
            (CHANGES, FieldValue::Bool(true), _) => Some(StepChange {
                item,
                there: !was.unwrap_or(!body),
                free_at: None,
            }),
            (CHANGES, FieldValue::Bool(false), _) => None,
            (THERE, FieldValue::Bool(there), Some(c)) => Some(StepChange {
                there: *there,
                free_at: c.free_at.filter(|_| *there),
                ..c
            }),
            (OWN_WARMTH, FieldValue::Bool(own), Some(c)) if body && c.there => Some(StepChange {
                free_at: own.then_some(WARM),
                ..c
            }),
            (FREE_AT, FieldValue::Number(t), Some(c)) if c.free_at.is_some() && *t > -273.15 => {
                Some(StepChange {
                    free_at: Some(*t),
                    ..c
                })
            }
            _ => return,
        };
        if let Some(step) = self.steps.get_mut(self.row) {
            step.set_change(item, next);
        }
    }

    /// The rows of the chosen item when it comes or goes.
    fn coming_fields(&self, out: &mut Vec<Field>) {
        let Some((_, body, change)) = self.coming() else {
            return;
        };
        let mut push = |key, value| out.push(Field { key, value });
        push(CHANGES, FieldValue::Bool(change.is_some()));
        let Some(change) = change else { return };
        push(THERE, FieldValue::Bool(change.there));
        if body && change.there {
            push(OWN_WARMTH, FieldValue::Bool(change.free_at.is_some()));
            if let Some(t) = change.free_at {
                push(FREE_AT, FieldValue::Number(t));
            }
        }
    }

    fn called(&self, i: usize, lang: Lang) -> String {
        match &self.items[i].1 {
            Called::Own(name) => name.clone(),
            Called::Text(key) => tr(lang, key).to_owned(),
        }
    }

    /// The chosen item in the chosen step.
    fn cell(&self) -> Option<(What, Option<f64>)> {
        let what = self.items.get(self.item)?.0;
        Some((what, value(self.steps.get(self.row)?, what)))
    }
}

impl Command for LoadSteps {
    fn id(&self) -> &'static str {
        "ana_load_steps"
    }

    fn prompt(&self) -> &'static str {
        "prompt_ana_load_steps"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.analysis().ok_or(NO_ANALYSIS)?;
        self.cases = Cases::of(cx, fits);
        if self.cases.is_empty() {
            return Err("err_ana_no_nonlinear");
        }
        self.load(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        self.cases.push_field(&mut out);
        let mut push = |key, value| out.push(Field { key, value });
        let list = |rows, row| FieldValue::List {
            rows,
            selected: (row < rows).then_some(row),
        };
        push(STEPS, list(self.steps.len(), self.row));
        let button = |enabled| FieldValue::Button { enabled };
        push(ADD, button(self.steps.len() < MOST_STEPS));
        push(REMOVE, button(!self.steps.is_empty()));
        push(EARLIER, button(self.row > 0));
        let Some(step) = self.steps.get(self.row) else {
            return out;
        };
        push(NAME, FieldValue::Edit);
        push(HOURS, FieldValue::Number(step.hours));
        let (value, min, max) = (step.kept.into(), 1, MOST_KEPT.into());
        push(KEPT, FieldValue::Integer { value, min, max });
        if self.items.is_empty() {
            push("f_ana_note", FieldValue::Info("ana_note_nothing_to_step"));
            return out;
        }
        push(ITEMS, list(self.items.len(), self.item));
        if self.coming().is_some() {
            self.coming_fields(&mut out);
        } else if let Some((_, times)) = self.cell() {
            let mut push = |key, value| out.push(Field { key, value });
            push(CHANGES, FieldValue::Bool(times.is_some()));
            if let Some(times) = times {
                push(TIMES, FieldValue::Number(times));
            }
        }
        out
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        let heads = match key {
            STEPS => ["ana_axis_step", "ana_step_changes"],
            ITEMS => ["ana_rep_name", "ana_step_to"],
            _ => return Vec::new(),
        };
        heads.map(|key| tr(lang, key).to_owned()).into()
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let lang = Lang::En;
        match key {
            CASES => self.cases.rows(),
            STEPS => {
                let changed = |s: &LoadStep| {
                    let all = 0..self.items.len();
                    let of = all.filter_map(|i| {
                        if let What::There { item, .. } = self.items[i].0 {
                            let sign = if s.change(item)?.there {
                                "+"
                            } else {
                                "\u{2212}"
                            };
                            return Some(format!("{sign} {}", self.called(i, lang)));
                        }
                        let times = value(s, self.items[i].0)?;
                        Some(format!(
                            "{} \u{d7} {}",
                            number_text(times, 4),
                            self.called(i, lang)
                        ))
                    });
                    of.collect::<Vec<_>>().join(", ")
                };
                let row = |s: &LoadStep| text_row(format!("{}\t{}", s.name, changed(s)));
                self.steps.iter().map(row).collect()
            }
            ITEMS => {
                let Some(step) = self.steps.get(self.row) else {
                    return Vec::new();
                };
                let row = |i: usize| {
                    let what = self.items[i].0;
                    if let What::There { item, .. } = what {
                        let same = || tr(lang, "ana_step_same").to_owned();
                        let to = (step.change(item)).map_or_else(same, |c| there_text(c, lang));
                        return text_row(format!("{}\t{to}", self.called(i, lang)));
                    }
                    let to = match (value(step, what), self.before(what)) {
                        (Some(v), _) => number_text(v, 4),
                        (None, Some(v)) => {
                            format!("{} ({})", tr(lang, "ana_step_same"), number_text(v, 4))
                        }
                        (None, None) => tr(lang, "ana_step_same").to_owned(),
                    };
                    text_row(format!("{}\t{to}", self.called(i, lang)))
                };
                (0..self.items.len()).map(row).collect()
            }
            _ => Vec::new(),
        }
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        match (key, row) {
            (CASES, row) => {
                let before = self.cases.chosen();
                self.cases.select(row);
                if self.cases.chosen() != before {
                    self.load(cx);
                }
            }
            (STEPS, Some(row)) if row < self.steps.len() => self.row = row,
            (ITEMS, Some(row)) if row < self.items.len() => self.item = row,
            _ => {}
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.coming().is_some() && [CHANGES, THERE, OWN_WARMTH, FREE_AT].contains(&key) {
            self.set_coming(key, &value);
            return;
        }
        match (key, value) {
            (CHANGES, FieldValue::Bool(on)) => {
                let what = self.items.get(self.item).map(|i| i.0);
                let from = what.and_then(|w| self.before(w)).unwrap_or(1.0);
                self.change(on.then_some(from));
            }
            (TIMES, FieldValue::Number(v)) if v.is_finite() => self.change(Some(v)),
            (HOURS, FieldValue::Number(v)) if v.is_finite() && v >= 0.0 => {
                if let Some(step) = self.steps.get_mut(self.row) {
                    step.hours = v;
                }
            }
            (KEPT, FieldValue::Integer { value, .. }) => {
                if let Some(step) = self.steps.get_mut(self.row) {
                    step.kept = value.clamp(1, MOST_KEPT.into()) as u32;
                }
            }
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match (key, self.steps.get(self.row)) {
            (NAME, Some(step)) => step.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        let text = text.trim();
        if key != NAME {
            return Ok(());
        }
        if text.is_empty() {
            return Err("err_ana_step_name");
        }
        if let Some(step) = self.steps.get_mut(self.row) {
            text.clone_into(&mut step.name);
        }
        Ok(())
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            ADD if self.steps.len() < MOST_STEPS => {
                let step = LoadStep::new(number_after(&self.steps));
                let at = (self.row + 1).min(self.steps.len());
                self.steps.insert(at, step);
                self.row = at;
            }
            REMOVE if self.row < self.steps.len() => {
                self.steps.remove(self.row);
                self.row = self.row.min(self.steps.len().saturating_sub(1));
            }
            EARLIER if self.row > 0 && self.row < self.steps.len() => {
                self.steps.swap(self.row, self.row - 1);
                self.row -= 1;
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.cases.chosen().ok_or("err_ana_no_nonlinear")?;
        let mut next = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        if let Some(study) = next.study_mut(id) {
            study.steps = std::mem::take(&mut self.steps);
            let none = study.steps.is_empty();
            if let StudyKind::Nonlinear(l) = &mut study.kind {
                match (none, l.way) {
                    // Without steps it goes up again, as a new case does.
                    (true, Way::Steps) => l.way = Way::Up,
                    (true, _) => {}
                    (false, _) => l.go_by_steps(),
                }
            }
        }
        write(cx, next);
        cx.analysis.current = Some(id);
        Ok(Flow::Finish)
    }
}
