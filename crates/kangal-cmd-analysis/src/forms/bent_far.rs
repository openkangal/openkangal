// SPDX-License-Identifier: AGPL-3.0-or-later
//! What thin parts and frames share in the window when they bend far: the table
//! and the line of the way there, the states as steps, and what is said of it
//! (docs/design/shells-and-beams.md, "Bent far").

use crate::analysis::{FormCell, FormValues, Weight};
use crate::analysis_fields::{Fields, Step};
use kangal_analysis::thin::{FarKept, FarWay};
use kangal_field::larger;

/// Percent.
const PERCENT: f64 = 100.0;

fn plastic(state: &FarKept) -> f64 {
    PERCENT * state.plastic_strain.iter().copied().fold(0.0, larger)
}

/// Puts the way of the loads into numbers, table, line and words.
pub(super) fn with_way(mut values: FormValues, way: &FarWay, kept: &[FarKept]) -> FormValues {
    let rows = kept.iter().map(|state| {
        [
            state.part,
            state.field.max_displacement.value,
            state.field.max_von_mises.value,
            plastic(state),
        ]
        .map(FormCell::from)
        .to_vec()
    });
    let line = way.steps.iter().map(|s| [s.moved, s.part]).collect();
    values = values
        .number("reached", way.reached())
        .table("far_steps", rows.collect())
        .chart("far_path", vec![("Loads".to_owned(), line)]);
    if let Some(peak) = way.peak {
        let text = format!(
            "It gives way at {peak:.3} times the loads: from there it snaps to another shape."
        );
        values = values.number("gives_way", peak).say(Weight::Critical, text);
    }
    if let Some(why) = &way.early {
        let text = match way.peak {
            // Behind the largest load the part goes down, below none as well.
            Some(_) => format!(
                "Behind that it was followed to {:.3} times the loads: {why}. The last state \
                 shown belongs there, not to the whole loads.",
                way.reached()
            ),
            None => format!(
                "It was followed up to {:.3} times the loads only: {why}. All that is shown \
                 belongs to that part of them.",
                way.reached()
            ),
        };
        values = values.say(Weight::Critical, text);
    }
    // Far beyond what metal sheets bear; a soft foil can come there. The limit is in
    // `kangal_shell::far::foils`.
    if way.foils > 0.0 {
        let share = (PERCENT * way.foils).max(0.1);
        let text = format!(
            "{share:.1} % of the walls lie in triangles too large for so thin a wall under so \
             strong a pull: neighbours may tilt against each other, so shape and stresses may \
             be wrong there. A finer mesh helps, or quadrilaterals."
        );
        values = values.say(Weight::Critical, text);
    }
    if kept.iter().any(|s| !s.plastic_strain.is_empty()) {
        let most = kept.iter().map(plastic).fold(0.0, larger);
        values = values.number("plastic_strain", most);
        values = match most > 0.0 {
            true => values.say(
                Weight::Warning,
                format!("The walls yield: up to {most:.3} % of plastic strain."),
            ),
            false => values.say(Weight::Good, "Nothing yields."),
        };
    }
    values
}

/// The states as the steps of the fields; `at` is the part of the loads.
pub(super) fn fields(kept: Vec<FarKept>) -> Fields {
    let mut out = Fields::default();
    for state in kept {
        let own = Fields::of_static(state.field, false);
        out.skin = own.skin;
        out.steps.extend(own.steps.into_iter().map(|step| Step {
            at: state.part,
            plastic_strain: state.plastic_strain.clone(),
            ..step
        }));
    }
    out
}

/// The texts both kinds use.
pub(super) const TEXT: &[(&str, &str, &str)] = &[
    ("f_ana_far", "Bends far", ""),
    ("f_ana_far_step", "Largest step, of the loads", ""),
    ("f_ana_far_steps", "On the way", ""),
    ("ana_col_far_part", "Times the loads", ""),
    ("ana_col_far_way", "Largest displacement", ""),
    ("ana_col_far_stress", "Von Mises stress", ""),
    ("ana_col_far_plastic", "Plastic strain, %", ""),
    ("f_ana_far_path", "Loads over the displacement", ""),
    ("ana_far_reached", "Loads reached, times", ""),
    ("ana_far_peak", "Gives way at, times the loads", ""),
];
