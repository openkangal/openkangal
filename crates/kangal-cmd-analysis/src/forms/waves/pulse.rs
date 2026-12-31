// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pulse through a Wall in the window.

use super::outcome::computed;
use super::{asked, case, icons, Around, GIGA};
use crate::analysis::{
    FieldValues, FormCell, FormValues, Settings, Weight, WAVE_ELECTRIC, WAVE_PULSE,
};
use crate::analysis_fields::Step;
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::waves::{compute_pulse, decibel, PulseAsked, PulsePoint, PulseResult};
use kangal_analysis::{AnalysisError, Watch};

struct PulseEngine;

/// W/mm² in a W/m².
const PER_SQUARE_METRE: f64 = 1e-6;
/// kV/mm in a V/mm.
const KILO: f64 = 1e-3;
/// ns in a s.
pub(super) const NANO: f64 = 1e9;
/// Points of a curve over time.
const POINTS: usize = 1000;
const PERCENT: f64 = 100.0;

/// A curve with fewer points that keeps its strongest ones.
pub(super) fn thinned(points: impl Iterator<Item = [f64; 2]>) -> Vec<[f64; 2]> {
    let all: Vec<[f64; 2]> = points.collect();
    let own = all.len().div_ceil(POINTS).max(1);
    let strongest = |part: &[[f64; 2]]| {
        let of = |a: &[f64; 2], b: &[f64; 2]| a[1].abs().total_cmp(&b[1].abs());
        part.iter().copied().max_by(of).unwrap_or_default()
    };
    all.chunks(own).map(strongest).collect()
}

fn axis(s: &Settings, id: &str) -> usize {
    match s.chosen(id) {
        "x" => 0,
        "y" => 1,
        _ => 2,
    }
}

fn wanted(s: &Settings) -> PulseAsked {
    PulseAsked {
        axis: axis(s, "along"),
        field: axis(s, "field"),
        apart: [s.get("apart"), s.get("apart_across")],
        from: GIGA * s.get("from"),
        to: GIGA * s.get("to"),
        points: s.count("points"),
        shown: GIGA * s.get("shown"),
        density: PER_SQUARE_METRE * s.get("density"),
        in_a_wave: s.count("in_a_wave"),
    }
}

fn said(mut out: FormValues, asked: &PulseAsked, r: &PulseResult) -> FormValues {
    if let Some(f) = r.rings {
        let text = format!(
            "The bodies still ring at {:.4} GHz when the time ran out: what is told near it is \
             smeared. A study that solves each frequency tells it better.",
            f / GIGA
        );
        out = out.say(Weight::Warning, text);
    }
    if asked.to > r.sideways {
        let text = format!(
            "From {:.3} GHz on the wall also sends waves slanting to its sides: they count as \
             kept, and the open ends are made for waves that go straight.",
            r.sideways / GIGA
        );
        out = out.say(Weight::Warning, text);
    }
    if r.slanted > 0.0 {
        let text = format!(
            "{:.0} % of the skins lie slanted to the bricks and are stairs: compute again with \
             more bricks in a wave and look what changes.",
            (PERCENT * r.slanted).max(1.0)
        );
        out = out.say(Weight::Warning, text);
    }
    out.say(
        Weight::Note,
        format!(
            "{} bricks. The wall repeats to its sides as in mirrors, and the wave meets it \
             straight on.",
            r.bricks
        ),
    )
}

fn values(asked: &PulseAsked, r: &PulseResult) -> FormValues {
    let row = |p: &PulsePoint| -> Vec<FormCell> {
        vec![
            (p.frequency / GIGA).into(),
            decibel(p.back).into(),
            decibel(p.through).into(),
            (PERCENT * p.kept()).into(),
        ]
    };
    let level = |name: &str, of: fn(&PulsePoint) -> f64| {
        let points = r.points.iter().map(|p| [p.frequency / GIGA, of(p)]);
        (name.to_owned(), points.collect::<Vec<_>>())
    };
    let time = |name: &str, k: usize| {
        let points = r.over_time.iter().map(|v| [NANO * v[0], v[k]]);
        (name.to_owned(), thinned(points))
    };
    let out = FormValues::of(&WAVE_PULSE)
        .table("wave_pulse", r.points.iter().map(row).collect())
        .chart(
            "wave_pulse_levels",
            vec![
                level("Let through", |p| decibel(p.through)),
                level("Sent back", |p| decibel(p.back)),
            ],
        )
        .chart(
            "wave_pulse_time",
            vec![
                time("Comes in at the wall", 1),
                time("Sent back, before the wall", 2),
                time("Let through, behind the wall", 3),
            ],
        );
    let most = |of: fn(&PulsePoint) -> f64| {
        let all = r.points.iter().map(|p| (of(p), p.frequency));
        all.max_by(|a, b| a.0.total_cmp(&b.0))
    };
    let mut out = said(out, asked, r);
    if let Some((through, at)) = most(|p| decibel(p.through)) {
        out = out
            .number("through", through)
            .number("through_at", at / GIGA);
    }
    if let Some((back, _)) = most(|p| decibel(p.back)) {
        out = out.number("back", back);
    }
    if let Some((kept, _)) = most(PulsePoint::kept) {
        out = out.number("kept", PERCENT * kept);
    }
    out
}

impl OnBodies for PulseEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let wanted = wanted(&asked(job, &WAVE_PULSE)?);
        let around = Around {
            permittivity: 1.0,
            outside: 0.0,
            // A loss that is typed for one frequency follows it here, so no band is told.
            range: [wanted.to; 2],
        };
        let (case, mut notes) = case(job, bodies, &around)?;
        if case.bodies.is_empty() {
            return Err(AnalysisError::BadInput("no body"));
        }
        let mut found = compute_pulse(&case.bodies, &wanted, watch)?;
        let values = values(&wanted, &found);
        notes.append(&mut found.notes);
        let electric = found.electric.iter().map(|v| KILO * v).collect();
        let step = Step {
            at: wanted.shown / GIGA,
            forms: vec![FieldValues::plain(&WAVE_ELECTRIC, electric)],
            ..Step::default()
        };
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(computed(
            values,
            found.skin,
            vec![step],
            found.bricks,
            notes,
            &ids,
        ))
    }
}

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WAVE_PULSE,
    engine: Engine::Own(&PulseEngine),
    entries: None,
    create: |_| study(&WAVE_PULSE),
    // Its material is that of the resonator.
    loads: &[],
    group: "tb_ana_waves",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_wave_pulse", icons::PULSE)],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_wave_pulse", "Pulse through a Wall", ""),
    (
        "prompt_ana_case_wave_pulse",
        "Say the way of the wave, its field and the band, then OK",
        "",
    ),
    (
        "map_ask_wave_pulse",
        "How much of an electromagnetic wave gets through a wall, a radome or a grid, over a \
         whole band?",
        "",
    ),
    ("f_ana_wave_pulse_along", "The wave goes along", ""),
    ("f_ana_wave_pulse_field", "Its electric field along", ""),
    ("ana_wave_pulse_x", "X", ""),
    ("ana_wave_pulse_y", "Y", ""),
    ("ana_wave_pulse_z", "Z", ""),
    (
        "f_ana_wave_pulse_apart",
        "Gap to the next piece along the field",
        "",
    ),
    (
        "f_ana_wave_pulse_apart_across",
        "Gap to the next piece across the field",
        "",
    ),
    ("f_ana_wave_pulse_bricks", "Bricks in the shortest wave", ""),
    ("f_ana_wave_pulse", "What the wall does to the wave", ""),
    ("ana_col_wave_pulse_back", "Sent back", ""),
    ("ana_col_wave_pulse_through", "Let through", ""),
    ("ana_col_wave_pulse_kept", "Kept in %", ""),
    (
        "f_ana_wave_pulse_levels",
        "Let through and sent back over the frequency",
        "",
    ),
    ("f_ana_wave_pulse_time", "The pulse over time", ""),
    ("ana_axis_wave_pulse_level", "Level", ""),
    (
        "ana_axis_wave_pulse_field",
        "Field over that of the pulse",
        "",
    ),
    ("ana_axis_wave_nanoseconds", "Time in ns", ""),
    ("ana_wave_pulse_through", "Most let through", ""),
    ("ana_wave_pulse_through_at", "At the frequency", ""),
    ("ana_wave_pulse_back", "Most sent back", ""),
    ("ana_wave_pulse_kept", "Most kept in %", ""),
];

const FILES: &[&str] = &[
    "crates/kangal-model/src/analysis/forms/waves/pulse.rs",
    "crates/kangal-cmd-analysis/src/forms/waves/pulse.rs",
    "crates/kangal-analysis/src/waves/pulse.rs",
    "crates/kangal-pulse/src/lib.rs",
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_wave_pulse",
    summary: en("Adds a case in which a short electromagnetic pulse meets a wall of bodies straight on: what comes back, what gets through and what is kept, over a whole band from one run."),
    when: en("For radomes, windows, absorbers, grids and shields with holes, and for how much of a wave a layer of water or a board stops."),
    steps: &[
        en("Draw one piece of the wall: the program repeats it to its sides as in mirrors. Give every body a material."),
        en("Click Pulse through a Wall, choose the axes and the band, and click OK."),
        en("Add a Wave Material where a permittivity follows the frequency, as that of water does."),
        en("Click Compute. Results shows the levels over the frequency, the pulse over time, and the field on the bodies at one frequency."),
    ],
    inputs: &[
        en("The wave goes along: up this axis. Its electric field stands along another one."),
        en("Gap to the next piece: between the bodies and their neighbours. 0 along both makes an endless wall of a plate."),
        en("Lowest and highest frequency: the band of the pulse, at most a factor of 10000."),
        en("Frequency of the picture, and the power the wave brings to each square metre then."),
        en("Bricks in the shortest wave, in the densest of the bodies: 20 are late by a degree in each wave; 10 do for a first look."),
    ],
    creates: en("Pulse through a Wall.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Bricks end at the flat sides of the bodies, so plates that lie along the axes are exact; round and slanted skins are stairs, and their share is told. Two sides very near each other make small bricks and many steps. Metal loses nothing here. Something that rings for long, such as a filter, is better computed frequency by frequency. Waves that come slanting are not in it."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WAVE_PULSE); forms::waves::pulse -> kangal_analysis::waves::compute_pulse -> kangal_pulse::through", FILES, "Analysis::studies (analysis::Study)"),
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_waves::c64;

    #[test]
    fn the_usual_field_stands_across_the_way() {
        let usual = Filled::usual(&WAVE_PULSE);
        let own = wanted(&usual.settings);
        assert_eq!((own.axis, own.field), (0, 1));
        assert_eq!((own.from, own.to, own.in_a_wave), (1e9, 3e9, 20));
        let other = usual
            .with("along", 2.0)
            .unwrap()
            .with("field", 2.0)
            .unwrap();
        let own = wanted(&other.settings);
        assert_eq!((own.axis, own.field), (2, 0));
    }

    #[test]
    fn what_comes_out_is_told() {
        let point = |f: f64, back: f64, through: f64| PulsePoint {
            frequency: f,
            back: c64::new(back, 0.0),
            through: c64::new(0.0, through),
        };
        let r = PulseResult {
            points: vec![point(1e9, 0.1, 0.9), point(2e9, 0.5, 0.5)],
            over_time: (0..5000)
                .map(|i| [i as f64 * 1e-12, 0.0, 0.0, 1.0])
                .collect(),
            sideways: 1.5e9,
            slanted: 0.25,
            ..PulseResult::default()
        };
        let asked = wanted(&Filled::usual(&WAVE_PULSE).settings);
        let v = values(&asked, &r);
        assert!(v.fits(&WAVE_PULSE));
        assert!((v.numbers["through"][0] - 20.0 * 0.9f64.log10()).abs() < 1e-9);
        assert_eq!(v.numbers["through_at"], [1.0]);
        assert!((v.numbers["kept"][0] - 50.0).abs() < 1e-9);
        assert!(v.charts["wave_pulse_time"][0].1.len() <= POINTS);
        let warned = v.said.iter().filter(|s| s.weight == Weight::Warning);
        assert_eq!(warned.count(), 2);
    }
}
