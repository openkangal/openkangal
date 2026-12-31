// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks a product keeps (docs/design/clash.md, "Kept results"): the
//! window works on copies of them and writes them all with OK.

use super::{ClashCommand, WORDS};
use crate::clash::rules::{Action, Among, Rule, Words};
use crate::clash::{state_of, Change, KeptCheck, KeptConflict, Seen, NEW_CHECK};
use crate::command::{Cell, Cx, Sheet, SheetRow};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::kept_cuts::free_name;
use crate::product::{component_of, is_root_item, root_item, view_id, ComponentId};
use crate::units::{NumberFormat, Quantity};

/// What a rule can do, as in [`Action`].
const ACTIONS: [&str; 3] = [
    "clash_rule_leave_out",
    "clash_rule_clearance",
    "clash_rule_fit",
];
/// What a new clearance or fit starts with, mm.
const CLEARANCE: f64 = 1.0;
const FIT: f64 = 0.1;

pub(super) fn words(lang: Lang) -> Words<'static> {
    Words {
        any: tr(lang, WORDS[0]),
        standard: tr(lang, WORDS[1]),
        same: tr(lang, WORDS[2]),
        gone: tr(lang, WORDS[3]),
    }
}

impl ClashCommand {
    /// The check in the window as it is kept.
    fn check(&self, cx: &Cx) -> KeptCheck {
        let parts = &cx.constraints.parts;
        let (one, two) = self.scope.selections();
        let chosen = |on: bool, f: Option<FeatureId>| {
            f.filter(|f| on && !is_root_item(*f)).map(component_of)
        };
        let results = self.results.as_deref().unwrap_or_default();
        // What is gone was told once.
        let there = results.iter().filter(|c| c.change != Some(Change::Gone));
        KeptCheck {
            id: self.kept.get(self.at).map_or(NEW_CHECK, |k| k.id),
            name: self.name.clone(),
            scope: self.scope,
            one: chosen(one, self.one),
            two: chosen(two, self.two),
            rules: self.rules.clone(),
            as_drawn: self.as_drawn,
            without_hidden: self.without_hidden,
            made_of: self.made_of.clone(),
            clearance: self.options().clearance,
            conflicts: there.map(|c| KeptConflict::of(c, parts)).collect(),
            not_checked: self.absent.list(),
        }
    }

    /// Puts the check in the window among the kept ones. One nothing was done
    /// with is none.
    pub(super) fn put(&mut self, cx: &Cx) {
        let check = self.check(cx);
        match self.kept.get_mut(self.at) {
            Some(old) => *old = check,
            None if self.results.is_some() || !self.rules.is_empty() => self.kept.push(check),
            None => {}
        }
    }

    /// A new check, set as the one before it but for its name and rules.
    pub(super) fn begin_check(&mut self) {
        self.at = self.kept.len();
        self.name = free_name("Check", self.kept.iter().map(|k| k.name.as_str()));
        self.rules.clear();
        self.rule = None;
        self.made_of.clear();
        self.results = None;
        (self.taken, self.in_threads, self.pairs) = (Vec::new(), 0, 0);
        (self.old, self.stale) = (false, false);
        self.chosen = None;
        self.preview = None;
    }

    /// Shows kept check `at`: the pairs whose parts are still there.
    pub(super) fn take_up(&mut self, cx: &Cx, at: usize) {
        let Some(kept) = self.kept.get(at).cloned() else {
            return;
        };
        self.begin_check();
        self.at = at;
        let feature = |on: bool, c: Option<ComponentId>| {
            on.then(|| c.map_or_else(root_item, |c| view_id(c, 0)))
        };
        let (one, two) = kept.scope.selections();
        (self.one, self.two) = (feature(one, kept.one), feature(two, kept.two));
        self.name = kept.name;
        self.scope = kept.scope;
        self.kind = usize::from(kept.clearance.is_some());
        self.clearance = kept.clearance.unwrap_or(self.clearance);
        self.rules = kept.rules;
        self.as_drawn = kept.as_drawn;
        self.without_hidden = kept.without_hidden;
        // Only a check of an older version has no mark of what it saw.
        if kept.made_of.is_empty() && !self.name.is_empty() && kept.conflicts.is_empty() {
            return;
        }
        let parts = &cx.constraints.parts;
        let conflicts = kept.conflicts.iter().filter_map(|k| k.found(parts));
        self.results = Some(conflicts.collect());
        self.absent = super::AbsentRows::kept(&kept.not_checked);
        self.stale = !kept.made_of.is_empty() && kept.made_of != state_of(&Seen::of(cx));
        self.made_of = kept.made_of;
        self.old = true;
    }

    /// The rules as a table: the two sides, what is done, how much, and how
    /// many pairs each took.
    pub(super) fn rules_table(&self, cx: &Cx) -> Sheet {
        let lang = self.lang;
        let format = cx.options.number_format();
        let words = words(lang);
        let Some(p) = cx.doc.product() else {
            return Sheet::default();
        };
        let line = |(i, r): (usize, &Rule)| {
            let (action, much) = match r.action {
                Action::LeaveOut => (0, None),
                Action::Clearance(c) => (1, Some(c)),
                Action::Fit(c) => (2, Some(c)),
            };
            let size = much.map_or_else(String::new, |v| format.number(Quantity::Length, v));
            // Before a check nothing is known of it.
            let taken = self.taken.get(i).map_or_else(String::new, usize::to_string);
            let sides = [words.any, words.standard];
            SheetRow::of(vec![
                Cell::chosen(r.a.words(p, &words), sides, true),
                Cell::chosen(
                    r.b.words(p, &words),
                    [words.any, words.standard, words.same],
                    true,
                ),
                Cell::chosen(
                    tr(lang, ACTIONS[action]),
                    ACTIONS.map(|k| tr(lang, k)),
                    true,
                ),
                Cell::typed(size, much.is_some()),
                Cell::text(taken),
            ])
        };
        let heads = [
            "f_clash_side_a",
            "f_clash_side_b",
            "f_clash_action",
            "f_clash_much",
            "f_clash_taken",
        ];
        Sheet {
            columns: heads.map(|k| tr(lang, k).to_owned()).into(),
            rows: self.rules.iter().enumerate().map(line).collect(),
        }
    }

    pub(super) fn type_rule(
        &mut self,
        cx: &Cx,
        (row, column): (usize, usize),
        text: &str,
    ) -> Result<(), &'static str> {
        let p = cx.doc.product().ok_or("err_asm_not_product")?;
        let lang = self.lang;
        let Some(r) = self.rules.get_mut(row) else {
            return Ok(());
        };
        match column {
            0 => {
                let side = Among::read(text, p, &words(lang));
                if side == Among::SameProduct {
                    return Err("err_clash_same_side");
                }
                r.a = side;
            }
            1 => r.b = Among::read(text, p, &words(lang)),
            2 => {
                let k = ACTIONS.iter().position(|k| tr(lang, k) == text.trim());
                r.action = match k.ok_or("err_clash_action")? {
                    0 => Action::LeaveOut,
                    1 => Action::Clearance(CLEARANCE),
                    _ => Action::Fit(FIT),
                };
            }
            3 => {
                let v = length(&cx.options.number_format(), text)?;
                r.action = match r.action {
                    Action::LeaveOut => Action::LeaveOut,
                    Action::Clearance(_) => Action::Clearance(v),
                    Action::Fit(_) => Action::Fit(v),
                };
            }
            _ => return Ok(()),
        }
        self.taken.clear();
        Ok(())
    }
}

fn length(format: &NumberFormat, text: &str) -> Result<f64, &'static str> {
    let v = format.parse(crate::params::ParamKind::Length, text);
    let v = v.map_err(|_| "err_clash_much")?;
    (v.is_finite() && v >= 0.0)
        .then_some(v)
        .ok_or("err_clash_much")
}
