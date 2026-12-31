// SPDX-License-Identifier: AGPL-3.0-or-later
//! Warm seams (docs/design/weld-fatigue.md, "Limits"): the classes of welds are
//! those at room temperature, which is said where the part is known to be warmer.

use crate::analysis::{Load, Values, TEMPERATURE};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::commands::study_feeds::ROOM;
use crate::engines::Job;

/// °C: up to here the classes hold for aluminium as for steel, which loses strength
/// from about 100 °C on. The metal of a seam is not known here, so the lower one counts.
const HOLDS: f64 = 70.0;

/// What to say of the warmth of the cases that go in, if anything.
pub(super) fn said(job: &Job) -> Option<String> {
    let mut hottest = job.kelvin() - ZERO_CELSIUS;
    let mut strained = false;
    for fed in &job.fed {
        let Some(case) = job.a.study(fed.input.from) else {
            continue;
        };
        for load in &case.loads {
            if let Load::Temperature(more) = load.what {
                hottest = hottest.max(ROOM + more);
            }
        }
        let heat = case.inputs.iter().filter(|i| i.what == TEMPERATURE);
        for from in heat.filter_map(|i| job.a.study(i.from)) {
            if let Some(Values::Heat(v)) = from.solution.as_ref().map(|s| &s.values) {
                hottest = hottest.max(v.highest);
            }
        }
        // Temperatures of another analysis leave only the strain they cause.
        let steps = fed.fields.steps.iter();
        strained |= steps.flat_map(|s| &s.free_strain).any(|e| *e > 0.0);
    }
    told(hottest, strained)
}

/// `hottest` in °C as far as it is known; `strained`: something warms the part.
fn told(hottest: f64, strained: bool) -> Option<String> {
    let warm = match (hottest > HOLDS, strained && hottest < ROOM + 1.0) {
        (true, _) => format!("The part gets up to {hottest:.0} °C warm"),
        (_, true) => "The part is warmed by another analysis".to_owned(),
        _ => return None,
    };
    Some(format!(
        "{warm}, but the welds are judged with their strength at room temperature. It holds to \
         about 100 °C in steel and {HOLDS:.0} °C in aluminium; a warmer seam cracks earlier than \
         told here. Type a class of its own, lowered for the temperature, for the welds that get \
         warm."
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn warm_seams_are_told_and_cool_ones_are_not() {
        assert!(told(ROOM, false).is_none());
        assert!(told(60.0, true).is_none());
        let text = told(250.0, true).unwrap();
        assert!(text.contains("250 °C") && text.contains("room temperature"));
        assert!(told(ROOM, true).unwrap().contains("another analysis"));
    }
}
