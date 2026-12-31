// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fields of a solution (docs/design/analysis-document.md, "Results"):
//! the nodes and skin of the mesh, and one or more steps of values on the
//! nodes. A static case has one step, a frequency case one per mode; a
//! study over time would have one per moment. Pictures, the results file
//! and the report work on these, whatever kind of study they came from.

use crate::analysis::{FieldId, FieldValues};
use crate::analysis_stress::{principal, von_mises};
use glam::DVec3;
use kangal_analysis::electro::KeptLosses;
use kangal_analysis::flow::{RoomGrid, RoomLine, WallState};
use kangal_analysis::heat::PlacedHeat;
use kangal_analysis::{FrequencyResult, StaticResult};
use std::borrow::Cow;
use std::sync::Arc;

/// The mesh the values stand on, shared by the studies computed on it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Skin {
    /// The nodes, on the part as designed.
    pub nodes: Vec<DVec3>,
    /// Triangles of node indices, outwards; a parabolic element face makes
    /// four, the last one in its middle.
    pub triangles: Vec<[u32; 3]>,
    /// Do the triangles come in such fours?
    pub parabolic: bool,
    /// The face each triangle lies on, by its number in the solid of its own
    /// body; empty when it is not known (a results file of an earlier
    /// version). The triangles of a face stand together.
    pub faces: Vec<u32>,
}

/// The values of one step, one per node; empty: the step has none.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Step {
    /// What the step is at: Hz for a mode, s for a moment, 0 for a static
    /// case; [`Step::OF_ALL`] where it shows a whole course, as a mean does.
    pub at: f64,
    /// mm; for a mode the shape, its largest length 1.
    pub displacement: Vec<DVec3>,
    /// MPa.
    pub von_mises: Vec<f64>,
    /// MPa: xx, yy, zz, yz, xz, xy.
    pub stress: Vec<[f64; 6]>,
    /// K.
    pub temperature: Vec<f64>,
    /// W/m².
    pub flux: Vec<DVec3>,
    /// Of a study of heat with a current: V, and A/mm². Zero in what does
    /// not conduct.
    pub voltage: Vec<f64>,
    pub current: Vec<DVec3>,
    /// Of a fatigue case: repeats, the share used, and the safety factor.
    pub life: Vec<f64>,
    pub damage: Vec<f64>,
    pub fatigue_safety: Vec<f64>,
    /// Of a nonlinear case: all the plastic strain gathered. Its stresses do
    /// not follow from its displacements alone.
    pub plastic_strain: Vec<f64>,
    /// Of a flow, on the walls: Pa, the pull along them in Pa, W/(m²·K).
    pub pressure: Vec<f64>,
    pub shear: Vec<DVec3>,
    pub film: Vec<f64>,
    /// The walls as other studies take them, body by body as the study has
    /// them, and the room the fluid is in.
    pub walls: Option<Arc<WallState>>,
    pub room: Option<Arc<RoomGrid>>,
    /// The heat of a wave in the bodies by place, for a study of heat.
    pub placed_heat: Option<Arc<PlacedHeat>>,
    /// Likewise all the creep strain.
    pub creep_strain: Vec<f64>,
    /// MPa, on the face of each pair whose nodes are counted; 0 elsewhere.
    pub contact_pressure: Vec<f64>,
    /// mm: what rubbing has taken off both faces of a pair together, on the same one;
    /// empty where nothing wears.
    pub worn_depth: Vec<f64>,
    /// How many times larger the stress could be before the material yields,
    /// with the strength it has at the place; empty where one strength holds
    /// for a whole body.
    pub reserve: Vec<f64>,
    /// The strain the temperatures that go in give the material without
    /// stress, the same in every direction: with it the stresses of single
    /// elements follow from the displacements. Empty: nothing goes in.
    pub free_strain: Vec<f64>,
    /// What only described kinds give, each field once.
    pub forms: Vec<FieldValues>,
    /// The triangles of the skin that are not there in this step, by rising
    /// number: their elements broke, or stand inside until others break.
    pub hidden: Vec<u32>,
    /// The ways of the grains in it.
    pub grains: Vec<RoomLine>,
    /// The heat of an alternating field in the elements, for a study of heat.
    pub losses: Option<Arc<KeptLosses>>,
    /// Ways through space that belong to the result, such as rays of light.
    pub ways: Vec<Way>,
    /// Of a case that goes by steps, in its last state: what it takes to go
    /// on with other steps behind those done.
    pub going_on: Option<Arc<GoingOn>>,
}

/// The whole state of a nonlinear case at the end of a step
/// (docs/design/nonlinear-case.md, "Going on").
#[derive(Clone, Debug, Default, PartialEq)]
pub struct GoingOn {
    /// So many steps of the table are done.
    pub steps: usize,
    /// The stamp of the study with these steps alone.
    pub stamp: String,
    /// As the engine writes it; nobody else reads it.
    pub state: Vec<u8>,
}

/// A way through space, straight between its points, in a colour of its own.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Way {
    /// mm.
    pub points: Vec<DVec3>,
    /// Red, green and blue.
    pub colour: [u8; 3],
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fields {
    pub skin: Arc<Skin>,
    pub steps: Vec<Step>,
}

impl Step {
    /// Stands at [`Step::at`] of what shows no moment but a whole course. Such steps are
    /// before all others.
    pub const OF_ALL: f64 = -1.0;
}

impl Fields {
    /// The steps that are moments, one after the other.
    pub fn moments(&self) -> &[Step] {
        let first = self.steps.partition_point(|s| s.at == Step::OF_ALL);
        &self.steps[first..]
    }
}

/// What a picture's colours stand for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    VonMises,
    /// The largest principal stress.
    PrincipalMax,
    /// The smallest principal stress.
    PrincipalMin,
    PrincipalMid,
    /// The largest principal stress less the smallest: twice the largest
    /// shear stress.
    Tresca,
    /// A component of the stress along the part's axes: xx, yy, zz, yz, xz,
    /// xy (0 to 5).
    Stress(usize),
    Displacement,
    /// The displacement along X, Y or Z (0 to 2).
    Along(usize),
    Temperature,
    /// The heat that flows, whichever way.
    HeatFlux,
    Voltage,
    /// The size of the current density.
    Current,
    Life,
    Damage,
    FatigueSafety,
    PlasticStrain,
    /// Of a flow, on the walls.
    FlowPressure,
    WallShear,
    Film,
    CreepStrain,
    ContactPressure,
    WornDepth,
    /// A field of a described kind.
    Form(FieldId),
}

impl Quantity {
    /// What its values in `step` measure; a mode shape has no unit.
    pub fn measures(self, step: &Step) -> crate::units::Quantity {
        use crate::units::Quantity as Q;
        match self {
            Quantity::VonMises
            | Quantity::PrincipalMax
            | Quantity::PrincipalMid
            | Quantity::PrincipalMin
            | Quantity::Tresca
            | Quantity::Stress(_)
            | Quantity::ContactPressure => Q::Pressure,
            Quantity::Temperature => Q::Temperature,
            Quantity::HeatFlux => Q::HeatFlux,
            Quantity::Film => Q::HeatTransfer,
            // Pa: far below the unit stresses are shown in.
            Quantity::FlowPressure | Quantity::WallShear => Q::Real,
            Quantity::Voltage
            | Quantity::Current
            | Quantity::Life
            | Quantity::Damage
            | Quantity::FatigueSafety
            | Quantity::PlasticStrain
            | Quantity::CreepStrain => Q::Real,
            Quantity::WornDepth => Q::Length,
            Quantity::Form(f) => f.0.quantity,
            // A shape has no stresses either.
            _ if step.stress.is_empty() && step.von_mises.is_empty() => Q::Real,
            _ => Q::Length,
        }
    }

    /// Can its values never be negative?
    pub fn is_size(self) -> bool {
        if let Quantity::Form(f) = self {
            return f.0.is_size;
        }
        matches!(
            self,
            Quantity::VonMises
                | Quantity::Tresca
                | Quantity::Displacement
                | Quantity::HeatFlux
                | Quantity::Current
                | Quantity::Life
                | Quantity::Damage
                | Quantity::FatigueSafety
                | Quantity::PlasticStrain
                | Quantity::WallShear
                | Quantity::Film
                | Quantity::CreepStrain
                | Quantity::ContactPressure
                | Quantity::WornDepth
        )
    }
}

impl Quantity {
    /// Its value for the stress `s` (xx, yy, zz, yz, xz, xy); `None` when it
    /// is not read from a stress.
    pub fn of_stress(self, s: &[f64; 6]) -> Option<f64> {
        Some(match self {
            Quantity::VonMises => von_mises(s),
            Quantity::PrincipalMax => principal(s)[0],
            Quantity::PrincipalMid => principal(s)[1],
            Quantity::PrincipalMin => principal(s)[2],
            Quantity::Tresca => {
                let p = principal(s);
                p[0] - p[2]
            }
            Quantity::Stress(i) => s[i.min(5)],
            Quantity::Displacement
            | Quantity::Along(_)
            | Quantity::Temperature
            | Quantity::HeatFlux
            | Quantity::Voltage
            | Quantity::Current
            | Quantity::Life
            | Quantity::Damage
            | Quantity::FatigueSafety
            | Quantity::PlasticStrain
            | Quantity::FlowPressure
            | Quantity::WallShear
            | Quantity::Film
            | Quantity::CreepStrain
            | Quantity::ContactPressure
            | Quantity::WornDepth
            | Quantity::Form(_) => return None,
        })
    }
}

impl Step {
    /// The values of `q` on the nodes; `None` when the step has none.
    pub fn values(&self, q: Quantity) -> Option<Vec<f64>> {
        let moved = |f: &dyn Fn(&DVec3) -> f64| self.displacement.iter().map(f).collect();
        let values: Vec<f64> = match q {
            Quantity::VonMises => self.von_mises.clone(),
            Quantity::Temperature => self.temperature.clone(),
            Quantity::Life => self.life.clone(),
            Quantity::Damage => self.damage.clone(),
            Quantity::FatigueSafety => self.fatigue_safety.clone(),
            Quantity::PlasticStrain => self.plastic_strain.clone(),
            Quantity::FlowPressure => self.pressure.clone(),
            Quantity::Film => self.film.clone(),
            Quantity::WallShear => self.shear.iter().map(|s| s.length()).collect(),
            Quantity::CreepStrain => self.creep_strain.clone(),
            Quantity::ContactPressure => self.contact_pressure.clone(),
            Quantity::WornDepth => self.worn_depth.clone(),
            Quantity::Form(f) => self.form(f).map_or_else(Vec::new, |v| v.sizes.clone()),
            Quantity::HeatFlux => self.flux.iter().map(|q| q.length()).collect(),
            Quantity::Voltage => self.voltage.clone(),
            Quantity::Current => self.current.iter().map(|q| q.length()).collect(),
            Quantity::Displacement => moved(&|d| d.length()),
            Quantity::Along(axis) => moved(&|d| d[axis.min(2)]),
            q => self.stress.iter().filter_map(|s| q.of_stress(s)).collect(),
        };
        (!values.is_empty()).then_some(values)
    }

    /// Field `f` of a described kind, when the step has it.
    pub fn form(&self, f: FieldId) -> Option<&FieldValues> {
        self.forms.iter().find(|v| v.of == f)
    }

    /// The way `q` points at each node, for values that have one.
    pub fn directions(&self, q: Quantity) -> Option<&[DVec3]> {
        let all = match q {
            Quantity::Displacement => &self.displacement,
            Quantity::HeatFlux => &self.flux,
            Quantity::Form(f) => &self.form(f)?.along,
            _ => return None,
        };
        (!all.is_empty()).then_some(all)
    }

    /// Is triangle `t` of the skin not there in it?
    pub fn hides(&self, t: usize) -> bool {
        self.hidden.binary_search(&(t as u32)).is_ok()
    }

    /// The largest length of a displacement.
    pub fn largest(&self) -> f64 {
        (self.displacement.iter().map(|d| d.length())).fold(0.0, f64::max)
    }
}

impl Fields {
    /// Are the temperatures those of a course over time? They run between the
    /// nodes in smaller elements than others do (docs/design/heat.md).
    pub fn is_heat_over_time(&self) -> bool {
        let warm = |s: &Step| s.at > 0.0 && !s.temperature.is_empty();
        self.steps.last().is_some_and(warm)
    }

    /// The skin as it is in `step`. Its triangles have other numbers than
    /// those of the whole skin when some are hidden.
    pub fn skin_at(&self, step: &Step) -> Cow<'_, Skin> {
        let skin = &*self.skin;
        if step.hidden.is_empty() {
            return Cow::Borrowed(skin);
        }
        let seen = |t: &usize| !step.hides(*t);
        Cow::Owned(Skin {
            nodes: skin.nodes.clone(),
            triangles: (0..skin.triangles.len())
                .filter(seen)
                .map(|t| skin.triangles[t])
                .collect(),
            parabolic: skin.parabolic,
            faces: (0..skin.faces.len())
                .filter(seen)
                .map(|t| skin.faces[t])
                .collect(),
        })
    }

    /// The fields of a static case; `parabolic`: the elements it was
    /// computed with.
    #[doc(hidden)]
    pub fn of_static(r: StaticResult, parabolic: bool) -> Fields {
        Fields {
            skin: Arc::new(Skin {
                nodes: r.nodes,
                triangles: r.skin,
                parabolic,
                faces: Vec::new(),
            }),
            steps: vec![Step {
                at: 0.0,
                displacement: r.displacement,
                von_mises: r.von_mises,
                stress: r.stress,
                ..Step::default()
            }],
        }
    }

    /// The fields of a frequency case: a step per mode.
    #[doc(hidden)]
    pub fn of_modes(r: FrequencyResult, parabolic: bool) -> Fields {
        Fields {
            skin: Arc::new(Skin {
                nodes: r.nodes,
                triangles: r.skin,
                parabolic,
                faces: Vec::new(),
            }),
            steps: Fields::shapes(r.modes.into_iter().map(|m| (m.frequency, m.shape))),
        }
    }

    /// Shapes without a size of their own as steps, each at its value.
    pub fn shapes(all: impl Iterator<Item = (f64, Vec<DVec3>)>) -> Vec<Step> {
        all.map(|(at, displacement)| Step {
            at,
            displacement,
            ..Step::default()
        })
        .collect()
    }

    /// Says on which face of its solid each triangle lies, and puts those
    /// of a face together. `of_bodies` has a list for each body, in the order
    /// of the triangles; the bodies stay one after the other.
    #[doc(hidden)]
    pub fn sort_by_face(&mut self, of_bodies: &[Vec<u32>]) {
        let faces = of_bodies.concat();
        if faces.len() != self.skin.triangles.len() {
            return;
        }
        let mut order = Vec::with_capacity(faces.len());
        for own in of_bodies {
            let first = order.len();
            let sorted = face_order(own, self.skin.parabolic).into_iter();
            order.extend(sorted.map(|t| first + t));
        }
        let mut place = vec![0; order.len()];
        for (new, old) in order.iter().enumerate() {
            place[*old] = new as u32;
        }
        for step in &mut self.steps {
            step.hidden.iter_mut().for_each(|t| *t = place[*t as usize]);
            step.hidden.sort_unstable();
        }
        self.skin = Arc::new(Skin {
            nodes: self.skin.nodes.clone(),
            triangles: order.iter().map(|t| self.skin.triangles[*t]).collect(),
            parabolic: self.skin.parabolic,
            faces: order.iter().map(|t| faces[*t]).collect(),
        });
    }

    /// Shares the skin of `other` when it is the same one: studies on one
    /// mesh keep (and store) its nodes once.
    #[doc(hidden)]
    pub fn share_skin(&mut self, other: &Fields) {
        if self.skin == other.skin {
            self.skin = other.skin.clone();
        }
    }
}

/// The order that puts the triangles of a face together: what a list of one
/// entry per triangle of the solver's skin has to be brought into to go
/// with [`Skin::triangles`]. The fours of a parabolic element face stay
/// together.
#[doc(hidden)]
pub fn face_order(faces: &[u32], parabolic: bool) -> Vec<usize> {
    let group = if parabolic { 4 } else { 1 };
    let mut order: Vec<usize> = (0..faces.len()).collect();
    order.sort_by_key(|t| (faces[t / group * group], *t));
    order
}

/// Solutions on one mesh, each so many times, added up. `None` when they
/// are not on one mesh or have no stresses.
#[doc(hidden)]
pub fn combine(parts: &[(f64, &Fields)]) -> Option<Fields> {
    let (_, first) = parts.first()?;
    let nodes = first.skin.nodes.len();
    let mut displacement = vec![DVec3::ZERO; nodes];
    let mut stress = vec![[0.0; 6]; nodes];
    let mut free_strain = Vec::new();
    for (factor, f) in parts {
        let step = f.steps.first()?;
        let fits = step.displacement.len() == nodes && step.stress.len() == nodes;
        if !fits || f.skin != first.skin {
            return None;
        }
        for (sum, d) in displacement.iter_mut().zip(&step.displacement) {
            *sum += *d * *factor;
        }
        if !step.free_strain.is_empty() {
            free_strain.resize(nodes, 0.0);
        }
        for (sum, e) in free_strain.iter_mut().zip(&step.free_strain) {
            *sum += e * factor;
        }
        for (sum, s) in stress.iter_mut().zip(&step.stress) {
            for (sum, v) in sum.iter_mut().zip(s) {
                *sum += v * factor;
            }
        }
    }
    Some(Fields {
        skin: first.skin.clone(),
        steps: vec![Step {
            at: 0.0,
            von_mises: stress.iter().map(von_mises).collect(),
            displacement,
            stress,
            free_strain,
            ..Step::default()
        }],
    })
}

impl Skin {
    pub fn bounds(&self) -> (DVec3, DVec3) {
        let first = self.nodes.first().copied().unwrap_or(DVec3::ZERO);
        (self.nodes.iter()).fold((first, first), |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    }

    /// The edges of the elements on the skin, each once. The triangle in
    /// the middle of a parabolic face is left out: its sides are no edges
    /// of the element.
    pub fn edges(&self) -> Vec<[u32; 2]> {
        let group = if self.parabolic { 4 } else { 1 };
        let mut out = Vec::with_capacity(self.triangles.len() * 3 / 2);
        for face in self.triangles.chunks(group) {
            let corners = if self.parabolic && face.len() == 4 {
                &face[..3]
            } else {
                face
            };
            let inner =
                |a: u32, b: u32| corners.len() == 3 && face[3].contains(&a) && face[3].contains(&b);
            for t in corners {
                for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
                    if !inner(a, b) {
                        out.push([a.min(b), a.max(b)]);
                    }
                }
            }
        }
        out.sort_unstable();
        out.dedup();
        out
    }
}
