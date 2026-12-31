// SPDX-License-Identifier: AGPL-3.0-or-later
//! What came out of a Piezo Part study, as its numbers, tables, charts and pictures.

use super::largest;
use crate::analysis::{FieldValues, FormValues, Weight, PIEZO};
use crate::analysis_fields::Step;
use crate::forms::room::cell;
use glam::DVec3;
use kangal_analysis::coupled::{PiezoMotions, PiezoResult, PiezoSwing};

/// nC in a C, and pF in a F.
const NANO: f64 = 1e9;
const PICO: f64 = 1e12;
/// V/mm in a kV/mm.
const KILO: f64 = 1e3;

type Told = (FormValues, Vec<Step>);

fn ways(of: &[DVec3]) -> f64 {
    largest(of.iter().map(|u| u.length()))
}

/// `against`: kV/mm against the poling that is too much; 0: not judged.
pub(super) fn steady(r: &PiezoResult, against: f64, pushed: bool) -> Told {
    let rows = r.electrodes.iter().map(|(name, volts, charge)| {
        vec![name.clone().into(), (*volts).into(), (NANO * charge).into()]
    });
    let mut out = FormValues::of(&PIEZO)
        .number("moved", ways(&r.moved))
        .number("stress", largest(r.von_mises.iter().copied()))
        .number("strongest", r.strongest / KILO)
        .table("electrodes", rows.collect());
    // A charge of a push is none of the voltage.
    if let ([a, b], false) = (&r.electrodes[..], pushed) {
        if a.1 != b.1 {
            out = out.number("capacitance", PICO * (a.2 - b.2) / (2.0 * (a.1 - b.1)));
        }
    }
    let most = r.against / KILO;
    if against > 0.0 && most > against {
        let text = format!(
            "The field runs against the poling with up to {most:.3} kV/mm, more than the \
             {against:.3} kV/mm allowed: the ceramic can lose its poling there."
        );
        out = out.say(Weight::Critical, text);
    } else if against > 0.0 {
        let text = format!("Against the poling the field stays at {most:.3} kV/mm.");
        out = out.say_good("the field", r.strongest, text);
    } else if most > 0.0 {
        let text = format!(
            "The field runs against the poling with up to {most:.3} kV/mm: compare it with the \
             data sheet of the ceramic."
        );
        out = out.say(Weight::Note, text);
    }
    out = out.say(
        Weight::Note,
        "By the straight law of the data sheet: in strong fields a ceramic moves further, and \
         not the same way back.",
    );
    let [potential, field] = [0, 1].map(|i| PIEZO.fields[i]);
    let step = Step {
        displacement: r.moved.clone(),
        von_mises: r.von_mises.clone(),
        stress: r.stress.clone(),
        forms: vec![
            FieldValues::plain(potential, r.potential.clone()),
            FieldValues::directed(field, r.field.iter().map(|e| *e / KILO).collect()),
        ],
        ..Step::default()
    };
    (out, vec![step])
}

/// Forces that stand still have no part in what swings.
fn without_loads(out: FormValues, pushed: bool) -> FormValues {
    match pushed {
        true => out.say(
            Weight::Note,
            "The forces and pressures have no part in it: they stand still.",
        ),
        false => out,
    }
}

pub(super) fn motions(r: &PiezoMotions, asked: usize, pushed: bool) -> Told {
    let rows = r.all.iter().map(|m| {
        let coupling = m.coupling.filter(|_| m.open.is_some());
        vec![m.joined.into(), cell(m.open), cell(coupling)]
    });
    let best = r.all.iter().filter_map(|m| m.coupling);
    let mut out = FormValues::of(&PIEZO)
        .number(
            "lowest_frequency",
            r.all.first().map_or(f64::NAN, |m| m.joined),
        )
        .table("motions", rows.collect());
    if r.all.iter().any(|m| m.coupling.is_some()) {
        out = out.number("coupling", largest(best));
    }
    if r.rigid > 0 {
        let text = format!(
            "It moves as a whole in {} ways, which are left out: nothing holds it there.",
            r.rigid
        );
        out = out.say(Weight::Note, text);
    }
    if r.all.len() < asked {
        let text = format!("Only {} motions were found.", r.all.len());
        out = out.say(Weight::Note, text);
    }
    let step = |m: &kangal_analysis::coupled::PiezoMotion| Step {
        at: m.joined,
        displacement: m.moved.clone(),
        ..Step::default()
    };
    let steps = r.all.iter().map(step).collect();
    (without_loads(out, pushed), steps)
}

pub(super) fn swing(r: &PiezoSwing, pushed: bool) -> Told {
    let all = &r.swing.all;
    let size = |z: [f64; 2]| z[0].hypot(z[1]);
    let line = |of: &dyn Fn(&kangal_analysis::coupled::AtFrequency) -> f64| {
        let points = all.iter().map(|a| [a.frequency, of(a)]).collect();
        vec![(String::new(), points)]
    };
    let least = all.iter().map(|a| size(a.impedance));
    let out = FormValues::of(&PIEZO)
        .number("moved", largest(all.iter().map(|a| a.moved)))
        .number("least_impedance", least.fold(f64::INFINITY, f64::min))
        .number("least_at", r.swing.at_least)
        .chart("impedance", line(&|a| size(a.impedance)))
        .chart(
            "phase",
            line(&|a| a.impedance[1].atan2(a.impedance[0]).to_degrees()),
        )
        .chart("moved", line(&|a| a.moved))
        .say(
            Weight::Note,
            "The picture shows how far each point swings along X, Y and Z at the least \
             impedance, not which way it goes at one moment.",
        );
    let edge = [all.first(), all.last()].map(|a| a.map(|a| a.frequency));
    let out = match all.len() > 2 && edge.contains(&Some(r.swing.at_least)) {
        true => out.say(
            Weight::Note,
            "The impedance is least at the end of the range: a resonance may lie beyond it.",
        ),
        false => out,
    };
    let step = Step {
        at: r.swing.at_least,
        displacement: r.moved.clone(),
        ..Step::default()
    };
    (without_loads(out, pushed), vec![step])
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::coupled::{AtFrequency, PiezoMotion, Swing};

    #[test]
    fn a_steady_voltage_tells_the_capacitance_and_the_poling() {
        let r = PiezoResult {
            moved: vec![DVec3::X * 1e-4],
            electrodes: vec![("Top".into(), 100.0, 5e-9), ("Bottom".into(), 0.0, -5e-9)],
            strongest: 2000.0,
            against: 900.0,
            ..PiezoResult::default()
        };
        let (v, steps) = steady(&r, 0.5, false);
        assert!(v.fits(&PIEZO) && steps.len() == 1);
        assert!((v.numbers["capacitance"][0] - 50.0).abs() < 1e-9);
        assert_eq!(v.numbers["strongest"], [2.0]);
        assert_eq!(v.said[0].weight, Weight::Critical);
        let (v, _) = steady(&r, 1.0, true);
        assert_eq!(v.said[0].weight, Weight::Good);
        assert!(!v.numbers.contains_key("capacitance"));
    }

    #[test]
    fn motions_and_swings_fill_their_tables_and_charts() {
        let motion = |open| PiezoMotion {
            joined: 1000.0,
            open,
            coupling: open.map(|_| 0.36),
            moved: vec![DVec3::Z],
        };
        let r = PiezoMotions {
            all: vec![motion(Some(1070.0)), motion(None)],
            rigid: 6,
            ..PiezoMotions::default()
        };
        let (v, steps) = motions(&r, 3, true);
        assert!(v.fits(&PIEZO));
        assert_eq!((v.tables["motions"].len(), steps.len()), (2, 2));
        assert_eq!(v.numbers["coupling"], [0.36]);
        assert_eq!(v.said.len(), 3);

        let at = |frequency, z| AtFrequency {
            frequency,
            impedance: [z, -z],
            moved: 1e-3 / z,
        };
        let r = PiezoSwing {
            swing: Swing {
                all: vec![at(1.0, 5.0), at(2.0, 1.0), at(3.0, 4.0)],
                at_least: 2.0,
                moved: Vec::new(),
            },
            ..PiezoSwing::default()
        };
        let (v, _) = swing(&r, false);
        assert!(v.fits(&PIEZO));
        assert_eq!(v.numbers["least_at"], [2.0]);
        assert!((v.charts["phase"][0].1[1][1] + 45.0).abs() < 1e-9);
    }
}
