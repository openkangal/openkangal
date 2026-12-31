// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cured Corner study: from its settings to the corner and back.

use super::{failed, numbers, PERCENT};
use crate::analysis::{FormValues, Settings, Weight, CURED_CORNER};
use crate::engines::{Job, Outcome};
use crate::forms::sought::settings;
use kangal_analysis::AnalysisError;
use kangal_wound::{ply_shrinks, Corner};

const MILLIONTH: f64 = 1e-6;
/// Degrees of a wall that goes straight on.
const STRAIGHT: f64 = 180.0;

fn corner(s: &Settings) -> Result<Corner, AnalysisError> {
    let shrinks = match s.chosen("shrinks") {
        "resin" => ply_shrinks(
            PERCENT * s.get("lost"),
            [s.get("fibre_young"), s.get("resin_young")],
            PERCENT * s.get("fibres"),
        )
        .map_err(failed)?,
        "ply" => ["lost_along", "lost_through"].map(|id| -PERCENT * s.get(id)),
        _ => [0.0; 2],
    };
    Ok(Corner {
        turn: STRAIGHT - s.get("inside"),
        expands: ["along", "through"].map(|id| MILLIONTH * s.get(id)),
        warmer: s.get("used_at") - s.get("sets_at"),
        shrinks,
    })
}

fn told(s: &Settings) -> Result<FormValues, AnalysisError> {
    let own = corner(s)?;
    let cooled = Corner {
        shrinks: [0.0; 2],
        ..own
    };
    let closes = own.closes().map_err(failed)?;
    let tool = STRAIGHT - own.tool().map_err(failed)?;
    let inside = s.get("inside");
    let way = if closes < 0.0 { "opens" } else { "closes" };
    let mut out = FormValues::of(&CURED_CORNER)
        .number("closes", closes)
        .number("becomes", inside - closes)
        .number("tool", tool)
        .number("by_heat", cooled.closes().map_err(failed)?)
        .say(
            Weight::Note,
            format!(
                "The corner {way} by {:.3} degrees. A tool with {tool:.3} degrees between its \
                 walls gives the {inside} degrees drawn.",
                closes.abs()
            ),
        );
    if s.chosen("shrinks") == "not" {
        out = out.say(
            Weight::Warning,
            "Without the shrinking of the resin this is only a part of it, often about half.",
        );
    }
    Ok(out.say(
        Weight::Note,
        "An estimate: friction on the tool bends long thin flanges, resin pressed out at the \
         corner and uneven layups move it too. Radius and thickness have no part in it.",
    ))
}

pub(super) fn compute(job: &Job) -> Outcome {
    numbers(told(&settings(job, &CURED_CORNER)?)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_corner_closes_and_its_tool_makes_up_for_it() {
        let set = [("along", 0.0), ("shrinks", 2.0), ("lost_through", 0.5)];
        let usual = Filled::usual(&CURED_CORNER);
        let own = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        let v = told(&own.settings).unwrap();
        assert!(v.fits(&CURED_CORNER));
        assert!((v.numbers["closes"][0] - 0.961_647).abs() < 1e-6);
        assert!((v.numbers["by_heat"][0] - 0.506_838).abs() < 1e-6);
        // The tool is a little more open than the part.
        assert!(v.numbers["tool"][0] > 90.9 && v.numbers["tool"][0] < 91.0);
        let wide = own.with("inside", 120.0).unwrap();
        let v = told(&wide.settings).unwrap();
        assert!((v.numbers["closes"][0] - 0.641_098).abs() < 1e-6);
    }
}
