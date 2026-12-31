// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drop Test and Impact study: a short blow, followed step by step as waves
//! run through the part (docs/design/impact-cases.md).

use super::{is_elastic, nonlinear, Basis, Family, Held, Kind, Shields, Shows, StudyKind, Thrown};
use crate::analysis::gives_impact::OF_IMPACT;
use crate::analysis::graph::STARTED_FEED;
use crate::analysis::{ItemId, Load, Restraint, SensorKind::*, Values};
use kangal_matdata::{Needs, Property};
use serde::{Deserialize, Serialize};

/// The way a body goes, along an axis of the part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Toward {
    X,
    Y,
    Z,
    NegX,
    NegY,
    #[default]
    NegZ,
}

impl Toward {
    pub const ALL: [Toward; 6] = [
        Toward::X,
        Toward::Y,
        Toward::Z,
        Toward::NegX,
        Toward::NegY,
        Toward::NegZ,
    ];
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "ana_toward_x",
        "ana_toward_y",
        "ana_toward_z",
        "ana_toward_neg_x",
        "ana_toward_neg_y",
        "ana_toward_neg_z",
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// Of length one.
    pub fn direction(self) -> [f64; 3] {
        let mut out = [0.0; 3];
        out[self.index() % 3] = if self.index() < 3 { 1.0 } else { -1.0 };
        out
    }
}

/// What a drop and an impact have in common.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Blow {
    pub toward: Toward,
    /// Another way than along an axis, any length: for a fall on an edge or
    /// a corner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub along: Option<[f64; 3]>,
    /// What flies also turns about its centre of mass: turns per minute,
    /// right-handed about `about`.
    #[serde(default)]
    pub turns: f64,
    #[serde(default)]
    pub about: Toward,
    /// Of all that touches.
    pub friction: f64,
    /// It is less while faces slide; absent: always the same.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sliding: Option<FrictionOfSliding>,
    /// A body touches itself where it folds; else it goes through itself.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub itself: bool,
    /// The analysed bodies that do not bend.
    #[serde(default, skip_serializing_if = "Shields::is_empty")]
    pub rigid: Shields,
    /// Small elements get up to this part of the mass of their body more, for
    /// longer steps; 0: none.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub added: f64,
    /// The force is also told through the filter of this channel class, Hz; 0: as
    /// it is only.
    #[serde(default, skip_serializing_if = "is_none")]
    pub filter: u32,
    /// Metals yield along the curve of their material.
    pub yields: bool,
    /// An element breaks at this plastic strain; 0: nothing breaks.
    pub breaks_at: f64,
    /// And at this largest pull, MPa, for brittle materials; 0: not by it.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub breaks_pull: f64,
    /// An element that allows less than this part of the first step in time
    /// is taken out; 0: none is.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub breaks_step: f64,
    /// How long it is followed, ms; 0: until it is clear of the floor.
    pub follow: f64,
    /// So many moments are kept, evenly spread.
    pub kept: u32,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

fn is_none(class: &u32) -> bool {
    *class == 0
}

/// Friction falls from that at rest to `friction` with the speed `v`, as
/// `exp(-falls v)`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrictionOfSliding {
    /// Of fast sliding.
    pub friction: f64,
    /// s/mm.
    pub falls: f64,
}

/// `d`, which is not zero, with length one.
pub(super) fn of_length_one(d: [f64; 3]) -> [f64; 3] {
    // First by the largest, so that no square is out of reach.
    let most = d.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    let d = d.map(|v| v / most);
    let long = d.iter().map(|v| v * v).sum::<f64>().sqrt();
    d.map(|v| v / long)
}

impl Blow {
    pub const USUAL: Blow = Blow {
        toward: Toward::NegZ,
        along: None,
        turns: 0.0,
        about: Toward::Z,
        friction: 0.0,
        sliding: None,
        itself: false,
        rigid: Shields::NONE,
        added: 0.0,
        filter: 0,
        yields: true,
        breaks_at: 0.0,
        breaks_pull: 0.0,
        breaks_step: 0.0,
        follow: 0.0,
        kept: 20,
    };
    pub const KEPT: [u32; 2] = [2, 100];
    /// More than half of the first step would take out sound elements.
    pub const LARGEST_STEP: f64 = 0.5;
    /// More added mass would make it another part.
    pub const MOST_ADDED: f64 = 0.05;
    /// The channel classes; the first is none.
    pub const CLASSES: [u32; 5] = [0, 60, 180, 600, 1000];

    fn is_usable(&self) -> bool {
        let [least, most] = Blow::KEPT;
        let sound = |v: f64| v.is_finite() && v >= 0.0;
        let way = |d: [f64; 3]| d.iter().all(|v| v.is_finite()) && d != [0.0; 3];
        self.along.is_none_or(way)
            && self.turns.is_finite()
            && sound(self.friction)
            && (self.sliding)
                .is_none_or(|s| sound(s.friction) && sound(s.falls) && s.friction <= self.friction)
            && (0.0..=Blow::MOST_ADDED).contains(&self.added)
            && Blow::CLASSES.contains(&self.filter)
            && sound(self.breaks_at)
            && sound(self.breaks_pull)
            && (0.0..=Blow::LARGEST_STEP).contains(&self.breaks_step)
            && sound(self.follow)
            && (least..=most).contains(&self.kept)
    }

    /// The way it goes, of length one.
    pub fn direction(&self) -> [f64; 3] {
        let Some(d) = self.along else {
            return self.toward.direction();
        };
        of_length_one(d)
    }

    fn stamp(&self) -> String {
        let mut text = format!(
            "{:?} {:?} {} {:?} {} {} {} {} {} ",
            self.toward,
            self.along,
            self.turns,
            self.about,
            self.friction,
            self.yields,
            self.breaks_at,
            self.follow,
            self.kept
        );
        if let Some(s) = self.sliding {
            text += &format!("sliding {} {} ", s.friction, s.falls);
        }
        if self.itself {
            text += "itself ";
        }
        if self.breaks_pull > 0.0 {
            text += &format!("pull {} ", self.breaks_pull);
        }
        if self.breaks_step > 0.0 {
            text += &format!("step {} ", self.breaks_step);
        }
        for id in self.rigid.ids() {
            text += &format!("rigid {id} ");
        }
        if self.added > 0.0 {
            text += &format!("added {} ", self.added);
        }
        if self.filter > 0 {
            text += &format!("filter {} ", self.filter);
        }
        text
    }
}

/// A fall onto a hard floor.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Fall {
    pub blow: Blow,
    /// mm.
    pub height: f64,
    /// Out of the floor, any length; absent: straight against the fall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub floor: Option<[f64; 3]>,
}

impl Fall {
    pub const USUAL: Fall = Fall {
        blow: Blow::USUAL,
        height: 1000.0,
        floor: None,
    };

    fn is_usable(&self) -> bool {
        let way = |d: [f64; 3]| d.iter().all(|v| v.is_finite()) && d != [0.0; 3];
        self.blow.is_usable()
            && self.height > 0.0
            && self.height.is_finite()
            && self.floor.is_none_or(way)
    }
}

/// Bodies that fly against a wall, one of them against the others, or all of
/// them against shields.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hit {
    pub blow: Blow,
    /// m/s.
    pub speed: f64,
    /// The body that flies against the others; absent: all of them fly
    /// against the shields, or without any against a hard wall.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flies: Option<ItemId>,
    /// The bodies that should hold what flies.
    #[serde(default, skip_serializing_if = "Shields::is_empty")]
    pub shields: Shields,
    /// What flies was let go by a body that turned: `speed` and the way and
    /// turning of `blow` do not count then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thrown: Option<Thrown>,
}

impl Hit {
    pub const USUAL: Hit = Hit {
        blow: Blow::USUAL,
        speed: 5.0,
        flies: None,
        shields: Shields::NONE,
        thrown: None,
    };

    fn is_usable(&self) -> bool {
        let thrown = self.thrown.is_none_or(|t| t.is_usable());
        self.blow.is_usable() && self.speed > 0.0 && self.speed.is_finite() && thrown
    }
}

/// The properties a blow reads.
fn read() -> Needs {
    let mut own = nonlinear::read(None);
    own.refining.insert(Property::BreakingStrain);
    own.refining.insert(Property::FastFlow);
    own
}

/// What both have in common.
const COMMON: Kind = Kind {
    base: "",
    family: Family::Structure,
    question: "",
    command: "",
    prompt: "",
    solution: "ana_tree_impact_solution",
    basis: Basis::Mesh,
    held: Held::Not,
    restraints: |_| false,
    loads: None,
    needs_load: None,
    has_values: is_elastic,
    needing: |_| Some(read()),
    feeds: &[STARTED_FEED],
    gives: &OF_IMPACT,
    shows: Shows::Yielding(super::Beside::NOTHING),
    over_time: true,
    joints_open: true,
    refines: false,
    sensors: &[MaxVonMises, PlasticStrain, FloorForce, Mass, VonMisesAway],
    first_sensors: 3,
    is_value: |v| matches!(v, Values::Impact(_)),
    is_usable: |_| false,
    settings: |_| String::new(),
    reads_density: true,
};

pub(super) const DROP: Kind = Kind {
    base: "Drop Test",
    question: "map_ask_drop",
    command: "ana_case_drop",
    prompt: "prompt_ana_case_drop",
    is_usable: |kind| matches!(kind, StudyKind::Drop(f) if f.is_usable()),
    settings: |kind| match kind {
        StudyKind::Drop(f) => {
            let floor = f
                .floor
                .map_or_else(String::new, |n| format!("floor {n:?} "));
            format!("drop {}{} {floor}", f.blow.stamp(), f.height)
        }
        _ => String::new(),
    },
    ..COMMON
};

pub(super) const IMPACT: Kind = Kind {
    base: "Impact",
    question: "map_ask_impact",
    command: "ana_case_impact",
    prompt: "prompt_ana_case_impact",
    // The body that is hit can be held, and a shaft can turn in its bearings.
    held: Held::CanFloat,
    restraints: |r| {
        let special = *r == Restraint::Wheel || r.is_of_point() || r.is_of_a_cut();
        !special && r.only_presses() != Some(true)
    },
    // Without a table they act from the start. A load of turning is that of a body whose
    // turning is held up, which nothing does here.
    loads: Some(|l| {
        l.is_of_structure() && !matches!(l, Load::Temperature(_) | Load::Rotation { .. })
    }),
    is_usable: |kind| matches!(kind, StudyKind::Impact(h) if h.is_usable()),
    settings: |kind| match kind {
        StudyKind::Impact(h) => {
            let mut out = format!("impact {}{} {:?} ", h.blow.stamp(), h.speed, h.flies);
            for shield in h.shields.ids() {
                out += &format!("shield {shield} ");
            }
            out + &h.thrown.map_or_else(String::new, |t| t.stamp())
        }
        _ => String::new(),
    },
    ..COMMON
};

impl StudyKind {
    /// The blow of a drop or an impact; none for the other kinds.
    pub fn blow(mut self) -> Option<Blow> {
        self.blow_mut().copied()
    }

    pub fn blow_mut(&mut self) -> Option<&mut Blow> {
        match self {
            StudyKind::Drop(f) => Some(&mut f.blow),
            StudyKind::Impact(h) => Some(&mut h.blow),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ways_go_along_the_axes() {
        for (i, toward) in Toward::ALL.into_iter().enumerate() {
            assert_eq!(toward.index(), i);
            let d = toward.direction();
            assert_eq!(d[i % 3], if i < 3 { 1.0 } else { -1.0 });
            assert_eq!(d.iter().map(|v| v.abs()).sum::<f64>(), 1.0);
        }
        let mut blow = Blow::USUAL;
        assert_eq!(blow.direction(), [0.0, 0.0, -1.0]);
        blow.along = Some([3e200, 0.0, -4e200]);
        let d = blow.direction();
        assert!((d[0] - 0.6).abs() < 1e-12 && (d[2] + 0.8).abs() < 1e-12);
        assert!(blow.is_usable());
        blow.along = Some([0.0; 3]);
        assert!(!blow.is_usable());
    }
}
