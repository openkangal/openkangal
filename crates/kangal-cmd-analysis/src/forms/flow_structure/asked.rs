// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of a Flow and Structure study in the units of the engine.

use crate::analysis::{Amount, Load, Settings};
use crate::engines::more_of;
use glam::DVec3;
use kangal_analysis::flow::{
    Cells, End, FlowCase, Fluid, FluidPlace, Ground, Matter, Passes, Runs, Stirred, Stream, Warmth,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::AnalysisError;
use kangal_kernel::brep::Solid;

/// l/min to m³/s.
pub(super) const LITRES: f64 = 1.0 / 60_000.0;
/// mm/s to m/s.
const MM: f64 = 1e-3;

fn fluid(s: &Settings) -> Fluid {
    match s.chosen("fluid") {
        "water" => Fluid::WATER,
        "air" => Fluid::AIR,
        _ => Fluid {
            density: s.get("density"),
            // mPa s.
            viscosity: 1e-3 * s.get("viscosity"),
            ..Fluid::WATER
        },
    }
}

/// The axis (0 to 2) and whether it is against it.
fn toward(name: &str) -> Option<(usize, bool)> {
    let (axis, against) = match name.strip_prefix("neg_") {
        Some(axis) => (axis, true),
        None => (name, false),
    };
    let axis = ["x", "y", "z"].iter().position(|a| *a == axis)?;
    Some((axis, against))
}

fn stream(s: &Settings) -> Result<Stream, AnalysisError> {
    let (axis, against) =
        toward(s.chosen("toward")).ok_or(AnalysisError::BadInput("the stream"))?;
    let way = DVec3::AXES[axis] * if against { -1.0 } else { 1.0 };
    let ground = toward(s.chosen("ground")).map(|(axis, against)| Ground {
        side: 2 * axis as u8 + u8::from(!against),
        moves: false,
    });
    Ok(Stream {
        velocity: way * s.get("speed") * MM,
        temperature: 20.0,
        ground,
        mirror: None,
    })
}

/// Where a load lets fluid pass; `None`: it does not.
pub(super) fn end(load: &Load, faces: Vec<BodyFace>) -> Option<End> {
    let (passes, temperature, share) = match *load {
        Load::Inlet {
            amount,
            temperature,
            share,
            ..
        } => {
            let passes = match amount {
                Amount::Speed(v) => Passes::Speed(v),
                Amount::Volume(v) => Passes::Volume(v * LITRES),
                Amount::Mass(m) => Passes::Mass(m),
            };
            (passes, temperature, share)
        }
        Load::OpenEnd {
            pressure,
            temperature,
            share,
            ..
        } => (Passes::Open(pressure), temperature, share),
        _ => return None,
    };
    Some(End {
        faces,
        passes,
        temperature,
        share,
        gases: [0.0; 3],
        more: more_of(load),
    })
}

pub(super) fn case<'a>(
    s: &Settings,
    bodies: Vec<&'a Solid>,
    ends: Vec<End>,
) -> Result<FlowCase<'a>, AnalysisError> {
    let size = s.get("cell_size");
    Ok(FlowCase {
        bodies,
        fluid: fluid(s),
        matter: Matter::default(),
        gas: None,
        fire: None,
        place: match s.chosen("place") {
            "around" => FluidPlace::Around(stream(s)?),
            _ => FluidPlace::Inside,
        },
        ends,
        walls: Vec::new(),
        turbulence: match s.chosen("swirls") {
            "laminar" => Stirred::Never,
            "turbulent" => Stirred::Always,
            _ => Stirred::Told,
        },
        warmth: Warmth::None,
        cells: Cells {
            size: (size > 0.0).then_some(size),
            finer: match s.chosen("cells") {
                "coarse" => 0.7,
                "fine" => 1.4,
                _ => 1.0,
            },
            at_walls: s.count("at_walls") as u32,
            ..Cells::default()
        },
        rounds: s.count("flow_rounds"),
        runs: Runs::default(),
        zones: Vec::new(),
        time: None,
        carried: None,
        air: Default::default(),
        grains: None,
        ice: None,
    })
}
