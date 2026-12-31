// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables and curves of a rotor case (docs/design/study-kinds.md,
//! "Rotors"), the same in Results, in the report and in a saved file.

use crate::analysis::{CriticalValue, Judged, RotorValues, Speeds, TorqueSwing};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::picture::Words;
use crate::result_tables::number_cell;
use crate::table::{head, Cell, Table};
use crate::units::Quantity as Q;

/// The critical speeds: which way the rotor whirls, how damped it is, and how
/// far the speed is from where it runs; what to think of that when a distance
/// is wished.
pub(crate) fn criticals(words: &Words, v: &RotorValues, of: &Speeds) -> Table {
    let (lang, f) = (words.lang, words.format);
    let way = |sense: f64| match sense {
        s if s > 0.5 => "ana_whirl_with",
        s if s < -0.5 => "ana_whirl_against",
        _ => "ana_whirl_flat",
    };
    let row = |c: &CriticalValue| {
        let far = (of.running > 0.0).then(|| 100.0 * c.away(of.runs()));
        let mut cells = vec![
            Cell::of(f, Q::AngularVelocity, c.speed),
            Cell::text(tr(lang, way(c.sense))),
            Cell::of(f, Q::Real, 100.0 * c.damping),
            number_cell(f, Q::Real, far),
            Cell::of(f, Q::Real, c.order),
            number_cell(f, Q::Real, c.peak()),
        ];
        let judged = v.judged(c, of).map(|j| match j {
            Judged::Far => "ana_critical_far",
            Judged::Flat => "ana_critical_flat",
            Judged::Near => "ana_critical_near",
            Judged::Idle => "ana_critical_idle",
        });
        cells.extend(judged.map(|key| Cell::text(tr(lang, key))));
        cells
    };
    let mut heads = vec![
        head(tr(lang, "ana_critical_speed"), f, Q::AngularVelocity),
        tr(lang, "ana_col_whirl").to_owned(),
        tr(lang, "ana_col_damping").to_owned(),
        tr(lang, "ana_col_margin").to_owned(),
        tr(lang, "ana_col_order").to_owned(),
        tr(lang, "ana_col_peak").to_owned(),
    ];
    if of.running > 0.0 && of.apart > 0.0 {
        heads.push(tr(lang, "ana_col_judged").to_owned());
    }
    Table {
        heads,
        rows: v.criticals.iter().map(row).collect(),
    }
}

/// The critical speeds over the stiffness of the bearings, with the speeds it
/// runs at.
pub(crate) fn map_chart(words: &Words, v: &RotorValues, of: &Speeds) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let point = |[k, speed]: [f64; 2]| [k, f.to_display(Q::AngularVelocity, speed)];
    let mut series: Vec<Series> = (v.map.iter().enumerate())
        .map(|(i, line)| Series {
            name: format!("{} {}", tr(lang, "ana_critical_speed"), i + 1),
            points: line.iter().copied().map(point).collect(),
        })
        .collect();
    let [from, to] = of.runs();
    let ends = v
        .map
        .first()
        .and_then(|l| Some([l.first()?[0], l.last()?[0]]));
    let mut runs = |key, speed: f64| {
        if let Some(ends) = ends {
            series.push(Series {
                name: tr(lang, key).to_owned(),
                points: ends.map(|k| point([k, speed])).to_vec(),
            });
        }
    };
    if from > 0.0 {
        runs("ana_map_runs", from);
        if to > from {
            runs("ana_map_runs_to", to);
        }
    }
    let axis = |key: &'static str, what| Axis {
        title: head(tr(lang, key), f, what),
        logarithmic: true,
    };
    Chart {
        x: axis("ana_col_map_stiffness", Q::Real),
        y: axis("ana_col_speed", Q::AngularVelocity),
        series,
    }
}

/// Which stiffnesses keep the critical speeds as far as wished from where the
/// rotor runs, in a sentence; `None`: there is no map or no wish.
pub(crate) fn clear(words: &Words, v: &RotorValues, of: &Speeds) -> Option<String> {
    let (lang, f) = (words.lang, words.format);
    let number = |k| f.result_number(Q::Real, k);
    let ranges: Vec<String> = (v.clear(of)?.iter())
        .map(|[from, to]| format!("{} \u{2013} {} N/mm", number(*from), number(*to)))
        .collect();
    let part = f.result_number(Q::Real, 100.0 * of.apart);
    Some(match ranges.is_empty() {
        true => tr(lang, "ana_map_never_clear").replacen("{}", &part, 1),
        false => {
            tr(lang, "ana_map_clear")
                .replacen("{}", &part, 1)
                .replacen("{}", &ranges.join(", "), 1)
        }
    })
}

/// The motions of a rotor over the speed (W. Campbell), with the lines of what
/// comes once and `also` times a turn: where one meets a motion the speed is
/// critical.
pub(crate) fn whirl_chart(words: &Words, v: &RotorValues, also: f64) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let point = |[speed, hertz]: [f64; 2]| {
        [
            f.to_display(Q::AngularVelocity, speed),
            f.to_display(Q::Frequency, hertz),
        ]
    };
    let mut series: Vec<Series> = (v.lines.iter().enumerate())
        .map(|(i, line)| Series {
            name: format!("{} {}", tr(lang, "ana_motion"), i + 1),
            points: line.iter().copied().map(point).collect(),
        })
        .collect();
    let speeds = v.lines.iter().flatten().map(|p| p[0]);
    let most = speeds.fold(0.0, f64::max);
    series.push(Series {
        name: tr(lang, "ana_once_a_turn").to_owned(),
        points: [0.0, most].map(|s| point([s, s / 60.0])).to_vec(),
    });
    // What drives a line that twists is in its values.
    let more = match &v.twist {
        Some(t) => t.orders.clone(),
        None => vec![also],
    };
    // No higher than the motions, or they would lie flat at the bottom.
    let highest = v.lines.iter().flatten().map(|p| p[1]).fold(0.0, f64::max);
    for order in more.into_iter().filter(|o| *o > 0.0 && *o != 1.0) {
        let end = most.min(1.1 * highest * 60.0 / order);
        series.push(Series {
            name: format!(
                "{} {}",
                f.result_number(Q::Real, order),
                tr(lang, "ana_times_a_turn")
            ),
            points: [0.0, end].map(|s| point([s, order * s / 60.0])).to_vec(),
        });
    }
    let axis = |key, what| axis(words, key, what);
    Chart {
        x: axis("ana_col_speed", Q::AngularVelocity),
        y: axis("ana_col_frequency", Q::Frequency),
        series,
    }
}

/// Has a line that twists nothing that dampens it? Its torques then have no
/// height at a critical speed.
pub(crate) fn is_undamped(v: &RotorValues) -> bool {
    !v.criticals.is_empty() && v.criticals.iter().all(|c| c.damping == 0.0)
}

fn torques_of(v: &RotorValues) -> impl Iterator<Item = &TorqueSwing> {
    v.twist.iter().flat_map(|t| &t.torques)
}

/// How far the torque swings to each side of its mean at every place of a
/// line that twists.
pub(crate) fn torques(words: &Words, v: &RotorValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let row = |t: &TorqueSwing| {
        vec![
            Cell::text(&t.name),
            number_cell(f, Q::Moment, t.running),
            Cell::of(f, Q::Moment, t.most),
            Cell::of(f, Q::AngularVelocity, t.at),
            number_cell(f, Q::Pressure, t.shear),
        ]
    };
    Table {
        heads: vec![
            tr(lang, "ana_rep_name").to_owned(),
            head(tr(lang, "ana_col_twist_running"), f, Q::Moment),
            head(tr(lang, "ana_col_twist_most"), f, Q::Moment),
            head(tr(lang, "ana_col_most_at"), f, Q::AngularVelocity),
            head(tr(lang, "ana_col_twist_shear"), f, Q::Pressure),
        ],
        rows: torques_of(v).map(row).collect(),
    }
}

/// The same over the speed.
pub(crate) fn torque_chart(words: &Words, v: &RotorValues) -> Chart {
    let f = words.format;
    let point = |p: &[f64; 2]| {
        [
            f.to_display(Q::AngularVelocity, p[0]),
            f.to_display(Q::Moment, p[1]),
        ]
    };
    let series = torques_of(v).map(|t| Series {
        name: t.name.clone(),
        points: t.over_speed.iter().map(point).collect(),
    });
    Chart {
        x: axis(words, "ana_col_speed", Q::AngularVelocity),
        y: axis(words, "ana_col_twist_torque", Q::Moment),
        series: series.collect(),
    }
}

fn axis(words: &Words, key: &'static str, what: Q) -> Axis {
    Axis {
        title: head(tr(words.lang, key), words.format, what),
        logarithmic: false,
    }
}
