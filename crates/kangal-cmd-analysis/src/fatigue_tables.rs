// SPDX-License-Identifier: AGPL-3.0-or-later
//! The curve and the table of a fatigue case (docs/design/study-kinds.md,
//! "Fatigue"), the same in Results and in the report.

use crate::analysis::{CycleCount, FatigueValues, StudyKind};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::Words;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;

/// The life at the worst place over the times the loads are taken, with the
/// repeats a case of `kind` wants.
pub(crate) fn over_load(words: &Words, kind: StudyKind, v: &FatigueValues) -> Chart {
    let axis = |key, logarithmic| Axis {
        title: tr(words.lang, key).to_owned(),
        logarithmic,
    };
    let line = |key, points| Series {
        name: tr(words.lang, key).to_owned(),
        points,
    };
    let mut series = vec![line("ana_life", v.over_load.clone())];
    if let (StudyKind::Fatigue(asked), [first, .., last]) = (kind, &v.over_load[..]) {
        let wanted = [first[0], last[0]].map(|times| [times, asked.wanted]);
        series.push(line("f_ana_wanted_life", wanted.to_vec()));
    }
    Chart {
        x: axis("ana_axis_times", false),
        y: axis("ana_life", true),
        series,
    }
}

/// The cycles counted at the worst place; empty where every repeat is one.
pub(crate) fn cycles(words: &Words, v: &FatigueValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let shares = v.cycles.iter().any(|c| c.share.is_some());
    let row = |c: &CycleCount| {
        let mut cells = vec![
            Cell::of(f, Q::Pressure, c.range),
            Cell::of(f, Q::Pressure, c.mean),
            Cell::of(f, Q::Real, c.count),
        ];
        if shares {
            cells.push(c.share.map_or(Cell::text("-"), Cell::percent));
        }
        cells
    };
    let mut heads = vec![
        head(tr(lang, "ana_col_range"), f, Q::Pressure),
        head(tr(lang, "ana_col_cycle_mean"), f, Q::Pressure),
        tr(lang, "ana_col_per_repeat").to_owned(),
    ];
    if shares {
        heads.push(tr(lang, "ana_col_damage_share").to_owned());
    }
    match v.cycles.is_empty() {
        true => Table::default(),
        false => Table {
            heads,
            rows: v.cycles.iter().map(row).collect(),
        },
    }
}
