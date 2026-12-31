// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a heat computation is made of, on the faces of solids
//! (docs/design/heat.md).

use crate::structure::BodyFace;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_heat::{
    Amount, Coefficient, FaceAction, Friction, HeatMaterial, Layer, Mirror, Pass, Rule, Strength,
};

/// A body at its place in the assembly.
#[derive(Clone, Debug)]
pub struct HeatPart<'a> {
    /// What it is called in messages.
    pub name: String,
    pub solid: &'a Solid,
    pub material: HeatMaterial,
}

/// What acts on faces, which may belong to several bodies. A face without a
/// condition lets no heat through.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatCondition {
    pub name: String,
    pub faces: Vec<BodyFace>,
    pub action: FaceAction,
}

/// Heat made inside bodies; none listed: all of them.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatSource {
    pub name: String,
    pub bodies: Vec<usize>,
    pub strength: Strength,
}

/// Two groups of faces that pass heat to each other.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatContact {
    pub name: String,
    pub first: Vec<BodyFace>,
    pub second: Vec<BodyFace>,
    pub pass: Pass,
    /// Parts of the faces further apart than this exchange nothing, mm;
    /// `None`: in proportion to the elements.
    pub reach: Option<f64>,
}

/// A bolt that stands for its solid and conducts along itself.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatBolt {
    pub name: String,
    /// Under the head, and under the nut or in the threaded hole.
    pub ends: [Vec<BodyFace>; 2],
    /// Where it starts and ends.
    pub axis: [DVec3; 2],
    pub diameter: f64,
    /// How far from the axis head and nut lie on their faces, mm; 0: 0.8
    /// times the diameter. As for [`crate::structure::Bolt`].
    pub bearing: [f64; 2],
    /// mW/(mm·K).
    pub conductivity: f64,
    /// mJ/(mm³·K); 0 when it stores nothing.
    pub capacity: f64,
}

/// Faces that radiate to each other; all other faces of the bodies stand in
/// the way. See [`kangal_heat::Enclosure`].
#[derive(Clone, Debug, PartialEq)]
pub struct HeatEnclosure {
    pub name: String,
    /// Faces with their emissivity, above 0 up to 1.
    pub faces: Vec<(Vec<BodyFace>, Coefficient)>,
    /// What is seen past the faces, K; `None`: the space is closed.
    pub surroundings: Option<Amount>,
    pub mirrors: Vec<Mirror>,
}

/// Thin layers on faces, the first one on the body.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatCoat {
    pub name: String,
    pub faces: Vec<BodyFace>,
    pub layers: Vec<Layer>,
    /// The numbers of the conditions that act on their outside.
    pub conditions: Vec<usize>,
}

/// Where a temperature is felt.
#[derive(Clone, Debug, PartialEq)]
pub enum HeatSensor {
    /// The mean over faces.
    Mean(Vec<BodyFace>),
    /// A place, mm; the body it lies in is found.
    Point(DVec3),
    /// The warmest place of these bodies; none listed: of all.
    Highest(Vec<usize>),
}

/// What lets conditions and sources act in part, by the temperature felt.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatSwitch {
    pub name: String,
    pub feels: HeatSensor,
    pub rule: Rule,
    pub conditions: Vec<usize>,
    pub sources: Vec<usize>,
}

/// Bodies and all that carries heat to, from and between them.
#[derive(Clone, Debug, Default)]
pub struct HeatStructure<'a> {
    pub bodies: Vec<HeatPart<'a>>,
    pub conditions: Vec<HeatCondition>,
    pub sources: Vec<HeatSource>,
    pub contacts: Vec<HeatContact>,
    pub bolts: Vec<HeatBolt>,
    pub enclosures: Vec<HeatEnclosure>,
    /// Heat of faces that rub on each other in one of the contacts.
    pub frictions: Vec<Friction>,
    pub coats: Vec<HeatCoat>,
    pub switches: Vec<HeatSwitch>,
}
