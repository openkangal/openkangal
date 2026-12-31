// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the studies of waves have in common in their results: pictures, the
//! tables and curves of ports, and the file of their parameters.

use super::super::room::{cell, text};
use super::GIGA;
use crate::analysis::{
    FieldValues, FormCell, FormValues, ItemId, Line, Values, Weight, WAVE_ELECTRIC,
    WAVE_ELECTRIC_NOW, WAVE_INTO_METAL, WAVE_MAGNETIC, WAVE_MAGNETIC_NOW,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_structure::solved_bodies;
use crate::engines::{Computed, Parts};
use glam::DVec3;
use kangal_analysis::waves::{
    decibel, touchstone, Driven, InPairs, PortsResult, TogetherPort, WaveCase, WavePicture,
    WaveSkin,
};
use kangal_waves::{c64, frequency};
use std::sync::Arc;

/// kV/mm in a V/mm.
const KILO: f64 = 1e-3;
/// W/m² in a W/mm².
const PER_AREA: f64 = 1e6;
/// More lines than this make no readable chart: of so many ports only what
/// comes back is drawn. The table and the file have all.
const MOST_LINES: usize = 16;
/// From this error of the parameters on it is told as a warning.
const COARSE: f64 = 0.02;

/// The picture of one field.
pub(super) fn step(p: WavePicture, at: f64) -> Step {
    let scaled = |all: Vec<f64>, by: f64| all.into_iter().map(|v| by * v).collect();
    let along = |all: Vec<DVec3>, by: f64| all.into_iter().map(|v| by * v).collect();
    let mut forms = vec![
        FieldValues::plain(&WAVE_ELECTRIC, scaled(p.electric, KILO)),
        FieldValues::directed(&WAVE_ELECTRIC_NOW, along(p.electric_now, KILO)),
        FieldValues::plain(&WAVE_MAGNETIC, p.magnetic),
        FieldValues::directed(&WAVE_MAGNETIC_NOW, p.magnetic_now),
    ];
    if p.into_metal.iter().any(|v| *v > 0.0) {
        forms.push(FieldValues::plain(
            &WAVE_INTO_METAL,
            scaled(p.into_metal, PER_AREA),
        ));
    }
    let placed_heat = (!p.heat.body.is_empty()).then(|| Arc::new(p.heat));
    Step {
        at,
        forms,
        placed_heat,
        ..Step::default()
    }
}

/// `bodies`: those of an analysis that lists its bodies.
pub(super) fn computed(
    values: FormValues,
    skin: WaveSkin,
    steps: Vec<Step>,
    elements: usize,
    notes: Vec<String>,
    bodies: &[ItemId],
) -> Computed {
    Computed {
        values: Values::Form(values),
        elements,
        meshes: Vec::new(),
        parts: Parts {
            bodies: solved_bodies(bodies, &skin.bodies),
            joints: Vec::new(),
            notes,
        },
        fields: Fields {
            skin: Arc::new(Skin {
                nodes: skin.nodes,
                triangles: skin.triangles,
                parabolic: false,
                faces: skin.faces,
            }),
            steps,
        },
    }
}

/// W, in each body and in metal nobody drew, of the first picture.
pub(super) fn lost(case: &WaveCase, p: &WavePicture) -> Vec<Vec<FormCell>> {
    let names = case.bodies.iter().map(|b| text(&b.name));
    let rows = names.zip(&p.lost).map(|(name, w)| vec![name, (*w).into()]);
    let mut out: Vec<Vec<FormCell>> = rows.collect();
    if p.elsewhere > 0.0 {
        out.push(vec![text("Metal without a body"), p.elsewhere.into()]);
    }
    out
}

/// The name of what is driven in `d`.
pub(super) fn driven_by<'a>(r: &'a PortsResult, d: &Driven) -> &'a str {
    d.mode.map_or("All together", |m| &r.names[m])
}

fn together(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let row = |t: &TogetherPort| {
        vec![
            text(&r.names[t.mode]),
            t.power.into(),
            t.ahead.into(),
            // Nothing can be said of a port nothing comes to.
            cell((t.power > 0.0).then(|| 10.0 * t.back.max(1e-20).log10())),
        ]
    };
    r.together.iter().map(row).collect()
}

fn balance(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let row = |d: &Driven| {
        let bodies = d.picture.lost.iter().sum::<f64>() / d.power;
        let elsewhere = d.picture.elsewhere / d.power;
        // Of one piece of a mirrored antenna, as the power is.
        let sent = d.antenna.as_ref().map(|a| {
            let taken = 1.0 - d.back - d.through;
            a.efficiency * taken
        });
        vec![
            text(driven_by(r, d)),
            d.back.into(),
            d.through.into(),
            bodies.into(),
            elsewhere.into(),
            cell(sent),
        ]
    };
    r.driven.iter().map(row).collect()
}

fn modes(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let row = |(i, m): (usize, &Option<kangal_analysis::waves::PortMode>)| {
        let name = text(&r.names[i]);
        let Some(m) = m else {
            let none = || text("-");
            return vec![name, none(), none(), none(), none(), none()];
        };
        let length = m.propagation.filter(|_| m.goes_through());
        let input = (m.is_line && m.goes_through())
            .then(|| c64::new(1.0, 0.0) / r.scattering.input_admittance(i));
        vec![
            name,
            cell(m.cut_off.map(|k| frequency(k) / GIGA)),
            cell(length.map(|b| std::f64::consts::TAU / b.re)),
            cell(m.impedance().map(|z| z.re)),
            cell(input.map(|z| z.re)),
            cell(input.map(|z| z.im)),
        ]
    };
    r.modes.iter().enumerate().map(row).collect()
}

fn parameters(r: &PortsResult) -> Vec<Vec<FormCell>> {
    let n = r.names.len();
    let s = &r.scattering;
    let pairs = (0..n).flat_map(|j| (0..n).map(move |i| (i, j)));
    let pairs = pairs.filter(|(i, j)| s.there[*i] && s.there[*j]);
    pairs
        .map(|(i, j)| {
            let v = s.s.at(i, j);
            vec![
                text(&r.names[i]),
                text(&r.names[j]),
                decibel(v).into(),
                v.arg().into(),
            ]
        })
        .collect()
}

/// What pairs of ports do, driven against each other and together.
fn in_pairs(mut out: FormValues, r: &InPairs) -> FormValues {
    let n = r.names.len();
    let few = n * n <= MOST_LINES;
    let all = || (0..n).flat_map(|j| (0..n).map(move |i| (i, j)));
    let name = |i: usize| text(&r.names[i]);
    if let Some(s) = &r.shown {
        let row = |(i, j): (usize, usize)| {
            let v = s.at(i, j);
            vec![name(i), name(j), decibel(v).into(), v.arg().into()]
        };
        out = out.table("wave_pairs", all().map(row).collect());
    }
    let line = |(i, j): (usize, usize)| {
        let points = r.points.iter();
        let points = points.map(|(k, s)| [frequency(*k) / GIGA, decibel(s.at(i, j))]);
        let called = format!("{} from {}", r.names[i], r.names[j]);
        (called, points.collect::<Vec<_>>())
    };
    let shown = all().filter(|(i, j)| few || i == j);
    if !r.points.is_empty() {
        out = out.chart("wave_pair_levels", shown.map(line).collect());
    }
    out.say(
        Weight::Note,
        "A pair driven against each other refers to twice the resistance of one port, driven \
         together to half of it. What two unlike halves turn from one into the other stands beside \
         it.",
    )
}

/// The lines of the parameters over the frequency; where a mode does not go
/// through there is no point.
fn curves(r: &PortsResult, of: impl Fn(c64) -> f64) -> Vec<Line> {
    let n = r.names.len();
    let few = n * n <= MOST_LINES;
    let pairs = (0..n).flat_map(|j| (0..n).map(move |i| (i, j)));
    let mut out = Vec::new();
    for (i, j) in pairs.filter(|(i, j)| few || i == j) {
        // As the matrix has them: out of the first, into the second.
        let name = format!("S{}{}{}", i + 1, if n > 9 { "," } else { "" }, j + 1);
        let there = |p: &&kangal_waves::SweepPoint| p.scattering.there[i] && p.scattering.there[j];
        let points = r.points.iter().filter(there);
        let line: Vec<[f64; 2]> = points
            .map(|p| [frequency(p.wave_number) / GIGA, of(p.scattering.s.at(i, j))])
            .collect();
        if !line.is_empty() {
            out.push((name, line));
        }
    }
    out
}

/// Input resistance and reactance of the first line or gap.
pub(super) fn input(r: &PortsResult) -> Vec<Line> {
    let first = r
        .modes
        .iter()
        .position(|m| m.as_ref().is_some_and(|m| m.is_line));
    let Some(i) = first else { return Vec::new() };
    let of = |part: fn(c64) -> f64| -> Vec<[f64; 2]> {
        let points = r.points.iter().filter(|p| p.scattering.there[i]);
        points
            .map(|p| {
                let z = c64::new(1.0, 0.0) / p.scattering.input_admittance(i);
                [frequency(p.wave_number) / GIGA, part(z)]
            })
            .filter(|p| p[1].is_finite())
            .collect()
    };
    let name = &r.names[i];
    vec![
        (format!("{name}, resistance"), of(|z| z.re)),
        (format!("{name}, reactance"), of(|z| z.im)),
    ]
}

/// The numbers, tables and curves both kinds with ports give.
pub(super) fn ports(mut out: FormValues, r: &PortsResult, refer: f64) -> FormValues {
    out = out
        .table("wave_balance", balance(r))
        .table("wave_parameters", parameters(r))
        .table("wave_modes", modes(r))
        .chart("wave_levels", curves(r, decibel))
        .chart("wave_phases", curves(r, |v| v.arg()));
    if !r.together.is_empty() {
        out = out.table("wave_together", together(r));
    }
    if let Some(pairs) = &r.pairs {
        out = in_pairs(out, pairs);
    }
    let first = r
        .points
        .iter()
        .filter(|p| p.scattering.there.first() == Some(&true));
    let back = first.map(|p| (decibel(p.scattering.s.at(0, 0)), p.wave_number));
    if let Some((least, k)) = back.reduce(|a, b| if b.0 < a.0 { b } else { a }) {
        out = out
            .number("least_back", least)
            .number("least_back_at", frequency(k) / GIGA);
    }
    if r.scattering.there.first() == Some(&true) {
        out = out.number("back", decibel(r.scattering.s.at(0, 0)));
    }
    if r.driven.is_empty() {
        let text = "At the frequency of the pictures no wave goes through any port: it lies below \
                    the cut-off of all modes.";
        out = out.say(Weight::Warning, text);
    }
    let gone = r
        .points
        .iter()
        .filter(|p| !p.scattering.there.iter().all(|t| *t));
    let gone = gone.count();
    if gone > 0 {
        let text = format!(
            "At {gone} of {} frequencies a mode is below its cut-off. The curves \
             and the file leave these frequencies out.",
            r.points.len()
        );
        out = out.say(Weight::Note, text);
    }
    let solved = format!(
        "{} of {} frequencies were solved in full; the others follow from these",
        r.solved,
        r.points.len()
    );
    out = if r.solved == r.points.len() {
        out
    } else if r.error > COARSE {
        let text = format!(
            "{solved}, with an error of up to {:.1e}: ask for more accuracy.",
            r.error
        );
        out.say(Weight::Warning, text)
    } else {
        let text = format!("{solved}, checked to {:.1e}.", r.error);
        out.say(Weight::Good, text)
    };
    // A file of nothing helps nobody.
    if gone < r.points.len() {
        match touchstone::write(&r.names, &r.points, refer) {
            Ok(file) => out = out.with_file(&format!("s{}p", r.names.len()), file),
            Err(why) => {
                let text = format!("There is no file of the parameters: {why}.");
                out = out.say(Weight::Note, text);
            }
        }
    }
    out
}
