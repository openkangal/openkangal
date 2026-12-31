// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study of heat whose bodies an alternating field or an electromagnetic
//! wave heats (docs/design/heat.md, "Heat from losses"), or the cells of a
//! battery pack (docs/design/batteries.md).

use super::heat::needs_capacity;
use super::heat_flow::about_the_same;
use super::Job;
use crate::analysis::{FormValues, ItemId, Values, Weight, BATTERY_PACK, HEAT_OF_CELLS, LOSSES};
use kangal_analysis::heat::{heat_from_places, Amount, HeatSource, HeatStructure, Strength};
use kangal_analysis::{AnalysisError, Meshed};
use std::ops::Range;

/// What heats the study.
pub(super) struct Lost {
    pub study: ItemId,
    /// The numbers of its sources.
    pub sources: Range<usize>,
    /// What the user should know of it.
    pub notes: Vec<String>,
}

/// Puts the heat of the field that goes into the study on `structure`, whose
/// bodies are meshed as `meshed`; none when no field goes into it.
pub(super) fn lost(
    job: &Job,
    meshed: &[&Meshed],
    structure: &mut HeatStructure,
) -> Result<Option<Lost>, AnalysisError> {
    let Some(fed) = job.fed.iter().find(|f| f.input.what == LOSSES) else {
        return Ok(None);
    };
    let from = about_the_same(job, fed)?;
    if let Values::Form(v) = &fed.solution.values {
        if v.form == BATTERY_PACK.id {
            return of_cells(job, &from.name, from.id, v, fed.input.factor, structure).map(Some);
        }
    }
    let mut notes = vec![format!(
        "The heat of {} is that at the temperature it was computed with: metal that gets warmer \
         resists more",
        from.name
    )];
    // Heat that is wrong or missing there is so here too.
    if let Values::Form(v) = &fed.solution.values {
        let warnings = v.said.iter().filter(|s| s.weight == Weight::Warning);
        notes.extend(warnings.map(|s| format!("{}: {}", from.name, s.text)));
    }
    let factor = fed.input.factor;
    let first = fed.fields.steps.first();
    let by_element = first.and_then(|s| s.losses.as_deref());
    let by_place = first.and_then(|s| s.placed_heat.as_deref());
    let source = match (by_element, by_place) {
        (Some(kept), _) => {
            let mut source = kept.as_source(&from.name, meshed)?;
            if let Strength::AtNodes(all) = &mut source.strength {
                all.iter_mut().flatten().for_each(|v| *v *= factor);
            }
            source
        }
        (_, Some(kept)) => heat_from_places(&from.name, kept, factor, meshed)?,
        _ => {
            let text = format!("{} makes no heat in the bodies", from.name);
            return Err(AnalysisError::Condition(text));
        }
    };
    structure.sources.push(source);
    Ok(Some(Lost {
        study: from.id,
        sources: structure.sources.len() - 1..structure.sources.len(),
        notes,
    }))
}

/// mW in a W.
const MILLI: f64 = 1e3;

/// The mean of a line over its time.
fn mean(line: &[[f64; 2]]) -> f64 {
    let (Some(first), Some(last)) = (line.first(), line.last()) else {
        return 0.0;
    };
    let whole = last[0] - first[0];
    if whole <= 0.0 {
        return first[1];
    }
    let area = |w: &[[f64; 2]]| 0.5 * (w[0][1] + w[1][1]) * (w[1][0] - w[0][0]);
    line.windows(2).map(area).sum::<f64>() / whole
}

/// The heat of each cell of a pack in its body: over time as the pack had
/// it, in a steady study its mean.
fn of_cells(
    job: &Job,
    name: &str,
    study: ItemId,
    values: &FormValues,
    factor: f64,
    structure: &mut HeatStructure,
) -> Result<Lost, AnalysisError> {
    let refused = |why: String| Err(AnalysisError::Condition(why));
    let over_time = needs_capacity(job.study);
    let bodies = job.bodies()?;
    let first = structure.sources.len();
    let lines = values.charts.get(HEAT_OF_CELLS);
    for (cell, line) in lines.into_iter().flatten() {
        let mut own = bodies.iter().enumerate().filter(|(_, b)| b.name == cell);
        let body = match (own.next(), own.next()) {
            (Some((body, _)), None) => body,
            (None, _) => return refused(format!("{cell} of {name} takes no part in this study")),
            _ => return refused(format!("two bodies are called {cell}: {name} heats one")),
        };
        let scale = MILLI * factor;
        let strength = if over_time {
            let mut points: Vec<[f64; 2]> = line.iter().map(|p| [p[0], scale * p[1]]).collect();
            // After its end the pack rests.
            points.extend(line.last().map(|p| [p[0], 0.0]));
            Amount::Table(points)
        } else {
            Amount::Constant(scale * mean(line))
        };
        structure.sources.push(HeatSource {
            name: format!("{name}: {cell}"),
            bodies: vec![body],
            strength: Strength::Total(strength),
        });
    }
    if structure.sources.len() == first {
        return refused(format!(
            "{name} has kept no heat of its cells: compute it again"
        ));
    }
    let what = match over_time {
        true => "as it runs there; after its end they rest",
        false => "the mean over the whole load. For the course take Heat over Time",
    };
    let mut notes = vec![format!(
        "The heat of the cells is that of {name}, {what}. It was computed with the temperatures \
         {name} found: if those here are far from them, give {name} the cooling that brings them \
         together"
    )];
    let warnings = values.said.iter().filter(|s| s.weight == Weight::Critical);
    notes.extend(warnings.map(|s| format!("{name}: {}", s.text)));
    Ok(Lost {
        study,
        sources: first..structure.sources.len(),
        notes,
    })
}

#[cfg(test)]
mod tests {
    use super::mean;

    #[test]
    fn the_mean_counts_by_time() {
        assert_eq!(mean(&[[0.0, 2.0], [1.0, 2.0], [1.0, 0.0], [4.0, 0.0]]), 0.5);
        assert_eq!(mean(&[[3.0, 7.0]]), 7.0);
        assert_eq!(mean(&[]), 0.0);
    }
}
