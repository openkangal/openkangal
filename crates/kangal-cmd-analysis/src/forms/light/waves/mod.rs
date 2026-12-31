// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of light as a wave, numbers alone (docs/design/light-waves.md):
//! Thin Layers, Light Guide and Grating Orders. The waves are those of
//! `kangal_optics::{layers, grooves}`.

mod grating;
mod guide;
mod help;
mod icons;
mod layers;
mod texts;

use crate::analysis::{
    FormCell, FormValues, Load, Settings, StudyForm, Values, LIGHT_GRATING, LIGHT_GUIDE,
    LIGHT_LAYERS, THIN_LAYERS,
};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Engine, Job, Outcome, Parts};
use crate::forms::{load, study, Window};
use kangal_analysis::AnalysisError;
use kangal_optics::layers::Swing;
use kangal_optics::surface::Film;

pub(in crate::forms) static LAYERS: Window = Window {
    form: &LIGHT_LAYERS,
    engine: Engine::Solutions(layers::compute),
    entries: None,
    create: |_| study(&LIGHT_LAYERS),
    loads: &[|_| load(&THIN_LAYERS)],
    group: "tb_ana_light_layers",
    texts: texts::LAYERS,
    help: help::LAYERS,
    icons: icons::LAYERS,
};

pub(in crate::forms) static GUIDE: Window = Window {
    form: &LIGHT_GUIDE,
    engine: Engine::Solutions(guide::compute),
    entries: None,
    create: |_| study(&LIGHT_GUIDE),
    // Its layers are those of the Thin Layers study.
    loads: &[],
    group: "tb_ana_light_layers",
    texts: texts::GUIDE,
    help: help::GUIDE,
    icons: icons::GUIDE,
};

pub(in crate::forms) static GRATING: Window = Window {
    form: &LIGHT_GRATING,
    engine: Engine::Solutions(grating::compute),
    entries: None,
    create: |_| study(&LIGHT_GRATING),
    loads: &[],
    group: "tb_ana_light_layers",
    texts: texts::GRATING,
    help: help::GRATING,
    icons: icons::GRATING,
};

const PERCENT: f64 = 100.0;
/// Of a diagram over wavelengths.
const POINTS: usize = 160;

fn named(swing: Swing) -> &'static str {
    match swing {
        Swing::Across => "across the plane of the light (s)",
        Swing::Within => "in the plane of the light (p)",
    }
}

/// A number, or `-` where there is none.
fn cell(v: f64) -> FormCell {
    if v.is_finite() {
        v.into()
    } else {
        FormCell::Text("-".to_owned())
    }
}

/// The layers typed, the one light meets first on top.
fn films(job: &Job) -> Vec<Film> {
    let mut out = Vec::new();
    for l in &job.study.loads {
        let Load::Form(own) = l.what else { continue };
        if own.of.id != THIN_LAYERS.id {
            continue;
        }
        let one = l.rows.iter().map(|r| Film {
            index: r[0],
            loss: r[1],
            thick: r[2],
        });
        let one: Vec<Film> = one.collect();
        for _ in 0..own.settings.count("times") {
            out.extend_from_slice(&one);
        }
    }
    out
}

/// `count` wavelengths evenly between two settings.
fn colours(s: &Settings, count: usize) -> Result<Vec<f64>, AnalysisError> {
    let (from, to) = (s.get("short"), s.get("long"));
    if to <= from {
        return Err(super::given::condition(
            "the diagram ends at a shorter wavelength than it begins",
        ));
    }
    let at = |i: usize| from + (to - from) * i as f64 / (count - 1) as f64;
    Ok((0..count).map(at).collect())
}

fn asked(job: &Job, form: &StudyForm) -> Result<Settings, AnalysisError> {
    super::asked(job.study, form)
}

/// Numbers alone: there is nothing to draw.
fn numbers(values: FormValues) -> Outcome {
    Ok(Computed {
        values: Values::Form(values),
        fields: Fields::default(),
        elements: 0,
        meshes: Vec::new(),
        parts: Parts::default(),
    })
}
