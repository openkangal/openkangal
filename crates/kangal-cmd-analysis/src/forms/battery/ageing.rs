// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cell Ageing study: the capacity left by a published law.

use super::{failed, numbers, settings};
use crate::analysis::{FormValues, Settings, Weight, CELL_AGEING};
use crate::engines::{Job, Outcome};
use kangal_battery::ageing::{Law, Use, YEAR};

/// Steps of the chart, and of the table.
const POINTS: u32 = 100;
const ROWS: u32 = 10;
/// Beyond so many years it is not looked for.
const MOST_YEARS: f64 = 100.0;

fn asked(s: &Settings) -> (Law, Use) {
    let law = match s.chosen("law") {
        "iron_at_rest" => Law::IronAtRest,
        _ => Law::Nickel,
    };
    let by = Use {
        kelvin: s.get("warmth"),
        voltage: s.get("voltage"),
        charge: s.get("charge"),
        depth: s.get("depth"),
        middle: s.get("middle"),
        rounds: s.get("rounds"),
    };
    (law, by)
}

pub(super) fn compute(job: &Job) -> Outcome {
    let s = settings(job, &CELL_AGEING)?;
    let (law, by) = asked(&s);
    let years = s.get("years");
    let after = |y: f64| law.lost(&by, YEAR * y).map_err(failed);
    let mut lines = [Vec::new(), Vec::new(), Vec::new()];
    let mut rows = Vec::new();
    for k in 0..=POINTS {
        let y = years * f64::from(k) / f64::from(POINTS);
        let l = after(y)?;
        let all = [l.left(), 1.0 - l.at_rest, 1.0 - l.in_use].map(|v| 100.0 * v.max(0.0));
        (lines.iter_mut().zip(all)).for_each(|(line, v)| line.push([y, v]));
        if k % (POINTS / ROWS) == 0 {
            let row = [y, all[0], 100.0 * l.at_rest, 100.0 * l.in_use];
            rows.push(row.map(Into::into).to_vec());
        }
    }
    let end = after(years)?;
    let wanted = s.get("wanted");
    let lasts = law
        .days_until(&by, wanted, YEAR * MOST_YEARS)
        .map_err(failed)?;
    let lasts = lasts.map(|d| d / YEAR);
    let [left, rest, used] = lines;
    let mut out = FormValues::of(&CELL_AGEING)
        .number("left", 100.0 * end.left().max(0.0))
        .number("at_rest", 100.0 * end.at_rest)
        .number("in_use", 100.0 * end.in_use)
        .table("years", rows)
        .chart(
            "left",
            vec![
                ("left".to_owned(), left),
                ("if it only rested".to_owned(), rest),
                ("if only use counted".to_owned(), used),
            ],
        );
    let percent = 100.0 * wanted;
    out = match lasts {
        Some(y) if y < years => out.number("years", y).say(
            Weight::Critical,
            format!("After {y:.1} years only {percent:.0} % of the capacity is left."),
        ),
        Some(y) => out.number("years", y).say(
            Weight::Good,
            format!(
                "After {years} years {:.0} % of the capacity is left; {percent:.0} % are reached \
                 after {y:.1} years.",
                100.0 * end.left()
            ),
        ),
        None => out.say(
            Weight::Good,
            format!(
                "After {years} years {:.0} % of the capacity is left.",
                100.0 * end.left()
            ),
        ),
    };
    for text in law.outside(&by) {
        out = out.say(Weight::Warning, text);
    }
    if end.left() < 0.7 {
        out = out.say(
            Weight::Warning,
            "Below about 70 to 80 % of its capacity a cell can fail suddenly; no smooth law \
             foresees that.",
        );
    }
    let source = match law {
        Law::Nickel => {
            "The law: J. Schmalstieg et al., J. Power Sources 257 (2014) 325, for one make of \
             18650 cell with 2.05 Ah, nickel, manganese and cobalt. Use counts by rounds of the \
             capacity, whatever the size of the cell. Its rise of resistance is not in here."
        }
        Law::IronAtRest => {
            "The law: E. Sarasketa-Zabala et al., as given in Appl. Sci. 10 (2020) 5330, for one \
             make of cell with iron phosphate at rest."
        }
    };
    numbers(out.say(Weight::Note, source).say(
        Weight::Warning,
        "Another make of cell can lose twice or half as much: use this to compare ways of \
         keeping a cell, and take the years from tests of your own cell.",
    ))
}
