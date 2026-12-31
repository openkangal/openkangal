// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fuel Cell (docs/design/gas-cells.md): what it asks for and gives is
//! `kangal_model::analysis::GAS_CELL`; it is computed by `kangal_battery::gas_cell`.

mod outcome;
mod window;

pub(super) use window::WINDOW;

use crate::analysis::{Settings, Study, Values};
use crate::analysis_fields::Fields;
use crate::engines::{BodyOf, Computed, Job, OnBodies, Outcome, Parts};
use kangal_analysis::{AnalysisError, Stage, Watch};
use kangal_battery::gas_cell::{along, Along, Fed, GasCell, Place, Slow};
use kangal_battery::BatteryError;

/// cm² in a mm², cm in a mm, Pa in a MPa, and a percent.
const CM2: f64 = 1e-2;
const CM: f64 = 0.1;
const MPA: f64 = 1e6;
const PERCENT: f64 = 0.01;

struct GasCellEngine;

struct Found {
    gives: bool,
    cell: GasCell,
    place: Place,
    cells: f64,
    /// A, and A/cm².
    current: f64,
    density: f64,
    fed: Fed,
    along: Option<Along>,
    /// The part of the current that makes hydrogen.
    makes: f64,
}

fn why(e: BatteryError) -> AnalysisError {
    match e {
        BatteryError::Stopped => AnalysisError::Stopped,
        e => AnalysisError::Condition(e.to_string()),
    }
}

fn found(s: &Settings) -> Result<Found, AnalysisError> {
    let gives = s.chosen("works") == "cell";
    let rest = s.get("rest");
    if !gives && rest <= 0.0 {
        return Err(AnalysisError::Condition(
            "type the current at rest of your electrolyser: there is no usual one".to_owned(),
        ));
    }
    let cell = GasCell {
        slow: match gives {
            true => Slow::Platinum(s.get("platinum")),
            false => Slow::Typed([rest, s.get("helps")]),
        },
        membrane: CM * s.get("membrane"),
        contact: s.get("contact"),
        most: (gives && s.is_on("limited")).then(|| s.get("most")),
    };
    // Water lies on the membrane of an electrolyser, and the gases it makes are pure.
    let place = Place {
        temperature: s.get("temperature"),
        pressures: ["hydrogen_side", "oxygen_side"].map(|id| MPA * s.get(id)),
        oxygen: if gives {
            PERCENT * s.get("oxygen")
        } else {
            1.0
        },
        moist: if gives { PERCENT * s.get("moist") } else { 1.0 },
    };
    cell.check().map_err(why)?;
    place.check().map_err(why)?;
    let current = s.get("current");
    let density = current / (CM2 * s.get("area"));
    let fed = Fed {
        hydrogen: s.get("much_hydrogen"),
        air: s.get("much_air"),
    };
    let asked = gives && s.is_on("along");
    let along = asked.then(|| along(&cell, &place, fed, density));
    Ok(Found {
        gives,
        cell,
        place,
        cells: s.count("cells") as f64,
        current,
        density,
        fed,
        along: along.transpose().map_err(why)?,
        makes: PERCENT * s.get("makes"),
    })
}

impl OnBodies for GasCellEngine {
    fn stages(&self, _study: &Study) -> usize {
        1
    }

    fn compute(&self, job: &Job, _bodies: &[BodyOf], watch: &mut Watch) -> Outcome {
        let form = job.study.kind.form();
        let form = form.ok_or(AnalysisError::BadInput("the settings of the cell"))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        Ok(Computed {
            values: Values::Form(found(&form.settings)?.values()?),
            fields: Fields::default(),
            elements: 0,
            meshes: Vec::new(),
            parts: Parts::default(),
        })
    }
}
