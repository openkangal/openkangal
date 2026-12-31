// SPDX-License-Identifier: AGPL-3.0-or-later
//! What comes out: temperatures, heat through every face condition and
//! contact, and how well they balance. Design: `docs/design/heat.md`.

use crate::quality::HeatQuality;
use kangal_field::FieldSeries;

/// How the heat goes at one moment, mW. Without storage and rounding the
/// conditions and sources together give zero.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Flows {
    /// Into the bodies through each condition, in their order.
    pub conditions: Vec<f64>,
    /// Made by each source.
    pub sources: Vec<f64>,
    pub contacts: Vec<ContactFlow>,
    /// Along each rod from its first end to its second.
    pub rods: Vec<f64>,
    /// In the order of the enclosures of the model.
    pub enclosures: Vec<EnclosureFlow>,
    /// Made by an electric current.
    pub current: f64,
    /// What the bodies take up by growing warmer.
    pub stored: f64,
    /// What rounding alone can leave of the sums above.
    pub rounding: f64,
}

impl Flows {
    /// All that goes in, all that goes out (both positive), and what is
    /// missing between them and the heat stored, as a part of the larger.
    pub fn balance(&self) -> Balance {
        let outside = self.enclosures.iter().map(|e| &e.surroundings);
        let parts = self.conditions.iter().chain(&self.sources).chain(outside);
        let parts = parts
            .chain(self.contacts.iter().map(|c| &c.made))
            .chain([&self.current]);
        Balance::of(parts, self.stored, self.rounding)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Balance {
    pub into: f64,
    pub out: f64,
    pub stored: f64,
    pub error: f64,
}

impl Balance {
    /// Of heat `parts` (positive: in) of which `stored` stays. What is
    /// missing within the `rounding` is no error.
    pub(crate) fn of<'a>(
        parts: impl Iterator<Item = &'a f64>,
        stored: f64,
        rounding: f64,
    ) -> Balance {
        let (mut into, mut out) = (0.0, 0.0);
        for q in parts {
            if *q > 0.0 {
                into += q;
            } else {
                out -= q;
            }
        }
        let size = into.max(out).max(stored.abs());
        let left = (into - out - stored).abs();
        Balance {
            into,
            out,
            stored,
            error: if left > rounding { left / size } else { 0.0 },
        }
    }
}

/// What a contact lets through.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ContactFlow {
    /// From the first faces to the second, mW.
    pub heat: f64,
    /// The common area, mm².
    pub area: f64,
    /// The mean temperature of the first faces there less that of the
    /// second, K.
    pub drop: f64,
    /// Made between them by friction, mW; half of it goes to each side.
    pub made: f64,
}

/// What passes in an enclosure.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EnclosureFlow {
    /// Into the bodies through each of its radiators, mW.
    pub faces: Vec<f64>,
    /// From the surroundings into the enclosure, mW. Without them the faces
    /// add to zero.
    pub surroundings: f64,
}

/// One state of the bodies.
#[derive(Clone, Debug)]
pub struct HeatState {
    /// K, at the nodes of each body.
    pub temperature: Vec<Vec<f64>>,
    /// mW/mm², at the nodes of each body: the mean of the elements there.
    pub flux: Vec<Vec<[f64; 3]>>,
    /// The temperatures of the two ends of each rod.
    pub rods: Vec<[f64; 2]>,
    pub flows: Flows,
    /// Of each switch the part that acts; of one that goes on and off the share
    /// of the time it is on.
    pub shares: Vec<f64>,
    /// The lowest and the highest temperature outside each coat, K.
    pub outside: Vec<[f64; 2]>,
    /// The temperature each stream leaves with, K, in the order of the
    /// conditions; `None` for the others.
    pub leaves: Vec<Option<f64>>,
    /// How many times the equations were solved.
    pub iterations: usize,
    pub quality: HeatQuality,
    pub notes: Vec<Note>,
}

/// What the user should know about a result.
#[derive(Clone, Debug, PartialEq)]
pub enum Note {
    /// Temperatures of a body left the range its material was given for; the
    /// value at the end of the range was used.
    OutsideMaterial {
        body: String,
        given: [f64; 2],
        reached: [f64; 2],
    },
    /// Natural convection was reckoned with a formula beyond the numbers it
    /// is given for.
    OutsideFormula {
        condition: String,
        /// Whose number: of Rayleigh or of Prandtl.
        number: &'static str,
        given: [f64; 2],
        reached: f64,
    },
    /// The mean temperature (K) of fluid and surface left the range the
    /// fluid is given for; the value at the end of the range was used.
    OutsideFluid {
        condition: String,
        given: [f64; 2],
        reached: [f64; 2],
    },
    /// Two conditions hold a common node at different temperatures; the
    /// later one counts there.
    TwoTemperatures { first: String, second: String },
    /// Only this part of the smaller side of a contact lies on the other.
    PartlyCovered { contact: String, part: f64 },
    /// The heat of a source was given for these temperatures only; beyond, the
    /// value at the end of them was used.
    OutsideTable {
        source: String,
        given: [f64; 2],
        reached: [f64; 2],
    },
    /// The steps could not become as small as the accuracy asked for.
    StepsAtLeast { time: f64 },
}

/// One computed step.
#[derive(Clone, Debug, PartialEq)]
pub struct StepSummary {
    pub time: f64,
    pub lowest: f64,
    pub highest: f64,
    pub flows: Flows,
    /// The error (K) estimated for this step; 0 for the start.
    pub error: f64,
}

/// A computation over time.
#[derive(Clone, Debug)]
pub struct HeatHistory {
    /// The temperatures (K) of each body at the stored times.
    pub temperature: Vec<FieldSeries>,
    /// Every computed step, the start included.
    pub steps: Vec<StepSummary>,
    /// The heat each condition brought in from the start to the end, mJ,
    /// then each source.
    pub conditions: Vec<f64>,
    pub sources: Vec<f64>,
    /// The heat that passed in each enclosure, mJ.
    pub enclosures: Vec<EnclosureFlow>,
    /// Made by an electric current, mJ.
    pub current: f64,
    /// Made in each contact by friction, mJ.
    pub rubbed: Vec<f64>,
    /// The heat the bodies took up, mJ.
    pub stored: f64,
    /// How each switch went.
    pub switches: Vec<Switched>,
    /// Why it ended before its time.
    pub ended: Option<Ended>,
    /// At the end, as of a [`HeatState`].
    pub outside: Vec<[f64; 2]>,
    pub leaves: Vec<Option<f64>>,
    /// Of the whole time: balance, error of the steps, and the mesh over
    /// the steps kept.
    pub quality: HeatQuality,
    pub notes: Vec<Note>,
}

/// How a switch went over time.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Switched {
    /// When it went on (`true`) or off, s; the first one is its state at the
    /// start. Empty for a rule that is no switch.
    pub times: Vec<(f64, bool)>,
    /// The time its loads acted, each moment by its part, s.
    pub acted: f64,
}

/// What ended a computation over time.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Ended {
    /// Nothing changes any more: `rest` K at most are still to come.
    Settled { time: f64, rest: f64 },
    /// The warmest place reached the temperature, K.
    Reached { time: f64, limit: f64 },
}
