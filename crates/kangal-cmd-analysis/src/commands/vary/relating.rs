// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study that say what must hold between its inputs,
//! such as `Bore < Width - 2 mm` (docs/design/parameter-study.md,
//! "Relations").

use crate::analysis::{Formula, ParameterStudy, Relation};
use crate::command::{Field, FieldValue, ListRow};
use crate::i18n::{tr, Lang};
use crate::parameter_study::results::{input_read, read_name};
use crate::parameter_study::Setting;
use crate::table::text_row;

pub(super) const RELATIONS: &str = "f_ana_relations";
pub(super) const NEW: &str = "f_ana_relation_new";
pub(super) const WHY: &str = "f_ana_relation_why";
pub(super) const DROP: &str = "f_ana_relation_drop";

/// The signs between two sides, the longer ones first; is the right side the
/// smaller one?
const SIGNS: [(&str, bool); 6] = [
    ("<=", false),
    (">=", true),
    ("\u{2264}", false),
    ("\u{2265}", true),
    ("<", false),
    (">", true),
];

#[derive(Default)]
pub(super) struct Relating {
    chosen: Option<usize>,
    /// Why the relation typed last cannot be, in words.
    pub(super) why: String,
}

impl Relating {
    pub(super) fn push_rows(&self, study: &ParameterStudy, out: &mut Vec<Field>) {
        // One input alone has its range.
        if study.varied.len() < 2 && study.relations.is_empty() {
            return;
        }
        let mut push = |key, value| out.push(Field { key, value });
        push(NEW, FieldValue::Edit);
        if !self.why.is_empty() {
            push(WHY, FieldValue::Text);
        }
        let rows = study.relations.len();
        if rows > 0 {
            let selected = self.chosen.filter(|n| *n < rows);
            push(RELATIONS, FieldValue::List { rows, selected });
            let enabled = selected.is_some();
            push(DROP, FieldValue::Button { enabled });
        }
    }

    pub(super) fn choose(&mut self, row: Option<usize>) {
        self.chosen = row;
    }

    pub(super) fn drop_chosen(&mut self, study: &mut ParameterStudy) {
        if let Some(n) = self.chosen.take().filter(|n| *n < study.relations.len()) {
            study.relations.remove(n);
        }
    }

    /// Takes `text` as one more relation.
    pub(super) fn add(
        &mut self,
        setting: &Setting,
        study: &mut ParameterStudy,
        text: &str,
    ) -> Result<(), &'static str> {
        const WRONG: &str = "err_ana_vary_formula";
        self.why.clear();
        if text.trim().is_empty() {
            return Ok(());
        }
        let mut signs = SIGNS.iter();
        let split = signs.find_map(|(sign, turned)| Some((text.split_once(sign)?, *turned)));
        let Some(((left, right), is_turned)) = split else {
            tr(setting.lang, "ana_relation_form").clone_into(&mut self.why);
            return Err(WRONG);
        };
        let read = |side: &str| Formula::read(side, &|name| input_read(study, name));
        let made = read(left).and_then(|l| Ok((l, read(right)?)));
        let made = made.and_then(|(left, right)| {
            let (less, more) = match is_turned {
                true => (right, left),
                false => (left, right),
            };
            let relation = Relation { less, more };
            // A length beside a force is told now and not at every design.
            let mut tried = study.clone();
            tried.relations = vec![relation.clone()];
            let row: Vec<f64> = (study.varied.iter())
                .map(|v| v.values.all(v.kind).first().copied().unwrap_or(1.0))
                .collect();
            tried.keeps_relations(setting.analysis, &row)?;
            Ok(relation)
        });
        match made {
            Ok(relation) if !study.relations.contains(&relation) => {
                study.relations.push(relation);
                Ok(())
            }
            Ok(_) => Ok(()),
            Err(why) => {
                self.why = why.text(setting.lang);
                Err(WRONG)
            }
        }
    }

    pub(super) fn rows(setting: &Setting, study: &ParameterStudy) -> Vec<ListRow> {
        let side = |f: &Formula| f.shown(&|r| read_name(setting, study, r));
        let row = |r: &Relation| text_row(format!("{} \u{2264} {}", side(&r.less), side(&r.more)));
        study.relations.iter().map(row).collect()
    }

    /// `3 designs break a relation`; empty: none does.
    pub(super) fn left_out(count: usize, lang: Lang) -> String {
        match count {
            0 => String::new(),
            n => tr(lang, "ana_relation_left_out").replacen("{}", &n.to_string(), 1),
        }
    }
}
