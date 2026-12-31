// SPDX-License-Identifier: AGPL-3.0-or-later
//! A layer that gives its heat off by radiation alone.

use super::{refuse, spread, warmth, ZERO};
use crate::analysis::{FormValues, Settings, Weight, MELTING};
use crate::material::Material;
use kangal_additive::formula::Radiating;
use kangal_analysis::AnalysisError;

/// Places of the curve between its ends.
const PLACES: usize = 60;
/// A layer whose inside is this part of its fall behind its face is no longer
/// as warm below as above.
const EVEN: f64 = 0.1;

pub(super) fn of(s: &Settings, m: &Material) -> Result<FormValues, AnalysisError> {
    let (from, room, time) = (s.get("from"), s.get("room"), s.get("time"));
    if from <= room {
        return Err(refuse(
            "the layer has to be warmer than what it sees, or it does not cool",
        ));
    }
    let mean = 0.5 * (from + room);
    let [conducts, holds] = warmth(m, mean)?;
    let own = Radiating {
        holds,
        thick: s.get("thick"),
        shines: s.get("shines"),
        room,
    };
    let after = own.after(from, time);
    let area = s.get("area");
    let holding = own.holding(from, area);
    let points = spread([0.0, time], PLACES).map(|t| [t, own.after(from, t)]);
    let half = own.time(from, 0.5 * (from + room));
    let values = FormValues::of(&MELTING)
        .number("after", after)
        .number("holding", holding)
        .chart("warmth", vec![("Layer".to_owned(), points.collect())])
        .say(
            Weight::Note,
            format!(
                "It loses half of what it is warmer than its surroundings in {half:.3} s. To hold \
                 it at {:.0} \u{b0}C the beam has to leave {holding:.0} W in it.",
                from - ZERO
            ),
        )
        .say(
            Weight::Note,
            format!(
                "Only its upper side radiates, nothing goes down into the part, and its heat \
                 capacity is that at {:.0} \u{b0}C.",
                mean - ZERO
            ),
        );
    // What radiates has to come up through the layer first.
    let inside = holding / area * own.thick / conducts;
    Ok(match inside > EVEN * (from - room) {
        true => values.say(
            Weight::Warning,
            format!(
                "The layer is too thick to be as warm below as above: at first it is some \
                 {inside:.0} K warmer inside, and its face cools faster than told."
            ),
        ),
        false => values,
    })
}
