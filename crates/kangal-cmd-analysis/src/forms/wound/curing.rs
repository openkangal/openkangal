// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curing study: from its settings to the plate in the oven and back.

use super::{failed, numbers, PERCENT};
use crate::analysis::{FormValues, Settings, Weight, CURING};
use crate::engines::{Job, Outcome};
use crate::forms::sought::settings;
use kangal_analysis::AnalysisError;
use kangal_wound::{cured, Cured, Glass, Moment, Oven, Plate, Rate};

/// J in a kJ, and s in a minute.
const KILO: f64 = 1e3;
const MINUTE: f64 = 60.0;
/// The middle may pass the oven by so much, K: a choice of ours.
const HOTTER: f64 = 10.0;
/// Points of a chart.
const POINTS: usize = 400;

fn plate(s: &Settings) -> Plate {
    Plate {
        thickness: s.get("thickness"),
        density: s.get("density"),
        capacity: s.get("capacity"),
        conducts: s.get("conducts"),
        fibres: PERCENT * s.get("fibres"),
        resin_density: s.get("resin_density"),
        heat: KILO * s.get("heat"),
        rate: match s.chosen("law") {
            "typed" => Rate::General {
                a: [s.get("a1"), s.get("a2")],
                e: [KILO * s.get("e1"), KILO * s.get("e2")],
                m: s.get("m"),
                n: s.get("n"),
            },
            _ => Rate::Epoxy3501,
        },
        glass: Glass {
            raw: s.get("glass_raw"),
            cured: s.get("glass_cured"),
            bend: s.get("glass_bend"),
        },
    }
}

/// Up, one or two holds, and back to the room.
fn oven(s: &Settings) -> Oven {
    let (room, rate) = (s.get("room"), s.get("rate") / MINUTE);
    let mut all = vec![[0.0, room]];
    let mut then = |to: f64, hold: f64| {
        let [t, from] = all[all.len() - 1];
        let there = t + (to - from).abs() / rate;
        if there > t {
            all.push([there, to]);
        }
        if hold > 0.0 {
            all.push([there + hold, to]);
        }
    };
    then(s.get("warm_one"), s.get("hold_one"));
    if s.get("hold_two") > 0.0 {
        then(s.get("warm_two"), s.get("hold_two"));
    }
    then(room, 0.0);
    Oven(all)
}

fn told(s: &Settings, r: &Cured) -> FormValues {
    let every = r.course.len().div_ceil(POINTS).max(1);
    let line = |name: &str, of: &dyn Fn(&Moment) -> f64| {
        let points = r.course.iter().step_by(every).chain(r.course.last());
        let points = points.map(|m| [m.time, of(m)]).collect();
        (name.to_owned(), points)
    };
    let end = r.course.last().map_or(0.0, |m| m.cured[0]);
    let mut out = FormValues::of(&CURING)
        .number("above", r.above.0)
        .number("hottest", r.hottest)
        .number("cured", end / PERCENT)
        .chart(
            "warmth",
            vec![
                line("oven", &|m| m.oven),
                line("middle", &|m| m.middle),
                line("glass point in the middle", &|m| m.glass),
            ],
        )
        .chart(
            "cured",
            vec![
                line("middle", &|m| m.cured[0] / PERCENT),
                line("at the face", &|m| m.cured[1] / PERCENT),
            ],
        );
    let text = format!(
        "The middle gets {:.1} K hotter than the oven, after {:.0} minutes.",
        r.above.0,
        r.above.1 / MINUTE
    );
    out = match r.above.0 > HOTTER {
        true => out.say(
            Weight::Warning,
            format!("{text} Warm it more slowly, or hold it longer before the last step."),
        ),
        false => out.say_good("the heat of the reaction", s.get("heat"), text),
    };
    out = match r.set {
        Some(set) => out
            .number("sets_at", set.temperature)
            .number("sets_when", set.time)
            .say(
                Weight::Note,
                format!(
                    "It keeps its shape from {:.0} minutes on, at {:.1} °C: the corners of the \
                     part close from there on (Cured Corner).",
                    set.time / MINUTE,
                    set.temperature - 273.15
                ),
            ),
        None => out.say(
            Weight::Warning,
            "The resin does not become a glass: at the end it is still soft, or its glass points \
             lie above all temperatures.",
        ),
    };
    let source = match s.chosen("law") {
        "typed" => "The cure goes by the typed law.",
        _ => {
            "The law of the cure is that of the epoxy 3501-6 (W. I. Lee, A. C. Loos, G. S. \
             Springer 1982)."
        }
    };
    out.say(
        Weight::Note,
        format!(
            "{source} The heat of the reaction and the glass points are not told by it: take \
             them from the maker of the resin. Both faces are taken as warm as the oven; a tool \
             or an autoclave lags behind."
        ),
    )
}

fn found(s: &Settings) -> Result<FormValues, AnalysisError> {
    let r = cured(&plate(s), &oven(s)).map_err(failed)?;
    Ok(told(s, &r))
}

pub(super) fn compute(job: &Job) -> Outcome {
    numbers(found(&settings(job, &CURING)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn the_oven_goes_up_holds_and_comes_back() {
        let usual = Filled::usual(&CURING);
        let o = oven(&usual.settings).0;
        assert_eq!(o.len(), 6);
        // 97 K at 2 K a minute.
        assert!((o[1][0] - 2910.0).abs() < 1e-6 && o[2][0] - o[1][0] == 3600.0);
        assert_eq!((o[3][1], o[5][1]), (450.15, 293.15));
        let one = usual.with("hold_two", 0.0).unwrap();
        assert_eq!(oven(&one.settings).0.len(), 4);
    }

    #[test]
    fn a_thick_plate_is_warned_of() {
        let usual = Filled::usual(&CURING);
        let thin = usual.with("thickness", 1.0).unwrap();
        let v = found(&thin.settings).unwrap();
        assert!(v.fits(&CURING));
        assert_eq!(v.said[0].weight, Weight::Good);
        assert!(v.numbers["cured"][0] > 90.0 && v.numbers.contains_key("sets_at"));
        let thick = usual.with("thickness", 60.0).unwrap();
        let v = found(&thick.settings).unwrap();
        assert_eq!(v.said[0].weight, Weight::Warning);
        assert_eq!(v.charts["warmth"].len(), 3);
        // A law without a rate is refused.
        let none = usual.with("law", 1.0).unwrap();
        assert!(found(&none.settings).is_err());
    }
}
