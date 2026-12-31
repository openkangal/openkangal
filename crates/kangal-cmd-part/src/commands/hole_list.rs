// SPDX-License-Identifier: AGPL-3.0-or-later
//! Holes and Threads (docs/design/hole-extras.md §6): the holes of the part,
//! equal ones in one row with their count; a click on a row shows them. The
//! part's own thread table and the play of printed holes are kept here.

use super::feature;
use crate::body::Failure;
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelItem, FIELD_DECIMALS,
};
use crate::doc::{HoleRules, Reference};
use crate::hole_list::{hole_list, HoleRow, HoleSource};
use crate::i18n::{tr, Lang};
use crate::naming::SubName;
use crate::thread::{own_table, read_own, OWN_COLUMNS};

const LIST: &str = "f_hl_list";
const COUNT: &str = "f_hl_count";
const PLAY: &str = "f_hole_play";
const OWN: &str = "f_hl_own";
const COLUMNS: &str = "f_hl_columns";
const NOTE: &str = "f_hl_state";

/// The Holes and Threads window.
#[derive(Default)]
pub struct HoleListCommand {
    rows: Vec<HoleRow>,
    /// The row clicked, and which of its holes is shown alone.
    chosen: Option<(usize, Option<usize>)>,
    rules: HoleRules,
    /// The table of threads as typed.
    own: String,
    fault: Option<Failure>,
}

impl HoleListCommand {
    pub fn new(cx: &Cx) -> Self {
        let rules = cx.doc.state.hole_rules.clone();
        HoleListCommand {
            rows: hole_list(&cx.doc, &cx.build),
            own: own_table(&rules.threads),
            rules,
            ..HoleListCommand::default()
        }
    }

    /// Selects the holes of the chosen row, or the one of them that is shown.
    fn show(&self, cx: &mut Cx) {
        let Some((row, one)) = self.chosen else {
            cx.selection.clear();
            return;
        };
        let holes = self.rows.get(row).map_or(&[][..], |r| &r.holes);
        let shown = holes
            .iter()
            .enumerate()
            .filter(|(i, _)| one.is_none_or(|k| k == *i));
        cx.selection = shown
            .flat_map(|(_, faces)| faces)
            .filter_map(|f| {
                let face = Reference::Sub(SubName::Face(*f));
                crate::transformation::item_of(&face)
            })
            .collect::<Vec<SelItem>>();
    }
}

fn cells(row: &HoleRow, lang: Lang) -> String {
    let mm = |v: f64| number_text(v, FIELD_DECIMALS);
    let depth = match row.depth {
        Some(d) => mm(d),
        None => tr(lang, "hl_through").to_string(),
    };
    let thread = match (row.thread.is_empty(), row.thread_depth) {
        (false, Some(d)) => format!("{} x {}", row.thread, mm(d)),
        _ => row.thread.clone(),
    };
    let kind = match row.source {
        HoleSource::Hole => "hole",
        HoleSource::Opening => "hl_opening",
    };
    [
        row.holes.len().to_string(),
        tr(lang, kind).to_string(),
        mm(row.diameter),
        depth,
        thread,
        row.head.clone(),
        row.fit.clone(),
    ]
    .join("\t")
}

impl Command for HoleListCommand {
    fn id(&self) -> &'static str {
        "hole_list"
    }

    fn prompt(&self) -> &'static str {
        "prompt_hole_list"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn multiline(&self, key: &str) -> bool {
        key == OWN
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let count = self.rows.iter().map(|r| r.holes.len()).sum();
        let mut rows = vec![
            row(
                LIST,
                FieldValue::List {
                    rows: self.rows.len(),
                    selected: self.chosen.map(|c| c.0),
                },
            ),
            row(COUNT, FieldValue::Count(count)),
            row(PLAY, FieldValue::Length(self.rules.play.unwrap_or(0.0))),
            row(OWN, FieldValue::Edit),
            row(COLUMNS, FieldValue::Text),
        ];
        rows.extend(feature::note_row(NOTE, self.fault.as_ref()));
        rows
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != LIST {
            return Vec::new();
        }
        let lang = Lang::default();
        self.rows
            .iter()
            .map(|r| ListRow::plain(cells(r, lang)))
            .collect()
    }

    fn list_columns(&self, key: &str, lang: Lang) -> Vec<String> {
        if key != LIST {
            return Vec::new();
        }
        [
            "hl_col_count",
            "hl_col_kind",
            "hl_col_diameter",
            "hl_col_depth",
            "hl_col_thread",
            "hl_col_head",
            "hl_col_fit",
        ]
        .iter()
        .map(|k| tr(lang, k).to_string())
        .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        if key != LIST {
            return;
        }
        // The first click shows all, each further one the next hole alone.
        self.chosen = row.filter(|r| *r < self.rows.len()).map(|r| {
            let count = self.rows[r].holes.len();
            match self.chosen {
                Some((before, one)) if before == r && count > 1 => {
                    (r, Some(one.map_or(0, |k| (k + 1) % count)))
                }
                _ => (r, None),
            }
        });
        self.show(cx);
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            OWN => self.own.clone(),
            COLUMNS => OWN_COLUMNS.to_owned(),
            _ => feature::note_text(key, NOTE, self.fault.as_ref(), lang),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key != OWN {
            return Ok(());
        }
        self.own = text.to_owned();
        match read_own(text) {
            Ok(rows) => {
                self.rules.threads = rows;
                self.fault = None;
            }
            Err(why) => self.fault = Some(why),
        }
        Ok(())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let (PLAY, FieldValue::Length(v)) = (key, value) {
            self.rules.play = (v != 0.0).then_some(v);
        }
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.fault.as_ref().map_or(Ok(()), |f| Err(f.key)))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if let Some(fault) = &self.fault {
            return Err(fault.key);
        }
        if cx.doc.state.hole_rules != self.rules {
            cx.doc.checkpoint();
            cx.doc.state.hole_rules = self.rules.clone();
        }
        Ok(Flow::Finish)
    }
}
