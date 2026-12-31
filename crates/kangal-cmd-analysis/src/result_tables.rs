// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of a solution (docs/design/analysis-results-kept.md,
//! "Tables"): modes, reactions, bodies, connections,
//! bolts, refinement, peaks, values at points. Results,
//! the report and a saved file show the same rows.

use crate::analysis::{
    Analysis, BearingPush, Behaviour, BlowMoment, BlowPoint, BucklingValues, FrequencyValues,
    HeatValues, ImpactValues, JointValue, ModeValue, MomentValue, ResponseValues, RoundValue,
    ShieldValues, Solution, StaticValues, Study, StudyKind, Values as Numbers, RESONATOR,
};
use crate::analysis_fields::{Fields, Step};
use crate::analysis_sensors::{safety, ZERO_CELSIUS};
use crate::command::{Axis, Chart, Series};
use crate::i18n::{tr, Lang};
use crate::joint_tables::names;
use crate::mode_motion::{Motion, Shape};
use crate::picture::{Part, Peak, Solved, Values, Words};
use crate::table::{head, Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use glam::DVec3;

/// From this share on a mode moves the part as a whole in a direction.
const MAIN: f64 = 0.1;

/// A direction the loads do not pull along carries only rounding.
pub(crate) fn clean(force: [f64; 3]) -> [f64; 3] {
    let most = force.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    force.map(|v| if v.abs() < 1e-6 * most { 0.0 } else { v })
}

/// `X (N)`, `Y (N)`, `Z (N)` behind `name`.
fn heads_of(lang: Lang, name: &str, f: &NumberFormat, q: Q) -> [String; 3] {
    ["X", "Y", "Z"].map(|axis| head(&format!("{} {axis}", tr(lang, name)), f, q))
}

/// The kept moments of a drop or an impact.
pub(crate) fn blow_moments(words: &Words, v: &ImpactValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let row = |m: &BlowMoment| {
        vec![
            Cell::of(f, Q::Real, m.time),
            Cell::of(f, Q::Length, m.displacement.value),
            Cell::of(f, Q::Pressure, m.von_mises.value),
            Cell::of(f, Q::Real, 100.0 * m.plastic_strain.value),
        ]
    };
    Table {
        heads: vec![
            tr(lang, "ana_moment_ms").to_owned(),
            head(tr(lang, "ana_rep_displacement"), f, Q::Length),
            head(tr(lang, "ana_rep_stress"), f, Q::Pressure),
            tr(lang, "ana_col_plastic").to_owned(),
        ],
        rows: v.moments.iter().map(row).collect(),
    }
}

/// How each shield that was reached came out of a blow.
pub(crate) fn shields(words: &Words, v: &ImpactValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let row = |s: &ShieldValues| {
        let percent = |part: f64| Cell::of(f, Q::Real, 100.0 * part);
        vec![
            Cell::text(s.name.clone()),
            Cell::text(tr(lang, s.verdict.key())),
            Cell::of(f, Q::Length, s.bulge),
            percent(s.strain),
            percent(s.broken),
            percent(s.passed),
            Cell::of(f, Q::Length, s.hole.map_or(0.0, |h| h.width)),
            Cell::of(f, Q::Energy, s.taken),
        ]
    };
    Table {
        heads: vec![
            tr(lang, "ana_col_shield").to_owned(),
            tr(lang, "ana_col_shield_verdict").to_owned(),
            head(tr(lang, "ana_col_shield_bulge"), f, Q::Length),
            tr(lang, "ana_col_shield_strain").to_owned(),
            tr(lang, "ana_col_shield_broken").to_owned(),
            tr(lang, "ana_col_shield_passed").to_owned(),
            head(tr(lang, "ana_col_shield_hole"), f, Q::Length),
            head(tr(lang, "ana_col_shield_taken"), f, Q::Energy),
        ],
        rows: v.shield.iter().flat_map(|s| &s.each).map(row).collect(),
    }
}

/// How hard each shaft bearing was pushed in a blow.
pub(crate) fn pushed_bearings(words: &Words, v: &ImpactValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let row = |b: &BearingPush| {
        vec![
            Cell::text(b.name.clone()),
            Cell::of(f, Q::Force, b.force),
            Cell::of(f, Q::Real, b.time),
        ]
    };
    Table {
        heads: vec![
            tr(lang, "ana_col_pushed_bearing").to_owned(),
            head(tr(lang, "ana_col_pushed_with"), f, Q::Force),
            tr(lang, "ana_moment_ms").to_owned(),
        ],
        rows: v.bearings.iter().map(row).collect(),
    }
}

/// Where the energy of a blow is over the time.
pub(crate) fn energy_chart(words: &Words, v: &ImpactValues) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let line = |key, of: fn(&BlowPoint) -> f64| Series {
        name: tr(lang, key).to_owned(),
        points: (v.history.iter())
            .map(|p| [p.time, f.to_display(Q::Energy, of(p))])
            .collect(),
    };
    Chart {
        x: Axis {
            title: tr(lang, "ana_moment_ms").to_owned(),
            logarithmic: false,
        },
        y: Axis {
            title: head(tr(lang, "ana_axis_energy"), f, Q::Energy),
            logarithmic: false,
        },
        series: vec![
            line("ana_energy_motion", |p| p.motion),
            line("ana_energy_elastic", |p| p.elastic),
            line("ana_energy_taken", |p| p.taken),
        ],
    }
}

/// The force of a blow over the time, and through the filter when there is one.
pub(crate) fn force_chart(words: &Words, v: &ImpactValues) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let line = |key, of: fn(&BlowPoint) -> Option<f64>| Series {
        name: tr(lang, key).to_owned(),
        points: (v.history.iter())
            .filter_map(|p| Some([p.time, f.to_display(Q::Force, of(p)?)]))
            .collect(),
    };
    let both = [
        line("ana_force_raw", |p| Some(p.force)),
        line("ana_force_filtered", |p| p.filtered),
    ];
    Chart {
        x: Axis {
            title: tr(lang, "ana_moment_ms").to_owned(),
            logarithmic: false,
        },
        y: Axis {
            title: head(tr(lang, "f_ana_blow_force"), f, Q::Force),
            logarithmic: false,
        },
        series: both.into_iter().filter(|s| !s.points.is_empty()).collect(),
    }
}

/// What a response case goes over: the frequency, or the time.
fn over(kind: StudyKind) -> Q {
    match kind {
        StudyKind::MotionOverTime(_) => Q::Time,
        _ => Q::Frequency,
    }
}

/// Where the largest displacement of a response case comes; empty: at no
/// one frequency or time.
pub(crate) fn worst_at(words: &Words, kind: StudyKind, v: &ResponseValues) -> String {
    let said = |w| words.format.result(over(kind), w);
    v.worst.map_or_else(String::new, said)
}

/// How far the node that moves most goes, over the frequency or the time;
/// of random vibration the density of it.
pub(crate) fn response_chart(words: &Words, kind: StudyKind, v: &ResponseValues) -> Chart {
    let (lang, f) = (words.lang, words.format);
    let over = over(kind);
    let is_density = matches!(kind, StudyKind::Random(_));
    let size = |v| match is_density {
        true => v,
        false => f.to_display(Q::Length, v),
    };
    let point = |[x, y]: &[f64; 2]| [f.to_display(over, *x), size(*y)];
    let x = match over {
        Q::Time => "ana_col_time",
        _ => "ana_col_frequency",
    };
    Chart {
        x: Axis {
            title: head(tr(lang, x), f, over),
            logarithmic: is_density,
        },
        y: Axis {
            title: match is_density {
                true => tr(lang, "ana_axis_moved_density").to_owned(),
                false => head(tr(lang, "ana_rep_displacement"), f, Q::Length),
            },
            logarithmic: is_density,
        },
        series: vec![Series {
            name: String::new(),
            points: v.chart.iter().map(point).collect(),
        }],
    }
}

/// `v`, or a dash.
pub(crate) fn number_cell(f: &NumberFormat, q: Q, v: Option<f64>) -> Cell {
    v.map_or(Cell::text("-"), |v| Cell::of(f, q, v))
}

fn vector(f: &NumberFormat, q: Q, v: [f64; 3]) -> [Cell; 3] {
    v.map(|v| Cell::of(f, q, v))
}

/// What the shape of a mode mostly does, in words: twists or stretches the
/// part, moves or turns it as a whole, bends it, or else where its points
/// mostly go.
pub(crate) fn mode_words(
    lang: Lang,
    mode: &ModeValue,
    shape: Option<&Shape>,
    step: Option<&Step>,
) -> String {
    let largest = |v: [f64; 3]| {
        let i = (0..3).max_by(|a, b| v[*a].total_cmp(&v[*b])).unwrap_or(0);
        (["X", "Y", "Z"][i], v[i])
    };
    let (along, moved) = largest(mode.participation);
    let (about, turned) = largest(mode.turning.unwrap_or_default());
    let with = |key: &str, axis: &str| tr(lang, key).replacen("{}", axis, 1);
    let motion = shape.zip(step).and_then(|(s, m)| s.motion(&m.displacement));
    // One of the axes of the document, or that of the part.
    let named = |axis: DVec3| match largest(axis.abs().to_array()) {
        (letter, part) if part > 0.985 => letter,
        _ => tr(lang, "ana_mode_long_axis"),
    };
    match motion {
        Some(Motion::Twists(axis)) => return with("ana_mode_twists", named(axis)),
        Some(Motion::Stretches(axis)) => return with("ana_mode_stretches", named(axis)),
        _ => {}
    }
    if moved >= MAIN && moved >= turned {
        return with("ana_mode_along", along);
    }
    if turned >= MAIN {
        return with("ana_mode_about", about);
    }
    let Some(shape) = step.map(|s| &s.displacement).filter(|s| !s.is_empty()) else {
        return tr(lang, "ana_mode_local").to_owned();
    };
    let sum = match motion {
        Some(Motion::Bends(way)) => way,
        _ => shape.iter().map(|d| *d * *d).sum::<DVec3>(),
    };
    with("ana_mode_shape", largest(sum.to_array()).0)
}

/// The load factors of a buckling case, each with what is left of its
/// equations.
pub(crate) fn factors(words: &Words, v: &BucklingValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let rows = v.factors.iter().enumerate().map(|(i, one)| {
        vec![
            Cell::text((i + 1).to_string()),
            Cell::of(f, Q::Real, one.factor),
            Cell::text(format!("{:.0e}", one.remainder)),
        ]
    });
    Table {
        heads: ["ana_shape", "ana_load_factor", "ana_col_remainder"]
            .map(|key| tr(lang, key).to_owned())
            .to_vec(),
        rows: rows.collect(),
    }
}

/// The heat each load of `study` brings in; what comes out is negative.
pub(crate) fn heat_flows(
    words: &Words,
    a: Option<&Analysis>,
    study: &Study,
    v: &HeatValues,
) -> Table {
    let (lang, f) = (words.lang, words.format);
    let rows = v.flows.iter().filter_map(|flow| {
        let load = study.loads.iter().find(|l| l.id == flow.item);
        // Or the flow case that passes it.
        let name = match load {
            Some(l) => &l.name,
            None => &a?.study(flow.item)?.name,
        };
        Some(vec![Cell::text(name), Cell::of(f, v.measures(), flow.heat)])
    });
    Table {
        heads: vec![
            tr(lang, "ana_col_load").to_owned(),
            head(tr(lang, "ana_col_heat"), f, v.measures()),
        ],
        rows: rows.collect(),
    }
}

/// The moments kept of a study of heat over time.
pub(crate) fn moments(words: &Words, v: &HeatValues) -> Table {
    let f = words.format;
    let column = |key, what| head(tr(words.lang, key), f, what);
    let degrees = |celsius| Cell::of(f, Q::Temperature, celsius + ZERO_CELSIUS);
    let row = |m: &MomentValue| {
        let time = Cell::of(f, Q::Time, m.time);
        vec![time, degrees(m.lowest), degrees(m.highest)]
    };
    Table {
        heads: vec![
            column("ana_col_time", Q::Time),
            column("ana_col_lowest", Q::Temperature),
            column("ana_col_highest", Q::Temperature),
        ],
        rows: v.moments.iter().map(row).collect(),
    }
}

/// The modes: number, frequency, what each mostly does, and the shares of
/// mass and inertia; below them what the modes have together. The columns are
/// narrow, so that all of them can be seen at once.
pub(crate) fn modes(words: &Words, v: &FrequencyValues, fields: Option<&Fields>) -> Table {
    let shape = fields.and_then(|f| Shape::of(&f.skin));
    let steps = fields.map_or(&[][..], |f| &f.steps);
    let (lang, f) = (words.lang, words.format);
    let turning = v.modes.iter().any(|m| m.turning.is_some());
    let mut heads = vec![
        tr(lang, "ana_mode").to_owned(),
        head(tr(lang, "ana_col_frequency"), f, Q::Frequency),
        tr(lang, "ana_col_motion").to_owned(),
    ];
    let mut shares = vec!["X %", "Y %", "Z %"];
    if turning {
        shares.extend(["RX %", "RY %", "RZ %"]);
    }
    heads.extend(shares.iter().map(|s| (*s).to_owned()));
    let shares_of = |m: &ModeValue| {
        let mut out = m.participation.to_vec();
        if turning {
            out.extend(m.turning.unwrap_or_default());
        }
        out
    };
    let mut together = vec![0.0; shares.len()];
    let mut rows = Vec::new();
    for (i, m) in v.modes.iter().enumerate() {
        let own = shares_of(m);
        (together.iter_mut().zip(&own)).for_each(|(sum, v)| *sum += v);
        let mut row = vec![
            Cell::text((i + 1).to_string()),
            Cell::of(f, Q::Frequency, m.frequency),
            Cell::text(mode_words(lang, m, shape.as_ref(), steps.get(i))),
        ];
        row.extend(own.into_iter().map(Cell::percent));
        rows.push(row);
    }
    let none = || Cell::text("");
    let mut sum = vec![Cell::text(tr(lang, "ana_together")), none(), none()];
    sum.extend(together.into_iter().map(Cell::percent));
    rows.push(sum);
    Table { heads, rows }
}

/// The period and the effective mass of each mode and what the modes up to it have
/// together, along X, Y and Z.
pub(crate) fn effective_mass(words: &Words, v: &FrequencyValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = vec![
        tr(lang, "ana_mode").to_owned(),
        head(tr(lang, "ana_col_period"), f, Q::Time),
    ];
    heads.extend(heads_of(lang, "ana_col_mass", f, Q::Mass));
    let share = |axis| format!("{} {axis} %", tr(lang, "ana_col_cumulated"));
    heads.extend(["X", "Y", "Z"].map(share));
    let mut sum = [0.0; 3];
    let rows = v.modes.iter().enumerate().map(|(i, m)| {
        for (sum, p) in sum.iter_mut().zip(m.participation) {
            *sum += p;
        }
        let mut row = vec![
            Cell::text((i + 1).to_string()),
            Cell::of(f, Q::Time, 1.0 / m.frequency),
        ];
        row.extend(vector(f, Q::Mass, m.participation.map(|p| p * v.mass)));
        row.extend(sum.map(Cell::percent));
        row
    });
    let rows = rows.collect();
    Table { heads, rows }
}

/// What each restraint carries, with their sum and that of the loads.
pub(crate) fn reactions(words: &Words, study: &Study, v: &StaticValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = vec![tr(lang, "ana_rep_name").to_owned()];
    heads.extend(heads_of(lang, "ana_rep_force", f, Q::Force));
    heads.extend(heads_of(lang, "ana_rep_moment", f, Q::Moment));
    let mut rows: Vec<Vec<Cell>> = Vec::new();
    for r in &v.reactions {
        let of = study.restraints.iter().find(|i| i.id == r.item);
        let mut row = vec![Cell::text(of.map_or("", |i| i.name.as_str()))];
        row.extend(vector(f, Q::Force, clean(r.force)));
        row.extend(vector(f, Q::Moment, clean(r.moment)));
        rows.push(row);
    }
    let mut sum = |key: &str, force: [f64; 3]| {
        let mut row = vec![Cell::text(tr(lang, key))];
        row.extend(vector(f, Q::Force, clean(force)));
        row.extend((0..3).map(|_| Cell::text("")));
        rows.push(row);
    };
    sum("ana_all_restraints", v.reaction);
    if let Some(applied) = v.applied {
        sum("ana_all_loads", applied);
    }
    Table { heads, rows }
}

/// How far loads and restraints are from balance: the force left over, and
/// its part of the largest of the two and of the single reactions. Loads that
/// cancel each other, as a moment does, may leave nothing of all these: then
/// what is left is held against the force that does their work,
/// `2 U / u` with the energy `U` and the largest displacement `u`.
pub(crate) fn unbalanced(v: &StaticValues) -> Option<(f64, f64)> {
    let applied = DVec3::from(v.applied?);
    let held = DVec3::from(v.reaction);
    let rest = (applied + held).length();
    let single = v.reactions.iter().map(|r| DVec3::from(r.force).length());
    let sums = [applied.length(), held.length()];
    let most = kangal_field::largest(sums.into_iter().chain(single));
    // J to N mm.
    let working = 2000.0 * v.energy.unwrap_or(0.0) / v.max_displacement;
    if rest <= ROUNDING * working {
        return Some((rest, rest / working));
    }
    Some((rest, if most == 0.0 { 0.0 } else { rest / most }))
}

/// A force that is this part of those at work is what the equations leave over.
const ROUNDING: f64 = 1e-6;

/// What each body of several does: how far it moves, its stress and how far
/// it is from yielding.
pub(crate) fn bodies(words: &Words, solved: &Solved, step: usize) -> Table {
    let (lang, f) = (words.lang, words.format);
    let Some(step) = solved.fields.steps.get(step) else {
        return Table::default();
    };
    let stress = !step.von_mises.is_empty();
    let mut heads = vec![tr(lang, "ana_col_body").to_owned()];
    heads.push(head(tr(lang, "ana_rep_displacement"), f, Q::Length));
    if stress {
        heads.push(head(tr(lang, "ana_rep_stress"), f, Q::Pressure));
        heads.push(tr(lang, "ana_safety").to_owned());
    }
    let row = |p: &Part| {
        let [moved, von_mises] = solved.largest(p, step);
        let mut row = vec![Cell::text(&p.name), Cell::of(f, Q::Length, moved)];
        if stress {
            row.push(Cell::of(f, Q::Pressure, von_mises));
            row.push(number_cell(f, Q::Real, safety(p.yields, von_mises)));
        }
        row
    };
    let several = solved.parts.len() > 1;
    let rows = solved.parts.iter().filter(|_| several).map(row).collect();
    Table { heads, rows }
}

/// What each connection but the bolts carries, and how it stands.
pub(crate) fn connections(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = vec![
        tr(lang, "ana_rep_name").to_owned(),
        tr(lang, "ana_col_behaviour").to_owned(),
        tr(lang, "ana_rep_state").to_owned(),
    ];
    heads.extend(heads_of(lang, "ana_rep_force", f, Q::Force));
    heads.extend([
        head(tr(lang, "ana_col_area"), f, Q::Area),
        head(tr(lang, "ana_col_pressure"), f, Q::Pressure),
        head(tr(lang, "ana_col_gap"), f, Q::Length),
    ]);
    let row = |(name, j): (&String, &JointValue)| {
        let what = a.connection(j.connection).map(|c| c.behaviour);
        let touches = what.is_some_and(|b| b.is_contact());
        let mut row = vec![
            Cell::text(name),
            Cell::text(what.map_or("", |b| tr(lang, b.said()))),
            Cell::text(tr(lang, j.state.key())),
        ];
        row.extend(vector(f, Q::Force, clean(j.force)));
        for (q, v) in [
            (Q::Area, j.area),
            (Q::Pressure, j.pressure),
            (Q::Length, j.gap),
        ] {
            row.push(number_cell(f, q, touches.then_some(v)));
        }
        row
    };
    let names = names(a, joints);
    let rows = names.iter().zip(joints);
    let rows = rows.filter(|j| j.1.tension.is_none()).map(row).collect();
    Table { heads, rows }
}

/// The bolts: the tension they were tightened to and have now, and what
/// they carry.
pub(crate) fn bolts(words: &Words, a: &Analysis, joints: &[JointValue]) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = vec![
        tr(lang, "ana_rep_name").to_owned(),
        head(tr(lang, "ana_col_preload"), f, Q::Force),
        head(tr(lang, "ana_col_tension"), f, Q::Force),
    ];
    heads.extend(heads_of(lang, "ana_rep_force", f, Q::Force));
    heads.extend(heads_of(lang, "ana_rep_moment", f, Q::Moment));
    let row = |(name, j): (&String, &JointValue)| {
        let preload = match a.connection(j.connection).map(|c| c.behaviour) {
            Some(Behaviour::Bolt(b)) => b.preload,
            _ => None,
        };
        let mut row = vec![
            Cell::text(name),
            number_cell(f, Q::Force, preload),
            number_cell(f, Q::Force, j.tension),
        ];
        row.extend(vector(f, Q::Force, clean(j.force)));
        row.extend(vector(f, Q::Moment, clean(j.moment)));
        row
    };
    let names = names(a, joints);
    let rows = names.iter().zip(joints);
    let rows = rows.filter(|j| j.1.tension.is_some()).map(row).collect();
    Table { heads, rows }
}

/// What each mesh of a refinement gave.
pub(crate) fn passes(words: &Words, v: &StaticValues) -> Table {
    let (lang, f) = (words.lang, words.format);
    let heads = vec![
        tr(lang, "ana_rep_pass").to_owned(),
        tr(lang, "ana_rep_elements").to_owned(),
        tr(lang, "ana_rep_error").to_owned(),
        head(tr(lang, "ana_rep_displacement"), f, Q::Length),
        head(tr(lang, "ana_rep_stress"), f, Q::Pressure),
    ];
    let row = |(i, p): (usize, &crate::analysis::PassValue)| {
        vec![
            Cell::text((i + 1).to_string()),
            Cell::text(p.elements.to_string()),
            number_cell(f, Q::Real, p.error),
            Cell::of(f, Q::Length, p.max_displacement),
            Cell::of(f, Q::Pressure, p.max_von_mises),
        ]
    };
    let rows = v.passes.iter().enumerate().map(row).collect();
    Table { heads, rows }
}

/// The same of a study that is no static case: `by_stress` when it watched
/// its largest stress.
pub(crate) fn rounds(words: &Words, solution: &Solution, by_stress: bool) -> Table {
    let (lang, f) = (words.lang, words.format);
    if let Numbers::Form(_) = &solution.values {
        return field_rounds(words, solution);
    }
    let (name, what) = match (&solution.values, by_stress) {
        (Numbers::Frequency(_), _) => ("ana_rep_round_frequency", Q::Frequency),
        (Numbers::Buckling(_), _) => ("ana_rep_round_factor", Q::Real),
        (Numbers::Heat(_), _) => ("ana_rep_round_heat", Q::Temperature),
        (_, true) => ("ana_rep_stress", Q::Pressure),
        (_, false) => ("ana_rep_displacement", Q::Length),
    };
    // Temperatures are kept in °C and shown from K.
    let zero = match what {
        Q::Temperature => ZERO_CELSIUS,
        _ => 0.0,
    };
    let heads = vec![
        tr(lang, "ana_rep_pass").to_owned(),
        tr(lang, "ana_rep_elements").to_owned(),
        tr(lang, "ana_rep_nodes").to_owned(),
        tr(lang, "ana_rep_error").to_owned(),
        head(tr(lang, name), f, what),
        tr(lang, "ana_rep_change").to_owned(),
    ];
    let row = |(i, r): (usize, &RoundValue)| {
        vec![
            Cell::text((i + 1).to_string()),
            Cell::text(r.elements.to_string()),
            Cell::text(r.nodes.to_string()),
            number_cell(f, Q::Real, r.error),
            number_cell(f, what, r.value.map(|v| v + zero)),
            number_cell(f, Q::Real, r.change),
        ]
    };
    let rows = solution.rounds.iter().enumerate().map(row).collect();
    Table { heads, rows }
}

/// The same of a field: how wrong it is in percent is not known.
fn field_rounds(words: &Words, solution: &Solution) -> Table {
    let (lang, f) = (words.lang, words.format);
    let resonates = matches!(&solution.values, Numbers::Form(v) if v.form == RESONATOR.id);
    let (name, what) = match resonates {
        true => ("ana_rep_round_frequency", Q::Frequency),
        false => ("ana_rep_round_energy", Q::Energy),
    };
    // Of what goes through ports there is no such value.
    let valued = solution.rounds.iter().any(|r| r.value.is_some());
    let mut heads = ["ana_rep_pass", "ana_rep_elements", "ana_rep_nodes"]
        .map(|key| tr(lang, key).to_owned())
        .to_vec();
    if valued {
        heads.push(head(tr(lang, name), f, what));
    }
    heads.push(tr(lang, "ana_rep_change").to_owned());
    let row = |(i, r): (usize, &RoundValue)| {
        let mut row = vec![
            Cell::text((i + 1).to_string()),
            Cell::text(r.elements.to_string()),
            Cell::text(r.nodes.to_string()),
        ];
        if valued {
            row.push(number_cell(f, what, r.value));
        }
        row.push(number_cell(f, Q::Real, r.change));
        row
    };
    let rows = solution.rounds.iter().enumerate().map(row).collect();
    Table { heads, rows }
}

/// Places with a value: `name` is the head of the value.
pub(crate) fn at_points(
    words: &Words,
    name: &str,
    what: Q,
    points: &[(DVec3, Option<f64>)],
) -> Table {
    let (lang, f) = (words.lang, words.format);
    let mut heads = vec![tr(lang, "ana_col_point").to_owned()];
    heads.push(head(name, f, what));
    heads.extend(["X", "Y", "Z"].map(|axis| head(axis, f, Q::Length)));
    let row = |(i, (at, value)): (usize, &(DVec3, Option<f64>))| {
        let mut row = vec![Cell::text((i + 1).to_string())];
        row.push(number_cell(f, what, *value));
        row.extend(vector(f, Q::Length, at.to_array()));
        row
    };
    let rows = points.iter().enumerate().map(row).collect();
    Table { heads, rows }
}

pub(crate) fn peaks(words: &Words, name: &str, values: &Values, peaks: &[Peak]) -> Table {
    let points: Vec<_> = (peaks.iter().map(|p| (p.place.at, Some(p.value)))).collect();
    at_points(words, name, values.what, &points)
}

#[cfg(test)]
#[path = "result_tables_tests.rs"]
mod tests;
