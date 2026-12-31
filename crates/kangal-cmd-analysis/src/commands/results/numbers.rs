// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a static case in Results, and the tables beside them.

use super::{Results, BOLTS, CONNECTIONS, PASSES, REACTIONS, TREND, TREND_CHART};
use crate::analysis::StaticValues;
use crate::command::{Field, FieldValue};
use crate::joint_tables::JOINING;
use crate::result_tables::clean;
use crate::table::Table;
use crate::units::{NumberFormat, Quantity as Q};
use crate::wished_error::WISHED_ERROR;

/// `1, 2, 3 N`.
pub(crate) fn several(f: &NumberFormat, q: Q, v: [f64; 3]) -> String {
    format!("{}{}", f.result_list(q, &v), f.result_suffix(q))
}

/// Adds the list of `table` when it has rows.
pub(super) fn push_table(
    out: &mut Vec<Field>,
    key: &'static str,
    table: &Table,
    selected: Option<usize>,
) {
    if !table.rows.is_empty() {
        let rows = table.rows.len();
        out.push(Field {
            key,
            value: FieldValue::List { rows, selected },
        });
    }
}

impl Results {
    fn safety(&self, v: &StaticValues) -> Option<f64> {
        self.solved.as_ref()?.safety(v)
    }

    /// The numbers of a static case.
    pub(super) fn static_rows(&self, v: &StaticValues, out: &mut Vec<Field>) {
        let has_safety = self.safety(v).is_some();
        let rows = [
            ("f_ana_max_displacement", true),
            ("f_ana_max_displacement_at", true),
            ("f_ana_max_von_mises", true),
            ("f_ana_max_von_mises_at", true),
            ("f_ana_safety", has_safety),
            ("f_ana_energy", v.energy.is_some()),
            ("f_ana_error", v.error.is_some()),
            ("f_ana_applied", v.applied.is_some()),
            ("f_ana_reaction", true),
        ];
        out.extend(rows.iter().filter(|r| r.1).map(|r| Field {
            key: r.0,
            value: FieldValue::Text,
        }));
    }

    /// What each mesh of a refinement gave.
    pub(super) fn finer_meshes(&self, out: &mut Vec<Field>) {
        push_table(out, PASSES, &self.tables.passes, None);
        if self.tables.wished_error.is_some() {
            out.push(Field {
                key: WISHED_ERROR,
                value: FieldValue::Text,
            });
        }
    }

    /// The tables of a static case.
    pub(super) fn static_tables(&self, v: &StaticValues, out: &mut Vec<Field>) {
        if !v.reactions.is_empty() {
            push_table(out, REACTIONS, &self.tables.reactions, None);
        }
        self.connection_tables(out);
        self.finer_meshes(out);
        if !self.tables.trend.is_empty() {
            let rows = self.tables.trend.len();
            let selected = None;
            out.push(Field {
                key: TREND,
                value: FieldValue::List { rows, selected },
            });
        }
        if self.tables.trend_chart.is_some() {
            out.push(Field {
                key: TREND_CHART,
                value: FieldValue::Chart,
            });
        }
    }

    /// What the connections of a case of any kind carry.
    pub(super) fn connection_tables(&self, out: &mut Vec<Field>) {
        push_table(out, CONNECTIONS, &self.tables.connections, None);
        push_table(out, BOLTS, &self.tables.bolts, None);
        for ((key, _), table) in JOINING.iter().zip(&self.tables.joining) {
            push_table(out, *key, table, None);
        }
    }

    pub(super) fn static_text(&self, key: &str, v: &StaticValues) -> String {
        let f = &self.format;
        let number = |v| f.result_number(Q::Real, v);
        match key {
            "f_ana_max_displacement" => f.result(Q::Length, v.max_displacement),
            "f_ana_max_displacement_at" => several(f, Q::Length, v.max_displacement_at),
            "f_ana_max_von_mises" => f.result(Q::Pressure, v.max_von_mises),
            "f_ana_max_von_mises_at" => several(f, Q::Length, v.max_von_mises_at),
            "f_ana_energy" => f.result(Q::Energy, v.energy.unwrap_or(0.0)),
            "f_ana_safety" => self.safety(v).map_or_else(String::new, number),
            "f_ana_error" => format!("{} %", number(v.error.unwrap_or(0.0))),
            "f_ana_applied" => several(f, Q::Force, clean(v.applied.unwrap_or_default())),
            "f_ana_reaction" => several(f, Q::Force, clean(v.reaction)),
            _ => String::new(),
        }
    }
}
