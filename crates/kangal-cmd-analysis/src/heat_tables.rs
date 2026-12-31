// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Results and the report say of the current in a study of heat
//! (docs/design/heat.md, "In the window").

use crate::analysis::{ElectricValues, Study};
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};

/// A number of a unit the program has no quantity for.
fn with(f: &NumberFormat, value: f64, unit: &str) -> String {
    format!("{} {unit}", f.result_number(Q::Real, value))
}

/// The voltage at each load that drives the current, and what goes in there.
pub(crate) fn terminals(words: &Words, study: &Study, v: &ElectricValues) -> Table {
    let f = words.format;
    let rows = v.terminals.iter().filter_map(|t| {
        let load = study.loads.iter().find(|l| l.id == t.item)?;
        Some(vec![
            Cell::text(&load.name),
            Cell::of(f, Q::Real, t.voltage),
            Cell::of(f, Q::Real, t.current),
        ])
    });
    let head = |key| tr(words.lang, key).to_owned();
    Table {
        heads: vec![
            head("ana_col_load"),
            head("ana_col_volts"),
            head("ana_col_amps"),
        ],
        rows: rows.collect(),
    }
}

/// The other numbers of the current: the text key of each, and its value.
pub(crate) fn current(f: &NumberFormat, v: &ElectricValues) -> Vec<(&'static str, String)> {
    let mut out = vec![("f_ana_current_power", f.result(Q::Power, v.power))];
    if let Some(made) = v.made {
        out.push(("f_ana_current_made", f.result(Q::Energy, made)));
    }
    if let Some(ohm) = resistance(v) {
        // Those of busbars and shoes are small.
        out.push(("f_ana_resistance", with(f, 1e3 * ohm, "m\u{3a9}")));
    }
    out.push(("f_ana_current_density", with(f, v.density, "A/mm\u{b2}")));
    out
}

/// Ohm between two terminals through which one current runs.
fn resistance(v: &ElectricValues) -> Option<f64> {
    let [a, b] = v.terminals.as_slice() else {
        return None;
    };
    let through = 0.5 * (a.current - b.current);
    let own = (a.voltage - b.voltage) / through;
    (own.is_finite() && own > 0.0).then_some(own)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::TerminalValue;

    #[test]
    fn two_terminals_have_a_resistance() {
        let at = |voltage, current| TerminalValue {
            item: 1,
            voltage,
            current,
        };
        let mut v = ElectricValues {
            terminals: vec![at(0.0, -200.0), at(0.5, 200.0)],
            ..ElectricValues::default()
        };
        assert_eq!(resistance(&v), Some(0.0025));
        v.terminals.push(at(0.1, 0.0));
        assert_eq!(resistance(&v), None);
        v.terminals = vec![at(0.0, 0.0), at(0.0, 0.0)];
        assert_eq!(resistance(&v), None);
    }
}
