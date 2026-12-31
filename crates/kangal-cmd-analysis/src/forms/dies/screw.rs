// SPDX-License-Identifier: AGPL-3.0-or-later
//! The metering zone of a screw, and a thread that is drawn: plain liquids.

use super::{condition, refused, CUBIC, MEGA};
use crate::analysis::{FormValues, Settings, Weight, DIES};
use kangal_analysis::AnalysisError;
use kangal_dies::{Screw, Thread, SWINGS};

/// s in a minute.
const MINUTE: f64 = 60.0;
/// Deeper than this part of its width a channel is not shallow.
const SHALLOW: f64 = 0.1;
const POINTS: u32 = 60;

pub(super) fn of_screw(s: &Settings) -> Result<FormValues, AnalysisError> {
    let own = Screw {
        barrel: s.get("barrel"),
        deep: s.get("deep"),
        rises: s.get("rises"),
        flight: s.get("flight"),
        long: s.get("long"),
        turns: s.get("turns") / MINUTE,
        viscosity: MEGA * s.get("thick"),
    };
    own.check().map_err(refused)?;
    let ahead = s.get("ahead");
    let flow = own.forward() - own.back() * ahead;
    if flow < 0.0 {
        return Err(condition(format!(
            "the screw cannot hold {ahead:.3} MPa: with nothing let out it reaches {:.3} MPa",
            own.most()
        )));
    }
    let mut out = FormValues::of(&DIES)
        .number("pressure", ahead)
        .number("flow", flow / CUBIC)
        .number("rate", own.rate())
        .number("highest", own.most())
        .chart(
            "loss",
            vec![(
                String::new(),
                vec![[0.0, own.most()], [own.forward() / CUBIC, 0.0]],
            )],
        )
        .say(
            Weight::Note,
            "For a plain liquid: take the viscosity the melt has at the shear told here. Of a melt that thins the pressure costs more of the flow than this, and what leaks over the flights is not counted.",
        );
    if own.deep > SHALLOW * own.wide() {
        let text = "The channel is deeper than a tenth of its width: its flanks hold the melt back, which is not counted.";
        out = out.say(Weight::Warning, text);
    }
    Ok(out)
}

pub(super) fn of_thread(s: &Settings) -> Result<FormValues, AnalysisError> {
    let own = Thread {
        viscosity: MEGA * s.get("thick"),
        flow: CUBIC * s.get("flow"),
        long: s.get("long"),
        speed: s.get("speed"),
        drawn: s.get("drawn"),
    };
    own.check().map_err(refused)?;
    let line = (0..=POINTS).map(|i| {
        let z = f64::from(i) / f64::from(POINTS);
        [z * own.long, own.across_at(z)]
    });
    let mut out = FormValues::of(&DIES)
        .number("flow", own.flow / CUBIC)
        .number("speed", own.speed_at(1.0))
        .number("force", own.force())
        .number("stress", own.stress_at(1.0))
        .chart("thread", vec![(String::new(), line.collect())])
        .say(
            Weight::Note,
            "Without weight, cooling and the pull of the air. The stress is the pull along the thread at its end.",
        );
    if own.drawn > SWINGS {
        let text = "Drawn more than 20.2 times with its speed held at the end a thread swings by itself: thick and thin places follow one another.";
        out = out.say(Weight::Warning, text);
    }
    Ok(out)
}
