// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the run of a pack means, in words.

use super::asked::Asked;
use super::place::CellBody;
use crate::analysis::{FormValues, Weight};
use kangal_battery::{End, Outcome, Pack, ZERO};

/// More of the energy than this gone astray is told.
const BALANCED: f64 = 0.01;
/// So near to the warmest it may get, K, a cell is close: a rule of ours.
const CLOSE: f64 = 5.0;
/// From this over its share on it is told.
const UNEVEN: f64 = 1.2;

fn lasted(seconds: f64) -> String {
    match seconds {
        s if s < 120.0 => format!("{s:.1} s"),
        s if s < 7200.0 => format!("{:.1} min", s / 60.0),
        s => format!("{:.2} h", s / 3600.0),
    }
}

/// Why it ended.
fn end(pack: &Pack, bodies: &[CellBody], ran: &Outcome) -> (Weight, String) {
    let time = lasted(ran.time());
    let name = |c: usize| &bodies[c].name;
    let cell = &pack.cell;
    match ran.end {
        End::Time => (
            Weight::Good,
            format!("The pack bears the load for all of the {time}."),
        ),
        End::Lowest(c) => (
            Weight::Note,
            format!(
                "After {time} {} is at its lowest voltage of {} V: the discharge ends.",
                name(c),
                cell.lowest
            ),
        ),
        End::Highest(c) => (
            Weight::Note,
            format!(
                "After {time} {} is at its highest voltage of {} V: a charger goes on from here \
                 with less current, which is not in the study.",
                name(c),
                cell.highest
            ),
        ),
        End::Empty(c) => (Weight::Note, format!("After {time} {} is empty.", name(c))),
        End::Full(c) => (Weight::Note, format!("After {time} {} is full.", name(c))),
        End::TooWeak => (
            Weight::Critical,
            format!("After {time} the pack cannot give the power at any current."),
        ),
    }
}

pub(super) fn judged(
    mut out: FormValues,
    asked: &Asked,
    pack: &Pack,
    bodies: &[CellBody],
    ran: &Outcome,
) -> FormValues {
    let cell = &pack.cell;
    let (warmest, kelvin) = ran.warmest();
    let celsius = |k: f64| k - ZERO;
    let name = &bodies[warmest].name;
    if kelvin > cell.hottest {
        out = out.say(
            Weight::Critical,
            format!(
                "{name} gets {:.0} °C warm; it may have {:.0} °C at most.",
                celsius(kelvin),
                celsius(cell.hottest)
            ),
        );
    } else if kelvin > cell.hottest - CLOSE {
        out = out.say(
            Weight::Warning,
            format!(
                "{name} gets {:.0} °C warm, close to the {:.0} °C it may have.",
                celsius(kelvin),
                celsius(cell.hottest)
            ),
        );
    }
    let most = ran.cells.iter().map(|c| c.most_current);
    let most = most.fold(0.0, kangal_field::larger);
    if let Some(may) = cell.most_current.filter(|may| most > *may) {
        out = out.say(
            Weight::Critical,
            format!("A cell carries {most:.1} A; it bears {may} A all the time."),
        );
    }
    out = match end(pack, bodies, ran) {
        (Weight::Good, text) => out.say_good("the current of the cells", most, text),
        (weight, text) => out.say(weight, text),
    };
    if cell.most_current.is_none() && most > 0.0 {
        let text = format!(
            "How much current a cell bears all the time is not known: whether the {most:.1} A here \
             are too much is not judged. Type its largest current."
        );
        out = out.say(Weight::Warning, text);
    }
    let coldest = ran
        .moments
        .iter()
        .flat_map(|m| m.cells.iter().map(|c| c[3]));
    let coldest = coldest.fold(f64::INFINITY, f64::min);
    match cell.measured {
        Some([low, high]) if coldest < low - 0.5 || kelvin > high + 0.5 => {
            out = out.say(
                Weight::Warning,
                format!(
                    "The resistances were measured from {:.0} °C to {:.0} °C, the cells are at \
                     {:.0} °C to {:.0} °C: outside, the values of the ends are taken.",
                    celsius(low),
                    celsius(high),
                    celsius(coldest),
                    celsius(kelvin)
                ),
            );
        }
        None => {
            out = out.say(
                Weight::Note,
                "The resistances are known at one temperature only: a cold cell gives less than \
                 told here.",
            );
        }
        _ => {}
    }
    let emptiest = ran
        .moments
        .iter()
        .flat_map(|m| m.cells.iter().map(|c| c[0]));
    let emptiest = emptiest.fold(f64::INFINITY, f64::min);
    let known = cell.open.points()[0][0];
    if emptiest < known - 1e-3 {
        out = out.say(
            Weight::Warning,
            format!(
                "The open voltage is known down to a charge of {:.0} %, the cells go to {:.0} \
                 %: near the end their voltage falls sooner than told here.",
                100.0 * known,
                100.0 * emptiest
            ),
        );
    }
    if let Some(over) = out
        .numbers
        .get("uneven")
        .map(|v| v[0])
        .filter(|v| *v > UNEVEN)
    {
        out = out.say(
            Weight::Warning,
            format!(
                "Cells beside each other do not share evenly: one carries {over:.2} times its \
                 share."
            ),
        );
    }
    for doubt in asked.doubts(bodies) {
        out = out.say(Weight::Warning, doubt);
    }
    let astray = kangal_field::larger(ran.balance.abs(), ran.heat_balance.abs());
    if !(astray <= BALANCED) {
        out = out.say(
            Weight::Warning,
            format!(
                "{:.1} % of the energy is not accounted for: do not trust the numbers.",
                100.0 * astray
            ),
        );
    }
    if let Some(f) = &asked.fitted {
        let weight = match f.mean_off > 0.02 {
            true => Weight::Warning,
            false => Weight::Note,
        };
        out = out.say(
            weight,
            format!(
                "The constants fit the measured discharge to {:.1} mV in the mean, {:.1} mV at \
                 most.",
                1e3 * f.mean_off,
                1e3 * f.most_off
            ),
        );
    }
    if let Some(k) = &asked.known {
        out = out.say(
            Weight::Note,
            format!(
                "The cell is one make of its size, new: {}. Not known of it: {}. For a decision \
                 take your own cell by table or by measurement.",
                k.source, k.lacks
            ),
        );
    }
    out.say(
        Weight::Note,
        "Each cell has one temperature here, and heat does not go from cell to cell. For both \
         take the heat of the cells into a study of heat (Heated by the losses of).",
    )
}
