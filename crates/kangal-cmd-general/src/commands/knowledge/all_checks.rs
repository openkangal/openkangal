// SPDX-License-Identifier: AGPL-3.0-or-later
//! All Checks (docs/design/check-list.md): the checks of a part, or of all
//! parts of a product, that do not hold; a click on one leads to its place.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem};
use crate::i18n::{tr, Lang};
use crate::params::judged::Judged;
use crate::params::value::Held;
use crate::params::{CheckKind, ParamKind};
use crate::product::view_id;
use crate::units::NumberFormat;

const SUM: &str = "f_chk_sum";
const LIST: &str = "f_chk_list";
const ALL: &str = "f_chk_all";

#[derive(Default)]
pub struct AllChecksCommand {
    /// Those that hold are listed too.
    all: bool,
    /// Each with its row of the list.
    checks: Vec<(Judged, String)>,
    /// The row clicked.
    chosen: Option<usize>,
}

/// The row of `j`, its cells parted by tabs.
fn cells(j: &Judged, f: &NumberFormat) -> String {
    let lang = Lang::default();
    let value = |(name, kind, held): &(String, ParamKind, Held)| {
        format!("{name} = {}", f.held_text(*kind, held))
    };
    let values: Vec<String> = j.values.iter().map(value).collect();
    let state = match &j.state {
        Ok(true) => tr(lang, "check_holds").to_owned(),
        Ok(false) => tr(lang, "check_violated").to_owned(),
        Err(why) => format!("{}: {}", tr(lang, "check_broken"), why.text(lang)),
    };
    let kind = match j.kind {
        CheckKind::Silent => "opt_check_silent",
        CheckKind::Information => "opt_check_information",
        CheckKind::Warning => "opt_check_warning",
    };
    let cells = [
        state,
        j.part.clone(),
        j.name.clone(),
        j.condition.clone(),
        values.join(", "),
        j.message.clone(),
        tr(lang, kind).to_owned(),
    ];
    // A tab or a new line in a message would start another cell.
    cells.map(|c| c.replace(['\t', '\n'], " ")).join("\t")
}

impl AllChecksCommand {
    /// The checks listed: the broken ones first, then those that cannot be
    /// asked, then those that hold.
    fn listed(&self) -> Vec<&(Judged, String)> {
        let shown = |(j, _): &&(Judged, String)| self.all || !j.holds();
        let mut out: Vec<_> = self.checks.iter().filter(shown).collect();
        out.sort_by_key(|(j, _)| (j.holds(), !j.is_broken()));
        out
    }

    fn count(&self, of: impl Fn(&Judged) -> bool) -> usize {
        self.checks.iter().filter(|(j, _)| of(j)).count()
    }
}

impl Command for AllChecksCommand {
    fn id(&self) -> &'static str {
        "know_all_checks"
    }

    fn prompt(&self) -> &'static str {
        match self.checks.is_empty() {
            true => "prompt_chk_none",
            false => "prompt_chk_list",
        }
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        vec![
            row(SUM, FieldValue::Text),
            row(
                LIST,
                FieldValue::List {
                    rows: self.listed().len(),
                    selected: self.chosen,
                },
            ),
            row(ALL, FieldValue::Bool(self.all)),
        ]
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != SUM {
            return String::new();
        }
        let numbers = [
            self.count(Judged::is_broken),
            self.count(|j| j.state.is_err()),
            self.count(Judged::holds),
        ];
        let said = tr(lang, "chk_sum").to_owned();
        let put = |t: String, n: &usize| t.replacen("{}", &n.to_string(), 1);
        numbers.iter().fold(said, put)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        match key {
            LIST => {
                let listed = self.listed().into_iter();
                listed.map(|(_, text)| ListRow::plain(text)).collect()
            }
            _ => Vec::new(),
        }
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        if key != LIST {
            return Vec::new();
        }
        [
            "f_check_state",
            "chk_part",
            "f_check_name",
            "f_check_condition",
            "chk_now",
            "f_check_message",
            "f_check_kind",
        ]
        .iter()
        .map(|k| tr(lang, k).to_owned())
        .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != LIST {
            return;
        }
        let listed = self.listed();
        let count = listed.len();
        let chosen = row.and_then(|i| listed.get(i)).map(|c| &c.0);
        cx.selection = match chosen {
            None => Vec::new(),
            Some(j) if j.document == cx.doc.meta.id => {
                j.place.iter().map(|f| SelItem::Feature(*f)).collect()
            }
            // In a product: every instance of the part.
            Some(j) => {
                let all = cx.doc.product().map(|p| p.all()).unwrap_or_default();
                all.into_iter()
                    .filter(|c| c.document() == Some(j.document.as_str()))
                    .map(|c| SelItem::Feature(view_id(c.id, 0)))
                    .collect()
            }
        };
        self.chosen = row.filter(|i| *i < count);
    }

    fn sync(&mut self, cx: &mut Cx) {
        let f = cx.options.number_format();
        let below = cx.knowledge.below.iter().cloned();
        let all = cx.doc.judged_checks().into_iter().chain(below);
        self.checks = all
            .map(|j| (cells(&j, &f), j))
            .map(|(t, j)| (j, t))
            .collect();
        let count = self.listed().len();
        self.chosen = self.chosen.filter(|i| *i < count);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (ALL, FieldValue::Bool(on)) = (key, value) {
            self.all = on;
            self.chosen = None;
        }
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}
