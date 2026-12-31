// SPDX-License-Identifier: AGPL-3.0-or-later
//! Battery Pack study: the settings and the drawn cells as `kangal-battery`
//! takes them, and what came of it as numbers, tables, charts and a picture.

use super::asked::Asked;
use super::place::{cells, load, picture, sort, CellBody};
use super::said::judged;
use super::{failed, settings, why};
use crate::analysis::{FormCell, FormValues, Line, Settings, Values, BATTERY_PACK, HEAT_OF_CELLS};
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_battery::{
    run, Cell, Cooling, Draw, Feed, Load, Outcome as Ran, Pack, Start, Stream, Wiring,
};

pub(super) struct PackEngine;

/// ohm in a mohm, m² in a mm².
const MILLI: f64 = 1e-3;
const SQUARE: f64 = 1e-6;
/// Points of each line and steps of the picture, about.
const POINTS: usize = 150;
const PICTURES: usize = 30;

fn wiring(s: &Settings) -> Wiring {
    Wiring {
        joint: MILLI * s.get("joint"),
        rail: MILLI * s.get("rail"),
        link: MILLI * s.get("link"),
        feed: match s.chosen("feed") {
            "both_ends" => Feed::BothEnds,
            _ => Feed::OneEnd,
        },
    }
}

/// The load; `curve` is the table of the study, `whole` the capacity of a
/// row, Ah.
fn drawn(s: &Settings, curve: &[[f64; 2]], whole: f64) -> Load {
    let longest = s.get("longest");
    let even = |draw, value| Load::constant(draw, value, longest);
    let table = |draw| {
        let mut points = curve.to_vec();
        // What stands first holds from the beginning.
        if let Some(first) = points.first().copied().filter(|p| p[0] > 0.0) {
            points.insert(0, [0.0, first[1]]);
        }
        Load {
            draw,
            points,
            again: s.is_on("again"),
            longest,
        }
    };
    match s.chosen("draw") {
        "current" => even(Draw::Current, s.get("current")),
        "power" => even(Draw::Power, s.get("power")),
        "current_table" => table(Draw::Current),
        "power_table" => table(Draw::Power),
        _ => even(Draw::Current, s.get("rate") * whole),
    }
}

fn cooling(s: &Settings, cells: &[CellBody]) -> Cooling {
    let by = |c: &CellBody| match s.chosen("cooling") {
        "none" => 0.0,
        "plate" => 1.0 / s.get("contact"),
        _ => s.get("film") * SQUARE * c.area,
    };
    let carries = s.get("carries");
    Cooling {
        to_coolant: cells.iter().map(by).collect(),
        coolant: s.get("coolant"),
        streams: vec![Stream {
            cells: (0..cells.len()).collect(),
            carries: (carries > 0.0).then_some(carries),
        }],
        between: Vec::new(),
    }
}

/// A pack of `count` cells, the weak one among them.
fn pack(
    s: &Settings,
    of_cells: &Settings,
    cell: Cell,
    count: usize,
) -> Result<Pack, AnalysisError> {
    let beside = s.count("beside");
    if count % beside != 0 {
        return Err(why(format!(
            "{count} cells do not make whole rows of {beside}: pick the cells that miss, or \
             change the number beside each other"
        )));
    }
    let mut out = Pack::even(cell, beside, count / beside, wiring(s));
    let weak = of_cells.count("weak");
    if weak > count {
        return Err(why(format!(
            "cell {weak} is to be the weak one, but there are {count}"
        )));
    }
    if weak > 0 {
        let own = &mut out.cells[weak - 1];
        own.capacity = of_cells.get("weak_capacity");
        own.resistance = of_cells.get("weak_resistance");
    }
    Ok(out)
}

fn text(s: &str) -> FormCell {
    s.to_owned().into()
}

/// Values of the cells at a moment as one.
fn all_of(m: &kangal_battery::Moment, column: usize) -> impl Iterator<Item = f64> + '_ {
    m.cells.iter().map(move |c| c[column])
}

fn least(all: impl Iterator<Item = f64>) -> f64 {
    all.reduce(|a, b| if b < a || b.is_nan() { b } else { a })
        .unwrap_or(f64::NAN)
}

fn most(all: impl Iterator<Item = f64>) -> f64 {
    all.fold(f64::NEG_INFINITY, kangal_field::larger)
}

/// The largest current of a cell over the mean of its row.
fn uneven(pack: &Pack, ran: &Ran) -> f64 {
    let rows = ran.moments.iter().flat_map(|m| {
        m.cells.chunks(pack.beside).map(|row| {
            let mean = row.iter().map(|c| c[1]).sum::<f64>().abs() / row.len() as f64;
            let most = row
                .iter()
                .map(|c| c[1].abs())
                .fold(0.0, kangal_field::larger);
            (most, mean)
        })
    });
    // At rest there is nothing to share.
    let rows: Vec<(f64, f64)> = rows.collect();
    let whole = most(rows.iter().map(|r| r.1));
    let loaded = rows.iter().filter(|r| r.1 > 0.05 * whole && r.1 > 0.0);
    most(loaded.map(|r| r.0 / r.1)).max(1.0)
}

fn values(pack: &Pack, bodies: &[CellBody], ran: &Ran) -> FormValues {
    let time = ran.time();
    let mean = |joule: f64| if time > 0.0 { joule / time } else { 0.0 };
    let left = |c: usize| ran.moments.last().map_or(f64::NAN, |m| m.cells[c][0]);
    let row = |(n, (b, c)): (usize, (&CellBody, &kangal_battery::CellSum))| {
        vec![
            text(&b.name),
            ((n / pack.beside + 1) as f64).into(),
            c.hottest.into(),
            mean(c.heat).into(),
            c.given.into(),
            (100.0 * left(n)).into(),
            c.most_current.into(),
            c.lowest.into(),
        ]
    };
    let line = |name: &str, of: &dyn Fn(&kangal_battery::Moment) -> f64| -> Line {
        let points = ran.moments.iter().map(|m| [m.time, of(m)]);
        (name.to_owned(), points.collect())
    };
    let heat = |(n, b): (usize, &CellBody)| line(&b.name, &|m| m.cells[n][2]);
    let all_heat: f64 = ran.cells.iter().map(|c| c.heat).sum();
    let end = ran.moments.last();
    let apart = ran
        .moments
        .iter()
        .map(|m| most(all_of(m, 3)) - least(all_of(m, 3)));
    FormValues::of(&BATTERY_PACK)
        .number("lasts", time)
        .number("energy", ran.energy)
        .number("given", ran.given)
        .number(
            "left",
            end.map_or(f64::NAN, |m| 100.0 * least(all_of(m, 0))),
        )
        .number("voltage", end.map_or(f64::NAN, |m| m.voltage))
        .number("warmest", ran.warmest().1)
        .number("apart", most(apart))
        .number("heat", mean(all_heat))
        .number("uneven", uneven(pack, ran))
        .table(
            "cells",
            bodies.iter().zip(&ran.cells).enumerate().map(row).collect(),
        )
        .table(
            "energy",
            [
                ("Given to the load", ran.energy),
                ("Heat of the cells", all_heat),
                ("Heat of joints, rails and links", ran.in_wiring),
                ("Taken by the coolant", ran.cooled),
            ]
            .map(|(name, joule)| vec![text(name), joule.into()])
            .to_vec(),
        )
        .chart("voltage", vec![line("pack", &|m| m.voltage)])
        .chart("current", vec![line("pack", &|m| m.current)])
        .chart(
            "charge",
            vec![
                line("fullest cell", &|m| 100.0 * most(all_of(m, 0))),
                line("emptiest cell", &|m| 100.0 * least(all_of(m, 0))),
            ],
        )
        .chart(
            "temperature",
            vec![
                line("warmest cell", &|m| most(all_of(m, 3))),
                line("coolest cell", &|m| least(all_of(m, 3))),
            ],
        )
        .chart(HEAT_OF_CELLS, bodies.iter().enumerate().map(heat).collect())
}

impl OnBodies for PackEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = settings(job, &BATTERY_PACK)?;
        let (l, of_cells) = load(job)?;
        let mut drawn_cells = cells(job, bodies, l)?;
        sort(&mut drawn_cells, s.chosen("order"));
        // Studies of heat find the heat of a body by its name.
        let twice = |c: &&CellBody| drawn_cells.iter().filter(|d| d.name == c.name).count() > 1;
        if let Some(c) = drawn_cells.iter().find(twice) {
            return Err(why(format!(
                "two cells are called {}: give each a name of its own",
                c.name
            )));
        }
        let asked = Asked::of(l, &of_cells)?;
        let pack = pack(&s, &of_cells, asked.cell.clone(), drawn_cells.len())?;
        let whole = pack.beside as f64 * asked.cell.capacity;
        let load = drawn(&s, &job.study.curve, whole);
        let start = Start {
            charge: s.get("charge"),
            kelvin: s.get("start"),
        };
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let cooling = cooling(&s, &drawn_cells);
        let ran = run(&pack, &load, &cooling, start, POINTS, &watch.stopped).map_err(failed)?;
        let mut values = values(&pack, &drawn_cells, &ran);
        if let Some(rows) = asked.constants() {
            values = values.table("constants", rows);
        }
        values = judged(values, &asked, &pack, &drawn_cells, &ran);
        let every = ran.moments.len().div_ceil(PICTURES).max(1);
        let last = ran.moments.len() - 1;
        let shown = ran.moments.iter().enumerate();
        let shown = shown.filter(|(n, _)| n % every == 0 || *n == last);
        let shown = shown.map(|(_, m)| (m.time, all_of(m, 3).collect()));
        let (fields, parts) = picture(bodies, &drawn_cells, shown);
        // The last one: the warmest as a rule.
        let values = values.first_shown(fields.steps.len() - 1);
        Ok(Computed {
            values: Values::Form(values),
            elements: drawn_cells.len(),
            meshes: Vec::new(),
            parts,
            fields,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, BATTERY_CELLS};
    use kangal_battery::library;

    #[test]
    fn settings_reach_the_engine_in_its_units() {
        let usual = Filled::usual(&BATTERY_PACK);
        let w = wiring(&usual.with("rail", 0.2).unwrap().settings);
        assert_eq!((w.joint, w.rail, w.feed), (5e-4, 2e-4, Feed::OneEnd));
        // Once the capacity of a row of 10 Ah in an hour.
        let l = drawn(&usual.settings, &[], 10.0);
        assert_eq!(
            (l.draw, l.points.clone()),
            (Draw::Current, vec![[0.0, 10.0]])
        );
        let table = usual.with("draw", 4.0).unwrap().with("again", 1.0).unwrap();
        let l = drawn(&table.settings, &[[5.0, 20.0], [9.0, 0.0]], 10.0);
        assert_eq!(l.points[0], [0.0, 20.0]);
        assert!(l.again && l.draw == Draw::Power);
    }

    #[test]
    fn the_weak_cell_and_odd_rows() {
        let s = Filled::usual(&BATTERY_PACK)
            .with("beside", 2.0)
            .unwrap()
            .settings;
        let of = Filled::usual(&BATTERY_CELLS)
            .with("weak", 3.0)
            .unwrap()
            .settings;
        let cell = || library::known("power_18650").unwrap().cell;
        let p = pack(&s, &of, cell(), 4).unwrap();
        assert_eq!((p.cells[2].capacity, p.cells[0].capacity), (0.9, 1.0));
        assert_eq!(p.rows(), 2);
        assert!(pack(&s, &of, cell(), 5).is_err());
        assert!(pack(&s, &of, cell(), 2).is_err());
    }
}
