// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a cage motor does at every slip, as the numbers, tables and curves of
//! the study.

use super::super::machine::outcome::{of_section, percent, windings};
use super::super::magnetic::TESLA;
use super::super::room::text;
use super::Told;
use crate::analysis::{FormCell, FormValues, Values, Weight, CAGE_MOTOR};
use crate::engines::Computed;
use kangal_analysis::machine::{AtSlip, CageCase, CageResult};
use std::f64::consts::{SQRT_2, TAU};
use std::sync::Arc;

/// mH in a H.
const MILLI: f64 = 1e3;
/// What the gap passes and what the supply gives may differ by this part.
const AGREE: f64 = 0.02;

const NOT_COUNTED: &str = "Not counted: friction and fan, the waves of the slots, which add heat \
                           in the bars and make the torque ripple, slanted bars, currents from bar \
                           to bar through the iron. Motors above a few kW lose more than told.";

/// Effective, in one line of the supply.
fn of_line(phase: f64, is_delta: bool) -> f64 {
    phase / SQRT_2 * if is_delta { 3.0_f64.sqrt() } else { 1.0 }
}

pub(super) fn values(r: &CageResult, case: &CageCase, told: &Told) -> FormValues {
    let at = &r.at;
    let speed = |slip: f64| (1.0 - slip) * r.synchronous;
    let line = |p: &AtSlip| of_line(p.current, case.is_delta);
    let in_iron = |b: f64| b / TESLA / told.stacked;
    // The heat of the iron brakes as if it hung on the shaft.
    let shaft = at.torque * TAU * speed(at.slip) / 60.0 - r.iron;
    let mut out = FormValues::of(&CAGE_MOTOR)
        .number("torque", at.torque)
        .number("power", shaft)
        .number("slip", percent(at.slip))
        .number("current", line(at))
        .number("cosine", at.power_factor())
        .number("cage", at.bars + at.rings)
        .number("bar_current", at.bar_current / SQRT_2)
        .number("ring_current", at.ring_current / SQRT_2)
        .number("density", r.density)
        .number("standing_flux", in_iron(r.strongest[0]))
        .number("turning_flux", in_iron(r.strongest[1]));
    let is_lossless = r.resistance.is_none() || told.is_without_loss;
    if shaft > 0.0 && !is_lossless {
        out = out.number("efficiency", percent(shaft / (at.taken + r.iron)));
    }
    let mut losses = vec![
        vec![text("Bars"), at.bars.into()],
        vec![text("Rings"), at.rings.into()],
    ];
    if let Some(resistance) = r.resistance {
        out = out
            .number("resistance", resistance)
            .number("copper", at.winding);
        losses.push(vec![text("Windings"), at.winding.into()]);
    }
    if case.sheets.is_some() {
        out = out.number("iron", r.iron);
        losses.push(vec![text("Iron of the stator"), r.iron.into()]);
    }
    out = out
        .number("heat", at.bars + at.rings + at.winding + r.iron)
        .table("losses", losses);
    if let Some(w) = &r.winding {
        out = out
            .number("factor", w.factor(1))
            .table("windings", windings(w));
    }
    if let Some(ends) = r.ends {
        out = out.number("ends", MILLI * ends);
    }
    if let (Some(idle), Some(start)) = (r.curve.first(), r.curve.last()) {
        out = out
            .number("idle_current", line(idle))
            .number("start_current", line(start))
            .number("start_torque", start.torque);
    }
    match r.pull_out {
        Some((slip, torque)) => {
            out = out
                .number("most_torque", torque)
                .number("most_slip", percent(slip));
            if at.slip > slip {
                out = out.say(
                    Weight::Warning,
                    format!(
                        "At {:.0} rpm the motor is past its largest torque: under a steady load \
                         it would stop.",
                        speed(at.slip)
                    ),
                );
            }
        }
        None => {
            out = out.say(
                Weight::Note,
                "The torque grows up to standing still: there is no largest one between.",
            );
        }
    }
    let row = |p: &AtSlip| -> Vec<FormCell> {
        [
            speed(p.slip),
            percent(p.slip),
            p.torque,
            line(p),
            p.power_factor(),
            p.bars + p.rings,
            p.bar_current / SQRT_2,
        ]
        .map(FormCell::from)
        .to_vec()
    };
    let curve = |of: &dyn Fn(&AtSlip) -> f64| -> Vec<[f64; 2]> {
        // By rising speed.
        r.curve
            .iter()
            .rev()
            .map(|p| [speed(p.slip), of(p)])
            .collect()
    };
    out = out
        .table("speeds", r.curve.iter().map(row).collect())
        .chart("torque", vec![("torque".to_owned(), curve(&|p| p.torque))])
        .chart("current", vec![("current".to_owned(), curve(&line))]);

    // On two ways: through the gap, and from the supply.
    let passed = at.torque * TAU * r.synchronous / 60.0;
    let given = at.taken - at.winding;
    let off = (passed - given).abs() / at.taken.abs().max(1e-12);
    out = if off > AGREE {
        out.say(
            Weight::Warning,
            format!(
                "What passes the gap ({passed:.3} W) and what the supply gives beside the heat of \
                 the windings ({given:.3} W) differ by {:.1} % of the supply: use smaller \
                 triangles.",
                percent(off)
            ),
        )
    } else {
        out.say(
            Weight::Good,
            format!(
                "What passes the gap and what the supply gives beside the heat of the windings \
                 agree within {:.1} %.",
                percent(off).max(0.1)
            ),
        )
    };
    if r.resistance.is_none() {
        out = out.say(
            Weight::Warning,
            "The conductors have no resistivity: their heat and the efficiency are not known, and \
             the current at the start is too large.",
        );
    }
    if told.is_without_loss {
        out = out.say(
            Weight::Warning,
            "The heat of the iron is not known: type its loss at 1.5 T and 50 Hz and the \
             thickness of the sheets, or take a steel named after them, such as M270-35A, with a \
             resistivity.",
        );
    }
    if r.ends.is_none() {
        out = out.say(
            Weight::Note,
            "The phases are given body by body, so the way of the coils outside the iron is not \
             known: what their ends hold is left out, and the current at the start is too large.",
        );
    }
    out.say(Weight::Note, NOT_COUNTED)
}

fn notes(r: &CageResult, told: &Told) -> Vec<String> {
    let mut out = r.notes.clone();
    if r.sectors > 1 {
        out.push(format!(
            "computed on one of {} alike parts, {} triangles",
            r.sectors, r.triangles
        ));
    }
    out.push(format!(
        "{} slots and {} bars, a gap of {:.3} mm, iron {:.4} mm long, {:.4} mm of wire from slot to \
         slot at each end",
        r.slots, r.bars, r.gap, r.long, r.around_end
    ));
    if let Some(name) = &told.by_name {
        out.push(format!(
            "the loss of the iron is that in the name of {name}"
        ));
    }
    out.push(
        "a study of heat gets the heat of the rings in the bars, and that of the whole winding in \
         the conductors as drawn"
            .into(),
    );
    out
}

pub(super) fn computed(r: CageResult, case: &CageCase, told: &Told) -> Computed {
    let values = Values::Form(values(&r, case, told));
    let notes = notes(&r, told);
    let heat = (!r.placed.body.is_empty()).then(|| Arc::new(r.placed));
    of_section(values, r.triangles, notes, r.picture, heat)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_of_a_delta_carries_root_three_of_a_phase() {
        assert!((of_line(SQRT_2, false) - 1.0).abs() < 1e-12);
        assert!((of_line(SQRT_2, true) - 3.0_f64.sqrt()).abs() < 1e-12);
    }
}
