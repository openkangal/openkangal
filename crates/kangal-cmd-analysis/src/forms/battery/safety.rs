// SPDX-License-Identifier: AGPL-3.0-or-later
//! Battery Safety study: one cell runs away, or all stand in an oven; does it
//! go over to the others, also when the heat is a third more or less?

use super::asked::Asked;
use super::place::{cells, load, neighbours, picture, Between, CellBody};
use super::{failed, settings, why};
use crate::analysis::{FormCell, FormValues, Line, Settings, Values, Weight, BATTERY_SAFETY};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_battery::runaway::{
    heat, stops_at, Contents, Group, Heating, Path, Told, HEAT_DOUBT, PATH_DOUBT,
};
use kangal_battery::Cell;

pub(super) struct SafetyEngine;

/// Of still air at about 250 °C, W/(m·K).
const AIR: f64 = 0.042;
const SQUARE: f64 = 1e-6;
const POINTS: usize = 200;
const PICTURES: usize = 40;
/// A line in the chart for each cell up to so many.
const LINES: usize = 12;
const BALANCED: f64 = 0.01;

/// The heat a cell sets free, J: typed, or the larger of what its reactions
/// give by their measured heats and the electric energy it holds.
fn heat_of(s: &Settings, cell: &Cell) -> f64 {
    let typed = s.get("heat");
    if typed > 0.0 {
        return typed;
    }
    let reactions = Contents::of(cell.capacity).heat();
    reactions.max(cell.energy(0.0, s.get("charge")))
}

/// What radiates between two alike grey faces that see little else of each
/// other.
fn both_black(emissivity: f64) -> f64 {
    match emissivity > 0.0 {
        true => 1.0 / (2.0 / emissivity - 1.0),
        false => 0.0,
    }
}

fn group(s: &Settings, cell: &Cell, bodies: &[CellBody], near: &[Between]) -> Group {
    let barrier = s.chosen("between") == "barrier";
    let filling = if barrier { s.get("conducts") } else { AIR };
    let emissivity = s.get("emissivity");
    let path = |b: &Between| Path {
        cells: b.cells,
        conducts: filling * b.conducts,
        radiates: if barrier {
            0.0
        } else {
            both_black(emissivity) * b.sees
        },
    };
    // The smallest skin: the least heat goes away.
    let area = bodies.iter().map(|b| b.area).fold(f64::INFINITY, f64::min) * SQUARE;
    Group {
        count: bodies.len(),
        contents: Contents::of(cell.capacity).with_heat(heat_of(s, cell)),
        heat_capacity: cell.heat_capacity,
        inside: cell.inside,
        paths: near.iter().map(path).collect(),
        film: s.get("film") * area,
        radiates: emissivity * area,
    }
}

/// W/K between two cells near 500 K, the most of all pairs.
fn passes(group: &Group) -> f64 {
    const AT: f64 = 500.0;
    let all = group
        .paths
        .iter()
        .map(|p| p.conducts + 4.0 * 5.670_374e-8 * AT.powi(3) * p.radiates);
    all.fold(0.0, kangal_field::larger)
}

/// The nominal case, and those for a doubter and for one who hopes.
const CASES: [(&str, f64, f64); 3] = [
    ("As given", 1.0, 1.0),
    ("More heat, more of it passes", HEAT_DOUBT, PATH_DOUBT),
    (
        "Less heat, less of it passes",
        1.0 / HEAT_DOUBT,
        1.0 / PATH_DOUBT,
    ),
];

/// K of the hottest cell that did not run away.
fn held(told: &Told) -> Option<f64> {
    let own = told.fates.iter().filter(|f| f.ran_away.is_none());
    own.map(|f| f.hottest).reduce(kangal_field::larger)
}

fn text(s: &str) -> FormCell {
    s.to_owned().into()
}

fn or_dash(v: Option<f64>) -> FormCell {
    v.map_or_else(|| text("-"), FormCell::from)
}

fn tables(out: FormValues, bodies: &[CellBody], all: &[Told]) -> FormValues {
    let row = |(b, f): (&CellBody, &kangal_battery::runaway::Fate)| {
        vec![
            text(&b.name),
            or_dash(f.ran_away),
            f.hottest.into(),
            f.at.into(),
        ]
    };
    let case = |((name, heats, passes), t): (&(&str, f64, f64), &Told)| {
        vec![
            text(name),
            (*heats).into(),
            (*passes).into(),
            (t.ran_away() as f64).into(),
            or_dash(held(t)),
        ]
    };
    out.table("cells", bodies.iter().zip(&all[0].fates).map(row).collect())
        .table("doubt", CASES.iter().zip(all).map(case).collect())
}

/// The lines of the cells that got hottest.
fn lines(bodies: &[CellBody], told: &Told) -> Vec<Line> {
    let mut order: Vec<usize> = (0..bodies.len()).collect();
    order.sort_by(|a, b| told.fates[*b].hottest.total_cmp(&told.fates[*a].hottest));
    order.truncate(LINES);
    order.sort_unstable();
    let line = |c: usize| {
        let points = told.moments.iter().map(|(t, k)| [*t, k[c]]);
        (bodies[c].name.clone(), points.collect())
    };
    order.into_iter().map(line).collect()
}

fn verdict(out: FormValues, heating: Heating, all: &[Told], first: Option<&str>) -> FormValues {
    let [given, worse] = [&all[0], &all[1]];
    let more = 100.0 * (HEAT_DOUBT - 1.0);
    let Heating::One { cell, .. } = heating else {
        let count = given.ran_away();
        return match (count, worse.ran_away()) {
            (0, 0) => out.say(
                Weight::Good,
                format!("No cell runs away in this oven, nor with {more:.0} % more heat."),
            ),
            (0, n) => out.say(
                Weight::Warning,
                format!(
                    "No cell runs away in this oven, but {n} would with {more:.0} % more heat: \
                     that is within the doubt."
                ),
            ),
            (n, _) => out.say(
                Weight::Critical,
                format!("{n} cells run away in this oven."),
            ),
        };
    };
    let name = first.unwrap_or("The first cell");
    if given.fates[cell].ran_away.is_none() {
        return out.say(
            Weight::Warning,
            format!(
                "{name} never ran away: the heater is too weak or the time too short, so nothing \
                 is said about the others."
            ),
        );
    }
    let others = given.ran_away() - 1;
    if given.spreads(heating) {
        return out.say(
            Weight::Critical,
            format!("It spreads: after {name} {others} more run away."),
        );
    }
    if worse.spreads(heating) {
        return out.say(
            Weight::Critical,
            format!(
                "It stays in {name} as given, but spreads when a cell sets {more:.0} % more heat \
                 free and as much more passes: that is within the doubt, so do not rely on it."
            ),
        );
    }
    out.say(
        Weight::Good,
        format!(
            "By conduction and radiation it stays in {name}, also with {more:.0} % more heat of \
             which {more:.0} % more passes."
        ),
    )
}

impl OnBodies for SafetyEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job, &BATTERY_SAFETY)?;
        let (l, of_cells) = load(job)?;
        let own = cells(job, bodies, l)?;
        let asked = Asked::of(l, &of_cells)?;
        let near = neighbours(&own, s.get("reach"))?;
        let group = group(&s, &asked.cell, &own, &near);
        let heating = match s.chosen("begins") {
            "oven" => Heating::Oven,
            _ => {
                let first = s.count("first");
                if first > own.len() {
                    return Err(why(format!(
                        "cell {first} is to run away first, but there are {}",
                        own.len()
                    )));
                }
                Heating::One {
                    cell: first - 1,
                    power: s.get("power"),
                }
            }
        };
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let warmths = [s.get("start"), s.get("around")];
        let time = s.get("time");
        let ran = |heats: f64, paths: f64| {
            let own = group.doubted(heats, paths);
            heat(&own, heating, warmths, time, POINTS, &watch.stopped).map_err(failed)
        };
        let all = CASES
            .iter()
            .map(|(_, heats, paths)| ran(*heats, *paths))
            .collect::<Result<Vec<Told>, AnalysisError>>()?;
        let told = &all[0];
        let passes = passes(&group);
        let mut out = FormValues::of(&BATTERY_SAFETY)
            .number("ran_away", told.ran_away() as f64)
            .number(
                "hottest",
                told.fates
                    .iter()
                    .map(|f| f.hottest)
                    .fold(0.0, kangal_field::larger),
            )
            .number("heat", group.contents.heat())
            .chart("temperature", lines(&own, told));
        if let Some(v) = held(told) {
            out = out.number("next", v);
        }
        let first = told
            .fates
            .iter()
            .filter_map(|f| f.ran_away)
            .reduce(f64::min);
        if let Some(v) = first {
            out = out.number("first_at", v);
        }
        if passes > 0.0 {
            out = out.number("passes", passes);
        }
        out = tables(out, &own, &all);
        let named = match heating {
            Heating::One { cell, .. } => Some(own[cell].name.as_str()),
            Heating::Oven => None,
        };
        out = verdict(out, heating, &all, named);
        // How much less would be enough?
        if named.is_some() && first.is_some() && passes > 0.0 {
            let enough =
                stops_at(&group, heating, warmths, time, &watch.stopped).map_err(failed)?;
            out = match enough {
                Some(times) if times < 1.0 => out.number("may_pass", times * passes).say(
                    Weight::Note,
                    format!(
                        "It would stop with {:.3} W/K between two cells instead of {passes:.3} \
                             W/K (reckoned with {:.0} % more heat): wider gaps, or a barrier that \
                             conducts so much less.",
                        times * passes,
                        100.0 * (HEAT_DOUBT - 1.0)
                    ),
                ),
                Some(_) => out,
                None => out.say(
                    Weight::Note,
                    "Even two hundred times less heat between the cells would not stop it: the \
                     heat reaches the others from the surroundings, or they have no way to give \
                     it away.",
                ),
            };
        }
        out = notes(out, &s, &asked, &own, &near, told);
        let every = told.moments.len().div_ceil(PICTURES).max(1);
        let last = told.moments.len() - 1;
        let shown = told.moments.iter().enumerate();
        let shown = shown.filter(|(n, _)| n % every == 0 || *n == last);
        let (fields, parts) = picture(bodies, &own, shown.map(|(_, m)| m.clone()));
        // The hottest moment.
        let hot = |f: &crate::analysis_fields::Step| {
            f.temperature
                .iter()
                .copied()
                .fold(0.0, kangal_field::larger)
        };
        let hottest = fields.steps.iter().enumerate();
        let hottest = hottest.max_by(|a, b| hot(a.1).total_cmp(&hot(b.1)));
        out = out.first_shown(hottest.map_or(0, |h| h.0));
        Ok(Computed {
            values: Values::Form(out),
            elements: own.len(),
            meshes: Vec::new(),
            parts,
            fields,
        })
    }
}

/// What the numbers stand on and leave out.
fn notes(
    mut out: FormValues,
    s: &Settings,
    asked: &Asked,
    own: &[CellBody],
    near: &[Between],
    told: &Told,
) -> FormValues {
    if own.len() > 1 && near.is_empty() {
        out = out.say(
            Weight::Warning,
            format!(
                "No two cells are closer than {} mm, so none heats another here.",
                s.get("reach")
            ),
        );
    }
    let gap = near.iter().map(|b| b.gap).reduce(f64::min);
    if let Some(gap) = gap {
        out = out.say(
            Weight::Note,
            format!(
                "{} pairs of cells lie beside each other, the nearest {gap:.1} mm apart.",
                near.len()
            ),
        );
    }
    if asked.cell.name.contains("iron") {
        out = out.say(
            Weight::Warning,
            "The reactions are those of cobalt oxide. Iron phosphate sets less heat free and \
             begins later: this is for a doubter.",
        );
    }
    for doubt in asked.doubts(own) {
        out = out.say(Weight::Warning, doubt);
    }
    if !(told.balance.abs() <= BALANCED) {
        out = out.say(
            Weight::Warning,
            format!(
                "{:.1} % of the heat is not accounted for: do not trust the numbers.",
                100.0 * told.balance.abs()
            ),
        );
    }
    let by = match s.get("heat") > 0.0 {
        true => "The heat of a cell is that typed.",
        false => {
            "The heat of a cell is the larger of what its reactions gave in the calorimeter and \
             the electric energy in it; measured cells give from about that to twice as much. \
             Type a measured one."
        }
    };
    out.say(Weight::Note, by)
        .say(
            Weight::Warning,
            "Not in it: the hot gas and the particles a cell blows out, their fire, and the \
             current that flows from the cells beside it. They carry heat past gaps and \
             barriers. A pack is only shown to be safe by a test.",
        )
        .say(
            Weight::Note,
            format!(
                "The reactions were measured on full cells with graphite and cobalt oxide. In an \
                 oven of 155 °C the study lets such a cell run away after 34 minutes, the test \
                 took 51. The doubt of {:.0} % is a rule of this study.",
                100.0 * (HEAT_DOUBT - 1.0)
            ),
        )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_battery::library;

    #[test]
    fn a_barrier_takes_the_place_of_air_and_radiation() {
        let usual = Filled::usual(&BATTERY_SAFETY);
        let cell = library::known("power_18650").unwrap().cell;
        let near = [Between {
            cells: [0, 1],
            conducts: 0.5,
            sees: 1e-3,
            gap: 2.0,
        }];
        let body = |_| CellBody {
            body: 0,
            name: "Cell".into(),
            form: super::super::place::Form::Block,
            low: glam::DVec3::ZERO,
            high: glam::DVec3::ONE,
            area: 4000.0,
            volume: 17_000.0,
        };
        let bodies: Vec<CellBody> = (0..2).map(body).collect();
        let air = group(&usual.settings, &cell, &bodies, &near);
        assert!((air.paths[0].conducts - 0.5 * AIR).abs() < 1e-12);
        assert!((air.paths[0].radiates - 1e-3 / 1.5).abs() < 1e-12);
        assert!((air.film - 7.0 * 4e-3).abs() < 1e-12);
        let set = usual.with("between", 1.0).unwrap().settings;
        let filled = group(&set, &cell, &bodies, &near);
        assert_eq!(filled.paths[0].radiates, 0.0);
        assert!((filled.paths[0].conducts - 0.025).abs() < 1e-12);
        // 2.8 Ah at 3.6 V hold more than the reactions gave.
        let heat = air.contents.heat();
        assert!((30e3..45e3).contains(&heat), "{heat}");
        let typed = usual.with("heat", 5e4).unwrap().settings;
        let own = group(&typed, &cell, &bodies, &near).contents.heat();
        assert!((own - 5e4).abs() < 1e-6);
    }
}
