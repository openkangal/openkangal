// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pattern in a Wave in the window.

use super::super::room::{cell, text};
use super::outcome::{computed, lost, step};
use super::{asked, case, icons, Around, FILES, GIGA};
use crate::analysis::{FormCell, FormValues, Settings, Weight, WAVE_PATTERN};
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::waves::{
    compute_wave_pattern, Behind, Field, Leaves, Over, PassedPoint, PatternAsked, PatternResult,
};
use kangal_analysis::{AnalysisError, Watch};

struct PatternEngine;

/// W/mm² in a W/m².
const PER_SQUARE_METRE: f64 = 1e-6;
/// The three parts together may differ from 1 by this.
const BALANCED: f64 = 0.02;
/// A cell this part of a wave wide or wider is no even material.
const LIKE_STUFF: f64 = 0.1;

fn wanted(s: &Settings) -> Result<PatternAsked, AnalysisError> {
    let points = s.count("points");
    let over_angle = s.chosen("over") == "angle";
    let ids = match over_angle {
        true => ["from_theta", "to_theta"],
        false => ["from", "to"],
    };
    let [from, to] = ids.map(|id| s.get(id));
    if points > 1 && to < from {
        let why = match over_angle {
            true => "the last angle is below the first",
            false => "the highest frequency is below the lowest",
        };
        return Err(AnalysisError::Condition(why.into()));
    }
    // One point is the first.
    let to = if points > 1 { to } else { from };
    let behind = match s.chosen("behind") {
        "goes_on" => Behind::GoesOn,
        "metal" => Behind::Metal,
        _ => Behind::Empty,
    };
    let tilt = s.get("from_theta");
    Ok(PatternAsked {
        over: match over_angle {
            true => Over::Tilt {
                from,
                to,
                at: GIGA * s.get("from"),
            },
            false => Over::Frequency {
                from: GIGA * from,
                to: GIGA * to,
                tilt,
            },
        },
        points,
        turn: s.get("from_phi"),
        field: match s.chosen("field") {
            "within" => Field::Within,
            _ => Field::Across,
        },
        density: PER_SQUARE_METRE * s.get("density"),
        sides: [s.get("side_x"), s.get("side_y")],
        shift: s.get("shift"),
        behind,
        phase: s.get("phase"),
        // Where it is not asked for it does not count.
        stuff: s.is_on("stuff") && !over_angle && tilt == 0.0 && behind == Behind::Empty,
    })
}

fn range(asked: &PatternAsked) -> [f64; 2] {
    match asked.over {
        Over::Frequency { from, to, .. } => [from, to],
        Over::Tilt { at, .. } => [at; 2],
    }
}

fn way(l: &Leaves) -> Vec<FormCell> {
    let o = &l.order;
    vec![
        text(if o.end == 1 { "Back" } else { "Through" }),
        format!("{}, {}", o.number[0], o.number[1]).into(),
        text(match o.field {
            Field::Across => "along the pattern",
            Field::Within => "in the plane of the wave",
        }),
        cell(o.angle()),
        l.share.into(),
        l.strength.arg().into(),
    ]
}

fn materials(mut out: FormValues, r: &PatternResult) -> FormValues {
    let all = r.points.iter().filter_map(|p| Some((p, p.stuff?)));
    let all: Vec<_> = all
        .map(|(p, s)| {
            let (e, m) = (s.permittivity, s.permeability);
            [p.frequency / GIGA, e.re, -e.im, m.re, -m.im]
        })
        .collect();
    let line = |name: &str, i: usize| {
        let points = all.iter().map(|v| [v[0], v[i]]);
        (name.to_owned(), points.collect::<Vec<_>>())
    };
    out = out
        .table(
            "wave_pattern_stuff",
            all.iter().map(|v| v.map(FormCell::from).to_vec()).collect(),
        )
        .chart(
            "wave_pattern_values",
            vec![
                line("Permittivity", 1),
                line("Lost part of the permittivity", 2),
                line("Permeability", 3),
                line("Lost part of the permeability", 4),
            ],
        );
    if all.len() < r.points.len() {
        let text = format!(
            "At {} of {} frequencies hardly anything gets through: no values of a material can be \
             found there.",
            r.points.len() - all.len(),
            r.points.len()
        );
        out = out.say(Weight::Note, text);
    }
    let highest = r
        .points
        .iter()
        .map(|p| p.frequency)
        .fold(0.0, kangal_field::larger);
    let wide = r.sides[0].max(r.sides[1]) * highest / kangal_waves::LIGHT;
    if wide > LIKE_STUFF {
        let text = format!(
            "The cell is {wide:.2} of the shortest wave wide. Above a tenth a pattern is not like \
             an even material: its values depend on its thickness and on the angle, and a lost \
             part can come out below 0."
        );
        out = out.say(Weight::Warning, text);
    }
    out.say(
        Weight::Note,
        "The values of the material start from the first frequency: there the pattern must be \
         thinner than half a wave inside it. Those of two cells one behind the other must be the \
         same.",
    )
}

/// Where more or fewer waves leave than at the point before.
fn changes(points: &[PassedPoint], over_angle: bool) -> Option<String> {
    let at = |p: &PassedPoint| match over_angle {
        true => format!("{:.2} deg", p.tilt.to_degrees()),
        false => format!("{:.4} GHz", p.frequency / GIGA),
    };
    let pair = points
        .windows(2)
        .find(|w| w[0].leaves.len() != w[1].leaves.len())?;
    Some(format!(
        "Between {} and {} the number of directions waves leave in changes: the shares have a \
         kink there.",
        at(&pair[0]),
        at(&pair[1])
    ))
}

fn values(r: &PatternResult, asked: &PatternAsked) -> FormValues {
    let over_angle = matches!(asked.over, Over::Tilt { .. });
    let row = |p: &PassedPoint| -> Vec<FormCell> {
        vec![
            (p.frequency / GIGA).into(),
            p.tilt.into(),
            p.back.into(),
            p.through.into(),
            p.taken.into(),
            (p.leaves.len() as f64).into(),
        ]
    };
    let line = |name: &str, of: fn(&PassedPoint) -> f64| {
        let at = |p: &PassedPoint| match over_angle {
            true => p.tilt,
            false => p.frequency / GIGA,
        };
        let points = r.points.iter().map(|p| [at(p), of(p)]);
        (name.to_owned(), points.collect::<Vec<_>>())
    };
    let chart = match over_angle {
        true => "wave_pattern_angles",
        false => "wave_pattern_shares",
    };
    let mut out = FormValues::of(&WAVE_PATTERN)
        .table("wave_pattern", r.points.iter().map(row).collect())
        .chart(
            chart,
            vec![
                line("Sent back", |p| p.back),
                line("Let through", |p| p.through),
                line("Taken in", |p| p.taken),
            ],
        );
    let Some(first) = r.points.first() else {
        return out;
    };
    out = out
        .number("back", first.back)
        .number("through", first.through)
        .number("taken", first.taken)
        .table("wave_pattern_ways", first.leaves.iter().map(way).collect());
    if asked.stuff {
        out = materials(out, r);
    }
    let off = |p: &PassedPoint| (p.back + p.through + p.taken - 1.0).abs();
    let most = r.points.iter().map(off).fold(0.0, kangal_field::larger);
    // Also what is no number is told.
    out = if most <= BALANCED {
        let text = format!(
            "What is sent back, let through and taken in is all that comes, to {:.1} %.",
            100.0 * most
        );
        out.say(Weight::Good, text)
    } else {
        let text = format!(
            "What is sent back, let through and taken in differs from what comes by up to {:.0} %: \
             smaller elements tell more.",
            100.0 * most
        );
        out.say(Weight::Warning, text)
    };
    if let Some(text) = changes(&r.points, over_angle) {
        out = out.say(Weight::Note, text);
    }
    let text = format!(
        "One cell of {:.4} x {:.4} mm of an endless pattern. A real one has rims: it should be \
         more than about 10 cells wide, a rule of thumb.",
        r.sides[0], r.sides[1]
    );
    out.say(Weight::Note, text)
}

impl OnBodies for PatternEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &WAVE_PATTERN)?;
        let wanted = wanted(&s)?;
        let around = Around {
            permittivity: 1.0,
            outside: s.get("outside"),
            range: range(&wanted),
        };
        let (case, mut notes) = case(job, bodies, &around)?;
        let found = compute_wave_pattern(&case, &wanted, watch)?;
        let mut values = values(&found, &wanted);
        if let Some(first) = found.points.first() {
            values = values.table("wave_lost", lost(&case, &first.picture));
        }
        notes.extend(found.notes);
        let over_angle = matches!(wanted.over, Over::Tilt { .. });
        let steps = found.points.into_iter().map(|p| {
            let at = match over_angle {
                true => p.tilt.to_degrees(),
                false => p.frequency / GIGA,
            };
            step(p.picture, at)
        });
        let steps = steps.collect();
        let ids: Vec<_> = bodies.iter().filter_map(|b| b.id).collect();
        Ok(computed(
            values,
            found.skin,
            steps,
            found.elements,
            notes,
            &ids,
        ))
    }
}

pub(in crate::forms) static WINDOW: Window = Window {
    form: &WAVE_PATTERN,
    engine: Engine::Own(&PatternEngine),
    entries: None,
    create: |_| study(&WAVE_PATTERN),
    // Its walls and materials are those of the resonator.
    loads: &[],
    group: "tb_ana_waves",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_wave_pattern", icons::PATTERN)],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_wave_pattern", "Pattern in a Wave", ""),
    (
        "prompt_ana_case_wave_pattern",
        "Say how the bodies repeat and where the wave comes from, then OK",
        "",
    ),
    (
        "map_ask_wave_pattern",
        "What does a pattern that repeats send back of a wave, and what does it let through?",
        "",
    ),
    ("f_ana_wave_pattern_over", "Computed over", ""),
    ("ana_wave_pattern_frequency", "the frequency", ""),
    ("ana_wave_pattern_angle", "the angle from Z", ""),
    ("f_ana_wave_pattern_to_theta", "Up to the angle from Z", ""),
    ("f_ana_wave_pattern_points", "Points", ""),
    (
        "ana_wave_pattern_across",
        "along the pattern, across the way of the wave",
        "",
    ),
    (
        "ana_wave_pattern_within",
        "in the plane through Z and the wave",
        "",
    ),
    ("f_ana_wave_pattern_x", "Repeats along X every", ""),
    ("f_ana_wave_pattern_y", "Repeats along Y every", ""),
    (
        "f_ana_wave_pattern_shift",
        "Each row further along X by",
        "",
    ),
    ("f_ana_wave_pattern_behind", "Behind the bodies", ""),
    ("ana_wave_pattern_empty", "empty space", ""),
    (
        "ana_wave_pattern_goes_on",
        "the lowest body without end",
        "",
    ),
    ("ana_wave_pattern_metal", "a plane of metal", ""),
    (
        "f_ana_wave_pattern_stuff_too",
        "Values of an even material that does the same",
        "",
    ),
    ("ana_wave_pattern_back", "Sent back", ""),
    ("ana_wave_pattern_through", "Let through", ""),
    ("ana_wave_pattern_taken", "Taken in", ""),
    (
        "f_ana_wave_pattern",
        "What the pattern does to the wave",
        "",
    ),
    ("ana_col_wave_pattern_from", "Comes from, from Z", ""),
    ("ana_col_wave_pattern_back", "Sent back", ""),
    ("ana_col_wave_pattern_through", "Let through", ""),
    ("ana_col_wave_pattern_taken", "Taken in", ""),
    ("ana_col_wave_pattern_ways", "Waves that leave", ""),
    (
        "f_ana_wave_pattern_ways",
        "Waves that leave, at the first point",
        "",
    ),
    ("ana_col_wave_pattern_side", "Side", ""),
    ("ana_col_wave_pattern_number", "Number along X, Y", ""),
    ("ana_col_wave_pattern_field", "Electric field", ""),
    ("ana_col_wave_pattern_leaves", "From Z", ""),
    ("ana_col_wave_pattern_share", "Part of the power", ""),
    (
        "f_ana_wave_pattern_stuff",
        "Even material that does the same",
        "",
    ),
    ("ana_col_wave_pattern_e", "Permittivity", ""),
    ("ana_col_wave_pattern_e_lost", "Its lost part", ""),
    ("ana_col_wave_pattern_m", "Permeability", ""),
    ("ana_col_wave_pattern_m_lost", "Its lost part", ""),
    ("f_ana_wave_pattern_shares", "Parts over the frequency", ""),
    ("f_ana_wave_pattern_angles", "Parts over the angle", ""),
    (
        "f_ana_wave_pattern_values",
        "Values of the even material",
        "",
    ),
    ("ana_col_wave_pattern_value", "Value", ""),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_wave_pattern",
    summary: en("Adds a case in which the bodies are one cell of a pattern that repeats along X and Y without end, and a plane wave comes from above: how much is sent back, let through and taken in, and in which directions."),
    when: en("For screens with holes, grids, grooved plates, layers and materials made of small cells, where a wave meets very many equal pieces."),
    steps: &[
        en("Draw one cell flat over X and Y, its front towards +Z, and give every body a material."),
        en("Click Pattern in a Wave, type the frequency, how the cell repeats and where the wave comes from, and click OK."),
        en("Metal without a thickness: a Wave Wall on a face between two bodies, one of them of air."),
        en("Click Compute. Results shows the field in the cell at each point, the parts of the power, and each wave that leaves."),
    ],
    inputs: &[
        en("Computed over: the frequency at one angle, or the angle from Z at the lowest frequency. Points: with one the first is computed. Each is solved in full."),
        en("The wave comes from: the angle from Z, below 90 deg, and that about Z from X towards Y."),
        en("Its electric field: along the pattern and across the way of the wave, or in the plane through Z and the wave. Straight from above the second points along the angle from X, the first at a right angle to it."),
        en("Repeats every: the sides of the cell, the bodies in its middle. 0 takes the size of the bodies, for plates that go on."),
        en("Each row further along X by: for patterns whose rows are shifted, such as bricks or holes in triangles."),
        en("Behind the bodies: empty space, the lowest body without end as a thick plate, or a plane of metal at the lowest place with the resistivity typed below it."),
        en("Values of an even material: permittivity and permeability of a plate as thick as the bodies that sends back and lets through the same. Only over the frequency, straight from above and with empty space behind."),
        en("Power it brings and moment of the pictures: as in Body in a Wave."),
    ],
    creates: en("Pattern in a Wave.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("Real pieces have rims: they should be more than about 10 cells wide. When the cell is wider than half a wave or so, waves leave in several directions; their table gives number, angle and part of the power. Phases count from the top and the bottom of the bodies. At rims of thin metal small elements tell more. An antenna repeated in rows is not computed here: the Antenna study has rows, without coupling."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WAVE_PATTERN); forms::waves::pattern -> kangal_analysis::waves::compute_wave_pattern -> kangal_waves::cell", FILES, "Analysis::studies (analysis::Study)"),
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn a_pattern_is_asked_over_the_frequency_or_the_angle() {
        let usual = Filled::usual(&WAVE_PATTERN);
        let one = wanted(&usual.settings).unwrap();
        let alone = Over::Frequency {
            from: 1e9,
            to: 1e9,
            tilt: 0.0,
        };
        assert_eq!((one.over, one.behind), (alone, Behind::Empty));
        assert!(!one.stuff);
        let stuff = usual.with("stuff", 1.0).unwrap();
        assert!(wanted(&stuff.settings).unwrap().stuff);
        // At an angle the switch is not in sight, and does not count.
        let turned = stuff.with("from_theta", 0.5).unwrap();
        assert!(!wanted(&turned.settings).unwrap().stuff);
        let over = turned.with("over", 1.0).unwrap();
        let over = over.with("points", 5.0).unwrap();
        let found = wanted(&over.settings).unwrap();
        assert!(matches!(found.over, Over::Tilt { from, at, .. } if from == 0.5 && at == 1e9));
        assert_eq!(range(&found), [1e9; 2]);
        let back = over.with("to_theta", 0.1).unwrap();
        assert!(wanted(&back.settings).is_err());
    }

    #[test]
    fn parts_that_do_not_add_up_are_told() {
        let usual = Filled::usual(&WAVE_PATTERN);
        let mut asked = wanted(&usual.settings).unwrap();
        asked.stuff = true;
        let of = |taken: f64| {
            let r = PatternResult {
                points: vec![PassedPoint {
                    frequency: 1e9,
                    tilt: 0.0,
                    leaves: Vec::new(),
                    back: 0.5,
                    through: 0.3,
                    taken,
                    stuff: None,
                    picture: Default::default(),
                }],
                sides: [1.0; 2],
                ..PatternResult::default()
            };
            let v = values(&r, &asked);
            assert!(v.fits(&WAVE_PATTERN));
            v.said.iter().any(|s| s.weight == Weight::Warning)
        };
        assert!(!of(0.2));
        assert!(of(0.25));
    }
}
