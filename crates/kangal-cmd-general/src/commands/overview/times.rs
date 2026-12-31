// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools > Time per Feature...: what the last update spent its time on, the
//! slowest first. A click on a row selects the feature.

use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};

const LIST: &str = "ft_list";
const TOTAL: &str = "ft_total";
const ALL: &str = "ft_all";

/// A row: a feature with its time, milliseconds.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    feature: FeatureId,
    name: String,
    ms: f64,
    /// It ran in the last update; else its result was kept, and this is the
    /// time of an earlier one.
    now: bool,
}

#[derive(Default)]
pub struct FeatureTimes {
    rows: Vec<Row>,
    selected: Option<usize>,
    total: f64,
}

/// The part of the total no feature stands for; negative when features ran
/// side by side.
fn rest(rows: &[Row], total: f64) -> f64 {
    total - rows.iter().filter(|r| r.now).map(|r| r.ms).sum::<f64>()
}

fn share(ms: f64, total: f64) -> String {
    match total > 0.0 {
        true => format!("{:.1} %", 100.0 * ms / total),
        false => String::new(),
    }
}

impl FeatureTimes {
    fn read(&mut self, cx: &Cx) {
        let timings = &cx.build.timings;
        self.total = timings.total_ms;
        self.rows = (timings.features.iter())
            .filter_map(|t| {
                Some(Row {
                    feature: t.feature,
                    name: cx.doc.feature(t.feature)?.name.clone(),
                    ms: if t.ran { t.ms } else { t.last_ms? },
                    now: t.ran,
                })
            })
            .collect();
        self.rows.sort_by(|a, b| b.ms.total_cmp(&a.ms));
        self.selected = self.selected.filter(|i| *i < self.rows.len());
    }
}

impl Command for FeatureTimes {
    fn id(&self) -> &'static str {
        "feature_times"
    }

    fn prompt(&self) -> &'static str {
        "prompt_feature_times"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.read(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let list = FieldValue::List {
            rows: self.rows.len() + 1,
            selected: self.selected,
        };
        [
            (LIST, list),
            (TOTAL, FieldValue::Text),
            (ALL, FieldValue::Text),
        ]
        .map(|(key, value)| Field { key, value })
        .to_vec()
    }

    fn list_columns(&self, _key: &str, lang: Lang) -> Vec<String> {
        ["ft_feature", "ft_ms", "ft_share", "ft_when"]
            .map(|key| tr(lang, key).to_owned())
            .to_vec()
    }

    fn rows(&self, _key: &str) -> Vec<ListRow> {
        let line = |r: &Row| {
            let (share, when) = match r.now {
                true => (share(r.ms, self.total), "ft_now"),
                false => (String::new(), "ft_kept"),
            };
            let when = tr(Lang::En, when);
            ListRow::plain(format!("{}\t{:.1}\t{share}\t{when}", r.name, r.ms))
        };
        let left = rest(&self.rows, self.total);
        let last = match left < 0.0 {
            true => format!("{}\t\t\t", tr(Lang::En, "ft_side_by_side")),
            false => format!(
                "{}\t{left:.1}\t{}\t",
                tr(Lang::En, "ft_rest"),
                share(left, self.total)
            ),
        };
        let rows = self.rows.iter().map(line);
        rows.chain([ListRow::plain(last)]).collect()
    }

    fn select_row(&mut self, cx: &mut Cx, _key: &str, row: Option<usize>) {
        self.selected = row.filter(|i| *i < self.rows.len());
        if let Some(i) = self.selected {
            cx.selection = vec![SelItem::Feature(self.rows[i].feature)];
        }
    }

    fn text(&self, key: &str, _lang: Lang) -> String {
        match key {
            TOTAL => format!("{:.1} ms", self.total),
            ALL => format!("{:.1} ms", self.rows.iter().map(|r| r.ms).sum::<f64>()),
            _ => String::new(),
        }
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.read(cx);
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_is_what_no_feature_took() {
        let rows: Vec<Row> = [12.0, 310.0, 95.0, 1.0]
            .into_iter()
            .map(|ms| Row {
                feature: FeatureId(1),
                name: String::new(),
                ms,
                now: true,
            })
            .collect();
        assert_eq!(rest(&rows, 430.0), 12.0);
        assert_eq!(share(310.0, 430.0), "72.1 %");
        // Features that ran side by side took more than the whole.
        assert!(rest(&rows, 400.0) < 0.0);
    }
}
