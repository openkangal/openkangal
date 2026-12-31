// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Parameter Study shows of its designs (docs/design/parameter-study.md):
//! the rows of the table and of what is judged, the sizes of the elements,
//! how many designs there are, and a table of designs read from a file.

use super::relating::Relating;
use super::{Vary, APPLY, CHART, CLEAR, FINER, FOUND, JUDGED_HEAD, ONE, SAVE, SEARCH, TABLE, WHY};
use crate::analysis::{
    Analysis, DesignOutcome, DesignSize, ItemId, ParameterStudy, StudyKind, Varied, VariedValues,
};
use crate::command::{Cx, Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::parameter_study::sheet;
use crate::units::Quantity as Q;

/// Does a case choose the size of its cells by itself for each design? No
/// size of the bench reaches these.
pub(super) fn chooses_cells(a: &Analysis, study: &ParameterStudy) -> bool {
    let by_itself = |kind: StudyKind| kind.flowing().is_some_and(|f| f.cell_size == 0.0);
    let cases = a.with_inputs(&a.cases_of(study));
    let mut cases = cases.iter().filter_map(|id| a.study(*id));
    let changes_shape = study.varied.iter().any(|v| !v.document.is_empty());
    changes_shape && cases.any(|s| by_itself(s.kind))
}

/// Is a material elsewhere in its list than before? The rows of a table have
/// the places; more at the end change nothing.
pub(super) fn materials_moved(old: &[Varied], new: &[Varied]) -> bool {
    let is_moved = |(old, new): (&Varied, &Varied)| match (&old.values, &new.values) {
        (VariedValues::Materials(old), VariedValues::Materials(new)) => !new.starts_with(old),
        _ => false,
    };
    old.iter().zip(new).any(is_moved)
}

impl Vary {
    pub(super) fn table_rows(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let rows = self.table.rows.len();
        if rows == 0 {
            return;
        }
        if !self.holds {
            push("f_ana_note", FieldValue::Info("ana_vary_out_of_date"));
        }
        let selected = self.row;
        push(TABLE, FieldValue::List { rows, selected });
        let chosen = self.chosen_row();
        let failed = chosen.is_some_and(|r| matches!(r.outcome, DesignOutcome::Failed(_)));
        let sign = self.row.and_then(|i| self.signs.get(i));
        if sign.is_some_and(|s| s.1) {
            push(WHY, FieldValue::Text);
        }
        if !self.one.rows.is_empty() {
            let (rows, selected) = (self.one.rows.len(), None);
            push(ONE, FieldValue::List { rows, selected });
        }
        let enabled = chosen.is_some() && !failed;
        push(APPLY, FieldValue::Button { enabled });
        let enabled = enabled && self.holds;
        push(FINER, FieldValue::Button { enabled });
        push(SAVE, FieldValue::Button { enabled: true });
        push(CLEAR, FieldValue::Button { enabled: true });
        if self.chart.series.is_empty() {
            push("f_ana_note", FieldValue::Info("ana_vary_no_chart"));
        } else {
            push(CHART, FieldValue::Chart);
        }
    }

    pub(super) fn judged_rows(&self, out: &mut Vec<Field>) {
        let field = |key, value| Field { key, value };
        out.push(field(JUDGED_HEAD, FieldValue::Heading));
        self.judging.push_rows(&self.draft, out);
        if self.draft.limit_of(&self.judging.chosen).is_some() {
            out.push(field(SEARCH, FieldValue::Button { enabled: true }));
        }
        if !self.found.is_empty() {
            out.push(field(FOUND, FieldValue::Text));
        }
    }

    /// `Tetrahedron Mesh.1 5 mm`: the element sizes every design has.
    pub(super) fn sizes_text(&self) -> String {
        let a = &self.analysis;
        let sizes = self.draft.outcome.iter().flat_map(|t| &t.sizes);
        let name = |id: ItemId| {
            let mesh = a.meshes.iter().find(|m| m.id == id);
            let name = mesh.map(|m| &m.name);
            name.or(a.body(id).map(|b| &b.name)).cloned()
        };
        let one = |s: &DesignSize| {
            let size = self.format.result(Q::Length, s.size);
            Some(format!("{} {size}", name(s.of)?))
        };
        let all: Vec<String> = sizes.filter_map(one).collect();
        all.join(", ")
    }

    /// The table `text` as the designs; what is wrong stays in the dialog.
    pub(super) fn read_sheet(&mut self, cx: &Cx, text: &str) -> Result<(), &'static str> {
        let old = self.draft.varied.clone();
        let (draft, f) = (&mut self.draft, &self.format);
        let done = sheet::read(draft, &self.analysis, text, &cx.library, f, self.lang);
        self.sheet_why = done.err().unwrap_or_default();
        if materials_moved(&old, &self.draft.varied) {
            self.varied_changed();
        }
        match self.sheet_why.is_empty() {
            true => Ok(()),
            false => Err("err_ana_vary_sheet"),
        }
    }

    /// How many designs there are, and how many of them are known.
    pub(super) fn total_text(&self, lang: Lang) -> String {
        let wanted = match &self.wanted {
            Ok(wanted) => wanted,
            Err(why) => return why.clone(),
        };
        let known = self.rows_of_table().iter();
        let known = known.filter(|r| self.holds && wanted.contains(&r.values));
        let mut out = tr(lang, "ana_vary_total")
            .replacen("{}", &wanted.len().to_string(), 1)
            .replacen("{}", &known.count().to_string(), 1);
        let left_out = Relating::left_out(self.left_out, lang);
        if !left_out.is_empty() {
            out += "; ";
            out += &left_out;
        }
        out
    }
}
