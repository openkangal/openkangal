// SPDX-License-Identifier: AGPL-3.0-or-later
//! The life of the solder of the parts over the cycles of a Circuit Board study.

use super::body::{refused, why};
use crate::analysis::{FormCell, FormValues, Settings, Weight};
use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::AnalysisError;
use kangal_boards::solder::{until, Alloy, Cycle, Joint, Soldered};
use kangal_boards::Cooled;

/// The share of the joints that may have failed at the end of the life told.
pub(super) const FIRST: f64 = 0.01;
/// How much lives scatter (Weibull slope): joints without and with leads
/// (docs/design/boards.md, "Solder").
const SCATTER: [f64; 2] = [4.0, 2.0];
pub(super) const DAYS: f64 = 365.25;
/// 1/K in the 1e-6/K of a part.
pub(super) const PPM: f64 = 1e-6;

fn alloy(s: &Settings) -> Alloy {
    match s.chosen("alloy") {
        "sac205" => Alloy::Sac205,
        "sac105" => Alloy::Sac105,
        "tin_silver" => Alloy::TinSilver,
        "tin_lead" => Alloy::TinLead,
        _ => Alloy::Sac305,
    }
}

/// The joint of a part and its scatter; none for one with pins in holes, for
/// which the formula is not made.
fn joint(s: &Settings) -> Option<(Joint, f64)> {
    let height = s.get("solder");
    match s.chosen("joined") {
        "balls" | "leadless" => Some((Joint::Leadless { height }, SCATTER[0])),
        "leads" => {
            let joint = Joint::Leaded {
                stiffness: s.get("lead"),
                area: s.get("pad"),
                height,
            };
            Some((joint, SCATTER[1]))
        }
        _ => None,
    }
}

/// The solder of part `own` on a board that grows by `expands`, 1/K, and how
/// much its lives scatter.
pub(super) fn soldered(s: &Settings, own: &Settings, expands: f64) -> Option<(Soldered, f64)> {
    let (joint, scatter) = joint(own)?;
    let soldered = Soldered {
        alloy: alloy(s),
        joint,
        // The joint in the corner is the furthest one.
        reach: 0.5 * own.get("length").hypot(own.get("width")),
        part: PPM * own.get("expansion"),
        board: expands,
        factor: 1.0,
    };
    Some((soldered, scatter))
}

/// The temperatures of a cycle of part `n`, °C.
fn cycle(s: &Settings, found: &Cooled, n: usize) -> Cycle {
    let celsius = |k: f64| k - ZERO_CELSIUS;
    let dwell = s.get("dwell");
    if s.chosen("cycle") == "chamber" {
        let both = [s.get("low"), s.get("high")].map(celsius);
        return Cycle {
            part: both,
            board: both,
            dwell,
        };
    }
    let off = s.get("around");
    let own = &found.parts[n];
    Cycle {
        part: [off, own.case].map(celsius),
        board: [off, own.board].map(celsius),
        dwell,
    }
}

pub(super) fn needs_expansion(expands: f64) -> Result<(), AnalysisError> {
    if expands == 0.0 {
        return Err(why(
            "the life of the solder needs the thermal expansion of the material of the board",
        ));
    }
    Ok(())
}

/// `values` with the lives of the joints; `expands`: the board, 1/K.
pub(super) fn judged(
    mut values: FormValues,
    s: &Settings,
    parts: &[(Settings, &str)],
    found: &Cooled,
    expands: f64,
) -> Result<FormValues, AnalysisError> {
    if s.chosen("cycle") == "chamber" && s.get("high") <= s.get("low") {
        return Err(why(
            "the hot end of the cycle must be warmer than the cold one",
        ));
    }
    needs_expansion(expands)?;
    let mut rows = Vec::new();
    let mut shortest: Option<(&str, f64)> = None;
    let mut left_out = Vec::new();
    for (n, (own, name)) in parts.iter().enumerate() {
        let Some((soldered, scatter)) = soldered(s, own, expands) else {
            left_out.push(*name);
            continue;
        };
        let life = soldered.life(&cycle(s, found, n)).map_err(refused)?;
        let first = until(life.half, FIRST, scatter);
        let years = first / (DAYS * s.get("per_day"));
        rows.push(vec![
            FormCell::from((*name).to_owned()),
            life.strain.into(),
            life.half.into(),
            first.into(),
            years.into(),
        ]);
        if shortest.is_none_or(|(_, y)| years < y) {
            shortest = Some((name, years));
        }
    }
    let years = |r: &Vec<FormCell>| match r[4] {
        FormCell::Number(v) => v,
        FormCell::Text(_) => f64::INFINITY,
    };
    rows.sort_by(|a, b| years(a).total_cmp(&years(b)));
    values = values.table("solder", rows);
    if let Some((name, years)) = shortest {
        let wanted = s.get("years");
        values = values.number("years", years);
        values = if years < wanted {
            let text = format!(
                "The solder of {name} is the first to fail: 1 of 100 such parts after {years:.1} \
                 years, and {wanted:.0} are wanted."
            );
            values.say(Weight::Critical, text)
        } else if wanted <= 0.0 {
            let text = format!(
                "The solder of {name} is the first to fail: 1 of 100 such parts after {years:.1} \
                 years. Type the years wanted to have that judged."
            );
            values.say(Weight::Note, text)
        } else {
            let text = format!(
                "The solder lasts: 1 of 100 parts like {name} fails after {years:.0} years, all \
                 others later."
            );
            values.say(Weight::Good, text)
        };
    }
    if !left_out.is_empty() {
        let text = format!(
            "The formula for solder is not made for pins in holes; not judged: {}.",
            left_out.join(", ")
        );
        values = values.say(Weight::Note, text);
    }
    Ok(values)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, BOARD, BOARD_PART};
    use kangal_boards::PartHeat;

    #[test]
    fn the_weakest_joint_is_named() {
        let s = Filled::usual(&BOARD).with("life", 1.0).unwrap();
        let small = Filled::usual(&BOARD_PART);
        let stiff = small.with("expansion", 6.0).unwrap();
        let pins = small.with("joined", 3.0).unwrap();
        let parts = [
            (small.settings, "U1"),
            (stiff.settings, "U2"),
            (pins.settings, "T1"),
        ];
        let heat = PartHeat {
            case: 360.0,
            board: 350.0,
            ..PartHeat::default()
        };
        let found = Cooled {
            parts: vec![heat; 3],
            ..Cooled::default()
        };
        let values = FormValues::of(&BOARD);
        let v = judged(values.clone(), &s.settings, &parts, &found, 15e-6).unwrap();
        assert!(v.fits(&BOARD));
        assert_eq!(v.tables["solder"].len(), 2);
        assert_eq!(v.tables["solder"][0][0], "U2".to_owned().into());
        assert!(v.said.iter().any(|n| n.text.contains("T1")));
        assert!(judged(values, &s.settings, &parts, &found, 0.0).is_err());
    }
}
