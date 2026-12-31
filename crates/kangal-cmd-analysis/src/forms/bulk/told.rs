// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is told of blows, breaking, heat, swinging parts and a heap
//! (docs/design/bulk-grains-in-depth.md).

use super::asked::Asked;
use super::Found;
use crate::analysis::{FormCell, FormValues, Line, Weight};
use crate::forms::particles::M;
use kangal_particles::grains::{pieces_finer, Blows, Met, Outcome};
use kangal_particles::Motion;

/// More than this part of the work not found is said.
const OFF: f64 = 0.05;
/// Radiation is left out: above this it counts, K.
const HOT: f64 = 700.0;
/// The sizes of pieces, as parts of the largest grain that broke.
const SIZES: [f64; 9] = [1.0, 0.8, 0.65, 0.5, 0.25, 0.1, 0.04, 0.02, 0.01];

/// Who met whom, in words. Kinds of grain are told by the loads that bring
/// them.
fn met(asked: &Asked, met: Met) -> String {
    let kind = |k: u32| asked.brought_by[k as usize].as_str();
    match met {
        Met::Grains(a, b) if a == b => format!("grains of {}", kind(a)),
        Met::Grains(a, b) => format!("grains of {} on {}", kind(a), kind(b)),
        Met::Wall(w) => format!("on {}", asked.scene.walls[w as usize].name),
    }
}

fn blow_row(asked: &Asked, b: &Blows, time: f64) -> Vec<FormCell> {
    let hardest = b.spectrum().last().map_or(0.0, |s| s.0);
    let numbers = [
        b.count as f64 / time,
        b.energy / b.count.max(1) as f64,
        hardest,
        b.lost[0] / time,
        b.lost[1] / time,
    ];
    let mut row: Vec<FormCell> = vec![met(asked, b.met).into()];
    row.extend(numbers.map(FormCell::from));
    row
}

/// How fine the pieces of all that broke are; empty when nothing did.
fn pieces(ran: &Outcome) -> Vec<Vec<FormCell>> {
    let largest = ran.broken.iter().map(|b| b.size);
    let largest = largest.fold(0.0, kangal_field::larger);
    let whole: f64 = ran.broken.iter().map(|b| b.mass).sum();
    if whole <= 0.0 {
        return Vec::new();
    }
    let row = |part: f64| {
        let size = part * largest;
        let finer = 100.0 * pieces_finer(&ran.broken, size) / whole;
        vec![(size / M).into(), finer.into()]
    };
    SIZES.map(row).to_vec()
}

fn curve(name: &str, points: impl Iterator<Item = [f64; 2]>) -> Line {
    (name.to_owned(), points.collect())
}

pub(super) fn told(
    mut values: FormValues,
    asked: &Asked,
    ran: &Outcome,
    found: &Found,
) -> FormValues {
    let more = &asked.study.more;
    let time = (asked.study.end - asked.settings.measured_from).max(f64::MIN_POSITIVE);
    let power: f64 = ran.blows.iter().flat_map(|b| b.lost).sum::<f64>() / time;
    values = values
        .number("blow_power", power)
        .table(
            "blows",
            ran.blows.iter().map(|b| blow_row(asked, b, time)).collect(),
        )
        .chart(
            "blows",
            (ran.blows.iter())
                .map(|b| {
                    let points = b.spectrum().map(|(e, n)| [e, f64::from(n) / time]);
                    curve(&met(asked, b.met), points)
                })
                .collect(),
        );
    if let Some(work) = ran.work {
        let off = work.off();
        values = values.number("work_off", 100.0 * off);
        if off.abs() > OFF {
            values = values.say(
                Weight::Warning,
                format!(
                    "{:.0} % of the work done on the grains is not found again in motion, blows \
                     and rubbing: the step is too long for these grains.",
                    100.0 * off
                ),
            );
        }
    }
    if more.breaks.is_some() {
        let broken: f64 = ran.broken.iter().map(|b| b.mass).sum();
        values = values
            .number("broken", 100.0 * broken / ran.whole.max(f64::MIN_POSITIVE))
            .table("pieces", pieces(ran))
            .say(
                Weight::Note,
                "A grain that breaks is counted once and goes on whole: its pieces are told by \
                 size, not followed, and blows on them are not counted.",
            );
    }
    if !more.bonds.is_empty() {
        values = values.number("snapped", ran.snapped as f64);
    }
    if let Some(warm) = &more.warm {
        let points = ran.samples.iter();
        let points = points.filter_map(|s| Some([s.time, s.temperature?]));
        let line = curve("grains", points);
        let end = line.1.last().map_or(f64::NAN, |p| p[1]);
        let hottest = warm.walls.iter().flatten().copied().fold(end, f64::max);
        values = values.number("warmth", end).chart("warmth", vec![line]);
        if hottest > HOT {
            values = values.say(
                Weight::Warning,
                "Above about 700 K grains give much heat to each other by radiation, which is \
                 left out.",
            );
        }
        if warm.until > asked.study.end {
            values = match ran.later {
                Some(t) if t >= 0.999 * warm.until => values,
                Some(t) => values.say(
                    Weight::Warning,
                    format!("The heat was followed up to {t:.0} s only: it needs too many steps."),
                ),
                None => values.say(
                    Weight::Warning,
                    "The heat did not go on after the grains were followed: they still moved. \
                     Follow them until they rest.",
                ),
            };
        }
    }
    let swings = asked.study.walls.iter().enumerate();
    let swings = swings.filter(|(_, w)| matches!(w.motion, Motion::Swings(_)));
    let lines: Vec<Line> = swings
        .map(|(k, w)| {
            let points = ran
                .samples
                .iter()
                .map(|s| [s.time, s.turned[k].to_degrees()]);
            curve(&w.name, points)
        })
        .collect();
    if !lines.is_empty() {
        values = values.chart("swings", lines);
    }
    if found.moved > 0.0 {
        values = values.say(
            Weight::Note,
            format!(
                "The walls went back by up to {:.2} mm in {} rounds; pushes and pictures are \
                 those of the last one.",
                found.moved / M,
                found.rounds
            ),
        );
        if found.moved > found.rounds as f64 * found.least {
            values = values.say(
                Weight::Warning,
                "In a round a wall went back by more than the radius of a grain: take more \
                 rounds.",
            );
        }
    }
    heap(values, asked, found)
}

/// The pairs of friction and rolling that stand as steep as the heap.
fn heap(values: FormValues, asked: &Asked, found: &Found) -> FormValues {
    let Some(fit) = &found.heap else {
        return values;
    };
    let wanted = asked.given.get("heap");
    let pairs = fit.pairs(wanted);
    let rows = pairs
        .iter()
        .map(|p| p.map(FormCell::from).to_vec())
        .collect();
    let values = values.table("pairs", rows);
    let said = format!(
        "Balls of this size, stiffness and bounce stand at {:.1}\u{b0} + {:.1}\u{b0} by friction \
         + {:.1}\u{b0} by rolling, the nine computed heaps within {:.1}\u{b0}.",
        fit.flat, fit.friction, fit.rolling, fit.off
    );
    if pairs.is_empty() {
        return values.say(
            Weight::Warning,
            format!("{said} None that was tried stands at {wanted:.0}\u{b0}."),
        );
    }
    values.say(
        Weight::Note,
        format!(
            "{said} Every pair of the table stands at {wanted:.0}\u{b0}: one heap does not tell \
             which is right. Measure a second thing, such as the time a hopper takes, and choose \
             the pair that gives that too."
        ),
    )
}
