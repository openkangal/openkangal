// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a vehicle took over its course, as the numbers, table and curves of
//! the study.

use super::super::room::text;
use crate::analysis::{FormValues, Weight, VEHICLE};
use kangal_vehicle::{Asked, Coasted, Ran, Source};

/// mm in a m, J in a kWh, a MJ and a kJ.
const MM: f64 = 1e3;
const KWH: f64 = 3.6e6;
const MJ: f64 = 1e6;
const KJ: f64 = 1e3;
/// m the energies are told for.
const FAR: f64 = 1e5;
/// Points of a curve.
const POINTS: usize = 4000;

fn line(ran: &Ran, of: impl Fn(&[f64; 5]) -> f64) -> Vec<[f64; 2]> {
    let every = ran.course.len().div_ceil(POINTS).max(1);
    let last = ran.course.last().filter(|_| ran.course.len() % every != 1);
    let all = ran.course.iter().step_by(every).chain(last);
    all.map(|c| [c[0], of(c)]).collect()
}

pub(super) fn values(ran: &Ran, asked: &Asked, coasts: Option<Coasted>, unit: f64) -> FormValues {
    let w = &ran.wheels;
    let mut out = FormValues::of(&VEHICLE)
        .number("way", MM * w.way)
        .number("most_power", ran.most_power.1)
        .number("most_force", ran.most_force.1);
    let (has_battery, has_engine) = match asked.source {
        Source::Battery(_) => (true, false),
        Source::Engine(_) => (false, true),
        Source::Both(..) => (true, true),
    };
    if w.way > 0.0 {
        let each = |energy: f64| energy * FAR / w.way;
        out = out.number("wheels_each", each(w.drive) / KWH);
        if has_battery {
            out = out.number("battery_each", each(ran.battery) / KWH);
        }
        if has_engine {
            out = out.number("fuel_each", each(ran.fuel) / MJ);
        }
        if let Some(alone) = ran.alone {
            out = out.number("alone_each", each(alone) / MJ);
        }
    }
    if let Some(worth) = ran.worth {
        out = out.number("worth", worth);
    }
    match coasts {
        Some(c) => {
            out = out
                .number("coasts", MM * c.way)
                .number("coasts_time", c.time);
        }
        None => {
            out = out.say(
                Weight::Note,
                "Without drive it would roll on for ever: the slope pulls more than rolling and \
                 wind hold.",
            );
        }
    }
    // Where all of it goes; what the engine loses is the fuel less the rest.
    let mut goes = vec![
        ("Air", w.air),
        ("Rolling", w.rolling),
        ("Slope", w.slope),
        ("Speed left at the end", w.moving),
        ("Drive", ran.in_drive),
        ("Brakes, and what does not come back", ran.in_brakes),
        ("All else", ran.others),
    ];
    if has_battery {
        goes.push(("Battery", ran.in_battery));
    }
    let known: f64 = goes.iter().map(|g| g.1).sum();
    let given = ran.battery + ran.fuel;
    if has_engine {
        goes.push(("Engine", given - known));
    } else {
        let off = (given - known).abs() / given.abs().max(1.0);
        let told = format!("What the battery gives and where it goes agree within {off:.0e}.");
        out = match off < 1e-4 {
            true => out.say(Weight::Good, told),
            false => out.say(Weight::Warning, told),
        };
    }
    let whole = given.abs().max(f64::MIN_POSITIVE);
    let row =
        |(name, v): &(&str, f64)| vec![text(name), (v / KJ).into(), (100.0 * v / whole).into()];
    out = out.table("goes", goes.iter().map(row).collect());

    out = out
        .chart("speed", vec![("speed".into(), line(ran, |c| c[1] / unit))])
        .chart("power", vec![("at the wheels".into(), line(ran, |c| c[3]))]);
    if has_battery {
        let own = line(ran, |c| c[4] / KJ);
        out = out.chart("battery", vec![("out of the battery".into(), own)]);
    }
    if ran.worth.is_some() {
        out = out.say(
            Weight::Note,
            "Battery and engine share the work so that the battery ends as it began and the fuel \
             is least for this course. A vehicle that does not know its course takes more.",
        );
    }
    out.say(
        Weight::Note,
        "The parts of drive, braking and engine are the same at every speed and torque here: for \
         one real vehicle they come from its measured maps, and gears, cold parts and tyres that \
         slip are not in it.",
    )
}
