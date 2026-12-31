// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is computed: bodies with their materials, what acts on their faces,
//! heat made inside them, and what lets heat pass from one to the next.
//! Design: `docs/design/heat.md`.

use crate::by_place::PlaceField;
use crate::coat::Coat;
use crate::curve::{Amount, Coefficient, Curve};
use crate::element::Element;
use crate::natural::{Fluid, Surface};
use crate::pressed::Pressed;
use crate::radiation::Enclosure;
use crate::spot::Spot;
use crate::stream::Stream;
use crate::switch::Switch;
use crate::vec3::{add, cross, dot, norm, sub, V3};
use kangal_field::tet::Tet;
use kangal_field::{Bary, ElementType, Mesh};
use std::borrow::Cow;
use std::fmt;
use std::sync::Arc;

/// How well a body conducts, mW/(mm·K) (the same number as in W/(m·K)).
#[derive(Clone, Debug, PartialEq)]
pub enum Conductivity {
    Same(Curve),
    /// Along three unit vectors square to each other.
    Along {
        axes: [[f64; 3]; 3],
        values: [Curve; 3],
    },
    /// Along three directions that turn round a line, as those of a winding.
    Round {
        point: [f64; 3],
        /// Of the line, any length.
        direction: [f64; 3],
        /// Each of the three by its parts outwards, round and along the line.
        turn: [[f64; 3]; 3],
        values: [Curve; 3],
    },
}

/// The outward, round and along directions of the line at `at`; on the line
/// any that fit.
fn round_it(point: V3, direction: V3, at: V3) -> [V3; 3] {
    let unit = |v: V3| v.map(|x| x / norm(v));
    let along = unit(direction);
    let arm = sub(at, point);
    let mut out = arm;
    add(&mut out, -dot(arm, along), along);
    if norm(out) <= 1e-12 * norm(arm).max(f64::MIN_POSITIVE) {
        // The axis of the part the line leans to least.
        let least = (0..3).min_by(|a, b| along[*a].abs().total_cmp(&along[*b].abs()));
        out = [0.0; 3];
        out[least.unwrap_or(0)] = 1.0;
        let over = dot(out, along);
        add(&mut out, -over, along);
    }
    let out = unit(out);
    [out, cross(along, out), along]
}

impl Conductivity {
    pub(crate) fn curves(&self) -> &[Curve] {
        match self {
            Conductivity::Same(c) => std::slice::from_ref(c),
            Conductivity::Along { values, .. } | Conductivity::Round { values, .. } => values,
        }
    }

    pub(crate) fn is_constant(&self) -> bool {
        self.curves().iter().all(Curve::is_constant)
    }

    /// Is it the same matrix at every place of one temperature?
    pub(crate) fn is_straight(&self) -> bool {
        !matches!(self, Conductivity::Round { .. })
    }

    /// The integration points of the heat conducted in `tet`. Where it follows
    /// the temperature or the place the few points of a straight element are
    /// not enough: the heat would jump as soon as a middle node leaves the
    /// middle, and its change with the shape would be off.
    pub(crate) fn rule(&self, tet: &Tet) -> &'static [(Bary, f64)] {
        let same = self.is_constant() && self.is_straight();
        match tet.ty {
            ElementType::Tet10 if !same => tet.product_rule(),
            _ => tet.conduction_rule(),
        }
    }

    /// The same for an element of any shape; the others take all their points
    /// anyway.
    pub(crate) fn rule_of(&self, element: &Element) -> &'static [(Bary, f64)] {
        match element {
            Element::Tet(tet) => self.rule(tet),
            _ => element.conduction_rule(),
        }
    }

    /// Its three directions at the place `at`; `None`: it has none.
    pub(crate) fn axes(&self, at: V3) -> Option<[V3; 3]> {
        match self {
            Conductivity::Same(_) => None,
            Conductivity::Along { axes, .. } => Some(*axes),
            Conductivity::Round {
                point,
                direction,
                turn,
                ..
            } => {
                let base = round_it(*point, *direction, at);
                Some(turn.map(|parts| {
                    let mut out = [0.0; 3];
                    (parts.iter().zip(base)).for_each(|(p, b)| add(&mut out, *p, b));
                    out
                }))
            }
        }
    }

    /// The matrix that turns a temperature gradient into (minus) the flux, at
    /// the place `at`.
    pub fn tensor(&self, t: f64, at: V3) -> [[f64; 3]; 3] {
        let mut out = [[0.0; 3]; 3];
        match self {
            Conductivity::Same(c) => {
                let k = c.at(t);
                (0..3).for_each(|i| out[i][i] = k);
            }
            Conductivity::Along { values, .. } | Conductivity::Round { values, .. } => {
                for (axis, value) in self.axes(at).iter().flatten().zip(values) {
                    let k = value.at(t);
                    for (row, a) in out.iter_mut().zip(axis) {
                        for (entry, b) in row.iter_mut().zip(axis) {
                            *entry += k * a * b;
                        }
                    }
                }
            }
        }
        out
    }
}

/// The material of a body.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatMaterial {
    pub conductivity: Conductivity,
    /// The heat that warms 1 mm³ by 1 K, mJ/(mm³·K): density times specific
    /// heat. Only a computation over time needs it.
    pub capacity: Option<Curve>,
}

impl HeatMaterial {
    /// The same in every direction and at every temperature.
    pub fn new(conductivity: f64) -> HeatMaterial {
        HeatMaterial {
            conductivity: Conductivity::Same(conductivity.into()),
            capacity: None,
        }
    }

    pub fn with_capacity(mut self, capacity: impl Into<Curve>) -> HeatMaterial {
        self.capacity = Some(capacity.into());
        self
    }

    /// With the heat of melting on top of the capacity, which must be known.
    /// The same heat comes back on freezing. `None` when the capacity is not
    /// there or the values cannot be.
    pub fn with_melting(mut self, melting: Melting) -> Option<HeatMaterial> {
        let Melting { begins, ends, heat } = melting;
        let good = begins > 0.0 && ends > begins && ends.is_finite() && heat >= 0.0;
        if !(good && heat.is_finite()) {
            return None;
        }
        let capacity = self.capacity?;
        self.capacity = Some(capacity.raised(begins, ends, heat / (ends - begins)));
        Some(self)
    }
}

/// Melting between two temperatures, K. A pure substance melts at one; give
/// it a width of about a degree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Melting {
    pub begins: f64,
    pub ends: f64,
    /// The latent heat of 1 mm³, mJ: density times that of the mass.
    pub heat: f64,
}

/// A meshed body; its elements count over all blocks of the mesh.
#[derive(Clone, Debug)]
pub struct HeatBody<'a> {
    /// What it is called in messages.
    pub name: String,
    pub mesh: Cow<'a, Mesh>,
    pub material: HeatMaterial,
}

/// A side set of the mesh of one body.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Face {
    pub body: usize,
    pub set: String,
}

impl Face {
    pub fn new(body: usize, set: impl Into<String>) -> Face {
        Face {
            body,
            set: set.into(),
        }
    }
}

/// What acts on a face. Heat is positive into the body, temperatures are in
/// K.
#[derive(Clone, Debug, PartialEq)]
pub enum FaceAction {
    /// The faces have this temperature.
    Temperature(Amount),
    /// At each place this temperature, K, and as much warmer everywhere.
    TemperatureBy(PlaceField, Amount),
    /// The heat through all the faces together, mW, even over their area.
    Flow(Amount),
    /// mW/mm².
    Flux(Amount),
    /// At each place this heat, mW/mm², so many times.
    FluxBy(PlaceField, Amount),
    /// A liquid or gas at the temperature `around`; `film` in mW/(mm²·K).
    Convection { film: Coefficient, around: Amount },
    /// The same at several times, which rise; between them the film and the
    /// heat it brings to a cold wall change evenly.
    ConvectionOver(Vec<(f64, FilmField)>),
    /// A fluid at rest far away at the temperature `around`: the film
    /// follows from the shape of the surface and its own temperature.
    NaturalConvection {
        surface: Surface,
        fluid: Fluid,
        around: Amount,
    },
    /// A spot of heat that moves.
    Spot(Spot),
    /// Convection that differs from place to place, as a flow gives it.
    ConvectionBy(FilmField),
    /// A fluid that grows warmer on its way along the faces.
    Stream(Stream),
    /// Exchange with large surroundings at the temperature `around`;
    /// `emissivity` from 0 to 1.
    Radiation {
        emissivity: Coefficient,
        around: Amount,
    },
}

impl FaceAction {
    /// Does it say how warm the faces are?
    pub(crate) fn holds(&self) -> bool {
        matches!(
            self,
            FaceAction::Temperature(_) | FaceAction::TemperatureBy(..)
        )
    }

    /// Does the heat follow the temperature of the surface?
    pub(crate) fn has_film(&self) -> bool {
        match self {
            FaceAction::Temperature(_)
            | FaceAction::TemperatureBy(..)
            | FaceAction::Flow(_)
            | FaceAction::Flux(_)
            | FaceAction::FluxBy(..)
            | FaceAction::Spot(_) => false,
            FaceAction::Convection { .. }
            | FaceAction::ConvectionBy(_)
            | FaceAction::ConvectionOver(_)
            | FaceAction::Stream(_)
            | FaceAction::NaturalConvection { .. }
            | FaceAction::Radiation { .. } => true,
        }
    }
}

type FilmAt = dyn Fn(usize, [f64; 3]) -> Result<[f64; 2], String> + Send + Sync;

/// A film coefficient, mW/(mm²·K), and the temperature of the fluid, K, at
/// every place of the faces of a condition. It is read once at every
/// integration point.
#[derive(Clone)]
pub struct FilmField(Arc<FilmAt>);

impl FilmField {
    /// `at` gets the number of the face in the list of the condition and a
    /// place on it; `None` where nothing is known, which is refused.
    pub fn new(
        at: impl Fn(usize, [f64; 3]) -> Option<[f64; 2]> + Send + Sync + 'static,
    ) -> FilmField {
        FilmField(Arc::new(move |face, place| {
            at(face, place).ok_or_else(String::new)
        }))
    }

    /// The same with words where there is none.
    pub fn or_why(
        at: impl Fn(usize, [f64; 3]) -> Result<[f64; 2], String> + Send + Sync + 'static,
    ) -> FilmField {
        FilmField(Arc::new(at))
    }

    pub fn at(&self, face: usize, place: [f64; 3]) -> Option<[f64; 2]> {
        self.told(face, place).ok()
    }

    /// The same, or why there is none; empty when that is not known.
    pub(crate) fn told(&self, face: usize, place: [f64; 3]) -> Result<[f64; 2], String> {
        (self.0)(face, place)
    }
}

impl fmt::Debug for FilmField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("FilmField")
    }
}

impl PartialEq for FilmField {
    /// Two fields are equal when they are the same one.
    fn eq(&self, other: &FilmField) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Condition {
    pub name: String,
    pub faces: Vec<Face>,
    pub action: FaceAction,
}

/// Heat made inside bodies.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatSource {
    pub name: String,
    pub bodies: Vec<usize>,
    pub strength: Strength,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Strength {
    /// mW/mm³.
    PerVolume(Amount),
    /// mW in all the bodies together, even over their volume.
    Total(Amount),
    /// mW at the nodes of each of the bodies, in their order: heat that is
    /// not even, as another computation gives it. The same all the time.
    AtNodes(Vec<Vec<f64>>),
    /// mW all the bodies would make together if they were everywhere at this
    /// temperature, K; each place makes its part by its own.
    ByTemperature(Curve),
}

/// How heat passes between two faces.
#[derive(Clone, Debug, PartialEq)]
pub enum Pass {
    /// Both faces have the same temperature.
    Perfect,
    /// mW/(mm²·K).
    Conductance(f64),
    /// Through a gap filled with something at rest of this conductivity
    /// (for air [`Curve::air`]). The gap is that of the faces as they lie,
    /// or `width` everywhere; `added` stands for their roughness, mm.
    /// Without either, faces that lie on each other are refused.
    Gap {
        filling: Curve,
        width: Option<f64>,
        added: f64,
    },
    /// Two faces close together that radiate to each other, as wide plates
    /// do, with a gas at rest between them or nothing.
    Radiating {
        /// Above 0, up to 1, of the first and the second faces.
        emissivity: [Curve; 2],
        filling: Option<Curve>,
        /// As for a gap; it matters only when something fills it.
        width: Option<f64>,
    },
    /// Bare metal pressed on bare metal, wherever the faces lie on each other.
    Pressed(Pressed),
}

/// Two groups of faces that lie on each other or close together. Their
/// meshes need not match.
#[derive(Clone, Debug, PartialEq)]
pub struct HeatContact {
    pub name: String,
    pub first: Vec<Face>,
    pub second: Vec<Face>,
    pub pass: Pass,
    /// Parts of the faces further apart than this exchange nothing, mm;
    /// `None`: a quarter of the size of the elements there.
    pub reach: Option<f64>,
}

/// Heat made where two faces rub on each other.
#[derive(Clone, Debug, PartialEq)]
pub struct Friction {
    pub name: String,
    /// The number of the contact in [`HeatModel::contacts`], which says how
    /// heat passes from one face to the other. The heat is made in the
    /// middle of its resistance.
    pub contact: usize,
    pub heat: Rubbing,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Rubbing {
    /// Coefficient of friction times pressure times speed, mW/mm².
    PerArea(Amount),
    /// mW, even over the common area.
    Total(Amount),
}

/// A bolt, pin or wire that stands for its solid: it conducts along itself
/// between two groups of faces and exchanges nothing on its way.
#[derive(Clone, Debug, PartialEq)]
pub struct Rod {
    pub name: String,
    pub ends: [RodEnd; 2],
    pub conductivity: f64,
    /// Its section, mm², and its length, mm.
    pub section: f64,
    pub length: f64,
    /// mJ/(mm³·K); zero when it stores nothing.
    pub capacity: f64,
}

/// Where a rod holds on to a body.
#[derive(Clone, Debug, PartialEq)]
pub struct RodEnd {
    pub faces: Vec<Face>,
    /// Only the part of the faces inside this cylinder; `None`: all.
    pub zone: Option<Zone>,
    /// Between the faces and the end of the rod, mW/(mm²·K).
    pub conductance: f64,
}

/// A cylinder about an axis.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Zone {
    pub point: [f64; 3],
    /// Of length one.
    pub axis: [f64; 3],
    pub radius: f64,
    /// How far along the axis to either side of `point`.
    pub reach: f64,
}

/// Bodies and all that carries heat to, from and between them.
#[derive(Clone, Debug, Default)]
pub struct HeatModel<'a> {
    pub bodies: Vec<HeatBody<'a>>,
    pub conditions: Vec<Condition>,
    pub sources: Vec<HeatSource>,
    pub contacts: Vec<HeatContact>,
    pub rods: Vec<Rod>,
    pub frictions: Vec<Friction>,
    /// Spaces whose faces radiate to each other.
    pub enclosures: Vec<Enclosure>,
    /// Thin layers on faces.
    pub coats: Vec<Coat>,
    /// What lets conditions and sources act in part.
    pub switches: Vec<Switch>,
}
