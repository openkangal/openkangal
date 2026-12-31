// SPDX-License-Identifier: AGPL-3.0-or-later
//! Body in a Wave in the window.

use super::outcome::{computed, lost, step};
use super::{asked, case, icons, nearby, Around, FILES, GIGA};
use crate::analysis::{FormCell, FormValues, Settings, Weight, WAVE_BODY};
use crate::engines::{BodyOf, Engine, Job, OnBodies, Outcome};
use crate::forms::{study, Window};
use crate::help::analysis::dev;
use crate::help::{en, ToolHelp, NONE};
use kangal_analysis::waves::{
    compute_wave_body, BodyAsked, BodyResult, MetBody, Polarised, Tissue, WaveCase, WaveFrom,
};
use kangal_analysis::{AnalysisError, Watch};

struct BodyEngine;

/// W/mm² in a W/m².
const PER_SQUARE_METRE: f64 = 1e-6;
/// What is sent back and taken in may differ from what is missing behind the
/// bodies by this part.
const BALANCED: f64 = 0.02;

fn wanted(s: &Settings) -> Result<BodyAsked, AnalysisError> {
    let [from, to] = ["from", "to"].map(|id| GIGA * s.get(id));
    // One frequency is the lowest.
    let points = s.count("points");
    if points > 1 && to < from {
        let why = "the highest frequency is below the lowest";
        return Err(AnalysisError::Condition(why.into()));
    }
    Ok(BodyAsked {
        from,
        to: if points > 1 { to } else { from },
        points,
        wave: WaveFrom {
            theta: s.get("from_theta"),
            phi: s.get("from_phi"),
            field: match s.chosen("turning") {
                "right" => Polarised::Right,
                "left" => Polarised::Left,
                _ => Polarised::Straight(s.get("tilt")),
            },
            density: PER_SQUARE_METRE * s.get("density"),
        },
        phase: s.get("phase"),
        distance: s.get("distance"),
        tissue: nearby::tissue(s),
    })
}

fn by_mass(mut out: FormValues, case: &WaveCase, r: &BodyResult) -> FormValues {
    let all = r
        .points
        .iter()
        .filter_map(|m| Some((m.frequency, m.tissue.as_ref()?)));
    let all: Vec<_> = all.collect();
    let Some((_, first)) = all.first() else {
        return out;
    };
    if let Some((mean, _)) = first.mean {
        out = out.number("by_mass", mean);
    }
    let row = |(f, t): &(f64, &Tissue)| nearby::by_mass(format!("{:.4} GHz", f / GIGA), case, t);
    out = out.table("wave_tissue", all.iter().map(row).collect());
    nearby::by_mass_told(out, all.iter().map(|(_, t)| *t))
}

fn values(r: &BodyResult) -> FormValues {
    let row = |m: &MetBody| -> Vec<FormCell> {
        vec![
            (m.frequency / GIGA).into(),
            m.echo.into(),
            m.sent_back.into(),
            m.taken_in.into(),
            m.taken_out.into(),
        ]
    };
    let line = |name: &str, of: fn(&MetBody) -> f64| {
        let points = r.points.iter().map(|m| [m.frequency / GIGA, of(m)]);
        (name.to_owned(), points.collect::<Vec<_>>())
    };
    let mut out = FormValues::of(&WAVE_BODY)
        .table("wave_body", r.points.iter().map(row).collect())
        .chart(
            "wave_body_areas",
            vec![
                line("Echo", |m| m.echo),
                line("Sent back anywhere", |m| m.sent_back),
                line("Taken in", |m| m.taken_in),
            ],
        );
    let Some(first) = r.points.first() else {
        return out;
    };
    out = out
        .number("echo", first.echo)
        .number("sent_back", first.sent_back)
        .number("taken_in", first.taken_in)
        .chart(
            "wave_body_around",
            vec![(
                "Plane through Z and the wave, from Z".into(),
                first.around.clone(),
            )],
        );
    let off = |m: &MetBody| {
        let whole = m.sent_back + m.taken_in;
        (m.taken_out - whole).abs() / whole.max(m.taken_out.abs())
    };
    let most = r.points.iter().map(off).fold(0.0, kangal_field::larger);
    // Also what is no number is told.
    if !(most <= BALANCED) {
        let text = format!(
            "What is sent back and taken in differs from what the wave has lost behind the bodies \
             by up to {:.0} %: smaller elements or a larger distance to the outside tell more.",
            100.0 * most
        );
        out = out.say(Weight::Warning, text);
    } else {
        let text = format!(
            "What is sent back and taken in is what the wave has lost behind the bodies, to {:.1} %.",
            100.0 * most
        );
        out = out.say(Weight::Good, text);
    }
    out
}

impl OnBodies for BodyEngine {
    fn compute(&self, job: &Job, bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let s = asked(job, &WAVE_BODY)?;
        let wanted = wanted(&s)?;
        let around = Around {
            permittivity: 1.0,
            outside: 0.0,
            range: [wanted.from, wanted.to],
        };
        let (case, mut notes) = case(job, bodies, &around)?;
        let found = compute_wave_body(&case, &wanted, watch)?;
        let mut values = values(&found);
        if let Some(first) = found.points.first() {
            values = values.table("wave_lost", lost(&case, &first.picture));
            values = by_mass(values, &case, &found);
        }
        notes.extend(found.notes);
        let steps = found.points.into_iter();
        let steps = steps.map(|m| step(m.picture, m.frequency / GIGA)).collect();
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
    form: &WAVE_BODY,
    engine: Engine::Own(&BodyEngine),
    entries: None,
    create: |_| study(&WAVE_BODY),
    // Its walls and materials are those of the resonator.
    loads: &[],
    group: "tb_ana_waves",
    texts: TEXT,
    help: HELP,
    icons: &[("ana_case_wave_body", icons::BODY)],
};

const TEXT: &[(&str, &str, &str)] = &[
    ("ana_case_wave_body", "Body in a Wave", ""),
    (
        "prompt_ana_case_wave_body",
        "Say where the wave comes from and at which frequency, then OK",
        "",
    ),
    (
        "map_ask_wave_body",
        "What does a body send back of an electromagnetic wave that meets it, and what does it \
         take in?",
        "",
    ),
    ("f_ana_wave_body_theta", "The wave comes from, from Z", ""),
    (
        "f_ana_wave_body_phi",
        "The wave comes from, from X towards Y",
        "",
    ),
    ("f_ana_wave_body_field", "Its electric field", ""),
    ("ana_wave_body_straight", "stays along one line", ""),
    (
        "ana_wave_body_right",
        "turns right, seen the way it goes",
        "",
    ),
    ("ana_wave_body_left", "turns left, seen the way it goes", ""),
    (
        "f_ana_wave_body_tilt",
        "Turned from the plane through Z by",
        "",
    ),
    ("f_ana_wave_body_density", "Power it brings", ""),
    ("ana_wave_body_echo", "Echo", ""),
    ("ana_wave_body_sent", "Sent back anywhere", ""),
    ("ana_wave_body_taken", "Taken in", ""),
    ("f_ana_wave_body", "What the bodies do to the wave", ""),
    ("ana_col_wave_body_echo", "Echo", ""),
    ("ana_col_wave_body_sent", "Sent back anywhere", ""),
    ("ana_col_wave_body_taken", "Taken in", ""),
    ("ana_col_wave_body_out", "Missing behind the bodies", ""),
    ("ana_col_wave_body_area", "Area", ""),
    ("f_ana_wave_body_areas", "Areas over the frequency", ""),
    ("f_ana_wave_body_around", "Sent back by direction", ""),
];

const HELP: &[ToolHelp] = &[ToolHelp {
    id: "ana_case_wave_body",
    summary: en("Adds a case in which a plane electromagnetic wave from far away meets the bodies: the field on them, what they take in, and what they send back."),
    when: en("For the heat a body takes from a wave, the field inside a box with openings, and how much a body scatters."),
    steps: &[
        en("Give every body a material: a conductor, or an insulator with a relative permittivity."),
        en("Click Body in a Wave, type the frequency and where the wave comes from, and click OK."),
        en("Add a Wave Wall or a Wave Material where a face or a body is something else."),
        en("Click Compute. Results shows the field at each frequency, and areas: a power over what the wave brings to a square."),
    ],
    inputs: &[
        en("Lowest and highest frequency, frequencies: with one the lowest is computed. Each is solved in full."),
        en("The wave comes from: the angle from Z, and that about Z from X towards Y. 0 and 0 is a wave from above."),
        en("Its electric field: along one line in the plane through Z and the wave, or turned out of it; or turning to the right or left."),
        en("Power it brings: to each square metre across its way. 10 W/m2 is a field of 87 V/m."),
        en("Moment of the pictures: 0 deg when the field of the wave is largest at the middle of the bodies."),
        en("Power by mass: what bodies such as tissue take in, at one place and as a mean over cubes of 1 g or 10 g. They need a density and a resistivity or a loss tangent. It is an estimate, not proof that a limit is kept."),
        en("Room around it: from the bodies to the layer in which waves die out, in wave lengths. The elements are made small enough to have three of them there."),
    ],
    creates: en("Body in a Wave.n with its solution and sensors; one undo step."),
    shortcuts: NONE,
    tips: en("The bodies stand in empty space and may be a few wave lengths large at most. The echo is the area a body would need that sends evenly everywhere to send as much back to where the wave comes from. What is missing behind the bodies must be what they send and take in; the result tells when it is not. A Steady Heat study can take the losses of the first frequency."),
    dev: dev("commands::analysis_studies::StudySetup (StudyKind::Form, WAVE_BODY); forms::waves::body -> kangal_analysis::waves::compute_wave_body", FILES, "Analysis::studies (analysis::Study)"),
}];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    #[test]
    fn one_frequency_is_the_lowest() {
        let usual = Filled::usual(&WAVE_BODY);
        let one = wanted(&usual.settings).unwrap();
        assert_eq!((one.from, one.to), (1e9, 1e9));
        assert!((one.wave.density - 1e-5).abs() < 1e-18);
        let two = usual.with("points", 2.0).unwrap();
        assert_eq!(wanted(&two.settings).unwrap().to, 3e9);
        let turned = two.with("to", 0.5).unwrap();
        assert!(wanted(&turned.settings).is_err());
        let round = usual.with("turning", 1.0).unwrap();
        assert_eq!(
            wanted(&round.settings).unwrap().wave.field,
            Polarised::Right
        );
    }

    #[test]
    fn a_balance_that_is_off_is_told() {
        let met = |taken_out| MetBody {
            frequency: 1e9,
            echo: 3.0,
            sent_back: 2.0,
            taken_in: 1.0,
            taken_out,
            tissue: None,
            around: vec![[0.0, 3.0]],
            picture: Default::default(),
        };
        let of = |taken_out| {
            let r = BodyResult {
                points: vec![met(taken_out)],
                ..BodyResult::default()
            };
            let v = values(&r);
            assert!(v.fits(&WAVE_BODY));
            v.said[0].weight
        };
        assert_eq!(of(3.01), Weight::Good);
        assert_eq!(of(3.3), Weight::Warning);
    }
}
