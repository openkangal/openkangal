// SPDX-License-Identifier: AGPL-3.0-or-later
//! All Connections and Loads (docs/design/analysis-options.md, "One table"):
//! every connection, restraint and load in one table, filtered, marked and
//! changed together. The table holds nothing of its own: it changes a copy of
//! the analysis, and OK puts that in as one undo step.

use super::analysis_setup::{write, NO_ANALYSIS};
use super::analysis_values::{quantity_of, What};
use super::joining_values;
use crate::analysis::selection::fits;
use crate::analysis::{Analysis, Behaviour, Connection, ItemId, Support};
use crate::analysis_item_words as words;
use crate::analysis_session::item_of_support;
use crate::command::{
    Cell, Command, Cx, Field, FieldValue, Flow, Request, SelItem, Sheet, SheetRow,
};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const TABLE: &str = "f_ana_items";
const KIND: &str = "f_ana_items_kind";
const KINDS: &[&str] = &[
    "ana_items_all",
    "ana_items_connections",
    "ana_items_restraints",
    "ana_items_loads",
];
const FILTER: &str = "f_ana_items_filter";
const MARK: &str = "f_ana_mark_all";
/// What the marked rows do not agree about.
const UNLIKE: &str = "f_ana_items_unlike";
const COLUMNS: [&str; 8] = [
    "ana_items_name",
    "ana_items_mark",
    "ana_items_kind",
    "ana_items_study",
    "ana_items_bodies",
    "ana_items_faces",
    "ana_items_value",
    "ana_items_on",
];
const NAME_COLUMN: usize = 0;
const MARK_COLUMN: usize = 1;
const ON_COLUMN: usize = 7;
const FRICTION: &str = "f_ana_friction";
const PRELOAD: &str = "f_ana_preload";
const REACH: &str = "f_ana_reach";

/// What a row stands for.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Own {
    Joining(Behaviour, Option<f64>),
    Condition(What),
}

impl Own {
    /// The filter it belongs to, a row of [`KINDS`].
    fn group(self) -> usize {
        match self {
            Own::Joining(..) => 1,
            Own::Condition(What::Restraint(_)) => 2,
            Own::Condition(_) => 3,
        }
    }

    /// Have both the same rows of values?
    fn is_like(self, other: Own) -> bool {
        match (self, other) {
            (Own::Joining(a, _), Own::Joining(b, _)) => a.index() == b.index(),
            (Own::Condition(a), Own::Condition(b)) => a.base() == b.base(),
            _ => false,
        }
    }

    fn rows(self, on: &[Support]) -> Vec<Field> {
        let (behaviour, reach) = match self {
            Own::Condition(what) if what.has_values() => return what.rows(on),
            Own::Condition(_) => return Vec::new(),
            Own::Joining(behaviour, reach) => (behaviour, reach),
        };
        let row = |key, v| Field {
            key,
            value: FieldValue::Number(v),
        };
        let mut out = match behaviour {
            Behaviour::Friction(mu) => vec![row(FRICTION, mu)],
            Behaviour::Bolt(b) => vec![row(PRELOAD, b.preload.unwrap_or(0.0))],
            _ => Vec::new(),
        };
        out.extend(joining_values::rows(&behaviour));
        if behaviour.is_contact() {
            out.push(Field {
                key: REACH,
                value: FieldValue::Length(reach.unwrap_or(0.0)),
            });
        }
        out
    }

    fn set(&mut self, key: &str, value: FieldValue) {
        let (behaviour, reach) = match self {
            Own::Condition(what) => return what.set(key, value),
            Own::Joining(behaviour, reach) => (behaviour, reach),
        };
        match (key, value, &mut *behaviour) {
            (FRICTION, FieldValue::Number(v), Behaviour::Friction(mu)) if v >= 0.0 => *mu = v,
            (PRELOAD, FieldValue::Number(v), Behaviour::Bolt(b)) if v >= 0.0 => {
                b.preload = (v > 0.0).then_some(v);
            }
            (REACH, FieldValue::Length(v), _) if v >= 0.0 => *reach = (v > 0.0).then_some(v),
            (key, value, behaviour) => {
                joining_values::set(behaviour, key, &value);
            }
        }
    }
}

struct Row {
    id: ItemId,
    name: String,
    own: Own,
    study: String,
    bodies: String,
    on: Vec<Support>,
    value: String,
    in_use: bool,
}

#[derive(Default)]
pub struct AllItems {
    draft: Option<Analysis>,
    rows: Vec<Row>,
    marked: Vec<ItemId>,
    last: Option<usize>,
    kind: usize,
    filter: String,
    lang: Lang,
    format: NumberFormat,
}

fn on_connection(a: &Analysis, c: &Connection) -> Vec<Support> {
    let mut out = a.faces_of_side(&c.first);
    out.extend(a.faces_of_side(&c.second));
    out
}

impl AllItems {
    fn kind_of(&self, own: Own) -> String {
        match own {
            Own::Joining(b, _) => tr(self.lang, b.said()).to_owned(),
            Own::Condition(what) => what.base().to_owned(),
        }
    }

    /// The rows of the draft that the filters let through.
    fn read(&mut self, cx: &Cx) {
        self.lang = cx.options.language;
        self.format = cx.options.reading_format();
        let Some(a) = &self.draft else { return };
        let bodies = |on: &[Support]| {
            let source = cx.analysis.source.as_ref();
            let name = |s: &Support| match a.body_shown(s.shown()) {
                Some(b) => b.name.clone(),
                None => source.map_or_else(String::new, |x| x.name(s.shown())),
            };
            let mut names: Vec<String> = on.iter().map(name).collect();
            names.sort();
            names.dedup();
            names.join(", ")
        };
        let mut all = Vec::new();
        for c in &a.connections {
            let on = on_connection(a, c);
            let gap = c
                .measured
                .as_ref()
                .map(|m| self.format.result(Quantity::Length, m.gap[0]));
            all.push(Row {
                id: c.id,
                name: c.name.clone(),
                own: Own::Joining(c.behaviour, c.reach),
                study: String::new(),
                bodies: bodies(&on),
                value: match (c.behaviour, gap) {
                    (Behaviour::Bolt(b), _) => self
                        .format
                        .result(Quantity::Force, b.preload.unwrap_or(0.0)),
                    (Behaviour::Friction(mu), _) => self.format.result_number(Quantity::Real, mu),
                    (_, Some(gap)) => tr(self.lang, "ana_items_gap").replacen("{}", &gap, 1),
                    _ => String::new(),
                },
                on,
                in_use: c.on,
            });
        }
        for study in &a.studies {
            let held = [(&study.restraints, true), (&study.off.restraints, false)];
            let held = held
                .into_iter()
                .flat_map(|(l, on)| l.iter().map(move |i| (i, on)));
            let held = held.map(|(i, on)| {
                let words = words::restraint(self.lang, &i.what, &self.format);
                (i.supported(), What::Restraint(i.what), words, on)
            });
            let loads = [(&study.loads, true), (&study.off.loads, false)];
            let loads = loads
                .into_iter()
                .flat_map(|(l, on)| l.iter().map(move |i| (i, on)));
            let loads = loads.map(|(i, on)| {
                let words = words::load_item(self.lang, i, &self.format);
                (i.supported(), What::Load(i.what), words, on)
            });
            for (i, what, value, in_use) in held.chain(loads) {
                let on = a.with_groups(i.supports, i.groups);
                all.push(Row {
                    id: i.id,
                    name: i.name.to_owned(),
                    own: Own::Condition(what),
                    study: study.name.clone(),
                    bodies: bodies(&on),
                    on,
                    value,
                    in_use,
                });
            }
        }
        // A group of faces lets through what stands on one of them.
        let typed = self.filter.trim();
        let group = a.groups.iter().find(|g| g.name.eq_ignore_ascii_case(typed));
        let pattern = match typed.contains('*') {
            true => typed.to_owned(),
            false => format!("*{typed}*"),
        };
        all.retain(|r| {
            let named = || {
                let kind = self.kind_of(r.own);
                [&r.name, &kind, &r.study, &r.bodies]
                    .iter()
                    .any(|t| fits(&pattern, t))
            };
            let through = match group {
                Some(g) => r.on.iter().any(|s| g.faces().any(|f| f.is_same(s))),
                None => named(),
            };
            through && (self.kind == 0 || r.own.group() == self.kind)
        });
        // What is not seen is not changed.
        self.marked.retain(|m| all.iter().any(|r| r.id == *m));
        self.last = self.last.filter(|l| *l < all.len());
        self.rows = all;
    }

    fn marked(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| self.marked.contains(&r.id))
    }

    /// The marked rows with values when all of them are of one kind.
    fn alike(&self) -> Vec<&Row> {
        let all: Vec<&Row> = self.marked().collect();
        match all.first() {
            Some(first) if all.iter().all(|r| r.own.is_like(first.own)) => all,
            _ => Vec::new(),
        }
    }

    /// The rows of values the marked ones share, those of the first.
    fn values(&self) -> Vec<Field> {
        let alike = self.alike();
        let mut out = alike.first().map_or_else(Vec::new, |r| r.own.rows(&r.on));
        for r in alike.iter().skip(1) {
            let own = r.own.rows(&r.on);
            out.retain(|f| own.iter().any(|o| o.key == f.key));
        }
        out.retain(|f| !matches!(f.value, FieldValue::Info(_) | FieldValue::Button { .. }));
        out
    }

    /// The names of the rows of values that differ between the marked ones.
    fn unlike(&self) -> Vec<&'static str> {
        let alike = self.alike();
        let values = self.values().into_iter();
        let differs = |f: &Field| {
            let of = |r: &&Row| {
                let own = r.own.rows(&r.on);
                own.iter().any(|o| o.key == f.key && o.value != f.value)
            };
            alike.iter().any(of)
        };
        values
            .filter(differs)
            .map(|f| tr(self.lang, f.key))
            .collect()
    }

    fn change(&mut self, cx: &Cx, f: impl Fn(&mut Own)) {
        let own: Vec<(ItemId, Own)> = (self.alike().iter()).map(|r| (r.id, r.own)).collect();
        let Some(a) = &mut self.draft else { return };
        for (id, mut own) in own {
            f(&mut own);
            match own {
                Own::Joining(behaviour, reach) => {
                    if let Some(c) = a.connections.iter_mut().find(|c| c.id == id) {
                        (c.behaviour, c.reach) = (behaviour, reach);
                    }
                }
                Own::Condition(What::Restraint(new)) => {
                    let lists = a.studies.iter_mut();
                    let mut all =
                        lists.flat_map(|s| s.restraints.iter_mut().chain(&mut s.off.restraints));
                    if let Some(i) = all.find(|i| i.id == id) {
                        i.what = new;
                    }
                }
                Own::Condition(What::Load(new)) => {
                    let lists = a.studies.iter_mut();
                    let mut all = lists.flat_map(|s| s.loads.iter_mut().chain(&mut s.off.loads));
                    if let Some(i) = all.find(|i| i.id == id) {
                        i.what = new;
                    }
                }
                Own::Condition(What::Size(_)) => {}
            }
        }
        self.read(cx);
    }

    /// Uses the marked rows, or `id` when it is none of them, or not.
    fn use_them(&mut self, id: ItemId, on: bool) {
        let ids = match self.marked.contains(&id) {
            true => self.marked.clone(),
            false => vec![id],
        };
        let Some(a) = &mut self.draft else { return };
        for c in a.connections.iter_mut().filter(|c| ids.contains(&c.id)) {
            c.on = on;
        }
        a.switch(&ids, on);
    }

    fn rename(&mut self, id: ItemId, name: &str) -> Result<(), &'static str> {
        let a = self.draft.as_mut().ok_or(NO_ANALYSIS)?;
        let taken = a.connections.iter().any(|c| c.id != id && c.name == name)
            || (a.studies.iter()).any(|s| s.with_off().any(|i| i.id != id && i.name == name));
        if name.is_empty() || taken {
            return Err("err_ana_item_name");
        }
        for c in a.connections.iter_mut().filter(|c| c.id == id) {
            name.clone_into(&mut c.name);
        }
        for s in &mut a.studies {
            let held = s.restraints.iter_mut().chain(&mut s.off.restraints);
            for i in held.filter(|i| i.id == id) {
                name.clone_into(&mut i.name);
            }
            let loads = s.loads.iter_mut().chain(&mut s.off.loads);
            for i in loads.filter(|i| i.id == id) {
                name.clone_into(&mut i.name);
            }
        }
        Ok(())
    }

    fn toggle(&mut self, row: usize) {
        let Some(id) = self.rows.get(row).map(|r| r.id) else {
            return;
        };
        self.last = Some(row);
        match self.marked.iter().position(|m| *m == id) {
            Some(i) => {
                self.marked.remove(i);
            }
            None => self.marked.push(id),
        }
    }
}

impl Command for AllItems {
    fn id(&self) -> &'static str {
        "ana_all_items"
    }

    fn prompt(&self) -> &'static str {
        match self.marked.is_empty() {
            true => "prompt_ana_items",
            false => "prompt_ana_items_set",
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
        self.draft = Some(cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone());
        self.marked = std::mem::take(&mut cx.analysis.edit_all);
        self.read(cx);
        match self.rows.is_empty() {
            true => Err("err_ana_no_items"),
            false => Ok(Flow::Continue),
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        push(
            KIND,
            FieldValue::Choice {
                options: KINDS,
                selected: self.kind,
            },
        );
        push(FILTER, FieldValue::Edit);
        push(
            TABLE,
            FieldValue::Table {
                rows: self.rows.len(),
                selected: self.last,
            },
        );
        push(
            MARK,
            FieldValue::Button {
                enabled: !self.rows.is_empty(),
            },
        );
        if !self.unlike().is_empty() {
            push(UNLIKE, FieldValue::Text);
        }
        out.extend(self.values());
        out
    }

    fn sheet(&self, key: &str) -> Sheet {
        if key != TABLE {
            return Sheet::default();
        }
        let yes_no = ["ana_yes", "ana_no"].map(|k| tr(self.lang, k));
        let row = |r: &Row| {
            let marked = self.marked.contains(&r.id);
            SheetRow::of(vec![
                Cell::typed(r.name.clone(), true),
                Cell::chosen(yes_no[usize::from(!marked)], yes_no, true),
                Cell::text(self.kind_of(r.own)),
                Cell::text(r.study.clone()),
                Cell::text(r.bodies.clone()),
                Cell::text(r.on.len().to_string()),
                Cell::text(r.value.clone()),
                Cell::chosen(yes_no[usize::from(!r.in_use)], yes_no, true),
            ])
        };
        Sheet {
            columns: COLUMNS.map(|c| tr(self.lang, c).to_owned()).to_vec(),
            rows: self.rows.iter().map(row).collect(),
        }
    }

    fn field_quantity(&self, key: &str) -> Option<Quantity> {
        match key {
            PRELOAD => Some(Quantity::Force),
            _ => joining_values::quantity(key).or_else(|| quantity_of(key)),
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            FILTER => self.filter.clone(),
            UNLIKE => self.unlike().join(", "),
            _ => String::new(),
        }
    }

    fn live_text(&self, key: &str) -> bool {
        key == FILTER
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == FILTER {
            text.clone_into(&mut self.filter);
            self.read(cx);
            return Ok(());
        }
        Ok(())
    }

    // The session looks the cell up and asks here; `set_text` never gets one.
    fn set_cell(
        &mut self,
        cx: &mut Cx,
        key: &str,
        (row, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        if key != TABLE {
            return Ok(());
        }
        let Some(id) = self.rows.get(row).map(|r| r.id) else {
            return Err("err_ana_item_cell");
        };
        let text = text.trim();
        let on = match text {
            t if t.eq_ignore_ascii_case(tr(self.lang, "ana_yes")) => Some(true),
            t if t.eq_ignore_ascii_case(tr(self.lang, "ana_no")) => Some(false),
            _ => None,
        };
        match column {
            NAME_COLUMN => self.rename(id, text)?,
            MARK_COLUMN => {
                let on = on.ok_or("err_ana_yes_no")?;
                if self.marked.contains(&id) != on {
                    self.toggle(row);
                }
            }
            ON_COLUMN => self.use_them(id, on.ok_or("err_ana_yes_no")?),
            _ => return Err("err_ana_item_cell"),
        }
        self.read(cx);
        Ok(())
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if let (TABLE, Some(row)) = (key, row) {
            self.toggle(row);
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let (KIND, FieldValue::Choice { selected, .. }) = (key, value) {
            self.kind = selected.min(KINDS.len() - 1);
            return self.read(cx);
        }
        // Only what all of them have.
        if self.values().iter().any(|f| f.key == key) {
            self.change(cx, |own| own.set(key, value));
        }
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == MARK {
            self.marked = match self.marked.len() == self.rows.len() {
                true => Vec::new(),
                false => self.rows.iter().map(|r| r.id).collect(),
            };
        }
        Ok(Flow::Continue)
    }

    /// The faces of the marked rows.
    fn held(&self) -> Vec<SelItem> {
        self.marked()
            .flat_map(|r| r.on.iter().map(item_of_support))
            .collect()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.draft.as_ref().map(|_| ()).ok_or(NO_ANALYSIS))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let next = self.draft.clone().ok_or(NO_ANALYSIS)?;
        let bad = |c: &Connection| joining_values::bad(&c.behaviour);
        if let Some(why) = next.connections.iter().find_map(bad) {
            return Err(why);
        }
        write(cx, next);
        Ok(Flow::Finish)
    }
}
