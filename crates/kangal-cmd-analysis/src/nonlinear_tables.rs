// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables and curves of a nonlinear case (docs/design/nonlinear-case.md):
//! its states, the load over the way, creep over the time, and what the
//! connections carry on the way. Results and the report show the same.

use crate::analysis::{Analysis, ItemId, JointState, NonlinearValues, StateValue};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::Words;
use crate::result_tables::number_cell;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;

/// What the factor of a state counts: times the loads, or steps done.
pub(crate) fn counted(v: &NonlinearValues) -> &'static str {
    match v.steps.is_empty() {
        true => "ana_axis_times",
        false => "ana_axis_step",
    }
}

/// How many times the loads act in each state and what they do; the time and
/// the creep strain when there are any.
pub(crate) fn states(words: &Words, v: &NonlinearValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let creeps = v.creep_strain().is_some();
    let row = |s: &StateValue| {
        let mut row = vec![
            Cell::of(f, Q::Real, s.factor),
            Cell::of(f, Q::Length, s.displacement.value),
            Cell::of(f, Q::Pressure, s.von_mises.value),
            Cell::of(f, Q::Real, 100.0 * s.plastic_strain.value),
        ];
        if creeps {
            let strain = s.creep_strain.map(|p| 100.0 * p.value);
            row.push(number_cell(f, Q::Real, strain));
            row.push(Cell::of(f, Q::Real, s.hours));
        }
        row
    };
    let mut heads = vec![
        tr(lang, counted(v)).to_owned(),
        head(tr(lang, "ana_rep_displacement"), f, Q::Length),
        head(tr(lang, "ana_rep_stress"), f, Q::Pressure),
        tr(lang, "ana_col_plastic").to_owned(),
    ];
    if creeps {
        heads.extend(["ana_col_creep", "ana_axis_hours"].map(|key| tr(lang, key).to_owned()));
    }
    Table {
        heads,
        rows: v.states.iter().map(row).collect(),
    }
}

fn axis(title: String) -> Axis {
    Axis {
        title,
        logarithmic: false,
    }
}

/// The load over the way of the place that moves most, from the part without
/// load on; every step of a way beyond the largest load.
pub(crate) fn load_curve(words: &Words, v: &NonlinearValues) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let mut all: Vec<[f64; 2]> = v.curve.clone();
    if all.is_empty() {
        let states = v.states.iter().map(|s| [s.path, s.factor]);
        all = std::iter::once([0.0, 0.0]).chain(states).collect();
    }
    let shown = |[path, factor]: [f64; 2]| [f.to_display(Q::Length, path), factor];
    Chart {
        x: axis(head(tr(lang, "ana_rep_displacement"), f, Q::Length)),
        y: axis(tr(lang, counted(v)).to_owned()),
        series: vec![Series {
            name: String::new(),
            points: all.into_iter().map(shown).collect(),
        }],
    }
}

/// The largest creep strain over the time; `None`: nothing creeps.
pub(crate) fn creep_curve(words: &Words, v: &NonlinearValues) -> Option<Chart> {
    v.creep_strain()?;
    let point = |s: &StateValue| Some([s.hours, 100.0 * s.creep_strain?.value]);
    Some(Chart {
        x: axis(tr(words.lang, "ana_axis_hours").to_owned()),
        y: axis(tr(words.lang, "ana_col_creep").to_owned()),
        series: vec![Series {
            name: String::new(),
            points: v.states.iter().filter_map(point).collect(),
        }],
    })
}

fn name_of(a: &Analysis, id: ItemId) -> String {
    a.connection(id)
        .map_or_else(String::new, |c| c.name.clone())
}

/// What the connections carry in state `step`; no rows when there are none.
pub(crate) fn joints(words: &Words, a: &Analysis, v: &NonlinearValues, step: usize) -> Table {
    let (lang, f) = (words.lang, words.format);
    let own = v.joints.get(step).map_or(&[][..], Vec::as_slice);
    let wears = own.iter().any(|j| j.worn.is_some());
    let lets_in = own.iter().any(|j| j.entered.is_some());
    let row = |j: &JointState| {
        let faces = j.tension.is_none();
        let mut out = vec![
            Cell::text(name_of(a, j.connection)),
            Cell::text(tr(lang, j.state.key())),
            Cell::of(f, Q::Force, j.force),
            number_cell(f, Q::Force, j.tension),
            number_cell(f, Q::Area, faces.then_some(j.area)),
            number_cell(f, Q::Pressure, faces.then_some(j.pressure)),
            number_cell(f, Q::Length, faces.then_some(j.gap)),
        ];
        if wears {
            let depth = j.worn.map(|w| w.depth);
            out.extend([0, 1].map(|k| number_cell(f, Q::Length, depth.map(|d| d[k]))));
        }
        if lets_in {
            out.push(number_cell(f, Q::Area, j.entered.map(|e| e.area)));
            out.push(number_cell(f, Q::Force, j.entered.map(|e| e.force)));
        }
        out
    };
    let mut table = Table {
        heads: vec![
            tr(lang, "ana_rep_name").to_owned(),
            tr(lang, "ana_rep_state").to_owned(),
            head(tr(lang, "ana_rep_force"), f, Q::Force),
            head(tr(lang, "ana_col_tension"), f, Q::Force),
            head(tr(lang, "ana_col_area"), f, Q::Area),
            head(tr(lang, "ana_col_pressure"), f, Q::Pressure),
            head(tr(lang, "ana_col_gap"), f, Q::Length),
        ],
        rows: own.iter().map(row).collect(),
    };
    if wears {
        let of = |key| head(tr(lang, key), f, Q::Length);
        table
            .heads
            .extend(["ana_col_worn_first", "ana_col_worn_second"].map(of));
    }
    if lets_in {
        table.heads.push(head(tr(lang, "ana_col_wet"), f, Q::Area));
        table
            .heads
            .push(head(tr(lang, "ana_col_wet_force"), f, Q::Force));
    }
    table
}

/// The tension of each bolt over the loads; `None`: there are no bolts.
pub(crate) fn tensions(words: &Words, a: &Analysis, v: &NonlinearValues) -> Option<Chart> {
    let (lang, f) = (words.lang, words.format);
    let first = v.joints.first()?.iter();
    let bolts = first.filter(|j| j.tension.is_some()).map(|j| j.connection);
    let line = |bolt: ItemId| {
        let of = |(state, joints): (&StateValue, &Vec<JointState>)| {
            let own = joints.iter().find(|j| j.connection == bolt)?;
            Some([state.factor, f.to_display(Q::Force, own.tension?)])
        };
        Series {
            name: name_of(a, bolt),
            points: v.states.iter().zip(&v.joints).filter_map(of).collect(),
        }
    };
    let series: Vec<Series> = bolts.map(line).collect();
    (!series.is_empty()).then(|| Chart {
        x: axis(tr(lang, counted(v)).to_owned()),
        y: axis(head(tr(lang, "ana_col_tension"), f, Q::Force)),
        series,
    })
}
