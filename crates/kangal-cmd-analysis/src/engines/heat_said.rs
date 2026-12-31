// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a solution of heat says about regulated loads, layers, streams and its
//! end (docs/design/heat.md).

use crate::analysis_sensors::ZERO_CELSIUS;
use kangal_analysis::heat::{Ended, HeatResult, HeatSteps, HeatStructure, Rule, Switched};

/// Of a steady state.
pub(super) fn steady(of: &HeatStructure, r: &HeatResult) -> Vec<String> {
    let mut out = Vec::new();
    for (s, share) in of.switches.iter().zip(&r.shares) {
        let share = 100.0 * share;
        out.push(match s.rule {
            Rule::OnOff(_) => format!(
                "{}: on {share:.0} % of the time on the mean; the temperatures are those between \
                 its swings, which a Heat over Time shows",
                s.name
            ),
            Rule::By(_) => format!("{}: {share:.0} % of it acts", s.name),
        });
    }
    beside(of, &r.outside, &r.leaves, &mut out);
    out
}

/// Of a course over time; layers and streams at its end.
pub(super) fn over_time(of: &HeatStructure, r: &HeatSteps) -> Vec<String> {
    let end = r.steps.last().map_or(0.0, |s| s.time);
    let mut out = Vec::new();
    out.extend(r.ended.map(|e| match e {
        Ended::Settled { time, rest } => format!(
            "it ended after {time:.1} s, as nothing changes much any more: at most {rest:.2} K are \
             still to come"
        ),
        Ended::Reached { time, limit } => format!(
            "it ended after {time:.1} s, when the warmest place reached {:.1} \u{b0}C",
            limit - ZERO_CELSIUS
        ),
    }));
    for (s, how) in of.switches.iter().zip(&r.switches) {
        out.push(format!("{}: {}", s.name, went(how, end)));
    }
    beside(of, &r.outside, &r.leaves, &mut out);
    out
}

/// How a switch went until `end`.
fn went(how: &Switched, end: f64) -> String {
    let part = 100.0 * how.acted / end.max(f64::MIN_POSITIVE);
    let times = &how.times;
    if times.is_empty() {
        return format!("{part:.0} % of it acted on the mean");
    }
    let state = |on| if on { "on" } else { "off" };
    if times.len() == 1 {
        return format!("{} all the time", state(times[0].1));
    }
    let mut out = format!(
        "switched {} times, first {} at {:.1} s; on {part:.0} % of the time",
        times.len() - 1,
        state(times[1].1),
        times[1].0
    );
    // Only what has both ends counts for the mean.
    let mean = |on: bool| {
        let whole = times[1..].windows(2).filter(|w| w[0].1 == on);
        let long: Vec<f64> = whole.map(|w| w[1].0 - w[0].0).collect();
        (!long.is_empty()).then(|| long.iter().sum::<f64>() / long.len() as f64)
    };
    if let (Some(on), Some(off)) = (mean(true), mean(false)) {
        out += &format!("; on the mean {on:.1} s on and {off:.1} s off");
    }
    out
}

fn beside(of: &HeatStructure, outside: &[[f64; 2]], leaves: &[Option<f64>], out: &mut Vec<String>) {
    for (c, range) in of.coats.iter().zip(outside) {
        let [low, high] = range.map(|t| t - ZERO_CELSIUS);
        out.push(format!(
            "{}: its outside is at {low:.1} to {high:.1} \u{b0}C; the picture shows the body below",
            c.name
        ));
    }
    for (c, left) in of.conditions.iter().zip(leaves) {
        out.extend(left.map(|t| {
            format!(
                "{}: the fluid leaves at {:.1} \u{b0}C",
                c.name,
                t - ZERO_CELSIUS
            )
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_thermostat_is_told_by_its_whole_cycles() {
        let how = Switched {
            times: vec![(0.0, true), (100.0, false), (125.0, true), (140.0, false)],
            acted: 115.0,
        };
        let said = went(&how, 150.0);
        assert!(
            said.contains("switched 3 times, first off at 100.0 s"),
            "{said}"
        );
        assert!(said.contains("15.0 s on and 25.0 s off"), "{said}");
        let still = Switched {
            times: vec![(0.0, false)],
            acted: 0.0,
        };
        assert_eq!(went(&still, 10.0), "off all the time");
    }
}
