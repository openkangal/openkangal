// SPDX-License-Identifier: AGPL-3.0-or-later
//! The studies of batteries (docs/design/batteries.md): Battery Pack,
//! Battery Safety, Cell Layers and Cell Ageing. What they ask for and give is
//! `kangal_model::analysis::{BATTERY_PACK, ...}`; the physics is
//! `kangal-battery`.

mod ageing;
mod asked;
mod help;
mod help_cells;
mod icons;
mod layers;
mod pack;
mod place;
mod safety;
mod said;
mod texts;

use crate::analysis::{
    FormValues, Settings, StudyForm, Values, BATTERY_CELLS, BATTERY_PACK, BATTERY_SAFETY,
    CELL_AGEING, CELL_LAYERS,
};
use crate::analysis_fields::Fields;
use crate::engines::{Computed, Engine, Job, Outcome, Parts};
use crate::forms::{load, study, Window};
use kangal_analysis::AnalysisError;
use kangal_battery::BatteryError;

const GROUP: &str = "tb_ana_battery";

pub(super) static PACK: Window = Window {
    form: &BATTERY_PACK,
    engine: Engine::Own(&pack::PackEngine),
    entries: None,
    create: |_| study(&BATTERY_PACK),
    loads: &[|_| load(&BATTERY_CELLS)],
    group: GROUP,
    texts: texts::PACK,
    help: help::PACK,
    icons: icons::PACK,
};

pub(super) static SAFETY: Window = Window {
    form: &BATTERY_SAFETY,
    engine: Engine::Own(&safety::SafetyEngine),
    entries: None,
    create: |_| study(&BATTERY_SAFETY),
    // Its load is made by the Battery Pack study.
    loads: &[],
    group: GROUP,
    texts: texts::SAFETY,
    help: help::SAFETY,
    icons: icons::SAFETY,
};

pub(super) static LAYERS: Window = Window {
    form: &CELL_LAYERS,
    engine: Engine::Solutions(layers::compute),
    entries: None,
    create: |_| study(&CELL_LAYERS),
    loads: &[],
    group: GROUP,
    texts: texts::LAYERS,
    help: help_cells::LAYERS,
    icons: icons::LAYERS,
};

pub(super) static AGEING: Window = Window {
    form: &CELL_AGEING,
    engine: Engine::Solutions(ageing::compute),
    entries: None,
    create: |_| study(&CELL_AGEING),
    loads: &[],
    group: GROUP,
    texts: texts::AGEING,
    help: help_cells::AGEING,
    icons: icons::AGEING,
};

fn failed(e: BatteryError) -> AnalysisError {
    match e {
        BatteryError::Stopped => AnalysisError::Stopped,
        BatteryError::NotSolved(why) => AnalysisError::Solve(why),
        e => AnalysisError::Condition(e.to_string()),
    }
}

fn why(text: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(text.into())
}

/// The settings of the study when it is one of `form`.
fn settings(job: &Job, form: &StudyForm) -> Result<Settings, AnalysisError> {
    let own = job.study.kind.form().filter(|f| f.of.id == form.id);
    const NONE: AnalysisError = AnalysisError::BadInput("the settings of the battery");
    Ok(own.ok_or(NONE)?.settings)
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
