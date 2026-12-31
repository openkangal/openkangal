// SPDX-License-Identifier: AGPL-3.0-or-later
//! Blown Sheet study: what a mould leaves of a sheet, and a balloon of rubber.

use super::{asked, condition, numbers, refused, PERCENT};
use crate::analysis::{FormCell, FormValues, Settings, Weight, BLOWN_SHEET};
use crate::engines::{Job, Outcome};
use kangal_analysis::AnalysisError;
use kangal_dies::{Balloon, Mould};

const POINTS: usize = 100;
/// Balloons are drawn up to this stretch at least.
const DRAWN: f64 = 4.0;
const EVEN: &str = "The free bubble is taken as evenly thick and sticks where it touches first. A real sheet thins more at its top, and a cold mould or a plug that helps it down changes all of it: this shows where it gets thin, not by how much to the percent.";

pub(super) fn compute(job: &Job) -> Outcome {
    let s = asked(job, &BLOWN_SHEET)?;
    numbers(match s.chosen("into") {
        "balloon" => balloon(&s)?,
        "trough" => trough(&s)?,
        _ => cone(&s)?,
    })
}

fn row(place: &str, at: f64, thick: f64, left: f64) -> Vec<FormCell> {
    vec![
        FormCell::Text(place.to_owned()),
        at.into(),
        (thick * left).into(),
        (PERCENT * left).into(),
    ]
}

fn cone(s: &Settings) -> Result<FormValues, AnalysisError> {
    let (thick, half, mouth, tip) = (s.get("thick"), s.get("half"), s.get("mouth"), s.get("tip"));
    let own = Mould::Cone { half, mouth };
    own.check().map_err(refused)?;
    if tip > mouth {
        return Err(condition("the end of the cone is wider than its mouth"));
    }
    // How far down a radius lies.
    let down = |r: f64| (mouth - r) / half.tan();
    let line = own.along(POINTS).into_iter().filter(|l| l.at >= tip);
    let line = line.map(|l| [down(l.at), thick * l.left]).collect();
    let rows = [
        ("at the mouth", mouth),
        ("half way in", 0.5 * (mouth + tip)),
        ("at the end", tip),
    ];
    let rows = rows.map(|(place, r)| row(place, down(r), thick, own.wall(r)));
    let left = own.wall(tip);
    Ok(FormValues::of(&BLOWN_SHEET)
        .number("thinnest", thick * left)
        .number("left", PERCENT * left)
        .table("wall", Vec::from(rows))
        .chart("along", vec![(String::new(), line)])
        .say(Weight::Note, EVEN))
}

fn trough(s: &Settings) -> Result<FormValues, AnalysisError> {
    let (thick, wide, deep) = (s.get("thick"), s.get("wide"), s.get("deep"));
    let own = Mould::Trough { wide, deep };
    own.check().map_err(refused)?;
    let round = s.get("corner");
    let left = own.corner(round).ok_or_else(|| {
        condition("the corner is rounder than half the width: the floor would be all corner")
    })?;
    let floor = own.meets_floor().unwrap_or(0.0);
    let line = own
        .along(POINTS)
        .into_iter()
        .map(|l| [l.at, thick * l.left]);
    let rows = vec![
        row("at the rim", 0.0, thick, own.wall(0.0)),
        row("where the floor is met", floor, thick, own.wall(floor)),
        row("in the corner", deep, thick, left),
    ];
    Ok(FormValues::of(&BLOWN_SHEET)
        .number("thinnest", thick * left)
        .number("left", PERCENT * left)
        .table("wall", rows)
        .chart("along", vec![(String::new(), line.collect())])
        .say(Weight::Note, EVEN)
        .say(
            Weight::Note,
            "Of a long trough, seen across it. Where three walls meet a sheet gets thinner still.",
        ))
}

fn balloon(s: &Settings) -> Result<FormValues, AnalysisError> {
    let own = Balloon {
        first: s.get("first"),
        second: s.get("second"),
        thick: s.get("thick"),
        radius: s.get("radius"),
    };
    own.check().map_err(refused)?;
    let x = s.get("stretch");
    let far = DRAWN.max(1.2 * x);
    let line = (0..=POINTS).map(|i| {
        let x = 1.0 + (far - 1.0) * i as f64 / POINTS as f64;
        [x, own.pressure(x)]
    });
    let left = x.powi(-2);
    let mut out = FormValues::of(&BLOWN_SHEET)
        .number("thinnest", own.thick * left)
        .number("left", PERCENT * left)
        .number("pressure", own.pressure(x))
        .number("stress", own.stress(x))
        .chart("balloon", vec![(String::new(), line.collect())]);
    let [highest, lowest] = own.turns();
    if let Some((at, p)) = highest {
        out = out.number("highest", p).number("highest_at", at);
        let text = match lowest {
            Some((after, low)) => format!("Beyond {at:.2} times its size it grows on by itself with the pressure held, until {after:.2} times, where it takes {low:.4} MPa and more again."),
            None => format!("Beyond {at:.2} times its size it grows on by itself with the pressure held, and nothing in this law stops it."),
        };
        out = out.say(Weight::Warning, text);
    }
    Ok(out)
}
