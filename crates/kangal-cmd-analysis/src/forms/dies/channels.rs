// SPDX-License-Identifier: AGPL-3.0-or-later
//! Long channels and outlets of one room.

use super::{condition, liquid, refused, typed, Liquid, CUBIC, MEGA, PERCENT};
use crate::analysis::{FormCell, FormValues, Settings, Weight, DIES, DIE_OUTLETS};
use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_dies::{share, Bore, Channel, Loss};

/// MPa: melts and pastes are known to slip along walls from about here on.
const SLIPS: f64 = 0.1;
/// Wider than so many heights the short walls do not count.
const WIDE: f64 = 10.0;
/// Shorter than so many heights what is lost at the entry is no small part.
const SHORT: f64 = 10.0;
/// K.
const HOT: f64 = 10.0;
/// Off a line of measured points by more than this part, it is no law of powers.
const BENT: f64 = 0.1;
const ENTRY: &str = "Lost in the channel itself: what the liquid loses where it enters comes on top, and for melts that can be much.";

pub(super) fn opening(job: &Job, s: &Settings) -> Result<FormValues, AnalysisError> {
    let own = liquid(job, s)?;
    let (wide, high) = (s.get("wide"), s.get("high"));
    let bore = match s.chosen("shape") {
        "slot" => Bore::Slot { wide, high },
        "rectangle" => Bore::Rectangle { wide, high },
        _ => Bore::Round {
            across: s.get("across"),
        },
    };
    let long = s.get("long");
    let loss = match s.chosen("known") {
        "pressure" => {
            let loss = bore.under(&own.law, s.get("pressure") / long);
            let loss = loss.map_err(refused)?;
            if loss.stress <= own.yields {
                return Err(condition(format!(
                    "the pressure does not move it: at the walls it pulls with {:.4} MPa, and the \
                     liquid stands below {:.4} MPa",
                    loss.stress, own.yields
                )));
            }
            loss
        }
        _ => bore
            .loss(&own.law, CUBIC * s.get("flow"))
            .map_err(refused)?,
    };
    let pressure = loss.slope * long;
    let mut out = told(FormValues::of(&DIES), s, &own, &[loss], pressure)
        .number("flow", loss.flow / CUBIC)
        .number("speed", loss.flow / bore.area())
        .say(Weight::Note, ENTRY);
    if s.chosen("shape") == "slot" && wide < WIDE * high {
        let text = "The slot is less than ten heights wide, so its short walls count, which the formula leaves out: choose the rectangle.";
        out = out.say(Weight::Warning, text);
    }
    let size = match bore {
        Bore::Round { across } => across,
        _ => high.min(wide),
    };
    if long < SHORT * size {
        let text = "The channel is short: the entry may cost as much as the channel. A flow study of the die tells both.";
        out = out.say(Weight::Warning, text);
    }
    // The section of a rectangle is solved anew for each point.
    let points = if matches!(bore, Bore::Rectangle { .. }) {
        6
    } else {
        24
    };
    let mut line = Vec::new();
    for i in 1..=points {
        let flow = loss.flow * 2.0 * f64::from(i) / f64::from(points);
        let at = bore.loss(&own.law, flow).map_err(refused)?;
        line.push([flow / CUBIC, at.slope * long]);
    }
    Ok(out.chart("loss", vec![(String::new(), line)]))
}

/// What all channels have in common to tell.
fn told(
    mut out: FormValues,
    s: &Settings,
    own: &Liquid,
    all: &[Loss],
    pressure: f64,
) -> FormValues {
    let hardest = all.iter().max_by(|a, b| a.stress.total_cmp(&b.stress));
    let Some(hardest) = hardest else { return out };
    let warms = pressure / (MEGA * s.get("density") * s.get("capacity"));
    out = out
        .number("pressure", pressure)
        .number("rate", hardest.rate)
        .number("stress", hardest.stress)
        .number("warms", warms);
    if hardest.stress > SLIPS {
        let text = format!(
            "It pulls at the walls with {:.2} MPa. Melts and pastes begin to slip along walls from about 0.1 MPa on, and melts get rough skins there: the true loss is lower then.",
            hardest.stress
        );
        out = out.say(Weight::Warning, text);
    }
    if warms > HOT {
        let text = format!("The loss warms the liquid by {warms:.0} K on the way, and it gets thinner with that, which the formula does not count.");
        out = out.say(Weight::Warning, text);
    }
    let Some((rows, line)) = &own.found else {
        return out;
    };
    let cells = |r: &[f64; 2]| -> Vec<FormCell> {
        let of_line = line.factor * r[0].powf(line.exponent);
        vec![r[0].into(), r[1].into(), of_line.into()]
    };
    out = out
        .number("factor", line.factor / MEGA)
        .number("exponent", line.exponent)
        .table("curve", rows.iter().map(cells).collect());
    if line.off > BENT {
        let text = format!(
            "The measured points are off the line of powers by up to {:.0} %: it holds only between them. Measure more closely around the shear of this die, or type the law of a melt.",
            PERCENT * line.off
        );
        out = out.say(Weight::Warning, text);
    }
    let [low, high] = line.range;
    if all.iter().any(|l| l.rate < low || l.rate > high) {
        let text = format!(
            "At a wall it is sheared by {:.3} 1/s, but it was measured from {low:.3} to {high:.3} 1/s only.",
            hardest.rate
        );
        out = out.say(Weight::Warning, text);
    }
    out
}

/// A row of the table: the bore or the height, the width, 0 for a round one, and the length.
fn channel(row: &[f64]) -> Channel {
    let (a, b) = (row[0], row[1]);
    let bore = if b == 0.0 {
        Bore::Round { across: a }
    } else if a.max(b) >= WIDE * a.min(b) {
        Bore::Slot {
            wide: a.max(b),
            high: a.min(b),
        }
    } else {
        Bore::Rectangle { wide: b, high: a }
    };
    Channel { bore, long: row[2] }
}

fn size(bore: Bore) -> String {
    match bore {
        Bore::Round { across } => format!("round {across}"),
        Bore::Slot { wide, high } | Bore::Rectangle { wide, high } => format!("{wide} x {high}"),
    }
}

pub(super) fn outlets(job: &Job, s: &Settings) -> Result<FormValues, AnalysisError> {
    let own = liquid(job, s)?;
    let rows = typed(job, DIE_OUTLETS.id);
    let all: Vec<Channel> = (rows.iter())
        .flat_map(|(_, rows)| rows.iter().map(|r| channel(r)))
        .collect();
    if all.is_empty() {
        return Err(condition(
            "no outlets are typed: add Outlets of a Die to the study",
        ));
    }
    let flow = CUBIC * s.get("flow");
    let found = share(&own.law, &all, flow).map_err(refused)?;
    let speeds: Vec<f64> = (found.each.iter().zip(&all))
        .map(|(l, c)| l.flow / c.bore.area())
        .collect();
    let table = (found.each.iter().zip(&all).zip(&speeds).enumerate()).map(|(i, ((l, c), v))| {
        vec![
            ((i + 1) as f64).into(),
            FormCell::Text(size(c.bore)),
            (l.flow / CUBIC).into(),
            (PERCENT * l.flow / flow).into(),
            (*v).into(),
            l.rate.into(),
            l.stress.into(),
        ]
    });
    let table = table.collect();
    let area: f64 = all.iter().map(|c| c.bore.area()).sum();
    let (slow, fast) = speeds
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
            (l.min(*v), h.max(*v))
        });
    let mut out = told(FormValues::of(&DIES), s, &own, &found.each, found.pressure)
        .number("flow", flow / CUBIC)
        .number("speed", flow / area)
        .table("outlets", table)
        .say(Weight::Note, ENTRY);
    if fast > 1.05 * slow {
        let text = format!(
            "The fastest outlet runs {:.2} times as fast as the slowest. Longer channels for the fast ones bring them together: of a law of powers the length goes as the bore to the power 1 + n.",
            fast / slow
        );
        out = out.say(Weight::Note, text);
    } else if all.len() > 1 {
        out = out.say(Weight::Good, "All outlets run nearly as fast.");
    }
    let mut line = Vec::new();
    for i in 1..=6 {
        let part = f64::from(i) / 3.0;
        let at = share(&own.law, &all, flow * part).map_err(refused)?;
        line.push([flow * part / CUBIC, at.pressure]);
    }
    Ok(out.chart("loss", vec![(String::new(), line)]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_row_says_what_channel_it_is() {
        let of = |r: [f64; 3]| channel(&r).bore;
        assert_eq!(of([3.0, 0.0, 20.0]), Bore::Round { across: 3.0 });
        let slot = Bore::Slot {
            wide: 40.0,
            high: 2.0,
        };
        assert_eq!(of([2.0, 40.0, 20.0]), slot);
        assert_eq!(of([40.0, 2.0, 20.0]), slot);
        let square = Bore::Rectangle {
            wide: 4.0,
            high: 4.0,
        };
        assert_eq!(of([4.0, 4.0, 20.0]), square);
    }
}
