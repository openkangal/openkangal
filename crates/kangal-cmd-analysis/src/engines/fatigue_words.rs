// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computed life rests on, in words: the notes of the engine and the
//! way the mean stress was counted (docs/design/fatigue.md, "Mean stress").

use crate::analysis::{LONGEST, SAFEST};
use kangal_analysis::fatigue::{MeanStress, Measure, Note, StrainMean, Strength, WorstMeeting};

/// 1234 or 1.234e6.
pub(super) fn cycles_said(n: f64) -> String {
    match n < 1e5 {
        true => format!("{n:.0}"),
        false => format!("{n:.3e}"),
    }
}

fn life_said(life: f64) -> String {
    match life < LONGEST {
        true => format!("{} repeats", cycles_said(life)),
        false => "endless".into(),
    }
}

/// How much of the peak counts at the worst place, and the life by the peak.
pub(super) fn peak_said(part: f64, life: Option<f64>) -> String {
    let by_peak = life.map_or(String::new(), |l| {
        format!("; by the peak its life would be {}", life_said(l))
    });
    format!(
        "at its worst place {:.1} % of the peak counts{by_peak}",
        100.0 * part
    )
}

/// What the small turns that were left out do at the worst place: `damage`
/// without them, `before` with them.
pub(super) fn clean_said(damage: f64, before: Option<f64>) -> String {
    match before.filter(|b| *b > 0.0 && b.is_finite()) {
        Some(before) => format!(
            "the turns that were left out do {:.3} % of the damage at its worst place",
            100.0 * (before - damage) / before
        ),
        None => "the turns that were left out would do no damage at its worst place".into(),
    }
}

/// The meeting of events that does the most.
pub(super) fn meeting_said(m: &WorstMeeting, names: &[&str]) -> String {
    let [top, bottom] = m.events.map(|e| names.get(e).copied().unwrap_or("?"));
    let share = 100.0 * m.share;
    let count = cycles_said(m.cycle.count);
    match m.events[0] == m.events[1] {
        true => format!(
            "at its worst place the largest cycles of {top} do the most, {share:.1} % of the damage, {count} times in a repeat"
        ),
        false => format!(
            "at its worst place the top of {top} after the bottom of {bottom} does the most, {share:.1} % of the damage, {count} times in a repeat"
        ),
    }
}

/// What holds where nothing is judged: the lowest safety and its life.
pub(super) fn left_out_said(outside: Option<[f64; 2]>) -> String {
    match outside {
        Some([safety, life]) if safety < SAFEST => format!(
            "only the Judged Faces decide: of the places left out the worst has a safety of {safety:.3} and a life that is {}",
            life_said(life)
        ),
        _ => "only the Judged Faces decide: no place that is left out carries anything".into(),
    }
}

/// A note of the engine in words.
pub(crate) fn said(note: &Note) -> String {
    match note {
        Note::Estimated => "its fatigue values are estimated, not measured".into(),
        Note::CurveGoesOn => {
            "its curve does not say what holds for smaller stresses; it is taken to go on, on the safe side".into()
        }
        Note::SmallCyclesFree(n) => {
            format!("cycles below the endurance limit are not counted at {n} nodes")
        }
        Note::Yielding(n) => format!(
            "it yields at {n} nodes, where the S-N curve does not hold: compute by local strains"
        ),
        Note::AboveCurve(n) => {
            format!("the stress lies above the curve at {n} nodes: the life there is a guess")
        }
        Note::Broken(n) => format!("the mean stress alone breaks it at {n} nodes"),
        Note::AboveTensile(n) => format!(
            "the largest pull is above its tensile strength at {n} nodes: it can break there at once, whatever the life says"
        ),
        Note::PushOrPull {
            nodes,
            safety,
            life,
        } => format!(
            "at {nodes} nodes it is sheared and the stress counts as a push only by a hair; as a pull the least safety would be {safety:.3} and the life there {}: count it on a plane that is searched",
            life_said(*life)
        ),
    }
}

/// A life at another place is told when it is shorter than this part of the one at the
/// place of least safety: neighbours of that place differ by less.
const SHORTER: f64 = 0.9;

/// That the shortest life, at `at` in body `name`, is not at the place of least safety,
/// where it is `there` (`None`: endless).
pub(super) fn sooner_said(
    name: &str,
    at: [f64; 3],
    life: f64,
    there: Option<f64>,
) -> Option<String> {
    let there = there.unwrap_or(LONGEST);
    let [x, y, z] = at;
    (life < SHORTER * there).then(|| {
        format!(
            "{name}: the shortest life is not at the place of least safety, where it is {}, but \
             {} at ({x:.1}, {y:.1}, {z:.1}) mm: look at the picture of the life too, and go by the \
             shorter one when repeats count more than a reserve of load",
            life_said(there),
            life_said(life)
        )
    })
}

/// How the mean stress counts for `strength` when the stress is counted by
/// `measure`.
pub(crate) fn mean_stress(strength: &Strength, measure: Measure) -> String {
    match strength {
        Strength::Stress(_) if matches!(measure, Measure::CriticalShear(_)) => {
            "the mean stress counts by the largest pull across the plane of shear (Findley)".into()
        }
        Strength::Stress(s) if s.curve.stress_ratio.is_none() && s.mean == MeanStress::None => {
            "its S-N curve holds for every mean stress: none is corrected".into()
        }
        // One rule on top of a curve that was tested at every ratio.
        Strength::Stress(s) if s.curve.stress_ratio.is_none() => {
            format!(
                "{}, although its S-N curve is given for every mean stress",
                by_curve(&s.mean)
            )
        }
        Strength::Stress(s) => by_curve(&s.mean),
        Strength::Strain(s) => match s.mean {
            StrainMean::None => "the mean stress does not count",
            StrainMean::Morrow => "mean stress corrected after Morrow",
            StrainMean::SmithWatsonTopper => {
                "mean stress corrected after Smith, Watson and Topper, by the largest stress"
            }
        }
        .into(),
    }
}

fn by_curve(mean: &MeanStress) -> String {
    match mean {
        MeanStress::None => "the mean stress is not corrected".into(),
        MeanStress::Goodman => {
            "mean stress corrected after Goodman, by its tensile strength".into()
        }
        MeanStress::Soderberg => {
            "mean stress corrected after Soderberg, by its yield strength".into()
        }
        MeanStress::Gerber => "mean stress corrected after Gerber, by its tensile strength".into(),
        MeanStress::SmithWatsonTopper => {
            "mean stress corrected after Smith, Watson and Topper, by the largest stress".into()
        }
        MeanStress::Walker(g) => format!("mean stress corrected after Walker with {g}"),
        MeanStress::Sensitivity(m) => format!("mean stress corrected by its sensitivity {m}"),
        MeanStress::Curves(more) => format!(
            "mean stress read between its S-N curves at {} stress ratios",
            more.len() + 1
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::fatigue::rainflow::Cycle;

    #[test]
    fn events_are_told_by_name() {
        let cycle = Cycle {
            min: -150.0,
            max: 200.0,
            count: 1000.0,
        };
        let m = |events| WorstMeeting {
            events,
            cycle,
            share: 0.885,
        };
        let text = meeting_said(&m([0, 1]), &["Start", "Bump"]);
        assert!(
            text.contains("the top of Start after the bottom of Bump"),
            "{text}"
        );
        assert!(
            text.contains("88.5 %") && text.contains("1000 times"),
            "{text}"
        );
        let text = meeting_said(&m([1, 1]), &["Start", "Bump"]);
        assert!(text.contains("the largest cycles of Bump"), "{text}");
        assert!(clean_said(0.98, Some(1.0)).contains("2.000 %"));
        assert!(left_out_said(None).contains("no place"));
        let at = [1.0, 2.5, -3.0];
        let text = sooner_said("Arm", at, 6047.0, Some(20_000.0)).unwrap();
        assert!(
            text.contains("20000 repeats") && text.contains("6047 repeats at (1.0, 2.5, -3.0)")
        );
        assert!(sooner_said("Arm", at, 6047.0, None)
            .unwrap()
            .contains("endless"));
        assert!(sooner_said("Arm", at, 6047.0, Some(6100.0)).is_none());
        let text = said(&Note::PushOrPull {
            nodes: 3,
            safety: 0.6792,
            life: 2337.0,
        });
        assert!(text.contains("would be 0.679") && text.contains("2337 repeats"));
    }
}
