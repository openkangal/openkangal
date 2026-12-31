// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the document asks of the liquid and its vapour, as a case of `kangal_analysis::flow`.

use crate::analysis::Settings;
use crate::engines::{faces, more_of, passes, BodyOf, Job, Sizes};
use crate::forms::particles::{refuse, PA};
use kangal_analysis::flow::{
    Bubbles, Cells, End, FlowCase, Fluid, FluidPlace, Matter, Passes, Runs, Stirred, Vapour, Warmth,
};
use kangal_analysis::AnalysisError;
use kangal_matdata::water_vapour_pressure;

/// mPa·s to Pa·s.
const MILLI: f64 = 1e-3;
/// Gas constant of steam, J/(kg·K).
const STEAM: f64 = 461.52;

pub(super) struct Asked<'a> {
    pub case: FlowCase<'a>,
    pub vapour: Vapour,
    /// Pa, absolute: that around, and that of the vapour.
    pub around: f64,
    pub boils: f64,
    /// The names of the ends, in the order of the case.
    pub ends: Vec<String>,
}

/// The liquid, and of its vapour the density, the viscosity and the pressure, Pa absolute.
fn liquid(s: &Settings, around: f64) -> Result<(Fluid, [f64; 3]), AnalysisError> {
    if s.chosen("liquid") == "own" {
        let fluid = Fluid {
            density: s.get("density"),
            viscosity: s.get("viscosity") * MILLI,
            ..Fluid::WATER
        };
        let vapour = [
            s.get("vapour_density"),
            s.get("vapour_viscosity") * MILLI,
            s.get("boils") * PA,
        ];
        return Ok((fluid, vapour));
    }
    let kelvin = s.get("temperature");
    let Some(boils) = water_vapour_pressure(kelvin) else {
        return refuse("there is no liquid water at this temperature");
    };
    let known = kangal_matdata::builtin::find("Water");
    let known = known.ok_or(AnalysisError::BadInput("the fluid"))?;
    let state = known
        .fluid_at(kelvin, around.max(boils))
        .map_err(|e| AnalysisError::Condition(format!("water at {kelvin:.1} K: {e}")))?;
    let fluid = Fluid {
        density: state.density,
        viscosity: state.viscosity,
        ..Fluid::WATER
    };
    // Saturated steam as an ideal gas; its viscosity follows the temperature nearly evenly.
    let steam = [boils / (STEAM * kelvin), 9.7e-6 * kelvin / 293.15, boils];
    Ok((fluid, steam))
}

pub(super) fn of<'a>(job: &Job, bodies: &[BodyOf<'a>]) -> Result<Asked<'a>, AnalysisError> {
    const NO_FORM: AnalysisError = AnalysisError::BadInput("the kind of study");
    let s = job.study.kind.form().ok_or(NO_FORM)?.settings;
    let around = s.get("around") * PA;
    let (fluid, [density, viscosity, boils]) = liquid(&s, around)?;
    let (mut ends, mut names) = (Vec::new(), Vec::new());
    for l in &job.study.loads {
        let Some((passes, temperature, _)) = passes(&l.what) else {
            continue;
        };
        if matches!(passes, Passes::Open(p) if p + around < 0.0) {
            return refuse(format!(
                "{}: its pressure is below that of empty space: look at the pressure around",
                l.name
            ));
        }
        ends.push(End {
            faces: faces(bodies, &job.a.with_groups(&l.supports, &l.groups)),
            passes,
            temperature,
            share: 0.0,
            gases: [0.0; 3],
            more: more_of(&l.what),
        });
        names.push(l.name.clone());
    }
    let size = s.get("cell_size");
    let bore = s.get("bore");
    let sizes = Sizes::of(job, bodies);
    let case = FlowCase {
        bodies: bodies.iter().map(|b| &b.solid.solid).collect(),
        fluid,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place: FluidPlace::Inside,
        ends,
        walls: Vec::new(),
        turbulence: match s.chosen("turbulent") {
            "never" => Stirred::Never,
            "always" => Stirred::Always,
            _ => Stirred::Told,
        },
        warmth: Warmth::None,
        cells: Cells {
            size: (size > 0.0).then_some(size),
            finer: match s.chosen("cells") {
                "coarse" => 0.6,
                "fine" => 1.6,
                _ => 1.0,
            },
            at_walls: s.count("at_walls") as u32,
            on_faces: sizes.on_faces,
            within: sizes.within,
            ..Cells::default()
        },
        rounds: 1,
        runs: Runs::default(),
        zones: Vec::new(),
        time: None,
        carried: None,
        air: Default::default(),
        grains: None,
        ice: None,
    };
    Ok(Asked {
        case,
        vapour: Vapour {
            density,
            viscosity,
            boils: boils - around,
            bubbles: Bubbles {
                count: 10f64.powf(s.get("bubbles")),
                size: s.get("bubble_size") * 1e-6,
            },
            bore: (bore > 0.0).then_some(bore),
            compared: s.is_on("compared"),
        },
        around,
        boils,
        ends: names,
    })
}
