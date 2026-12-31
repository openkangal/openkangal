// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is kept of the results of a study (docs/design/
//! analysis-results-kept.md): pictures, values at points and values along
//! paths. Each says what is to be shown, never the values: they are read
//! from the solution as it is now, so nothing out of date can be shown.

use super::{FieldId, ItemId, Support, SystemAxes, WallLimits};
use crate::analysis_fields::Quantity;
use crate::doc::FeatureId;
use glam::DVec3;
use serde::{Deserialize, Serialize};

/// A result kept in the tree below the solution.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Kept {
    pub id: ItemId,
    /// `Picture.1`.
    pub name: String,
    pub what: KeptResult,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum KeptResult {
    Picture(Picture),
    Points(PointValues),
    Path(PathValues),
    Limits(WallLimits),
}

impl KeptResult {
    /// The base of its name.
    #[doc(hidden)]
    pub fn base(&self) -> &'static str {
        match self {
            KeptResult::Picture(_) => "Picture",
            KeptResult::Points(_) => "Points",
            KeptResult::Path(_) => "Path",
            KeptResult::Limits(_) => "Limits",
        }
    }

    /// The command that makes it, which is also its icon.
    #[doc(hidden)]
    pub fn command(&self) -> &'static str {
        match self {
            KeptResult::Picture(_) => "ana_results",
            KeptResult::Points(_) => "ana_points",
            KeptResult::Path(_) => "ana_path",
            KeptResult::Limits(_) => "ana_wall_limits",
        }
    }

    pub fn as_picture(&self) -> Option<&Picture> {
        match self {
            KeptResult::Picture(p) => Some(p),
            _ => None,
        }
    }

    /// The study whose result it is held against, if any.
    fn other(&self) -> Option<ItemId> {
        self.as_picture()?.against.map(|a| a.study)
    }

    /// Can it be shown at all: finite numbers, a range that runs upwards?
    pub(super) fn is_usable(&self) -> bool {
        match self {
            KeptResult::Picture(p) => p.is_usable(),
            KeptResult::Points(p) => {
                p.system.is_none_or(|s| s.is_usable())
                    && p.at.iter().flatten().all(|v| v.is_finite())
            }
            KeptResult::Path(p) => p.is_usable(),
            KeptResult::Limits(l) => l.is_usable(),
        }
    }
}

/// What the colours of a picture stand for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shown {
    #[default]
    VonMises,
    Tresca,
    PrincipalMax,
    PrincipalMid,
    PrincipalMin,
    /// A component of the stress: xx, yy, zz, yz, xz, xy (0 to 5), or in
    /// axes of a face 11, 22, 33, 23, 13, 12.
    Stress(u8),
    /// The strength of the material over the von Mises stress.
    Safety,
    Displacement,
    /// The displacement along an axis (0 to 2).
    Along(u8),
    Temperature,
    /// The heat that flows through a place, whichever way.
    HeatFlux,
    /// The voltage and the size of the current density, where a current
    /// makes the heat.
    Voltage,
    Current,
    /// Repeats of the loading, the share of the life used, and the factor on
    /// the loads, of a fatigue case.
    Life,
    Damage,
    FatigueSafety,
    /// The equivalent plastic strain of a nonlinear case.
    PlasticStrain,
    /// Of a flow: the speed in the room, m/s; on its walls the pressure and
    /// the pull along them, Pa, and the exchange of heat.
    Speed,
    /// The part that is a carried substance, in the room of a flow.
    Share,
    /// The part that is fuel not burnt yet, in the room of a flow.
    Unburnt,
    /// The part of the mass that is a gas mixed into the air (0 to 2), in the room of a flow.
    Gas(u8),
    /// How long ago the fluid came in, in the room of a flow.
    Age,
    /// How warm people feel, in the room of a flow.
    Felt,
    /// The speed over that of sound, in the room of a flow.
    Mach,
    FlowPressure,
    WallShear,
    Film,
    /// The equivalent creep strain of a nonlinear case.
    CreepStrain,
    /// Between faces that can part, on one of the two.
    ContactPressure,
    /// What rubbing took off both faces together, on the same one.
    WornDepth,
    /// A value only a described kind gives.
    Form(FieldId),
    /// What the formula of the picture ([`OwnValue`]) gives; in a flow it is
    /// known in the room alone.
    Own,
    /// The mesh on the deformed part, without colours.
    Mesh,
    /// The part as designed, without colours.
    Part,
}

impl Shown {
    /// The quantity of the fields it is, when it is one.
    pub fn quantity(self) -> Option<Quantity> {
        Some(match self {
            Shown::VonMises => Quantity::VonMises,
            Shown::Tresca => Quantity::Tresca,
            Shown::PrincipalMax => Quantity::PrincipalMax,
            Shown::PrincipalMid => Quantity::PrincipalMid,
            Shown::PrincipalMin => Quantity::PrincipalMin,
            Shown::Stress(i) => Quantity::Stress(i.min(5).into()),
            Shown::Displacement => Quantity::Displacement,
            Shown::Along(i) => Quantity::Along(i.min(2).into()),
            Shown::Temperature => Quantity::Temperature,
            Shown::HeatFlux => Quantity::HeatFlux,
            Shown::Voltage => Quantity::Voltage,
            Shown::Current => Quantity::Current,
            Shown::Life => Quantity::Life,
            Shown::Damage => Quantity::Damage,
            Shown::FatigueSafety => Quantity::FatigueSafety,
            Shown::PlasticStrain => Quantity::PlasticStrain,
            Shown::FlowPressure => Quantity::FlowPressure,
            Shown::WallShear => Quantity::WallShear,
            Shown::Film => Quantity::Film,
            Shown::CreepStrain => Quantity::CreepStrain,
            Shown::ContactPressure => Quantity::ContactPressure,
            Shown::WornDepth => Quantity::WornDepth,
            Shown::Form(f) => Quantity::Form(f),
            Shown::Speed
            | Shown::Share
            | Shown::Unburnt
            | Shown::Gas(_)
            | Shown::Age
            | Shown::Felt
            | Shown::Mach
            | Shown::Safety
            | Shown::Own
            | Shown::Mesh
            | Shown::Part => return None,
        })
    }

    /// Is it known in the room of a flow alone?
    pub fn is_of_room(self) -> bool {
        matches!(
            self,
            Shown::Speed
                | Shown::Share
                | Shown::Unburnt
                | Shown::Gas(_)
                | Shown::Age
                | Shown::Felt
                | Shown::Mach
        )
    }

    /// Does it need stresses?
    pub fn of_stress(self) -> bool {
        !matches!(
            self,
            Shown::Displacement
                | Shown::Along(_)
                | Shown::Temperature
                | Shown::HeatFlux
                | Shown::Voltage
                | Shown::Current
                | Shown::Life
                | Shown::Damage
                | Shown::FatigueSafety
                | Shown::PlasticStrain
                | Shown::Speed
                | Shown::Share
                | Shown::Unburnt
                | Shown::Gas(_)
                | Shown::Age
                | Shown::Felt
                | Shown::Mach
                | Shown::FlowPressure
                | Shown::WallShear
                | Shown::Film
                | Shown::CreepStrain
                | Shown::ContactPressure
                | Shown::WornDepth
                | Shown::Form(_)
                | Shown::Own
                | Shown::Mesh
                | Shown::Part
        )
    }

    /// Does it depend on the axes?
    pub fn is_component(self) -> bool {
        matches!(self, Shown::Stress(_) | Shown::Along(_))
    }

    /// Does it have values and colours?
    pub fn has_values(self) -> bool {
        !matches!(self, Shown::Mesh | Shown::Part)
    }
}

/// How the values become colours.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Colours {
    /// The value of the first and the last colour; absent: those of what is
    /// shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub range: Option<[f64; 2]>,
    /// So many bands of one colour each; absent: smooth.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bands: Option<u32>,
    /// Even steps are even factors.
    #[serde(skip_serializing_if = "is_usual")]
    pub log: bool,
}

impl Colours {
    /// The fewest and the most bands.
    pub const BANDS: [u32; 2] = [2, 24];

    fn is_usable(&self) -> bool {
        let rising = |r: [f64; 2]| r[0].is_finite() && r[1].is_finite() && r[0] < r[1];
        let [least, most] = Colours::BANDS;
        self.range.is_none_or(rising) && self.bands.is_none_or(|n| (least..=most).contains(&n))
    }
}

/// A plane that cuts the part open: square to one of its axes, or to a
/// direction of one's own.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CutAt {
    /// 0 to 2: X, Y, Z.
    pub axis: u8,
    /// Where on it, mm.
    pub at: f64,
    /// What lies on the far side stays, not the near one.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub far: bool,
    /// The direction the plane is square to, of any length, instead of the
    /// axis; `at` counts along it from the origin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normal: Option<[f64; 3]>,
}

impl CutAt {
    /// The direction the plane is square to, of length 1.
    pub fn direction(&self) -> DVec3 {
        let axis = DVec3::AXES[usize::from(self.axis.min(2))];
        self.normal
            .map_or(axis, |n| DVec3::from(n).normalize_or(axis))
    }

    /// A point of the plane, and the direction that looks at what is taken
    /// away.
    pub fn plane(&self) -> [DVec3; 2] {
        let along = self.direction();
        [along * self.at, if self.far { -along } else { along }]
    }

    fn is_usable(&self) -> bool {
        let real = |n: [f64; 3]| DVec3::from(n).try_normalize().is_some();
        self.axis < 3 && self.at.is_finite() && self.normal.is_none_or(real)
    }
}

/// A value of one's own: a formula over the fields of the result
/// (`params::own`).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnValue {
    /// `mises(S) / Yield`. Names that the result does not have leave the
    /// picture without values; the text stays.
    pub text: String,
    /// What the scale is called; empty: the formula itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    /// What it is told in; empty: a number without a unit.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub unit: String,
}

impl OwnValue {
    /// The longest name and unit.
    const SHORT: usize = 200;

    /// The name with the unit, for the head of a scale.
    pub fn title(&self) -> String {
        let name = match self.name.trim() {
            "" => self.text.trim(),
            name => name,
        };
        match self.unit.trim() {
            "" => name.to_owned(),
            unit => format!("{name} ({unit})"),
        }
    }

    fn is_usable(&self) -> bool {
        let short = |t: &str| t.chars().count() <= OwnValue::SHORT;
        self.text.chars().count() <= crate::params::expr::MAX_LENGTH
            && short(&self.name)
            && short(&self.unit)
    }
}

/// Only what lies above or below a value is shown.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Beyond {
    pub value: f64,
    pub above: bool,
}

/// Arrows drawn on the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Arrows {
    Displacement,
    /// The three principal stresses: outwards for tension, inwards for
    /// compression.
    Principal,
    /// The way the fluid goes, on the plane that cuts the picture open.
    Velocity,
    /// The value shown, along its direction.
    Shown,
}

/// Another study beside this one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Against {
    pub study: ItemId,
    /// Its mode or step.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub step: usize,
    pub how: AgainstHow,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum AgainstHow {
    /// Both parts next to each other in the same colours.
    Beside,
    /// The values of this study less those of the other one.
    Difference,
}

/// A picture of a result: what is shown and how. What is left at its usual
/// value is not written.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Picture {
    pub shown: Shown,
    /// The formula of [`Shown::Own`]; it is kept while something else is
    /// shown.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub own: Option<OwnValue>,
    /// The mode, from 0; 0 for a static case.
    #[serde(skip_serializing_if = "is_usual")]
    pub step: usize,
    /// The face whose axes the components are along: its own directions
    /// when it is flat, radial, tangential and axial when it is round.
    /// Absent: the axes of the part.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub axes: Option<Support>,
    /// Other axes than those of the part, when no face gives them.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemAxes>,
    /// How many times the displacement is amplified; absent: so that it
    /// can be seen.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub amplify: Option<f64>,
    /// The displacement without the movement of all bodies as one.
    #[serde(skip_serializing_if = "is_usual")]
    pub still: bool,
    #[serde(skip_serializing_if = "is_usual")]
    pub colours: Colours,
    /// The values of each element, not averaged where elements meet.
    #[serde(skip_serializing_if = "is_usual")]
    pub each_element: bool,
    /// Only these faces are coloured; none: all of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<Support>,
    /// Only these analysed bodies are shown; none: all of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<ItemId>,
    /// The largest and the smallest value are marked.
    #[serde(skip_serializing_if = "is_usual")]
    pub extremes: bool,
    /// So many of the largest peaks are marked.
    #[serde(skip_serializing_if = "is_usual")]
    pub peaks: u32,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut: Option<CutAt>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub beyond: Option<Beyond>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub arrows: Option<Arrows>,
    /// Of a flow: so many lines the fluid follows.
    #[serde(skip_serializing_if = "is_usual")]
    pub flow_lines: u32,
    /// Of a flow over time: the lines are what dye let in all the time would
    /// show, not those the fluid follows at the moment.
    #[serde(skip_serializing_if = "is_usual")]
    pub dye: bool,
    /// Of a flow: the ways of its grains.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub grains: bool,
    /// The part as designed is drawn as lines.
    #[serde(skip_serializing_if = "is_usual")]
    pub outline: bool,
    /// The safety factor to reach: a line where it is just reached.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub target: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub against: Option<Against>,
}

impl Picture {
    /// The most peaks marked.
    pub const MOST_PEAKS: u32 = 20;
    /// The most lines of a flow.
    pub const MOST_LINES: u32 = 200;

    /// Are its components along other directions than the part's axes?
    pub fn has_own_axes(&self) -> bool {
        self.axes.is_some() || self.system.is_some()
    }

    fn is_usable(&self) -> bool {
        let above = |v: Option<f64>, least: f64| v.is_none_or(|v| v.is_finite() && v >= least);
        above(self.amplify, 0.0)
            && above(self.target, f64::MIN_POSITIVE)
            && self.system.is_none_or(|s| s.is_usable())
            && self.colours.is_usable()
            && self.peaks <= Picture::MOST_PEAKS
            && self.flow_lines <= Picture::MOST_LINES
            && self.cut.is_none_or(|c| c.is_usable())
            && self.own.as_ref().is_none_or(OwnValue::is_usable)
            && self.beyond.is_none_or(|b| b.value.is_finite())
    }
}

/// Values at points of the part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PointValues {
    pub shown: Shown,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub step: usize,
    /// On the part as designed, mm.
    pub at: Vec<[f64; 3]>,
    /// Other axes than those of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemAxes>,
}

/// Where a path runs.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Course {
    /// Through these points, straight from one to the next, mm.
    Points(Vec<[f64; 3]>),
    /// Along an edge of the part.
    Edge(Support),
    /// Along the lines of a sketch of the part.
    Sketch(FeatureId),
}

/// Values along a path.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PathValues {
    pub shown: Shown,
    #[serde(default, skip_serializing_if = "is_usual")]
    pub step: usize,
    pub course: Course,
    /// How many points are read.
    pub count: u32,
    /// The stress is split into membrane and bending.
    #[serde(default, skip_serializing_if = "is_usual")]
    pub split: bool,
    /// Other axes than those of the part.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub system: Option<SystemAxes>,
    /// Not a value is read but the force and the moment through cuts square
    /// to the path, `count` of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cuts: Option<Cuts>,
}

/// Which part of a cut counts, and how its force and moment are told.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Cuts {
    /// Only these analysed bodies count; none: all of them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<ItemId>,
    /// Of what the plane cuts only the piece nearest to the path counts.
    #[serde(skip_serializing_if = "is_usual")]
    pub piece: bool,
    /// Along the axes of the part, not along the path and square to it.
    #[serde(skip_serializing_if = "is_usual")]
    pub part_axes: bool,
    /// The point the moment is about, mm; absent: the middle of each cut.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub about: Option<[f64; 3]>,
}

impl Cuts {
    /// The fewest and the most cuts.
    pub const COUNT: [u32; 2] = [1, 200];
}

impl PathValues {
    /// The fewest and the most points.
    pub const COUNT: [u32; 2] = [3, 1000];

    fn is_usable(&self) -> bool {
        let [least, most] = match &self.cuts {
            Some(c) if c.about.is_some_and(|p| p.iter().any(|v| !v.is_finite())) => return false,
            Some(_) => Cuts::COUNT,
            None => PathValues::COUNT,
        };
        let places = match &self.course {
            Course::Points(p) => p.len() >= 2 && p.iter().flatten().all(|v| v.is_finite()),
            Course::Edge(on) => on.edge.is_some(),
            Course::Sketch(_) => true,
        };
        self.system.is_none_or(|s| s.is_usable()) && places && (least..=most).contains(&self.count)
    }
}

/// Is `v` what an absent member stands for?
pub(super) fn is_usual<T: Default + PartialEq>(v: &T) -> bool {
    *v == T::default()
}

impl super::Study {
    /// The kept result `id`.
    pub fn kept_of(&self, id: ItemId) -> Option<&Kept> {
        self.kept.iter().find(|k| k.id == id)
    }

    /// The kept pictures.
    pub fn pictures(&self) -> impl Iterator<Item = (&Kept, &Picture)> {
        self.kept
            .iter()
            .filter_map(|k| Some((k, k.what.as_picture()?)))
    }
}

impl super::Analysis {
    /// Keeps `what` of study `study` under a new name. Its id.
    #[doc(hidden)]
    pub fn keep(&mut self, study: ItemId, what: KeptResult) -> Option<ItemId> {
        self.study(study)?;
        let (id, name) = self.name_new(what.base());
        self.study_mut(study)?.kept.push(Kept { id, name, what });
        Some(id)
    }

    /// Takes out the kept results held against a study that is gone, and
    /// from the others the bodies that are.
    pub(super) fn drop_lost_kept(&mut self) {
        let known: Vec<ItemId> = self.studies.iter().map(|s| s.id).collect();
        let stands = |k: &Kept| k.what.other().is_none_or(|id| known.contains(&id));
        let bodies: Vec<ItemId> = self.bodies.iter().map(|b| b.id).collect();
        for s in &mut self.studies {
            s.kept.retain(stands);
            for kept in &mut s.kept {
                match &mut kept.what {
                    KeptResult::Picture(p) => p.bodies.retain(|b| bodies.contains(b)),
                    KeptResult::Path(p) => {
                        if let Some(cuts) = &mut p.cuts {
                            cuts.bodies.retain(|b| bodies.contains(b));
                        }
                    }
                    KeptResult::Limits(l) => l.loads.retain(|l| known.contains(&l.study)),
                    KeptResult::Points(_) => {}
                }
            }
        }
    }

    /// The name of a kept result that cannot be shown or is held against no
    /// study, if there is one.
    pub(super) fn bad_kept(&self) -> Option<&str> {
        let mut all = self.studies.iter().flat_map(|s| &s.kept);
        let bad = |k: &&Kept| {
            let lost = k.what.other().is_some_and(|id| self.study(id).is_none());
            let loads = match &k.what {
                KeptResult::Limits(l) => l.loads.as_slice(),
                _ => &[],
            };
            lost || !k.what.is_usable() || !loads.iter().all(|l| self.has_load(l))
        };
        all.find(bad).map(|k| k.name.as_str())
    }
}
