// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the bodies of an analysis hold on to each other
//! (docs/design/analysis-bodies.md): faces that touch, bolts that stand for
//! their solids, welds, glue, joints of a mechanism, springs. Faces are kept by their persistent names, so a
//! connection follows its parts. Units: mm, N, MPa; turning stiffness in
//! N·m/rad.

use super::bodies::{is_yes, yes};
use super::fastener_values::{
    BreakValues, GlueValues, Motion, MotionValues, StrutValues, Tightened, WeldForm, WeldValues,
};
use super::{Analysis, ItemId, Support, Wearing};
use crate::doc::FeatureId;
use crate::product::ComponentId;
use serde::{Deserialize, Serialize};

/// What the two sides can do to each other.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Behaviour {
    /// They move as one.
    #[default]
    Bonded,
    /// They slide on each other and never part.
    Sliding,
    /// They slide without friction and may part.
    Touching,
    /// They may part; while they touch they slide only when pushed along
    /// harder than this many times the pressure.
    Friction(f64),
    /// They may part; while they touch they do not slide.
    Rough,
    /// A beam from the faces under the head to those under the nut, in
    /// place of the solids of the bolt.
    Bolt(BoltValues),
    /// A spring between the middles of the sides; without a second side to
    /// the ground.
    Spring(SpringValues),
    /// A weld between the faces; what else touches is another connection.
    Weld(WeldValues),
    /// A layer of glue: it holds until it lets go, then the sides may part.
    Glued(GlueValues),
    /// A joint of a mechanism between the middles of the sides; without a
    /// second side to the ground.
    Joint(MotionValues),
    /// A spring and a damper along the line between the middles.
    Strut(StrutValues),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BoltValues {
    /// The tension after tightening, N.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub preload: Option<f64>,
    /// mm; absent: the one found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<f64>,
    /// The diameter of the ring under head and nut that is loaded, mm;
    /// absent: the one found.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<f64>,
    /// How far the preload may be from the one above.
    #[serde(default, skip_serializing_if = "Tightened::is_usual")]
    pub tightened: Tightened,
    /// How much of its thread is in the part over there, mm; absent: it has
    /// a nut, or it is not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub engaged: Option<f64>,
    /// Absent: it holds whatever comes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breaks: Option<BreakValues>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SpringValues {
    /// Along X, Y and Z, N/mm.
    pub stiffness: [f64; 3],
    /// About X, Y and Z, N·m/rad.
    #[serde(default, skip_serializing_if = "no_turning")]
    pub turning: [f64; 3],
}

fn no_turning(v: &[f64; 3]) -> bool {
    *v == [0.0; 3]
}

impl Behaviour {
    /// The behaviours a dialog offers, in its order.
    pub const KEYS: &'static [&'static str] = &[
        "ana_bonded",
        "ana_sliding",
        "ana_touching",
        "ana_friction",
        "ana_rough",
        "ana_bolt",
        "ana_spring",
        "ana_weld",
        "ana_glued",
        "ana_joint",
        "ana_strut",
    ];
    /// The friction a behaviour starts with: dry steel on steel.
    pub const USUAL_FRICTION: f64 = 0.15;

    pub fn index(self) -> usize {
        match self {
            Behaviour::Bonded => 0,
            Behaviour::Sliding => 1,
            Behaviour::Touching => 2,
            Behaviour::Friction(_) => 3,
            Behaviour::Rough => 4,
            Behaviour::Bolt(_) => 5,
            Behaviour::Spring(_) => 6,
            Behaviour::Weld(_) => 7,
            Behaviour::Glued(_) => 8,
            Behaviour::Joint(_) => 9,
            Behaviour::Strut(_) => 10,
        }
    }

    /// The behaviour of row `index`, with its usual values.
    pub fn of_index(index: usize) -> Behaviour {
        match index {
            1 => Behaviour::Sliding,
            2 => Behaviour::Touching,
            3 => Behaviour::Friction(Self::USUAL_FRICTION),
            4 => Behaviour::Rough,
            5 => Behaviour::Bolt(BoltValues::default()),
            6 => Behaviour::Spring(SpringValues {
                stiffness: [1000.0; 3],
                turning: [0.0; 3],
            }),
            7 => Behaviour::Weld(WeldValues::default()),
            8 => Behaviour::Glued(GlueValues::default()),
            9 => Behaviour::Joint(MotionValues::default()),
            10 => Behaviour::Strut(StrutValues::default()),
            _ => Behaviour::Bonded,
        }
    }

    pub fn key(self) -> &'static str {
        Self::KEYS[self.index()]
    }

    /// What it is called where it is listed: a weld by its form, a joint by
    /// its kind.
    pub fn said(self) -> &'static str {
        match self {
            Behaviour::Weld(w) => WeldForm::KEYS[w.form.index()],
            Behaviour::Joint(j) => MotionValues::KEYS[j.kind()],
            Behaviour::Strut(_) if self.is_damper() => "ana_damper",
            _ => self.key(),
        }
    }

    /// The same between the sides the other way round.
    pub fn swap_sides(&mut self) {
        if let Behaviour::Joint(j) = self {
            for motion in &mut j.motions {
                if let Motion::Driven(by) = motion {
                    *by = -*by;
                }
            }
        }
    }

    /// Do its sides lie on each other, face on face?
    pub fn is_contact(self) -> bool {
        !matches!(
            self,
            Behaviour::Bolt(_)
                | Behaviour::Spring(_)
                | Behaviour::Weld(_)
                | Behaviour::Joint(_)
                | Behaviour::Strut(_)
        )
    }

    /// Can it stand on the ground, without a second side?
    pub fn takes_ground(self) -> bool {
        matches!(self, Behaviour::Spring(_) | Behaviour::Joint(_))
    }

    /// Does it only slow motions down, and hold nothing at rest?
    pub fn is_damper(self) -> bool {
        matches!(self, Behaviour::Strut(s) if s.stiffness == 0.0)
    }

    /// Can the sides part, so that the equations are solved several times?
    pub fn opens(self) -> bool {
        matches!(
            self,
            Behaviour::Touching | Behaviour::Friction(_) | Behaviour::Rough | Behaviour::Glued(_)
        )
    }

    pub(super) fn is_usable(&self) -> bool {
        let good = |v: f64| v.is_finite() && v >= 0.0;
        match self {
            Behaviour::Friction(mu) => good(*mu),
            Behaviour::Bolt(b) => {
                let size = |d: Option<f64>| d.is_none_or(|d| good(d) && d > 0.0);
                b.preload.is_none_or(good)
                    && size(b.diameter)
                    && size(b.head)
                    && size(b.engaged)
                    && b.breaks.is_none_or(|v| v.is_usable())
            }
            Behaviour::Spring(s) => s.stiffness.iter().chain(&s.turning).all(|v| good(*v)),
            Behaviour::Weld(w) => w.is_usable(),
            Behaviour::Glued(g) => g.is_usable(),
            Behaviour::Joint(j) => j.is_usable(),
            Behaviour::Strut(s) => s.is_usable(),
            _ => true,
        }
    }
}

/// Where the sides stand before any load.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Start {
    /// They just touch, whatever small gap or overlap the shapes have.
    #[default]
    Closed,
    /// As drawn: a gap has to close, an overlap presses.
    AsDrawn,
    /// This gap everywhere, mm; below zero a press fit.
    Gap(f64),
}

impl Start {
    pub const KEYS: &'static [&'static str] =
        &["ana_start_closed", "ana_start_drawn", "ana_start_gap"];

    pub fn is_usual(&self) -> bool {
        *self == Start::Closed
    }
}

/// How heat passes between the sides of a connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum HeatPass {
    /// Both sides have one temperature.
    #[default]
    Perfect,
    /// So much for each area and each K between them, W/(m²·K); 0: none.
    Conductance(f64),
    /// Through still air in the gap as it is drawn, and as thick a layer
    /// more as this for the roughness of the faces, mm.
    Air(f64),
    /// By radiation across the gap, with still air in it or nothing. The
    /// emissivities are those of the first and the second side.
    Radiation { emissivity: [f64; 2], air: bool },
    /// Through a paste, a glue, a pad, paint or scale between the sides,
    /// `thick` mm of what conducts `conducts` W/(m·K); it is not drawn.
    Filled { thick: f64, conducts: f64 },
    /// Bare metal pressed on bare metal: through the tips that touch and what
    /// is between them.
    Pressed(PressedFaces),
}

/// Two flat faces of bare metal pressed on each other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct PressedFaces {
    /// MPa on the area that is drawn.
    pub pressure: f64,
    /// Of the skin of the softer metal, MPa.
    pub hardness: f64,
    /// Of the first and the second side, root mean square, mm.
    pub roughness: [f64; 2],
    /// The mean slope of the flanks of that roughness, of both.
    pub slope: f64,
    /// Still air between the tips; else nothing.
    pub air: bool,
}

impl PressedFaces {
    /// Ground aluminium under light screws, in air.
    pub const USUAL: PressedFaces = PressedFaces {
        pressure: 1.0,
        hardness: 1100.0,
        roughness: [1e-3; 2],
        slope: 0.1,
        air: true,
    };
}

impl HeatPass {
    pub const KEYS: &'static [&'static str] = &[
        "ana_heat_perfect",
        "ana_heat_conductance",
        "ana_heat_air",
        "ana_heat_radiation",
        "ana_heat_filled",
        "ana_heat_pressed",
    ];
    /// Two milled faces.
    pub const USUAL_ROUGHNESS: f64 = 0.01;
    /// Steel on steel, dry, lightly pressed.
    pub const USUAL_CONDUCTANCE: f64 = 5000.0;

    pub fn is_usual(&self) -> bool {
        *self == HeatPass::Perfect
    }

    pub fn index(self) -> usize {
        match self {
            HeatPass::Perfect => 0,
            HeatPass::Conductance(_) => 1,
            HeatPass::Air(_) => 2,
            HeatPass::Radiation { .. } => 3,
            HeatPass::Filled { .. } => 4,
            HeatPass::Pressed(_) => 5,
        }
    }

    /// The one of row `index`, with its usual value.
    pub fn of_index(index: usize) -> HeatPass {
        match index {
            1 => HeatPass::Conductance(Self::USUAL_CONDUCTANCE),
            2 => HeatPass::Air(Self::USUAL_ROUGHNESS),
            // Oxidised or painted metal, as of the load Radiation.
            3 => HeatPass::Radiation {
                emissivity: [0.8; 2],
                air: true,
            },
            // A thin coat of paste.
            4 => HeatPass::Filled {
                thick: 0.1,
                conducts: 1.0,
            },
            5 => HeatPass::Pressed(PressedFaces::USUAL),
            _ => HeatPass::Perfect,
        }
    }

    pub fn is_usable(&self) -> bool {
        match self {
            HeatPass::Perfect => true,
            HeatPass::Conductance(v) | HeatPass::Air(v) => v.is_finite() && *v >= 0.0,
            HeatPass::Radiation { emissivity, .. } => {
                emissivity.iter().all(|e| *e > 0.0 && *e <= 1.0)
            }
            HeatPass::Filled { thick, conducts } => {
                [thick, conducts].iter().all(|v| **v > 0.0 && v.is_finite())
            }
            HeatPass::Pressed(p) => {
                let sizes = [p.pressure, p.hardness, p.slope];
                let mut all = sizes.iter().chain(&p.roughness);
                all.all(|v| *v > 0.0 && v.is_finite())
            }
        }
    }
}

/// Where a connection comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Origin {
    /// Found, and not touched since.
    Found,
    /// Found, then changed by the user.
    Changed,
    /// Made by hand.
    #[default]
    User,
}

/// What was measured when a connection was found.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Measured {
    /// The area that touches, mm².
    pub area: f64,
    /// The smallest and the largest gap, mm; below zero where the bodies
    /// are in each other.
    pub gap: [f64; 2],
}

/// The bolt a connection was found for.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FoundBolt {
    /// Where the head presses, on the axis, mm, and the direction from
    /// there to the other end: in the part of the bolt (the first of
    /// `fasteners`), so that they move with its component.
    pub origin: [f64; 3],
    pub axis: [f64; 3],
    /// mm.
    pub diameter: f64,
    /// mm.
    pub clamped_length: f64,
    /// The outer radius of the ring that presses at the head and at the
    /// other end, mm; of a threaded hole its radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bearing: Option<[f64; 2]>,
    /// The solids it stands for, the one with the shank first, then its
    /// nuts.
    pub fasteners: Vec<BodyPlace>,
}

/// A body by its place in the analysed document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BodyPlace {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub component: Vec<ComponentId>,
    pub body: FeatureId,
}

impl BodyPlace {
    /// The id its solid is shown under.
    pub fn shown(&self) -> FeatureId {
        super::shown_id(&self.component, self.body)
    }
}

/// Faces of one side: picked ones, and those of named groups.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Side {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<Support>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ItemId>,
}

impl Side {
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty() && self.groups.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Connection {
    pub id: ItemId,
    /// `Flange.1 - Gasket.1`.
    pub name: String,
    pub first: Side,
    #[serde(default, skip_serializing_if = "Side::is_empty")]
    pub second: Side,
    pub behaviour: Behaviour,
    /// The edges a weld runs along; none: they are found.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub line: Vec<Support>,
    #[serde(default, skip_serializing_if = "Start::is_usual")]
    pub start: Start,
    /// Parts of the faces further apart than this are not joined, mm;
    /// absent: in proportion to the elements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reach: Option<f64>,
    /// The faces of both sides get the smaller of their element sizes;
    /// absent: where the sides can part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub same_size: Option<bool>,
    /// The two bodies are meshed at once, and faces of them with the same outline get the
    /// same elements (docs/design/mesh-shared.md).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub same_mesh: bool,
    /// Of faces that lie on each other, in studies of heat.
    #[serde(default, skip_serializing_if = "HeatPass::is_usual")]
    pub heat: HeatPass,
    /// Of such faces, where a current makes heat: the electrical resistance
    /// of 1 mm² of them, Ω·mm²; absent: none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contact_resistance: Option<f64>,
    /// Friction holds no more than this, MPa, however hard the faces are pressed;
    /// absent: no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub most_friction: Option<f64>,
    /// What its faces lose where they rub, in studies that follow the way of the
    /// loads; absent: nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wear: Option<Wearing>,
    /// A pressure on the faces beside it enters where it is pressed with less than
    /// this times that pressure, in the same studies; absent: it stays out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub enters: Option<f64>,
    /// Off: kept, but not computed with.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub on: bool,
    pub origin: Origin,
    /// Why it was proposed, in words; empty for one made by hand.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub reason: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub measured: Option<Measured>,
    /// Kept when the behaviour is changed: it can go back to the bolt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bolt: Option<FoundBolt>,
    /// The first of the connections it differs from only in its place: the
    /// bolts of a flange. That one names itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub alike: Option<ItemId>,
}

impl Connection {
    /// Do the faces of both sides get the same element size? Pressure
    /// between faces that part is only as good as the coarser side; faces
    /// that hold together are joined well enough with unlike elements.
    pub fn has_same_size(&self) -> bool {
        let faces = self.behaviour.is_contact();
        faces && (self.same_mesh || self.same_size.unwrap_or(self.behaviour.opens()))
    }

    /// Do faces of both sides that lie on each other get the same elements?
    pub fn has_same_mesh(&self) -> bool {
        self.same_mesh && self.behaviour.is_contact()
    }

    /// Does it take the place of the solids of a bolt?
    pub fn replaces_bolt(&self) -> Option<&FoundBolt> {
        let is_bolt = matches!(self.behaviour, Behaviour::Bolt(_));
        self.bolt.as_ref().filter(|_| self.on && is_bolt)
    }

    /// The other way round.
    pub fn swap_sides(&mut self) {
        std::mem::swap(&mut self.first, &mut self.second);
        self.behaviour.swap_sides();
        if let Some(b) = &mut self.bolt {
            for (o, a) in b.origin.iter_mut().zip(&mut b.axis) {
                *o += *a * b.clamped_length;
                *a = -*a;
            }
            if let Some(ends) = &mut b.bearing {
                ends.swap(0, 1);
            }
        }
    }

    pub(super) fn is_usable(&self) -> bool {
        let gap = match self.start {
            Start::Gap(g) => g.is_finite(),
            _ => true,
        };
        let numbers = |b: &FoundBolt| {
            b.origin.iter().chain(&b.axis).all(|v| v.is_finite())
                && b.diameter > 0.0
                && b.clamped_length > 0.0
        };
        gap && self.behaviour.is_usable()
            && self.heat.is_usable()
            && self
                .contact_resistance
                .is_none_or(|r| r.is_finite() && r > 0.0)
            && self.most_friction.is_none_or(|m| m.is_finite() && m > 0.0)
            && self.wear.is_none_or(|w| w.is_usable())
            && self.enters.is_none_or(|e| e.is_finite() && e > 0.0)
            && self.reach.is_none_or(|r| r.is_finite() && r >= 0.0)
            && self.bolt.as_ref().is_none_or(numbers)
    }
}

impl Analysis {
    pub fn connection(&self, id: ItemId) -> Option<&Connection> {
        self.connections.iter().find(|c| c.id == id)
    }

    pub fn connection_mut(&mut self, id: ItemId) -> Option<&mut Connection> {
        self.connections.iter_mut().find(|c| c.id == id)
    }

    /// The connections alike to `id`, itself among them.
    pub fn alike_to(&self, id: ItemId) -> Vec<ItemId> {
        let family = self.connection(id).and_then(|c| c.alike);
        let same = |c: &&Connection| c.id == id || (family.is_some() && c.alike == family);
        self.connections.iter().filter(same).map(|c| c.id).collect()
    }

    /// All the faces of `side`, each once.
    pub fn faces_of_side(&self, side: &Side) -> Vec<Support> {
        self.with_groups(&side.faces, &side.groups)
    }
}
