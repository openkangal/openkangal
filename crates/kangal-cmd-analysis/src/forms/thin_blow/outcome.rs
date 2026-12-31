// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a blow on thin parts gave, as the numbers, charts and pictures of the
//! study.

use super::super::thin::bodies::{table, Taken};
use super::super::thin::wall_table;
use crate::analysis::{
    FieldValues, FormCell, FormValues, ItemId, Values, Weight, THIN_BLOW, WALL_THICKNESS,
};
use crate::analysis_fields::{Fields, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{BodyOf, Computed, Outcome, Parts};
use kangal_analysis::thin::{BlowMoment, BlowState, ThinBlow};
use kangal_field::larger;

/// Percent.
const PERCENT: f64 = 100.0;
/// N mm in J.
const JOULE: f64 = 1e-3;
/// From so much missing energy on, in percent, the result is doubted, and from so
/// much it is not to be used.
const DOUBT: f64 = 1.0;
const POOR: f64 = 5.0;

fn plastic(state: &BlowState) -> f64 {
    PERCENT * state.plastic_strain.iter().copied().fold(0.0, larger)
}

fn moments(states: &[BlowState]) -> Vec<Vec<FormCell>> {
    let row = |s: &BlowState| {
        [
            s.time,
            s.field.max_displacement.value,
            s.field.max_von_mises.value,
            plastic(s),
        ]
        .map(FormCell::from)
        .to_vec()
    };
    states.iter().map(row).collect()
}

fn with_charts(values: FormValues, history: &[BlowMoment], is_block: bool) -> FormValues {
    let line = |name: &str, of: &dyn Fn(&BlowMoment) -> [f64; 2]| {
        (name.to_owned(), history.iter().map(of).collect::<Vec<_>>())
    };
    let force = line("Force", &|h| [h.time, h.force]);
    let energies = vec![
        line("Motion", &|h| [h.time, h.motion * JOULE]),
        line("Elastic", &|h| [h.time, h.kept * JOULE]),
        line("Taken up", &|h| [h.time, h.taken * JOULE]),
    ];
    let values = values.chart("force", vec![force]).chart("energy", energies);
    if !is_block {
        return values;
    }
    // As far as the block goes on: the lines of a chart rise along its axis.
    let mut far = f64::NEG_INFINITY;
    let mut on = Vec::new();
    for h in history {
        if h.way > far {
            far = h.way;
            on.push([h.way, h.force]);
        }
    }
    values.chart("over_way", vec![("Force".to_owned(), on)])
}

fn said(mut values: FormValues, r: &ThinBlow, off: f64, judged: bool) -> FormValues {
    if let Some(why) = &r.early {
        let last = r.history.last().map_or(0.0, |h| h.time);
        let text = format!(
            "It was followed for {:.3} ms only: {why}. All that is shown belongs to that time.",
            1e3 * last
        );
        values = values.say(Weight::Critical, text);
    }
    if off.is_nan() || off >= POOR {
        let text = format!(
            "{off:.1} % of the energy is missing or too much: do not use this result, take \
             smaller elements."
        );
        values = values.say(Weight::Critical, text);
    } else if off > DOUBT {
        let text = format!("{off:.1} % of the energy is missing or too much.");
        values = values.say(Weight::Warning, text);
    } else {
        values = values.say(Weight::Good, format!("The energy balances to {off:.2} %."));
    }
    for text in &r.warnings {
        // The colour says that it is a warning.
        let text = text.strip_prefix("Warning: ").unwrap_or(text);
        values = values.say(Weight::Warning, text);
    }
    let most = r.states.iter().map(plastic).fold(0.0, larger);
    match most > 0.0 {
        true => values.say(
            Weight::Warning,
            format!("The parts yield: up to {most:.2} % of plastic strain."),
        ),
        false if judged => values.say(Weight::Good, "Nothing yields."),
        false => values.say(
            Weight::Note,
            "Whether the parts yield was not judged: Walls yield is off, or a material has no \
             yield strength.",
        ),
    }
}

pub(super) fn computed(
    (bodies, all, ropes): (&[BodyOf], &[Taken], &[bool]),
    r: ThinBlow,
    (is_block, judged): (bool, bool),
    notes: Vec<String>,
) -> Outcome {
    let force = r.history.iter().map(|h| h.force).fold(0.0, larger);
    let taken = r.history.last().map_or(f64::NAN, |h| h.taken * JOULE);
    let each = |of: &dyn Fn(&BlowState) -> f64| r.states.iter().map(of).fold(0.0, larger);
    let off = PERCENT * r.off;
    let walls = bodies.iter().zip(all);
    let walls = walls.filter_map(|(b, t)| Some((b, &t.walls()?.mesh)));
    let mut values = FormValues::of(&THIN_BLOW)
        .number("largest_force", force)
        .number("taken", taken)
        .number(
            "max_displacement",
            each(&|s| s.field.max_displacement.value),
        )
        .number("max_von_mises", each(&|s| s.field.max_von_mises.value))
        .number("plastic_strain", each(&plastic))
        .number("energy_off", off)
        .table("moments", moments(&r.states))
        .table("walls", wall_table(walls));
    if all.iter().any(|t| t.walls().is_none()) {
        let mut rows = table(bodies, all);
        for (row, _) in rows.iter_mut().zip(ropes).filter(|r| *r.1) {
            row[1] = "rope".to_owned().into();
        }
        values = values.table("taken", rows);
    }
    if is_block {
        let way = r.history.iter().map(|h| h.way).fold(0.0, larger);
        values = values
            .number("way", way)
            .number("mean_force", r.mean_force().unwrap_or(f64::NAN));
    }
    values = said(with_charts(values, &r.history, is_block), &r, off, judged);
    let elements = r.states.last().map_or(0, |s| s.field.elements);
    let mut fields = Fields::default();
    for state in r.states {
        let own = Fields::of_static(state.field, false);
        fields.skin = own.skin;
        let thickness = FieldValues::plain(&WALL_THICKNESS, r.thickness.clone());
        fields.steps.extend(own.steps.into_iter().map(|step| Step {
            at: state.time,
            plastic_strain: state.plastic_strain.clone(),
            forms: vec![thickness.clone()],
            ..step
        }));
    }
    let ids: Vec<ItemId> = bodies.iter().filter_map(|b| b.id).collect();
    Ok(Computed {
        values: Values::Form(values),
        fields,
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(&ids, &r.bodies),
            joints: Vec::new(),
            notes,
        },
    })
}
