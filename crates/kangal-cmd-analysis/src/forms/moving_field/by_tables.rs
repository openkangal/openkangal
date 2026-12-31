// SPDX-License-Identifier: AGPL-3.0-or-later
//! The course by tables: steady fields at some places and currents, then an
//! ordinary run over time of one block.

use super::outcome;
use crate::engines::Outcome;
use kangal_analysis::electro::{
    compute_pull, FieldCourse, MagneticGives, TimedCase, TimedResult, TimedRow,
};
use kangal_analysis::{AnalysisError, Watch};
use kangal_blocks::signals::{Course, Pull, PullMagnet, Sine};
use kangal_blocks::{run, BlockError, Diagram, Feed, Times};

/// m in a mm.
const MILLI: f64 = 1e-3;
/// m/s; slower it rests at an end.
const RESTS: f64 = 1e-3;

fn told(e: BlockError) -> AnalysisError {
    match e {
        BlockError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Condition(e.to_string()),
    }
}

pub(super) fn compute(case: &TimedCase, counts: [usize; 2], watch: &mut Watch) -> Outcome {
    let found = compute_pull(case, counts, watch)?;
    let (Some(moved), true, Some(resistance)) = (
        &case.moved,
        found.winding.on_voltage,
        found.winding.resistance,
    ) else {
        let why = "by tables the coil has to be on a voltage: let the field itself run";
        let text = format!("{}: {why}", found.winding.name);
        return Err(AnalysisError::Condition(text));
    };
    // Its value is the voltage the course counts from.
    let size = (case.field.sources.iter())
        .find_map(|s| match s.gives {
            MagneticGives::Coil { current, .. } => Some(current),
            _ => None,
        })
        .unwrap_or(0.0);
    let table = found.table.clone();
    let pull: Pull = Box::new(move |linkage, way| table.at(linkage, way / MILLI));
    let part = PullMagnet {
        pull,
        resistance,
        mass: found.mass,
        load: found.load,
        stiffness: moved.stiffness / MILLI,
        damping: moved.damping / MILLI,
        ends: moved.ends.map(|e| MILLI * e),
        back: moved.back,
        rests: RESTS,
    };
    let part = part.check().map_err(told)?;
    let mut d = Diagram::default();
    let name = "the voltage";
    let table = |rows| Course::new(rows).map_err(told);
    let course = match &case.course {
        FieldCourse::Constant => d.add(name, table(vec![[0.0, size]])?, &[]),
        FieldCourse::Table(rows) => {
            let rows = rows.iter().map(|r| [r[0], size * r[1]]).collect();
            d.add(name, table(rows)?, &[])
        }
        FieldCourse::Sine { frequency, ahead } => {
            let sine = Sine {
                mean: 0.0,
                size,
                hz: *frequency,
                phase: ahead.to_radians(),
            };
            d.add(name, sine, &[])
        }
    };
    let own = d.add(&moved.name, part, &[Feed::From(course, 0)]);
    let times = Times {
        start: 0.0,
        stop: case.end,
        longest: Some(0.01 * case.end),
        rel: 1e-7,
    };
    let stopped = watch.stopped;
    let watched = [(own, 0), (own, 1), (own, 2), (own, 3)];
    let (ran, _) = run(d, &watched, times, &mut |_| !stopped()).map_err(told)?;
    let row = |k: usize| TimedRow {
        t: ran.times[k],
        way: ran.lines[0][k] / MILLI,
        speed: ran.lines[1][k] / MILLI,
        force: ran.lines[3][k],
        currents: vec![ran.lines[2][k]],
        ..TimedRow::default()
    };
    let rows: Vec<TimedRow> = (0..ran.times.len()).map(row).collect();
    // The speed before the blow is that of the first row of its moment.
    let ends = ["hits its end", "rests at its end"];
    let blows = ran.moments.iter().filter(|m| ends.contains(&m.what));
    let hits = blows
        .filter_map(|m| {
            let before = rows.iter().find(|r| (r.t - m.t).abs() < 1e-9 * case.end)?;
            Some([m.t, before.speed])
        })
        .collect();
    let mut notes = found.notes;
    let most = kangal_field::largest(rows.iter().map(|r| r.currents[0].abs()));
    if most > 1.001 * found.table.highest {
        notes.push(format!(
            "the current gets to {most:.4} A, beyond the {:.4} A of the table: the iron is taken \
             to go on as at its end",
            found.table.highest
        ));
    }
    let result = TimedResult {
        windings: vec![found.winding],
        rows,
        hits,
        mass: Some(found.mass),
        elements: found.elements,
        notes,
        ..TimedResult::default()
    };
    Ok(outcome::by_tables(result, found.table.off))
}
