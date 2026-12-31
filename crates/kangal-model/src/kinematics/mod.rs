// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mechanisms of a product (docs/design/kinematics.md): what is stored. A
//! mechanism has joints between components, a fixed part and commands; a
//! joint is held by assembly constraints of the product, which stay what
//! they are. `machine` moves the parts, `convert` makes joints from the
//! constraints two parts already have, `analysis` says what is missing, `range` goes through
//! a command's range for `trace`, `distance` and `swept`, `graph` gives speeds.

pub mod analysis;
mod axis;
pub mod belt;
mod between;
pub mod clashing;
pub mod clashing_between;
pub mod command_law;
pub mod convert;
pub mod distance;
pub mod drive;
pub mod edge_track;
mod even;
mod follow;
pub mod geometry;
pub mod graph;
pub mod keep;
pub mod machine;
pub mod on_curve;
pub mod range;
pub mod swept;
pub mod time_table;
pub mod trace;
pub mod way;

use crate::asm_constraint::ConstraintId;
use crate::asm_constraint::ElementRef;
use crate::product::{ComponentId, Placement, Product};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// The row of the simulation's slider, which time moves too.
pub const VALUE_ROW: &str = "f_kin_value";

/// The id of a mechanism: from the product's `next_id`, as components.
pub type MechanismId = u64;
/// The id of a joint, from the same numbers.
pub type JointId = u64;

/// What a mechanism of the product holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Mechanism {
    pub id: MechanismId,
    /// `Mechanism.1`, unique in the product.
    pub name: String,
    /// The sub-product whose components it moves (the product that was
    /// active when it was made); `None`: the product at the top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner: Option<ComponentId>,
    /// The part that stays where it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fixed: Option<ComponentId>,
    /// In the order they were made.
    #[serde(default)]
    pub joints: Vec<Joint>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// What a joint lets its parts do.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum JointKind {
    /// They turn about an axis.
    Revolute,
    /// They slide along a direction.
    Prismatic,
    /// They turn about an axis and slide along it.
    Cylindrical,
    /// They move as one.
    Rigid,
    /// They turn about a common point.
    Spherical,
    /// They slide and turn on a common plane.
    Planar,
    /// They turn about two axes that cross at a right angle.
    Universal,
    /// Two shafts that meet in a point and turn alike however they are bent
    /// (a constant-velocity joint); `shafts`: the direction of each in its own
    /// part.
    Even { shafts: [[f64; 3]; 2] },
    /// They turn about an axis and move along it by `pitch` mm a turn;
    /// negative: a left-hand thread.
    Screw { pitch: f64 },
    /// The angles of two revolute joints with a common part keep a ratio.
    Gear {
        first: JointId,
        second: JointId,
        /// The teeth (or pitch radii) of the wheel of each joint: only
        /// their ratio counts.
        sizes: [f64; 2],
        /// One wheel is inside the other: they turn the same way.
        internal: bool,
        /// How the angles stood to each other when the gear was made
        /// (radians): which teeth mesh.
        phase: f64,
    },
    /// A pinion on its rack: a turn of the revolute joint `turn` moves the
    /// prismatic joint `slide` by `travel` mm; negative: the other way.
    Rack {
        turn: JointId,
        slide: JointId,
        travel: f64,
        /// The length less what the turn has moved it, as they mesh, mm.
        phase: f64,
    },
    /// Two prismatic joints on one cable: the second moves `ratio` times as
    /// far as the first; negative: the other way.
    Cable {
        first: JointId,
        second: JointId,
        ratio: f64,
        /// The second length less `ratio` times the first, mm.
        phase: f64,
    },
    /// Two wheels of one belt or chain: the angles of two revolute joints with
    /// a common part keep the ratio of the radii. More wheels: `Joint::wheels`.
    Belt {
        first: JointId,
        second: JointId,
        /// To the line that does not stretch; of a chain the teeth do.
        radii: [f64; 2],
        /// The belt is crossed: the wheels turn opposite ways.
        crossed: bool,
        /// As that of a gear, radians.
        phase: f64,
    },
    /// A point of the first part stays on a curve of the second.
    PointCurve,
    /// Curves of the two parts, in parallel planes, touch.
    Rolling {
        /// They may slip on each other; else they roll.
        slips: bool,
    },
}

impl JointKind {
    /// Whether it stands on elements of its parts in place of constraints
    /// (`Joint::on`).
    pub fn on_curve(&self) -> bool {
        matches!(self, JointKind::PointCurve | JointKind::Rolling { .. })
    }

    /// The two joints a gear, a rack, a cable or a belt couples.
    pub fn couples(&self) -> Option<[JointId; 2]> {
        match *self {
            JointKind::Gear { first, second, .. }
            | JointKind::Cable { first, second, .. }
            | JointKind::Belt { first, second, .. } => Some([first, second]),
            JointKind::Rack { turn, slide, .. } => Some([turn, slide]),
            _ => None,
        }
    }

    /// The same gear, rack or cable between joints `a` and `b`.
    pub fn between(mut self, a: JointId, b: JointId) -> JointKind {
        match &mut self {
            JointKind::Gear { first, second, .. }
            | JointKind::Cable { first, second, .. }
            | JointKind::Belt { first, second, .. } => {
                (*first, *second) = (a, b);
            }
            JointKind::Rack { turn, slide, .. } => (*turn, *slide) = (a, b),
            _ => {}
        }
        self
    }

    /// Whether its two joints can be of the kinds `of`, and its numbers are
    /// sound.
    fn sound_couple(&self, of: [JointKind; 2]) -> bool {
        use JointKind::{Prismatic, Revolute};
        let some = |v: f64| v.is_finite() && v != 0.0;
        match *self {
            JointKind::Gear { sizes, phase, .. }
            | JointKind::Belt {
                radii: sizes,
                phase,
                ..
            } => {
                of == [Revolute, Revolute]
                    && sizes.iter().all(|s| s.is_finite() && *s > 0.0)
                    && phase.is_finite()
            }
            JointKind::Rack { travel, phase, .. } => {
                of == [Revolute, Prismatic] && some(travel) && phase.is_finite()
            }
            JointKind::Cable { ratio, phase, .. } => {
                of == [Prismatic, Prismatic] && some(ratio) && phase.is_finite()
            }
            _ => false,
        }
    }

    /// How its two joints stand to each other, of a gear, a rack or a cable.
    pub fn phase(mut self) -> Option<f64> {
        self.phase_mut().map(|p| *p)
    }

    pub fn phase_mut(&mut self) -> Option<&mut f64> {
        match self {
            JointKind::Gear { phase, .. }
            | JointKind::Rack { phase, .. }
            | JointKind::Cable { phase, .. }
            | JointKind::Belt { phase, .. } => Some(phase),
            _ => None,
        }
    }

    /// The base of its name (`Revolute.1`).
    pub fn name(&self) -> &'static str {
        match self {
            JointKind::Revolute => "Revolute",
            JointKind::Prismatic => "Prismatic",
            JointKind::Cylindrical => "Cylindrical",
            JointKind::Rigid => "Rigid",
            JointKind::Spherical => "Spherical",
            JointKind::Planar => "Planar",
            JointKind::Universal => "Universal",
            JointKind::Even { .. } => "Even",
            JointKind::Screw { .. } => "Screw",
            JointKind::Rack { .. } => "Rack",
            JointKind::Cable { .. } => "Cable",
            JointKind::Belt { .. } => "Belt",
            JointKind::PointCurve => "Point on Curve",
            JointKind::Rolling { .. } => "Rolling",
            JointKind::Gear { .. } => "Gear",
        }
    }

    /// The command that makes it (and names its icon).
    pub fn command(&self) -> &'static str {
        match self {
            JointKind::Revolute => "kin_revolute",
            JointKind::Prismatic => "kin_prismatic",
            JointKind::Cylindrical => "kin_cylindrical",
            JointKind::Rigid => "kin_rigid",
            JointKind::Spherical => "kin_spherical",
            JointKind::Planar => "kin_planar",
            JointKind::Universal => "kin_universal",
            JointKind::Even { .. } => "kin_even",
            JointKind::Screw { .. } => "kin_screw",
            JointKind::Rack { .. } => "kin_rack",
            JointKind::Cable { .. } => "kin_cable",
            JointKind::Belt { .. } => "kin_belt",
            JointKind::PointCurve => "kin_point_curve",
            JointKind::Rolling { .. } => "kin_rolling",
            JointKind::Gear { .. } => "kin_gear",
        }
    }

    /// The motions a command can drive, the usual one first.
    pub fn motions(&self) -> &'static [Motion] {
        match self {
            JointKind::Revolute => &[Motion::Angle],
            // Of a point on a curve: the length of the curve up to it.
            JointKind::Prismatic | JointKind::PointCurve => &[Motion::Length],
            JointKind::Cylindrical | JointKind::Screw { .. } => &[Motion::Angle, Motion::Length],
            _ => &[],
        }
    }
}

/// What a command drives.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Motion {
    /// The angle about the joint's axis, radians.
    Angle,
    /// The length along it, mm.
    Length,
}

impl Motion {
    /// The least and the most a new command goes to.
    pub fn limits(self) -> [f64; 2] {
        match self {
            Motion::Angle => [-std::f64::consts::TAU, std::f64::consts::TAU],
            Motion::Length => [-100.0, 100.0],
        }
    }
}

/// The command of a joint: the motion the simulation drives, within its
/// limits.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drive {
    pub motion: Motion,
    pub lower: f64,
    pub upper: f64,
}

impl Drive {
    /// Its limits are numbers in order.
    fn ordered(&self) -> bool {
        self.lower.is_finite() && self.upper.is_finite() && self.lower < self.upper
    }

    pub fn new(motion: Motion) -> Drive {
        let [lower, upper] = motion.limits();
        Drive {
            motion,
            lower,
            upper,
        }
    }
}

/// A joint of a mechanism.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Joint {
    pub id: JointId,
    /// `Revolute.1`, unique in its mechanism.
    pub name: String,
    pub kind: JointKind,
    /// The constraints that hold it (none of a gear).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<ConstraintId>,
    /// The two components it joins: its values are of the second relative
    /// to the first (none of a gear).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<ComponentId>,
    /// Where the second part was in the frame of the first when the joint
    /// was made: its angle and length are 0 there.
    #[serde(default)]
    pub zero: Placement,
    /// Values count the other way along the axis.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    /// The wheels of a belt after the first two, in the order it runs over them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub wheels: Vec<belt::BeltWheel>,
    /// Of a joint on curves: an element of its first part and one of its
    /// second.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub on: Vec<ElementRef>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<Drive>,
    /// How far it goes in a motion no command drives: the mechanism stops
    /// there.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<Drive>,
    /// The value of its command over time, a formula of `t` in seconds.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub law: Option<crate::law::LawExpr>,
    /// The same by a table over time, in place of `law`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<time_table::TimeTable>,
    /// Its angle at the last position kept, radians: how many whole turns
    /// it has made (the parts alone do not tell).
    #[serde(default, skip_serializing_if = "is_nil")]
    pub turned: f64,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl Joint {
    /// A joint of no parts yet.
    fn new(id: JointId, name: String, kind: JointKind) -> Joint {
        Joint {
            id,
            name,
            kind,
            constraints: Vec::new(),
            parts: Vec::new(),
            zero: Placement::IDENTITY,
            reversed: false,
            wheels: Vec::new(),
            on: Vec::new(),
            command: None,
            stops: Vec::new(),
            law: None,
            table: None,
            turned: 0.0,
            extra: Map::new(),
        }
    }
}

fn is_nil(v: &f64) -> bool {
    *v == 0.0
}

/// The first `base.N` that `taken` does not have.
pub(crate) fn free_name(base: &str, taken: impl Fn(&str) -> bool) -> String {
    (1..)
        .map(|k| format!("{base}.{k}"))
        .find(|n| !taken(n))
        .expect("a free name")
}

impl Mechanism {
    pub fn joint(&self, id: JointId) -> Option<&Joint> {
        self.joints.iter().find(|j| j.id == id)
    }

    /// The part both joints of a gear or a rack have, if they have one.
    pub fn common(&self, a: JointId, b: JointId) -> Option<ComponentId> {
        let (a, b) = (self.joint(a)?, self.joint(b)?);
        a.parts.iter().copied().find(|c| b.parts.contains(c))
    }

    /// Every component a joint has, each once.
    pub fn parts(&self) -> Vec<ComponentId> {
        let mut out: Vec<ComponentId> = Vec::new();
        for c in self.joints.iter().flat_map(|j| &j.parts) {
            if !out.contains(c) {
                out.push(*c);
            }
        }
        out
    }

    /// The joint whose command the table of `j` goes over; `None` for a joint
    /// without such a table. An error when that joint cannot lead: it needs a
    /// command of the motion the table was made for, and none that follows
    /// another one itself.
    pub fn lead_of(&self, j: &Joint) -> Result<Option<&Joint>, &'static str> {
        let Some(over) = j.table.as_ref().and_then(|t| t.over) else {
            return Ok(None);
        };
        let leads = |k: &&Joint| {
            k.id != j.id
                && k.command.is_some_and(|d| d.motion == over.motion)
                && k.table.as_ref().is_none_or(|t| t.over.is_none())
        };
        let lead = self.joint(over.joint).filter(leads);
        lead.map(Some).ok_or("err_kin_table_lead")
    }

    /// Removes joint `id`, the gears, racks and cables on it and the tables
    /// over it.
    pub fn remove_joint(&mut self, id: JointId) {
        for j in &mut self.joints {
            let over = j.table.as_ref().and_then(|t| t.over);
            if over.is_some_and(|o| o.joint == id) {
                j.table = None;
            }
            j.wheels.retain(|w| w.joint != id);
        }
        self.joints
            .retain(|j| j.id != id && !j.kind.couples().is_some_and(|c| c.contains(&id)));
    }
}

impl Product {
    pub fn mechanism(&self, id: MechanismId) -> Option<&Mechanism> {
        self.mechanisms.iter().find(|m| m.id == id)
    }

    pub fn mechanism_mut(&mut self, id: MechanismId) -> Option<&mut Mechanism> {
        self.mechanisms.iter_mut().find(|m| m.id == id)
    }

    /// The mechanism `id` is, or the one that has joint `id`.
    pub fn mechanism_of(&self, id: u64) -> Option<MechanismId> {
        self.mechanisms
            .iter()
            .find(|m| m.id == id || m.joint(id).is_some())
            .map(|m| m.id)
    }

    /// Whether `id` is a constraint, a mechanism, a joint, a cut, a weld, a row or a
    /// kept way of looking (what `constraint_item` makes a selection of).
    pub fn has_relation(&self, id: u64) -> bool {
        self.constraint(id).is_some()
            || self.mechanism_of(id).is_some()
            || self.cut(id).is_some()
            || self.seam(id).is_some()
            || self.feature_of(id).is_some()
            || self.look(id).is_some()
    }

    pub fn joint_mut(&mut self, id: JointId) -> Option<&mut Joint> {
        self.mechanisms
            .iter_mut()
            .flat_map(|m| &mut m.joints)
            .find(|j| j.id == id)
    }

    /// Removes the mechanisms and joints among `ids`.
    pub fn remove_kinematics(&mut self, ids: &[u64]) {
        self.mechanisms.retain(|m| !ids.contains(&m.id));
        for m in &mut self.mechanisms {
            for id in ids {
                m.remove_joint(*id);
            }
        }
    }

    /// A new mechanism of the components below `owner`, with the first
    /// component a Fix constraint holds as its fixed part.
    pub fn add_mechanism(&mut self, owner: Option<ComponentId>) -> MechanismId {
        let id = self.next_id.max(1);
        self.next_id = id + 1;
        let name = free_name("Mechanism", |n| self.mechanisms.iter().any(|m| m.name == n));
        let fixed = self
            .bodies(owner)
            .into_iter()
            .find(|&c| self.fixed_in(owner, c));
        self.mechanisms.push(Mechanism {
            id,
            name,
            owner,
            fixed,
            joints: Vec::new(),
            extra: Map::new(),
        });
        id
    }

    /// A new joint of mechanism `to`, held by `constraints`, at zero where
    /// its parts are now.
    pub fn add_joint(
        &mut self,
        to: MechanismId,
        kind: JointKind,
        constraints: Vec<ConstraintId>,
        parts: Vec<ComponentId>,
    ) -> Option<JointId> {
        let zero = match parts[..] {
            [a, b] => Placement::from_transform(&self.world(b)?.then(&self.world(a)?.inverse())),
            _ => Placement::IDENTITY,
        };
        let id = self.next_id.max(1);
        let m = self.mechanism_mut(to)?;
        let name = free_name(kind.name(), |n| m.joints.iter().any(|j| j.name == n));
        m.joints.push(Joint {
            constraints,
            parts,
            zero,
            ..Joint::new(id, name, kind)
        });
        self.next_id = id + 1;
        Some(id)
    }

    /// Whether id `c` is a component of the product, or inside an instance
    /// that is one. (An instance made rigid again keeps the joints on its
    /// inside; they are broken until it is flexible.)
    fn has_body(&self, c: ComponentId) -> bool {
        let outer = crate::asm_flexible::inner_of(c).map_or(c, |(holder, _)| holder);
        self.component(outer).is_some()
    }

    /// Drops what mechanisms have of components that are gone: `ids` are
    /// those left.
    pub(crate) fn prune_mechanisms(&mut self, ids: &[ComponentId]) {
        let there = |c: &ComponentId| {
            ids.contains(&crate::asm_flexible::inner_of(*c).map_or(*c, |(holder, _)| holder))
        };
        self.mechanisms
            .retain(|m| m.owner.is_none_or(|o| there(&o)));
        for m in &mut self.mechanisms {
            m.fixed = m.fixed.filter(|c| there(c));
            let gone: Vec<JointId> = m
                .joints
                .iter()
                .filter(|j| !j.parts.iter().all(there))
                .map(|j| j.id)
                .collect();
            for id in gone {
                m.remove_joint(id);
            }
        }
    }

    /// Do the mechanisms hold together: ids free and below `next_id`,
    /// joints with two components (a gear, a rack or a cable with two joints
    /// of its kinds), limits in order. `seen`: the ids in use. The
    /// i18n key and detail of what does not.
    pub(crate) fn check_mechanisms(
        &self,
        seen: &mut Vec<u64>,
    ) -> Result<(), (&'static str, String)> {
        let mut take = |id: u64| {
            if seen.contains(&id) || id >= self.next_id {
                return Err(("chk_mechanism_id", id.to_string()));
            }
            seen.push(id);
            Ok(())
        };
        for m in &self.mechanisms {
            take(m.id)?;
            if m.fixed.is_some_and(|c| !self.has_body(c)) {
                return Err(("chk_mechanism_joint", m.name.clone()));
            }
            for j in &m.joints {
                take(j.id)?;
                let kind = |id: JointId| m.joint(id).map(|k| k.kind);
                let sound = match j.kind.couples() {
                    Some([a, b]) => {
                        let of = kind(a).zip(kind(b)).filter(|_| a != b);
                        let mut seen = vec![a, b];
                        let more = j.wheels.iter().all(|w| {
                            let new = !seen.contains(&w.joint);
                            seen.push(w.joint);
                            let two = kind(a).zip(kind(w.joint));
                            let pair = j.with_first(w);
                            new && two
                                .zip(pair)
                                .is_some_and(|((a, b), k)| k.sound_couple([a, b]))
                        });
                        more && of.is_some_and(|(a, b)| j.kind.sound_couple([a, b]))
                    }
                    None => {
                        matches!(j.parts[..], [a, b] if a != b)
                            && j.parts.iter().all(|c| self.has_body(*c))
                            && j.wheels.is_empty()
                            && j.on.len() == if j.kind.on_curve() { 2 } else { 0 }
                            && (j.constraints.is_empty() || !j.kind.on_curve())
                            && !matches!(j.kind, JointKind::Screw { pitch }
                                if !pitch.is_finite() || pitch == 0.0)
                            && !matches!(j.kind, JointKind::Even { shafts }
                                if shafts.iter().any(|d| glam::DVec3::from_array(*d).try_normalize().is_none()))
                    }
                };
                let mut limits = j.command.iter().chain(&j.stops);
                let ordered = limits.all(|d| j.kind.motions().contains(&d.motion) && d.ordered());
                let told =
                    j.table.as_ref().is_none_or(|t| t.check().is_ok()) && m.lead_of(j).is_ok();
                if !sound
                    || !ordered
                    || !told
                    || j.zero.transform().is_none()
                    || !j.turned.is_finite()
                {
                    return Err(("chk_mechanism_joint", format!("{}\\{}", m.name, j.name)));
                }
            }
        }
        Ok(())
    }
}
