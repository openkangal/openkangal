// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the turning rotor gave, as the numbers, tables, curves and pictures of
//! the study.

use super::super::magnetic::TESLA;
use super::super::room::text;
use super::asked::Asked;
use super::more;
use crate::analysis::{FieldValues, FormCell, FormValues, Line, Values, Weight, MACHINE};
use crate::analysis_fields::{Fields, Skin, Step, Way};
use crate::engines::{Computed, Parts};
use kangal_analysis::machine::{MachinePicture, MachineResult, Running, WholeRange, Winding};
use kangal_field::PlacedHeat;
use std::f64::consts::{FRAC_PI_2, SQRT_2, TAU};
use std::sync::Arc;

/// mWb in a V·s, and mH in a H.
const MILLI: f64 = 1e3;
/// The torque from the gap and that from the work of the voltages may differ by
/// this part.
const AGREE: f64 = 0.02;
/// From this part of the coercivity on a magnet is in doubt: a rule of ours,
/// the same as in Magnetic Field.
const CLOSE: f64 = 0.7;
/// Fewer rotor angles than this from slot to slot do not show the ripple.
const FINE: f64 = 4.0;
const LINES: [u8; 3] = [60, 60, 60];

const NOT_COUNTED: &str = "Not in the heat and the torque: friction, currents driven in magnets, \
                           sleeves and thick wires, small loops of the iron in the rotor, and \
                           the field at both ends of the machine.";

pub(in crate::forms) fn percent(part: f64) -> f64 {
    100.0 * part
}

/// Effective, from line to line, of the peak of a phase.
fn between_lines(phase: f64, is_delta: bool) -> f64 {
    let lines = if is_delta { 1.0 } else { 3.0_f64.sqrt() };
    lines * phase / SQRT_2
}

pub(in crate::forms) fn windings(w: &Winding) -> Vec<Vec<FormCell>> {
    let side = |(phase, sign): (usize, f64)| {
        let name = ["A", "B", "C"][phase];
        text(&format!("{}{name}", if sign > 0.0 { "+" } else { "-" }))
    };
    (0..w.slots())
        .map(|j| {
            vec![
                FormCell::from((j + 1) as f64),
                side(w.begins[j]),
                side(w.ends[j]),
            ]
        })
        .collect()
}

fn limits(r: &WholeRange, is_delta: bool) -> Vec<Vec<FormCell>> {
    let row = |p: &Running| {
        let i = p.current;
        [
            p.speed,
            p.torque,
            p.power(),
            i.size() / SQRT_2,
            (-i.d).atan2(i.q),
            between_lines(p.voltage, is_delta),
            percent(p.efficiency()),
        ]
        .map(FormCell::from)
        .to_vec()
    };
    r.limits.iter().map(row).collect()
}

fn efficiencies(r: &WholeRange) -> Vec<Vec<FormCell>> {
    let row = |p: &Running| {
        [
            p.speed,
            p.torque,
            percent(p.efficiency()),
            p.copper,
            p.iron,
            p.power_factor(),
        ]
        .map(FormCell::from)
        .to_vec()
    };
    r.levels.iter().flat_map(|(_, all)| all).map(row).collect()
}

fn range_of(mut out: FormValues, r: &WholeRange, asked: &Asked) -> FormValues {
    let most = r.map.best(r.supply.current);
    let (_, [along_d, along_q]) = r.map.constants(r.supply.current);
    out = out
        .number("along_d", MILLI * along_d)
        .number("along_q", MILLI * along_q)
        .number("most_torque", most.torque)
        .number("corner", r.corner);
    let power = r.limits.iter().map(Running::power).reduce(f64::max);
    out = out.number("most_power", power.unwrap_or(f64::NAN));
    match r.map.when_joined() {
        Some(i) => out = out.number("joined_current", i / SQRT_2),
        None => {
            out = out.say(
                Weight::Note,
                "The current that flows when the windings are joined at speed is larger than the \
                 largest current computed.",
            );
        }
    }
    // The torque over the angle, for a few sizes of current.
    let advances = (1..=4).map(|k| -> Line {
        let size = r.supply.current * f64::from(k) / 4.0;
        let at = |i: i32| FRAC_PI_2 * f64::from(i) / 30.0;
        let points = (0..=30).map(|i| [at(i), r.map.running(size, at(i), 0.0).torque]);
        (format!("{:.4} A", size / SQRT_2), points.collect())
    });
    let named = |torque: f64| format!("{torque:.3} N\u{b7}m");
    let levels = r.levels.iter().filter(|(_, all)| all.len() > 1);
    let levels: Vec<Line> = levels
        .map(|(torque, all)| {
            let points = all.iter().map(|p| [p.speed, percent(p.efficiency())]);
            (named(*torque), points.collect())
        })
        .collect();
    let line = r.limits.iter().map(|p| [p.speed, p.torque]).collect();
    let last = r.limits.last().map_or(0.0, |p| p.speed);
    let wanted = asked.case.range.map_or(0.0, |r| r.fastest);
    if last < 0.999 * wanted {
        out = out.say(
            Weight::Note,
            format!(
                "Above {last:.0} rpm the voltage of the magnets is too high for the supply, \
                 whatever the current: the curves end there."
            ),
        );
    }
    out = out
        .table("limits", limits(r, asked.is_delta))
        .table("efficiencies", efficiencies(r))
        .chart("advances", advances.collect())
        .chart("limits", vec![("largest torque".to_owned(), line)]);
    if levels.is_empty() {
        out
    } else {
        out.chart("efficiencies", levels)
    }
}

/// What is said of the magnets.
fn magnets(out: FormValues, r: &MachineResult) -> FormValues {
    let Some(limit) = r.coercivity else {
        return out.say(
            Weight::Note,
            "The coercivity of a magnet is not known: whether they keep their strength is not \
             judged.",
        );
    };
    let share = r.loaded.against.strongest / limit;
    let out = out.number("coercivity_used", share);
    let part = percent(share);
    if share >= 1.0 {
        out.say(
            Weight::Critical,
            format!(
                "The field against the magnets reaches {part:.0} % of their coercivity, in {:.1} \
                 % of them: they lose strength there for good, and the result is too favourable.",
                percent(r.loaded.against.beyond)
            ),
        )
    } else if share >= CLOSE {
        out.say(
            Weight::Warning,
            format!(
                "The field against the magnets reaches {part:.0} % of their coercivity: compare \
                 it with their data sheet at the highest temperature."
            ),
        )
    } else {
        out.say(
            Weight::Good,
            format!("The field against the magnets stays at {part:.0} % of their coercivity."),
        )
    }
}

fn values(r: &MachineResult, asked: &Asked) -> FormValues {
    let case = &asked.case;
    let on = r.running;
    let w = TAU * on.speed / 60.0 * case.asked.pairs as f64;
    // The sheets carry what the stack does with its gaps.
    let in_iron = |b: f64| b / TESLA / asked.stacked;
    let mut out = FormValues::of(&MACHINE)
        .number("torque", r.loaded.torque)
        .number("power", on.power())
        .number("ripple", percent(r.loaded.ripple))
        .number("cogging", r.idle.cogging_swing)
        .number("voltage", between_lines(on.voltage, asked.is_delta))
        .number(
            "back_voltage",
            between_lines(w * r.idle.linkage, asked.is_delta),
        )
        .number("distortion", percent(r.idle.distortion))
        .number("linkage", MILLI * r.idle.linkage)
        .number("density", r.density)
        .number("standing_flux", in_iron(r.strongest[0]))
        .number("turning_flux", in_iron(r.strongest[1]));
    let is_lossless = r.resistance.is_none() || asked.is_without_loss;
    if on.torque > 0.0 && on.speed > 0.0 && !is_lossless {
        out = out.number("efficiency", percent(on.efficiency()));
    }
    let mut losses = Vec::new();
    if let Some(resistance) = r.resistance {
        out = out
            .number("resistance", resistance)
            .number("copper", r.heat[0]);
        losses.push(vec![text("Windings"), r.heat[0].into()]);
    }
    if case.sheets.is_some() {
        out = out.number("iron", r.heat[1] + r.heat[2]);
        losses.push(vec![text("Iron of the stator"), r.heat[1].into()]);
        losses.push(vec![text("Iron of the rotor"), r.heat[2].into()]);
    }
    if !losses.is_empty() {
        out = out
            .number("heat", r.heat.iter().sum())
            .table("losses", losses);
    }
    if let Some(w) = &r.winding {
        out = out
            .number("factor", w.factor(1))
            .table("windings", windings(w));
    }
    let phases = ["A", "B", "C"].iter().enumerate();
    let voltages = phases.map(|(p, name)| -> Line {
        let all = r.idle.angles.iter().zip(&r.idle.voltages);
        (
            (*name).to_owned(),
            all.map(|(x, v)| [*x, w * v[p]]).collect(),
        )
    });
    let torque: Vec<[f64; 2]> = r.loaded.torques.clone();
    out = out.chart("voltage", voltages.collect());
    if torque.len() > 1 {
        out = out.chart("torque", vec![("torque".to_owned(), torque)]);
    }
    if r.idle.cogging.len() > 1 {
        out = out.chart(
            "cogging",
            vec![("without current".to_owned(), r.idle.cogging.clone())],
        );
    }

    // What it means.
    let work = r.loaded.torque_of_work;
    let whole = r
        .loaded
        .torque
        .abs()
        .max(work.abs())
        .max(r.idle.cogging_swing);
    let off = (r.loaded.torque - work).abs() / whole.max(1e-12);
    if case.current > 0.0 && off > AGREE {
        out = out.say(
            Weight::Warning,
            format!(
                "The torque from the field in the gap ({:.4} N\u{b7}m) and that from the voltages of the \
                 windings ({work:.4} N\u{b7}m) differ by {:.1} %: use smaller triangles.",
                r.loaded.torque,
                percent(off)
            ),
        );
    } else if case.current > 0.0 {
        out = out.say(
            Weight::Good,
            format!(
                "The torque from the field in the gap and that from the voltages of the windings \
                 agree within {:.1} %.",
                percent(off).max(0.1)
            ),
        );
    }
    out = magnets(out, r);
    if r.resistance.is_none() {
        out = out.say(
            Weight::Warning,
            "The conductors have no resistivity: their heat and the efficiency are not known.",
        );
    }
    if asked.is_without_loss {
        out = out.say(
            Weight::Warning,
            "The heat of the iron is not known: type its loss at 1.5 T and 50 Hz and the \
             thickness of the sheets, or take a steel named after them, such as M270-35A, with a \
             resistivity.",
        );
    }
    if r.slots > 0 {
        let from_slot_to_slot = 180.0 * (2 * case.asked.pairs) as f64 / r.slots as f64;
        let step = 180.0 / case.steps as f64;
        if from_slot_to_slot / step < FINE {
            out = out.say(
                Weight::Note,
                format!(
                    "Only {:.1} rotor angles from slot to slot: more of them show the ripple \
                     better.",
                    from_slot_to_slot / step
                ),
            );
        }
    }
    out = more::told(out, r, asked);
    if let Some(range) = &r.range {
        out = range_of(out, range, asked);
    }
    out.say(Weight::Note, NOT_COUNTED)
}

fn notes(r: &MachineResult, asked: &Asked) -> Vec<String> {
    let mut out = r.notes.clone();
    if r.sectors > 1 {
        out.push(format!(
            "computed on one of {} alike parts, {} triangles",
            r.sectors, r.triangles
        ));
    }
    out.push(format!(
        "a gap of {:.3} mm, iron {:.4} mm long, {:.4} mm of wire from slot to slot at each end",
        r.gap, r.long, r.around_end
    ));
    if let Some(name) = &asked.by_name {
        out.push(format!(
            "the loss of the iron is that in the name of {name}"
        ));
    }
    if r.resistance.is_some() {
        out.push(
            "a study of heat gets the heat of the whole winding, its ends too, in the conductors \
             as drawn"
                .into(),
        );
    }
    out
}

pub(super) fn computed(r: MachineResult, asked: &Asked) -> Computed {
    let values = Values::Form(values(&r, asked));
    let notes = notes(&r, asked);
    let heat = (!r.placed.body.is_empty()).then(|| Arc::new(r.placed));
    of_section(values, r.triangles, notes, r.picture, heat)
}

/// A result whose pictures are those of a section that turns.
pub(in crate::forms) fn of_section(
    values: Values,
    elements: usize,
    notes: Vec<String>,
    picture: MachinePicture,
    heat: Option<Arc<PlacedHeat>>,
) -> Computed {
    let flux = MACHINE.fields[0];
    let steps = picture.steps.into_iter().enumerate().map(|(i, s)| {
        let line = |points| Way {
            points,
            colour: LINES,
        };
        Step {
            at: s.angle,
            displacement: s.moved,
            forms: vec![FieldValues::directed(
                flux,
                s.flux.into_iter().map(|b| b / TESLA).collect(),
            )],
            ways: s.lines.into_iter().map(line).collect(),
            // Once is enough: it is the mean over time.
            placed_heat: if i == 0 { heat.clone() } else { None },
            ..Step::default()
        }
    });
    let steps = steps.collect();
    Computed {
        values,
        elements,
        meshes: Vec::new(),
        parts: Parts {
            // The section is one sheet through all of them.
            bodies: Vec::new(),
            joints: Vec::new(),
            notes,
        },
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: picture.nodes,
                triangles: picture.triangles,
                parabolic: false,
                faces: Vec::new(),
            }),
            steps,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_root_three_of_a_phase_in_a_star() {
        assert!((between_lines(100.0, false) - 122.474_487).abs() < 1e-5);
        assert!((between_lines(100.0, true) - 70.710_678).abs() < 1e-5);
    }

    #[test]
    fn the_table_of_the_winding_names_both_sides() {
        let w = Winding::new(12, 5, None, true).unwrap();
        let rows = windings(&w);
        assert_eq!(rows.len(), 12);
        assert_eq!(rows[0][1], text("+A"));
        let form = FormValues::of(&MACHINE).table("windings", rows);
        assert!(form.fits(&MACHINE));
    }
}
