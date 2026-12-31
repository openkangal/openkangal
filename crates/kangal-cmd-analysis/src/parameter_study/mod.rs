// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameter studies (docs/design/parameter-study.md): other designs of the
//! analysed document are made in copies of it and computed one after the
//! other. A design that cannot be made or computed says why; the others go
//! on. `inputs.rs` says what can be varied, `results.rs` what a design can be
//! held against, `search.rs` finds the value at which a result reaches a
//! limit, `listing.rs` has the tables and the chart, `matters.rs` says which
//! input matters, `answers.rs` draws the results over the inputs,
//! `scattering.rs` says how many parts fail and which design stays good,
//! `measured.rs` finds unknown inputs back, `sheet.rs` reads a list of designs
//! from a table.

pub(crate) mod answers;
pub(crate) mod inputs;
pub(crate) mod listing;
pub(crate) mod matters;
pub(crate) mod measured;
pub(crate) mod results;
pub(crate) mod scattering;
pub(crate) mod search;
pub(crate) mod sheet;

use crate::analysis::{
    Analysis, DesignOutcome, DesignRow, DesignTable, ItemId, ParameterStudy, Varied,
};
use crate::analysis_state::{design_stamp, designs_hold};
use crate::command::Cx;
use crate::design_bench::{DesignBench, MeshTold, Unsolved};
use crate::i18n::Lang;
use crate::progress;
use crate::units::{NumberFormat, Quantity};
use crate::workspace::design_trial::DesignChange;
use std::cmp::Ordering;

/// The text that says which design is computed.
const DESIGN: &str = "progress_design";

/// What the texts of a table and a chart need.
#[derive(Clone, Copy)]
pub(crate) struct Setting<'a> {
    pub(crate) analysis: &'a Analysis,
    pub(crate) lang: Lang,
    pub(crate) format: &'a NumberFormat,
}

/// Computes designs of a parameter study.
pub(crate) struct Bench<'a> {
    study: &'a ParameterStudy,
    /// As it was when the bench was made.
    analysis: Analysis,
    designs: DesignBench,
    lang: Lang,
    format: NumberFormat,
    /// The name of the analysis.
    name: String,
    cases: Vec<ItemId>,
    table: DesignTable,
}

/// What a difference of values of `q` is measured in: 5 K warmer is not 5 K.
pub(crate) fn difference(q: Quantity) -> Quantity {
    match q {
        Quantity::Temperature => Quantity::TemperatureDifference,
        q => q,
    }
}

fn is_solved(r: &DesignRow) -> bool {
    matches!(r.outcome, DesignOutcome::Solved { .. })
}

/// The values of a design for its parameters.
pub(crate) fn changes(varied: &[Varied], values: &[f64]) -> Vec<DesignChange> {
    let change = |(v, value): (&Varied, &f64)| DesignChange {
        document: v.document.clone(),
        parameter: v.parameter.clone(),
        value: *value,
    };
    varied.iter().zip(values).map(change).collect()
}

impl<'a> Bench<'a> {
    /// For `study` of the analysis in `cx`; the rows it has are taken over
    /// while they hold. Else the text key of why nothing can be computed.
    pub(crate) fn new(cx: &Cx, study: &'a ParameterStudy) -> Result<Bench<'a>, &'static str> {
        let a = cx.doc.analysis().ok_or("err_ana_only")?;
        let source = cx.analysis.source.as_ref().ok_or("err_ana_incomplete")?;
        let cases = a.cases_of(study);
        let table = match &study.outcome {
            // Designs with meshes of another kind differ by these too.
            Some(old)
                if old.cases == cases
                    && old.follow == study.follow
                    && designs_hold(a, study, source) =>
            {
                old.clone()
            }
            _ => DesignTable {
                stamps: vec![design_stamp(a, &cases, source)],
                cases: cases.clone(),
                sizes: Vec::new(),
                follow: study.follow,
                rows: Vec::new(),
            },
        };
        let designs = DesignBench::new(&cx.doc, source, &cx.options)?;
        let designs = designs
            .with_materials(inputs::materials_of(study))
            .following(study.follow);
        // Rows that are there and new ones have one size.
        let mut table = table;
        let designs = match table.sizes.is_empty() {
            true => designs,
            false => designs.with_sizes(&table.sizes),
        };
        table.sizes = designs.sizes().to_vec();
        Ok(Bench {
            study,
            analysis: a.clone(),
            designs,
            lang: cx.options.language,
            format: cx.options.reading_format(),
            name: cx.doc.state.name.clone(),
            cases,
            table,
        })
    }

    /// The same bench with meshes one step finer.
    pub(crate) fn on_finer_meshes(self) -> Bench<'a> {
        Bench {
            designs: self.designs.on_finer_meshes(),
            ..self
        }
    }

    /// The row of the design with `values`: one that is there already, or a
    /// new one. `None` when the user stopped it.
    pub(crate) fn row(&mut self, values: &[f64]) -> Option<DesignRow> {
        let known = self.table.rows.iter().find(|r| r.values == values);
        if let Some(row) = known {
            return Some(row.clone());
        }
        let made = self.computed(values);
        if progress::cancelled() {
            return None;
        }
        let outcome = made.unwrap_or_else(DesignOutcome::Failed);
        let (mesh_kept, meshed_anew) = match self.designs.mesh_told() {
            Some(MeshTold::Followed(kept)) => (Some(*kept), None),
            Some(MeshTold::New(why)) => (None, Some(why.clone())),
            None => (None, None),
        };
        let row = DesignRow {
            values: values.to_vec(),
            outcome,
            finer: None,
            mesh_kept,
            meshed_anew,
        };
        self.table.rows.push(row.clone());
        Some(row)
    }

    /// The numbers of a design, or in words why there are none.
    fn computed(&mut self, values: &[f64]) -> Result<DesignOutcome, String> {
        let (outcome, stamp) = self.outcome(values)?;
        if !self.table.stamps.contains(&stamp) {
            self.table.stamps.push(stamp);
        }
        Ok(outcome)
    }

    fn outcome(&mut self, values: &[f64]) -> Result<(DesignOutcome, String), String> {
        let changes = changes(&self.study.varied, values);
        let design = self.designs.solve(&changes, &self.cases, self.lang);
        let design = design.map_err(Unsolved::why)?;
        let outcome = DesignOutcome::Solved {
            mass: design.mass(&self.cases),
            cases: self.cases.iter().map(|id| design.numbers(*id)).collect(),
            numbers: self
                .cases
                .iter()
                .map(|id| design.all_numbers(*id))
                .collect(),
        };
        Ok((outcome, design.stamp))
    }

    /// The design of row `at` of the table once more, on the meshes of this
    /// bench: what it gave goes beside its numbers. False when the user
    /// stopped it.
    pub(crate) fn look_closer(&mut self, at: usize) -> bool {
        let Some(values) = self.table.rows.get(at).map(|r| r.values.clone()) else {
            return true;
        };
        progress::begin_work(&self.name, DESIGN, Some(1));
        if !progress::feature(0, &self.described(&values)) {
            return false;
        }
        let made = self.outcome(&values).map(|o| o.0);
        if progress::cancelled() {
            return false;
        }
        let made = made.unwrap_or_else(DesignOutcome::Failed);
        self.table.rows[at].finer = Some(Box::new(made));
        true
    }

    /// Computes the designs `wanted` that are not there yet, and again those
    /// that failed. False when the user stopped it: the finished rows stay.
    pub(crate) fn compute_all(&mut self, wanted: &[Vec<f64>]) -> bool {
        self.table.rows.retain(is_solved);
        progress::begin_work(&self.name, DESIGN, Some(wanted.len()));
        let mut finished = true;
        for (i, values) in wanted.iter().enumerate() {
            let going = progress::feature(i, &self.described(values));
            if !going || self.row(values).is_none() {
                finished = false;
                break;
            }
        }
        finished
    }

    /// The table, its rows by rising values.
    pub(crate) fn finish(mut self) -> DesignTable {
        self.table.rows.sort_by(|a, b| {
            let pairs = a.values.iter().zip(&b.values);
            let mut orders = pairs.map(|(a, b)| a.total_cmp(b));
            orders.find(|o| o.is_ne()).unwrap_or(Ordering::Equal)
        });
        self.table
    }

    /// `Thickness = 4 mm, Radius = 2 mm`.
    pub(crate) fn described(&self, values: &[f64]) -> String {
        let one = |(v, value): (&Varied, &f64)| {
            let value = inputs::value_text(&self.analysis, v, *value, &self.format);
            format!("{} = {value}", inputs::short_name(v))
        };
        let all: Vec<String> = self.study.varied.iter().zip(values).map(one).collect();
        all.join(", ")
    }
}
