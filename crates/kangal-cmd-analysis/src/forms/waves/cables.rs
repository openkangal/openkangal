// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cables study: from its settings to the voltages at the ends, over the frequency and
//! over time. Its words and help are in `cables_words.rs`.

use super::pulse::{thinned, NANO};
use super::PER_METRE;
use crate::analysis::{FormValues, Line, Settings, Values, Weight, CABLES};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Job, Outcome, Parts};
use crate::forms::room::text;
use crate::forms::sought::settings;
use kangal_analysis::AnalysisError;
use kangal_waves::lines::cables::{
    highest_frequency, met_along, Bundle, Ends, FirstLook, Ready, Shield, ShieldedEnds, Strand,
};
use kangal_waves::{WaveError, LIGHT};

/// Pieces of a line: at least so many, and so many while light runs through the fastest
/// change of the pulse.
const PIECES: usize = 40;
const IN_A_CHANGE: f64 = 20.0;
/// More steps than this say no more than the first look does.
const STEPS: f64 = 400_000.0;
const FEWEST: f64 = 4.0;
/// Runs through the line after the pulse.
const AFTER: f64 = 20.0;
/// Lines above this part of a wave are long: the first look says too much.
const SHORT: f64 = 0.05;
/// A cable inside a shield has to be shorter than this part of a wave.
const SHIELDED: f64 = 0.1;
/// H/mm in a nH/m, F/mm in a pF/m, V/mm in a V/m.
const NANOHENRY: f64 = 1e-12;
const PICOFARAD: f64 = 1e-15;

fn failed(e: WaveError) -> AnalysisError {
    match e {
        WaveError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Condition(e.to_string()),
    }
}

fn refuse<T>(text: String) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(text))
}

/// Hz, with even factors between them.
fn frequencies(s: &Settings) -> Result<Vec<f64>, AnalysisError> {
    let [from, to] = ["from", "to"].map(|id| s.get(id));
    if to <= from {
        return refuse("the highest frequency is not above the lowest".into());
    }
    let last = s.count("points") - 1;
    let at = |i: usize| from * (to / from).powf(i as f64 / last as f64);
    Ok((0..=last).map(at).collect())
}

/// Refuses what is above `most`, with the reason.
fn no_higher(s: &Settings, most: f64, why: &str) -> Result<(), AnalysisError> {
    match s.get("to") > most {
        true => refuse(format!(
            "{why}: take a highest frequency up to {most:.3e} Hz"
        )),
        false => Ok(()),
    }
}

/// The equations of lines hold for wires low over the metal.
fn low(s: &Settings, height: f64) -> Result<(), AnalysisError> {
    let why = "above a tenth of a wave over the metal a wire is an antenna, not a line";
    no_higher(s, highest_frequency(height), why)
}

fn strand(s: &Settings, [radius, height]: [&str; 2], aside: f64) -> Strand {
    Strand {
        radius: s.get(radius),
        height: s.get(height),
        aside,
    }
}

fn pulse(s: &Settings, curve: &[[f64; 2]]) -> Result<Ready, AnalysisError> {
    let own = match s.chosen("pulse") {
        "discharge" => Ready::Discharge {
            volts: s.get("charged"),
        },
        "surge" => Ready::Surge {
            height: s.get("surge"),
        },
        "surge_current" => Ready::SurgeCurrent {
            height: s.get("surge_current"),
        },
        "table" => Ready::Table(curve.iter().map(|[t, v]| [t / NANO, *v]).collect()),
        _ => Ready::Ramp {
            height: s.get("ramp_to"),
            rise: s.get("rise") / NANO,
        },
    };
    match own.is_usable() {
        true => Ok(own),
        false => refuse(
            "the table of the pulse needs two rows or more, with times in ns that rise".into(),
        ),
    }
}

/// Lines of a chart: the ends of the quiet wire and the near end of the driven one.
struct OverTime {
    lines: Vec<Line>,
    /// The highest voltage at the near and at the far end of the quiet wire.
    most: [f64; 2],
    note: Option<String>,
}

fn over_time(
    bundle: &Bundle,
    ends: &Ends,
    look: &FirstLook,
    length: f64,
    ready: &Ready,
) -> Result<OverTime, AnalysisError> {
    // A current goes into its resistor and the line: the same as this voltage behind it.
    let by = if ready.is_current() {
        ends.near[0]
    } else {
        1.0
    };
    let source = |t: f64| by * ready.value(t);
    let until = ready.busy() + AFTER * length / LIGHT;
    let fine = (IN_A_CHANGE * length / (LIGHT * ready.fastest())).ceil();
    let most = STEPS * length / (LIGHT * until);
    let made = |all: Vec<[f64; 4]>, note| {
        let line = |name: &str, k: usize| {
            let points = all.iter().map(|v| [NANO * v[0], v[k]]);
            (name.to_owned(), thinned(points))
        };
        let most = [2, 3].map(|k| kangal_field::largest(all.iter().map(|v| v[k].abs())));
        OverTime {
            lines: vec![
                line("Quiet wire, near end", 2),
                line("Quiet wire, far end", 3),
                line("Driven wire, near end", 1),
            ],
            most,
            note,
        }
    };
    if most >= FEWEST {
        let cells = fine.max(PIECES as f64).min(most.floor()) as usize;
        let note = (fine > most).then(|| {
            "The line is long against the fastest change of the pulse: over time its steepest \
             part is smoothed."
                .to_owned()
        });
        let found = bundle
            .over_time(length, ends, cells, until, &source, &|| false)
            .map_err(failed)?;
        let all = found.iter().map(|m| [m.at, m.near[0], m.near[1], m.far[1]]);
        return Ok(made(all.collect(), note));
    }
    // Light has long gone through before the pulse changes: the first look is the answer.
    let points = 4000;
    let step = until / points as f64;
    let share = ends.far[0] / (ends.near[0] + ends.far[0]);
    let all = (0..=points).map(|i| {
        let t = i as f64 * step;
        let slope = (source(t + 0.5 * step) - source(t - 0.5 * step)) / step;
        let sum = |v: [f64; 2]| slope * (v[0] + v[1]);
        [t, share * source(t), sum(look.near), sum(look.far)]
    });
    let note = "The line is so short against the pulse that its voltages follow the change of \
                the pulse at once.";
    Ok(made(all.collect(), Some(note.to_owned())))
}

fn wires(bundle: &Bundle, names: &[&str]) -> Vec<Vec<crate::analysis::FormCell>> {
    let row = |(i, name): (usize, &&str)| {
        vec![
            text(name),
            bundle.impedance(i).into(),
            (bundle.inductance(i, i) / NANOHENRY).into(),
            (bundle.capacitance(i, i) / PICOFARAD).into(),
        ]
    };
    let mut out: Vec<_> = names.iter().enumerate().map(row).collect();
    if bundle.wires() > 1 {
        out.push(vec![
            text("Between them"),
            text("-"),
            (bundle.inductance(0, 1) / NANOHENRY).into(),
            (-bundle.capacitance(0, 1) / PICOFARAD).into(),
        ]);
    }
    out
}

const CLOSE: &str = "Two wires, or a wire and the metal, are nearer than four radii: the charge \
                     of each pushes that of the other aside, which the formulas do not know. A \
                     Conductor Matrix of the drawn wires does.";

fn beside(s: &Settings, curve: &[[f64; 2]]) -> Result<FormValues, AnalysisError> {
    let all = [
        strand(s, ["radius", "height"], 0.0),
        strand(s, ["other_radius", "other_height"], s.get("apart")),
    ];
    low(s, kangal_field::larger(all[0].height, all[1].height))?;
    let bundle = Bundle::of(&all).map_err(failed)?;
    let length = s.get("length");
    let ends = Ends {
        near: vec![s.get("here"), s.get("other_here")],
        far: vec![s.get("there"), s.get("other_there")],
    };
    let look = bundle.first_look(length, &ends).map_err(failed)?;
    let mut lines: [Vec<[f64; 2]>; 4] = Default::default();
    let mut highest = 0.0;
    for f in frequencies(s)? {
        let [near, far] = bundle.at_frequency(f, length, &ends).map_err(failed)?;
        let own = [near[1].norm(), far[1].norm()];
        highest = kangal_field::larger(highest, kangal_field::larger(own[0], own[1]));
        let first = |v: [f64; 2]| std::f64::consts::TAU * f * (v[0] + v[1]).abs();
        let row = [own[0], own[1], first(look.near), first(look.far)];
        for (line, v) in lines.iter_mut().zip(row) {
            line.push([f, v]);
        }
    }
    let names = [
        "Near end",
        "Far end",
        "Near end, first look",
        "Far end, first look",
    ];
    let lines = names.iter().zip(lines);
    let lines = lines.map(|(n, l)| ((*n).to_owned(), l)).collect();
    let time = over_time(&bundle, &ends, &look, length, &pulse(s, curve)?)?;
    let [loops, nearness] = look.near.map(f64::abs);
    let share = 100.0 * loops / (loops + nearness);
    let fight = match loops > nearness {
        true => {
            "bring both wires nearer to the metal, move them apart, or lay the way back of each \
             beside it"
        }
        false => "move the wires apart, or close the quiet wire by smaller resistors",
    };
    let mut out = FormValues::of(&CABLES)
        .number("highest", highest)
        .number("near", time.most[0])
        .number("far", time.most[1])
        .table("cables_wires", wires(&bundle, &["Driven", "Quiet"]))
        .chart("cables_frequency", lines)
        .chart("cables_time", time.lines)
        .say(
            Weight::Note,
            format!(
                "{share:.0} % of what comes to the near end comes by the magnetic field between \
                 the loops, the rest by the electric field between the wires: {fight}."
            ),
        )
        .say(
            Weight::Note,
            "Over the frequency 1 V stands behind the resistor of the driven wire.",
        );
    let long = SHORT * LIGHT / length;
    if s.get("to") > long {
        let text = format!(
            "From {long:.3e} Hz on the line is longer than a twentieth of a wave: there the first \
             look says too much."
        );
        out = out.say(Weight::Note, text);
    }
    if let Some(note) = time.note {
        out = out.say(Weight::Note, note);
    }
    if bundle.is_close {
        out = out.say(Weight::Warning, CLOSE);
    }
    Ok(out)
}

fn shielded(s: &Settings) -> Result<FormValues, AnalysisError> {
    let length = s.get("length");
    let why = "a shielded cable is taken as short, up to a tenth of a wave";
    no_higher(s, SHIELDED * LIGHT / length, why)?;
    let resistivity = PER_METRE * s.get("resistivity");
    let shield = match s.chosen("shield") {
        "braid" => Shield::Braid {
            // mohm/m.
            resistance: 1e-6 * s.get("steady"),
            wire: s.get("wire"),
            resistivity,
            holes: NANOHENRY * s.get("holes"),
        },
        _ => Shield::Tube {
            inner: s.get("inner"),
            wall: s.get("wall"),
            resistivity,
        },
    };
    let current = s.get("on_shield");
    let [here, there] = ["here", "there"].map(|id| s.get(id));
    let mut lines: [Vec<[f64; 2]>; 2] = Default::default();
    let mut highest = 0.0;
    for f in frequencies(s)? {
        for (line, [here, there]) in lines.iter_mut().zip([[here, there], [there, here]]) {
            let own = shield.brings(f, length, ShieldedEnds { here, there });
            let own = current * own.map_err(failed)?.norm();
            highest = kangal_field::larger(highest, own);
            line.push([f, own]);
        }
    }
    let [one, two] = lines;
    let mut out = FormValues::of(&CABLES)
        .number("highest", highest)
        .chart(
            "cables_frequency",
            vec![("Near end".to_owned(), one), ("Far end".to_owned(), two)],
        )
        .say(
            Weight::Note,
            "The shield is tied to the metal at both ends and carries the same current all along. \
             Tied at one end only, the electric field enters at the open one, which is not in it.",
        );
    if s.chosen("shield") == "braid" {
        out = match s.get("holes") > 0.0 {
            true => out.say(
                Weight::Note,
                "What gets through the holes of the braid is as good as its typed value, which \
                 only a measurement gives.",
            ),
            false => out.say(
                Weight::Warning,
                "Without a measured value of its holes the braid is a closed wall: above about \
                 1 MHz a real one lets in far more.",
            ),
        };
    }
    Ok(out)
}

fn met(s: &Settings) -> Result<FormValues, AnalysisError> {
    let wire = strand(s, ["radius", "height"], 0.0);
    low(s, wire.height)?;
    let ends = [s.get("here"), s.get("there")];
    // V/mm in a V/m.
    let strength = PER_METRE * s.get("strength");
    let mut lines: [Vec<[f64; 2]>; 2] = Default::default();
    let mut highest = 0.0;
    for f in frequencies(s)? {
        let found = met_along(&wire, s.get("length"), ends, f).map_err(failed)?;
        for (line, v) in lines.iter_mut().zip(found) {
            let own = strength * v.norm();
            highest = kangal_field::larger(highest, own);
            line.push([f, own]);
        }
    }
    let bundle = Bundle::of(&[wire]).map_err(failed)?;
    let [one, two] = lines;
    let out = FormValues::of(&CABLES)
        .number("highest", highest)
        .table("cables_wires", wires(&bundle, &["Wire"]))
        .chart(
            "cables_frequency",
            vec![
                ("Near end, where the wave comes from".to_owned(), one),
                ("Far end".to_owned(), two),
            ],
        )
        .say(
            Weight::Note,
            "The wave runs along the wire with its electric field upright. The wire does not act \
             back on it, and waves from other sides are not in it.",
        );
    Ok(match bundle.is_close {
        true => out.say(Weight::Warning, CLOSE),
        false => out,
    })
}

fn told(s: &Settings, curve: &[[f64; 2]]) -> Result<FormValues, AnalysisError> {
    let out = match s.chosen("what") {
        "shield" => shielded(s)?,
        "wave" => met(s)?,
        _ => beside(s, curve)?,
    };
    Ok(match s.chosen("what") {
        "shield" => out,
        _ => out.say(
            Weight::Note,
            "The wires are bare, straight and lose nothing; the metal below them is flat and \
             wide.",
        ),
    })
}

pub(super) fn compute(job: &Job) -> Outcome {
    let values = told(&settings(job, &CABLES)?, &job.study.curve)?;
    Ok(Computed {
        values: Values::Form(values),
        fields: Fields::default(),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts::default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Filled, StudyForm};

    fn usual(set: &[(&str, f64)]) -> Filled<StudyForm> {
        let start = Filled::usual(&CABLES);
        set.iter().fold(start, |f, (id, v)| f.with(id, *v).unwrap())
    }

    #[test]
    fn two_wires_hear_each_other() {
        let v = told(&usual(&[]).settings, &[]).unwrap();
        assert!(v.fits(&CABLES));
        // The usual study is the known case: two wires of 2 m, a ramp of 1 V in 400 ns.
        let line = &v.charts["cables_frequency"];
        let (first, last) = (line[0].1[0], line[0].1[199]);
        assert!((first[1] / 1.844_631e-4 - 1.0).abs() < 1e-5, "{first:?}");
        assert!((last[1] / 7.661_753e-2 - 1.0).abs() < 1e-5, "{last:?}");
        assert!(v.numbers["near"][0] >= 7.339e-3 && v.numbers["far"][0] >= 6.826e-3);
        assert_eq!(v.tables["cables_wires"].len(), 3);
        for pulse in 1..4 {
            let own = usual(&[("pulse", f64::from(pulse))]);
            let v = told(&own.settings, &[]).unwrap();
            assert!(v.numbers["near"][0] > 0.0 && v.fits(&CABLES));
        }
        let table = usual(&[("pulse", 4.0)]);
        assert!(told(&table.settings, &[]).is_err());
        let v = told(&table.settings, &[[0.0, 0.0], [400.0, 1.0]]).unwrap();
        assert!((v.numbers["near"][0] / 7.34e-3 - 1.0).abs() < 0.2);
    }

    /// A line short against its pulse, with steps and with the first look alone.
    #[test]
    fn a_short_line_follows_at_once() {
        let own = usual(&[("length", 100.0)]).settings;
        let by = |rise: f64| {
            let own = own.with("rise", rise).unwrap();
            told(&own, &[]).unwrap().numbers["near"][0]
        };
        // 100 us would take too many steps, 10 us does not.
        let (stepped, followed) = (by(1e4), by(1e5));
        assert!(
            (stepped / followed / 10.0 - 1.0).abs() < 1e-3,
            "{stepped} {followed}"
        );
    }

    #[test]
    fn a_shield_and_a_wave_are_told() {
        let shield = usual(&[
            ("what", 1.0),
            ("length", 1000.0),
            ("from", 1e3),
            ("to", 1e6),
        ]);
        let v = told(&shield.settings, &[]).unwrap();
        assert!(v.fits(&CABLES) && !v.numbers.contains_key("near"));
        // Half of 0.0177 ohm for each A at low frequency.
        let low = v.charts["cables_frequency"][0].1[0][1];
        assert!((low / 8.83e-3 - 1.0).abs() < 0.01, "{low}");
        let braid = shield.with("shield", 1.0).unwrap();
        let v = told(&braid.settings, &[]).unwrap();
        assert!(v.said.iter().any(|s| s.weight == Weight::Warning));
        // Longer than a tenth of a wave.
        let long = shield.with("to", 1e8).unwrap();
        assert!(told(&long.settings, &[]).is_err());

        let wave = usual(&[("what", 2.0), ("from", 1e5)]);
        let v = told(&wave.settings, &[]).unwrap();
        let line = &v.charts["cables_frequency"];
        assert!((line[0].1[0][1] / 4.950_402e-5 - 1.0).abs() < 1e-5);
        assert!((line[1].1[199][1] / 2.256_635e-3 - 1.0).abs() < 1e-5);
        assert!(v.fits(&CABLES));
        let high = wave.with("to", 1e10).unwrap();
        assert!(told(&high.settings, &[]).is_err());
    }
}
