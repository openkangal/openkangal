// SPDX-License-Identifier: AGPL-3.0-or-later
//! What loads the part (docs/design/analysis-options.md, "Loads").

use super::PointAxes;
use crate::analysis::forms::{Filled, LoadForm};
use crate::analysis::{FlowZone, Moving, Sees};
use serde::{Deserialize, Serialize};

/// What a load does.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Load {
    /// MPa; positive pushes into the part.
    Pressure(f64),
    /// The total force over all the faces, N, along the part's axes.
    DistributedForce([f64; 3]),
    /// The total force square to the faces, N, as an even pressure over all
    /// of them; positive pushes into the part.
    NormalForce(f64),
    /// A force (N) and a moment (N·m) that act at a point of space, mm;
    /// without one at the middle of the faces.
    Remote {
        force: [f64; 3],
        moment: [f64; 3],
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<[f64; 3]>,
        /// The directions of both.
        #[serde(default, skip_serializing_if = "PointAxes::is_part")]
        axes: PointAxes,
        /// With large displacements both turn along with the faces.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        follows: bool,
    },
    /// The force of a pin or a shaft on one side of a cylinder, N, square to
    /// its axis.
    Bearing([f64; 3]),
    /// The pressure of a liquid at rest, `density` in kg/m³, whose surface
    /// is `level` mm from the origin along `up`.
    Liquid {
        density: f64,
        level: f64,
        up: [f64; 3],
    },
    /// The body's own weight or any even acceleration: the pull on it, m/s².
    /// On no face.
    Acceleration([f64; 3]),
    /// The body turns about a line, `speed` in turns per minute, and gains
    /// `spin_up` rad/s²; the line is the axis of the face it stands on, or
    /// without one the line given.
    Rotation {
        speed: f64,
        spin_up: f64,
        point: [f64; 3],
        direction: [f64; 3],
    },
    /// The whole body is so many K warmer than when it was free of stress.
    /// On no face.
    Temperature(f64),
    /// The faces have this temperature, °C.
    FixedTemperature(f64),
    /// The heat that goes in through all the faces together, W; negative
    /// comes out.
    HeatFlow(f64),
    /// The same for each area, W/m².
    HeatFlux(f64),
    /// A gas or liquid at `around` °C passes by; `film` in W/(m²·K).
    Convection {
        film: f64,
        around: f64,
        /// Is its table over time that of the film and not of `around`?
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        film_over_time: bool,
    },
    /// Air at rest at `around` °C, moved only by the warmth of the faces;
    /// the film follows from their shape. `up` is away from the ground.
    StillAir { around: f64, up: [f64; 3] },
    /// The faces see surroundings at `around` °C, or each other;
    /// `emissivity` 0 to 1.
    Radiation {
        emissivity: f64,
        around: f64,
        #[serde(default, skip_serializing_if = "Sees::is_usual")]
        sees: Sees,
    },
    /// Heat made inside the bodies its faces are on, or without faces in
    /// all of them, W together.
    HeatSource(f64),
    /// Heat made where its faces rub on those of another body, W together.
    FrictionHeat(f64),
    /// Flat faces where the model was cut along a plane of symmetry: faces
    /// that see each other are mirrored there. No heat passes them.
    HeatSymmetry,
    /// A spot of heat that runs over the faces.
    MovingHeat(Moving),
    /// The faces have this voltage, V.
    Voltage(f64),
    /// A current into the part through all the faces together, A; with
    /// `one_voltage` they have one voltage, as under a cable shoe, else it
    /// is even over their area.
    Current { amps: f64, one_voltage: bool },
    /// Fluid enters through the holes of these flat faces, or the passages
    /// these walls belong to: all together so much, at a temperature, °C.
    Inlet {
        amount: Amount,
        temperature: f64,
        /// The part of it that is the substance the flow carries, 0 to 1.
        #[serde(default)]
        share: f64,
        /// How far its speed wavers, as a part of it; absent: as usual, 5 % with
        /// eddies of ten times the own viscosity.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        stir: Option<f64>,
        /// It turns about the middle of each opening: so steeply its way stands to the
        /// way in, degrees, by the right hand about the way in.
        #[serde(default, skip_serializing_if = "is_nothing")]
        swirl: f64,
    },
    /// They open into still surroundings of this pressure, Pa over that around;
    /// what comes in has this temperature, °C.
    OpenEnd {
        pressure: f64,
        temperature: f64,
        #[serde(default)]
        share: f64,
        /// A grille there takes so many times the dynamic pressure.
        #[serde(default, skip_serializing_if = "is_nothing")]
        loss: f64,
        /// The pressure is this on average only: behind a bend, or with swirl.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        even: bool,
    },
    /// The walls slide along themselves, m/s, or turn about their axis, turns
    /// per minute; the grains of their roughness are so high, mm.
    MovingWall {
        slides: [f64; 3],
        turns: f64,
        roughness: f64,
        /// They are no walls for the flow but the plane it is mirrored at.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        slips: bool,
    },
    /// The bodies of these faces are no walls but mark a part of the room.
    Zone(FlowZone),
    /// A load only described kinds of study have (`forms/`).
    Form(Filled<LoadForm>),
}

fn is_nothing(v: &f64) -> bool {
    *v == 0.0
}

/// How much enters; a negative amount leaves.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum Amount {
    /// The mean speed, m/s.
    Speed(f64),
    /// l/min.
    Volume(f64),
    /// kg/s.
    Mass(f64),
}

impl Load {
    /// Steeper than this it would hardly go in, degrees.
    pub const MOST_SWIRL: f64 = 75.0;
    /// It cannot waver by more than so much of its speed.
    pub const MOST_STIR: f64 = 0.5;
}

impl Amount {
    pub const KEYS: &'static [&'static str] =
        &["ana_amount_speed", "ana_amount_volume", "ana_amount_mass"];

    pub fn index(self) -> usize {
        match self {
            Amount::Speed(_) => 0,
            Amount::Volume(_) => 1,
            Amount::Mass(_) => 2,
        }
    }

    pub fn of_index(i: usize, value: f64) -> Amount {
        match i {
            0 => Amount::Speed(value),
            1 => Amount::Volume(value),
            _ => Amount::Mass(value),
        }
    }

    pub fn value(self) -> f64 {
        let (Amount::Speed(v) | Amount::Volume(v) | Amount::Mass(v)) = self;
        v
    }
}

/// The faces a load needs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FacesNeeded {
    Some,
    /// One cylinder or cone gives an axis; without it the values do.
    Axis,
    /// Faces only say which bodies are meant; none: all.
    Bodies,
    None,
}

impl Load {
    /// The pull of the earth, m/s².
    pub const GRAVITY: f64 = 9.80665;
}
