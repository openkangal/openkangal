// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the study says of the voltage at which the gas around the bodies
//! starts to conduct (docs/design/electro.md, "When a gas gap starts").

use super::super::room::text;
use super::KILO;
use crate::analysis::{FormValues, Settings, Weight};
use kangal_analysis::electro::{ElectricResult, Filling, GapStart, Gas};

/// bar in a MPa.
const BAR: f64 = 10.0;
/// The law of air is so far from measured voltages at most.
const OFF: f64 = 0.10;
/// Elements the electrons should grow over, for the field to be known there.
const ELEMENTS: usize = 4;
/// Around 1 bar the law of air was compared with measured voltages.
const COMPARED: [f64; 2] = [0.8, 1.25];
/// Longer than this part of the whole line the growth fills an even gap.
const EVEN: f64 = 0.95;

/// The gas the settings ask for.
pub(super) fn filling(s: &Settings) -> Option<Filling> {
    let gas = match s.chosen("gas") {
        "air" => Gas::Air,
        "typed" => Gas::Typed {
            a: s.get("gas_a"),
            b: s.get("gas_b"),
            back: s.get("gas_back"),
        },
        _ => return None,
    };
    Some(Filling {
        gas,
        pressure: BAR * s.get("gas_pressure"),
        temperature: s.get("gas_temperature"),
    })
}

/// How sure the voltage is.
fn weight(times: f64) -> Weight {
    match times {
        t if t <= 1.0 => Weight::Critical,
        t if t <= 1.0 + OFF => Weight::Warning,
        _ => Weight::Good,
    }
}

fn verdict(s: &GapStart) -> String {
    let volts = match s.voltage {
        Some(v) => format!("at {:.2} kV, ", v / KILO),
        None => String::new(),
    };
    let then = match s.reach >= EVEN * s.gap {
        true => "The electrons grow over the whole gap, so it breaks through at once.",
        false => {
            "The electrons grow only near that place: the gas glows there first, and breaks \
             through at a higher voltage that is not computed."
        }
    };
    let now = match weight(s.times) {
        Weight::Critical => "It starts at the voltages of the study.",
        Weight::Warning => "That is within what the law can be off.",
        _ => "",
    };
    format!(
        "The gas starts to conduct {volts}{:.3} times the voltages of the study, at {} \
         ({:.2}, {:.2}, {:.2}). {then} {now}",
        s.times, s.body, s.place.x, s.place.y, s.place.z
    )
    .trim_end()
    .to_owned()
}

/// Adds the start of the gas to what is told.
pub(super) fn told(r: &ElectricResult, mut out: FormValues) -> FormValues {
    let s = match &r.start {
        None => return out,
        Some(Err(why)) => {
            let text = format!("The voltage at which the gas starts is not known: {why}.");
            return out.say(Weight::Note, text);
        }
        Some(Ok(s)) => s,
    };
    out = out.number("start_times", s.times);
    if let Some(v) = s.voltage {
        out = out.number("start_voltage", v);
    }
    let row = vec![
        text(&s.body),
        s.place.x.into(),
        s.place.y.into(),
        s.place.z.into(),
        (s.field / KILO).into(),
        s.reach.into(),
        s.growth.into(),
        s.gap.into(),
    ];
    out = out.table("gap_start", vec![row]).say(
        match s.field > 0.0 {
            true => weight(s.times),
            false => Weight::Note,
        },
        verdict(s),
    );
    if let Some(sharp) = s.sharp {
        let text = format!(
            "At sharp edges the field is {sharp:.1} times as high as at that place, and has no \
             limit: they are left out. A real edge has a radius and may start sooner. Draw it, \
             0.1 mm if none is known."
        );
        out = out.say(Weight::Warning, text);
    }
    if s.elements < ELEMENTS {
        let text = format!(
            "The electrons grow over {:.3} mm, in which there are only {} elements: make those \
             at that face {:.2} mm or smaller.",
            s.reach,
            s.elements,
            s.reach / ELEMENTS as f64
        );
        out = out.say(Weight::Warning, text);
    }
    if s.on_insulator {
        let text = "The line begins at an insulator. Charge that gathers on its face later is \
                    not known and changes the field.";
        out = out.say(Weight::Note, text);
    }
    out
}

/// What the law itself leaves open, for the pressure of the study.
pub(super) fn about_law(gas: &Filling) -> Option<String> {
    if gas.gas != Gas::Air {
        return None;
    }
    let far = !(COMPARED[0]..=COMPARED[1]).contains(&gas.pressure);
    let more = match far {
        true => " It was compared at 1 bar, not at this pressure.",
        false => "",
    };
    Some(format!(
        "The law of dry air gives voltages up to {:.0} % below measured ones. Moisture and dirt \
         are not seen.{more}",
        100.0 * OFF
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, ELECTRIC};

    #[test]
    fn a_study_of_an_old_file_does_not_look_for_it() {
        let usual = Filled::usual(&ELECTRIC);
        assert_eq!(filling(&usual.settings), None);
        let air = usual.with("gas", 1.0).unwrap();
        let gas = filling(&air.settings).unwrap();
        assert!(gas.gas == Gas::Air && (gas.pressure - 1.013).abs() < 1e-9);
        assert!(about_law(&gas).is_some_and(|t| !t.contains("not at this")));
        let thin = air.with("gas_pressure", 0.05).unwrap();
        let gas = filling(&thin.settings).unwrap();
        assert!(about_law(&gas).unwrap().contains("not at this"));
        let typed = usual.with("gas", 2.0).unwrap();
        let gas = filling(&typed.settings).unwrap();
        assert!(matches!(gas.gas, Gas::Typed { back, .. } if back == 0.01));
    }

    #[test]
    fn the_start_is_told_with_its_place_and_its_doubts() {
        let start = GapStart {
            times: 0.9,
            voltage: Some(9000.0),
            body: "Wire".into(),
            field: 7200.0,
            reach: 0.9,
            growth: 7.1,
            elements: 2,
            gap: 40.0,
            sharp: Some(3.0),
            ..GapStart::default()
        };
        let mut r = ElectricResult {
            start: Some(Ok(start)),
            ..ElectricResult::default()
        };
        let v = told(&r, FormValues::of(&ELECTRIC));
        assert!(v.fits(&ELECTRIC));
        assert_eq!(v.numbers["start_voltage"], [9000.0]);
        assert_eq!(v.said[0].weight, Weight::Critical);
        assert!(v.said[0].text.contains("9.00 kV") && v.said[0].text.contains("glows"));
        assert_eq!(v.said.len(), 3);
        r.start = Some(Err("no gas".into()));
        let v = told(&r, FormValues::of(&ELECTRIC));
        assert!(v.numbers.is_empty() && v.said[0].text.contains("no gas"));
    }
}
