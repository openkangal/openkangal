// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the course gave, as the numbers, tables, curves and pictures of the
//! study.

use super::super::magnetic::TESLA;
use super::super::room::{cell, text};
use crate::analysis::{FieldValues, FormCell, FormValues, ItemId, Values, Weight, MOVING_FIELD};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Parts};
use glam::DVec3;
use kangal_analysis::electro::{TimedResult, TimedRow};
use std::sync::Arc;

/// mWb in a V·s.
const MILLI: f64 = 1e3;
/// The rows of the table, and the points of a curve.
const ROWS: usize = 200;
const POINTS: usize = 4000;
/// The force of the tables may be so far off that of the fields.
const GOOD: f64 = 0.02;

/// At most about `count` rows, with the last one.
fn thinned(rows: &[TimedRow], count: usize) -> Vec<&TimedRow> {
    let every = rows.len().div_ceil(count).max(1);
    let last = rows.last().filter(|_| rows.len() % every != 1 && every > 1);
    rows.iter().step_by(every).chain(last).collect()
}

fn largest(rows: &[TimedRow], of: impl Fn(&TimedRow) -> f64) -> f64 {
    kangal_field::largest(rows.iter().map(|r| of(r).abs()))
}

fn windings(r: &TimedResult) -> Vec<Vec<FormCell>> {
    let last = r.rows.last();
    let row = |(k, w): (usize, &kangal_analysis::electro::TimedWinding)| {
        let at = |row: &TimedRow| row.currents.get(k).copied().unwrap_or(0.0);
        vec![
            text(&w.name),
            w.turns.into(),
            cell(w.resistance),
            largest(&r.rows, at).into(),
            cell(last.map(at)),
            cell(last.and_then(|l| l.linkages.get(k)).map(|v| MILLI * v)),
        ]
    };
    r.windings.iter().enumerate().map(row).collect()
}

/// Of both ways to compute; `moves`: is there a body that does?
fn values(r: &TimedResult, moves: bool) -> FormValues {
    let mut out = FormValues::of(&MOVING_FIELD).table("windings", windings(r));
    let drawn = thinned(&r.rows, POINTS);
    let line = |of: &dyn Fn(&TimedRow) -> f64| -> Vec<[f64; 2]> {
        drawn.iter().map(|r| [r.t, of(r)]).collect()
    };
    if !r.windings.is_empty() {
        let most = (0..r.windings.len()).map(|k| largest(&r.rows, |row| row.currents[k]));
        out = out.number("current", kangal_field::largest(most));
        let all = r.windings.iter().enumerate();
        let all = all.map(|(k, w)| (w.name.clone(), line(&|row| row.currents[k])));
        out = out.chart("currents", all.collect());
    }
    if moves {
        let last = r.rows.last().map_or(0.0, |l| l.way);
        out = out
            .number("way", last)
            .number("fastest", largest(&r.rows, |r| r.speed))
            .number("pull", largest(&r.rows, |r| r.force))
            .chart("ways", vec![("Way".into(), line(&|r| r.way))])
            .chart("speeds", vec![("Speed".into(), line(&|r| r.speed))])
            .chart("pulls", vec![("Pull".into(), line(&|r| r.force))]);
        if let Some(mass) = r.mass {
            out = out.number("mass", mass);
        }
        if let Some([t, speed]) = r.hits.first() {
            out = out.number("lands", *t).number("lands_with", speed.abs());
        }
        let hits = r.hits.iter().take(ROWS);
        let hits = hits.map(|[t, v]| vec![(*t).into(), v.abs().into()]);
        out = out.table("hits", hits.collect());
    }
    let rows = thinned(&r.rows, ROWS).into_iter().map(|r| {
        vec![
            r.t.into(),
            r.way.into(),
            r.speed.into(),
            r.force.into(),
            r.heat.into(),
        ]
    });
    out = out.table("course", rows.collect());
    if let Some(why) = &r.ended {
        let text = format!(
            "Before its time {why}. Draw the body nearer to the middle of its way, or leave more \
             room at its ends."
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

/// The field itself over time.
pub(super) fn computed(r: TimedResult, bodies: &[ItemId]) -> Computed {
    let [flux, current] = [0, 1].map(|i| MOVING_FIELD.fields[i]);
    let mut out = values(&r, r.reach.is_some()).number("heat", r.heat);
    let line = thinned(&r.rows, POINTS);
    let line = line.iter().map(|r| [r.t, r.heat]).collect();
    out = out.chart("heats", vec![("Heat".into(), line)]);
    let force = |(name, f): &(String, DVec3)| {
        let mut row = vec![text(name)];
        row.extend(f.to_array().map(FormCell::from));
        row
    };
    out = out.table("last_forces", r.forces.iter().map(force).collect());
    if let Some([low, high]) = r.reach {
        out = out.say(
            Weight::Note,
            format!(
                "The mesh of the room is stretched behind the body. It can follow it from \
                 {low:.4} to {high:.4} mm from where it is drawn."
            ),
        );
    }
    if let Some(t) = r.resolved {
        let end = r.rows.last().map_or(0.0, |l| l.t);
        let text = format!(
            "After a jump the currents in the metal begin in a thin skin. The elements follow it \
             from {t:.2e} s after the jump on; before that currents and forces are only roughly \
             known."
        );
        let weight = if t > 0.1 * end {
            Weight::Warning
        } else {
            Weight::Note
        };
        out = out.say(weight, text);
    }
    out = out.say(
        Weight::Note,
        "The pictures show the end of the course, on the bodies where they are drawn. What iron \
         loses by remembering is not in the heat, and magnets keep all their strength.",
    );
    let in_tesla: Vec<DVec3> = r.flux.iter().map(|b| *b / TESLA).collect();
    Computed {
        values: Values::Form(out),
        elements: r.elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &r.bodies),
            joints: Vec::new(),
            notes: r.notes,
        },
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: r.nodes,
                triangles: r.triangles,
                parabolic: false,
                faces: r.faces,
            }),
            steps: vec![Step {
                forms: vec![
                    FieldValues::directed(flux, in_tesla),
                    FieldValues::directed(current, r.current),
                ],
                ..Step::default()
            }],
        },
    }
}

/// By tables; `off`: how far their force is from that of the fields.
pub(super) fn by_tables(r: TimedResult, off: f64) -> Computed {
    let mut out = values(&r, true);
    let told = format!(
        "The pull of the tables and that of the fields they come from are {:.1} % apart at most.",
        100.0 * off
    );
    out = match off <= GOOD {
        true => out.say(Weight::Good, told),
        false => out.say(
            Weight::Warning,
            format!("{told} Take smaller elements at the gap, or more places."),
        ),
    };
    out = out.say(
        Weight::Note,
        "Without the currents in the iron: a real one pulls in and lets go later. The field \
         itself over time has them.",
    );
    Computed {
        values: Values::Form(out),
        elements: r.elements,
        meshes: Vec::new(),
        parts: Parts {
            notes: r.notes,
            ..Parts::default()
        },
        fields: Fields::default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::electro::TimedWinding;

    #[test]
    fn a_course_fits_the_form_of_the_study() {
        let row = |k: usize| TimedRow {
            t: 1e-3 * k as f64,
            way: 0.01 * k as f64,
            speed: 10.0,
            force: -(k as f64),
            currents: vec![0.1],
            linkages: vec![2e-3],
            heat: 0.5,
        };
        let r = TimedResult {
            windings: vec![TimedWinding {
                name: "Coil over Time.1".into(),
                turns: 100.0,
                on_voltage: true,
                resistance: Some(3.0),
            }],
            rows: (0..1001).map(row).collect(),
            hits: vec![[0.5, -20.0]],
            reach: Some([-1.0, 2.0]),
            resolved: Some(1e-4),
            forces: vec![("Body.1".into(), DVec3::X)],
            ..TimedResult::default()
        };
        assert_eq!(thinned(&r.rows, 200).last().unwrap().way, 10.0);
        let out = computed(r, &[]);
        let Values::Form(v) = out.values else {
            panic!("no form")
        };
        assert!(v.fits(&MOVING_FIELD));
        assert_eq!(v.numbers["lands"], [0.5]);
        assert_eq!(v.numbers["lands_with"], [20.0]);
        assert_eq!(v.numbers["pull"], [1000.0]);
        assert_eq!(v.tables["windings"][0][5], FormCell::Number(2.0));
    }
}
