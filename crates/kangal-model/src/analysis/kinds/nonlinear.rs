// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nonlinear Static study: a part that yields, bends far or is of rubber, loaded in
//! steps (docs/design/nonlinear-case.md).

use super::heat::gives_temperature;
use super::{is_elastic, Basis, Beside, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::OF_YIELDING;
use crate::analysis::graph::{Feed, FeedChoice, TEMPERATURE};
use crate::analysis::{FieldForm, SensorKind::*, Values};
use crate::units::Quantity;
use kangal_matdata::{Extra, Needs, Property, StudyKind as Needing};
use serde::{Deserialize, Serialize};

/// Which way the loads go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Way {
    /// From nothing to the largest.
    #[default]
    Up,
    /// And off again: what stays is what has yielded.
    UpAndOff,
    /// Up, to the opposite and up again: one whole cycle.
    ToAndFro,
    /// Each load and bolt as the table of steps says (`Study::steps`).
    Steps,
}

impl Way {
    pub const ALL: [Way; 4] = [Way::Up, Way::UpAndOff, Way::ToAndFro, Way::Steps];
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "ana_way_up",
        "ana_way_off",
        "ana_way_cycle",
        "ana_way_steps",
    ];

    /// The loads at its ends, as a part of the largest.
    fn ends(self) -> &'static [f64] {
        match self {
            Way::Up => &[1.0],
            Way::UpAndOff => &[1.0, 0.0],
            Way::ToAndFro => &[1.0, -1.0, 1.0],
            Way::Steps => &[],
        }
    }
}

/// The way beyond the largest load: the load is found and may fall.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Falling {
    /// It ends when the load has fallen to this part of its largest value.
    pub down_to: f64,
    /// No place moves further in one step, mm; 0: a hundredth of the size of
    /// the part.
    pub step: f64,
}

impl Falling {
    pub const USUAL: Falling = Falling {
        down_to: 0.5,
        step: 0.0,
    };

    fn is_usable(&self) -> bool {
        (0.0..=0.95).contains(&self.down_to) && self.step.is_finite() && self.step >= 0.0
    }
}

/// The part is a little bent before any load, as it would buckle.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Bent {
    /// Which buckling shape under its loads, counted from 1.
    pub shape: u32,
    /// How far the place that is off most is from the part as designed, mm.
    pub by: f64,
}

impl Bent {
    pub const MOST: u32 = 10;

    fn is_usable(&self) -> bool {
        (1..=Bent::MOST).contains(&self.shape) && self.by.is_finite() && self.by > 0.0
    }
}

/// The part is drawn as it is under its loads; the shape before them is looked
/// for.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawnLoaded {
    /// No place ends further than this from where it is drawn, mm; 0: a ten
    /// thousandth of the size of the part.
    pub within: f64,
    /// The study is run so many times at most in each way it is tried.
    pub rounds: u32,
}

impl DrawnLoaded {
    pub const USUAL: DrawnLoaded = DrawnLoaded {
        within: 0.0,
        rounds: 15,
    };
    pub const ROUNDS: [u32; 2] = [2, 60];

    fn is_usable(&self) -> bool {
        let [least, most] = DrawnLoaded::ROUNDS;
        self.within.is_finite() && self.within >= 0.0 && (least..=most).contains(&self.rounds)
    }
}

/// How far each place is from where it is drawn before the loads: only of a
/// part that is drawn as it is under them.
pub static FREE_SHAPE: FieldForm = FieldForm {
    id: "shape_before_load",
    name: "ana_free_shape",
    quantity: Quantity::Length,
    is_size: true,
    is_directed: true,
    small_is_bad: false,
};

/// A state that is kept.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reach {
    /// How many times the loads act.
    pub factor: f64,
    /// So long it takes from the state before, h.
    pub hours: f64,
}

/// How the loads of a nonlinear case act.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Loading {
    pub way: Way,
    /// The loads grow to so many times their size. A large number finds the
    /// load the part gives way at.
    pub times: f64,
    /// Metals yield along the curve of their material.
    pub yields: bool,
    /// Balance on the deformed shape, however far it moves.
    pub large: bool,
    /// So many states are kept on each way from one end to the next.
    pub kept: u32,
    /// The largest load stands for so long, h, and metals creep; 0: they do
    /// not.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub hours: f64,
    /// Followed beyond the largest load it can carry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beyond: Option<Falling>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bent: Option<Bent>,
    /// Weak damping leads it over a snap to its next balance.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub damped: bool,
    /// Bodies touch themselves where they fold, with this friction; absent: they
    /// go through themselves. Only with `large`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub itself: Option<f64>,
    /// Overlaps of faces that can part come little by little, over the first
    /// way or step.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub eased: bool,
    /// What is drawn is the shape under the loads. Only for loads that rise or
    /// go by steps.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub drawn: Option<DrawnLoaded>,
    /// The nodes inside a body go to better places when its elements get bad
    /// on the way. Only with `large`, and where the loads rise, come off or go
    /// to and fro.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub puts_right: bool,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

impl Loading {
    pub const USUAL: Loading = Loading {
        way: Way::Up,
        times: 1.0,
        yields: true,
        large: false,
        kept: 10,
        hours: 0.0,
        beyond: None,
        bent: None,
        damped: false,
        itself: None,
        eased: false,
        drawn: None,
        puts_right: false,
    };
    pub const KEPT: [u32; 2] = [1, 50];

    /// Can the drawn shape be the one under the loads? It is what the way
    /// ends in, so the loads must not have come off again.
    pub fn can_be_drawn_loaded(&self) -> bool {
        matches!(self.way, Way::Up | Way::Steps) && self.beyond.is_none() && self.bent.is_none()
    }

    /// Its loads go by the table of the study; what cannot go beside it, ends.
    pub fn go_by_steps(&mut self) {
        self.way = Way::Steps;
        self.beyond = None;
        self.hours = 0.0;
        self.puts_right = false;
    }

    /// Can elements be put right on the way as the loads go? Not where the
    /// shape before the loads is looked for node by node.
    pub fn may_put_right(&self) -> bool {
        let stays = self.beyond.is_none() && self.drawn.is_none();
        self.large && stays && !self.damped && self.way != Way::Steps
    }

    fn is_usable(&self) -> bool {
        let [least, most] = Loading::KEPT;
        let straight_up = self.way == Way::Up && self.hours == 0.0;
        self.times.is_finite()
            && self.times > 0.0
            && (least..=most).contains(&self.kept)
            && self.hours.is_finite()
            && self.hours >= 0.0
            && self.beyond.is_none_or(|b| straight_up && b.is_usable())
            && self.bent.is_none_or(|b| b.is_usable())
            && (self.itself).is_none_or(|f| self.large && f.is_finite() && f >= 0.0)
            && !(self.damped && (self.beyond.is_some() || self.hours > 0.0))
            && !(self.way == Way::Steps && self.hours > 0.0)
            && (self.drawn).is_none_or(|d| self.can_be_drawn_loaded() && d.is_usable())
            && !(self.puts_right && !self.may_put_right())
    }

    /// The states that are kept. Under a load that stands creep is fast at
    /// first, so the times between them grow.
    pub fn states(&self) -> Vec<Reach> {
        let at_once = |factor| Reach { factor, hours: 0.0 };
        let mut out: Vec<Reach> = self.factors().into_iter().map(at_once).collect();
        if self.hours > 0.0 {
            let until = |i: u32| self.hours * (f64::from(i) / f64::from(self.kept)).powi(2);
            let standing = (1..=self.kept).map(|i| Reach {
                factor: self.times,
                hours: until(i) - until(i - 1),
            });
            let up = self.kept as usize;
            out.splice(up..up, standing);
        }
        out
    }

    /// The factor of the loads at each state without the time.
    fn factors(&self) -> Vec<f64> {
        let mut out = Vec::new();
        let mut from = 0.0;
        for to in self.way.ends() {
            let part = |i: u32| f64::from(i) / f64::from(self.kept);
            out.extend((1..=self.kept).map(|i| self.times * (from + part(i) * (to - from))));
            from = *to;
        }
        out
    }
}

/// The values it reads: the curve, the strength when there is no curve, and
/// those of rubber; creep when the load stands.
pub(super) fn read(asked: Option<Loading>) -> Needs {
    let mut own = Needs::of(Needing::Plastic).with(Extra::YieldSafety);
    own.useful.insert(Property::Rubber);
    own.refining.insert(Property::SpecialLaw);
    own.refining.insert(Property::BreakingByState);
    // A step can last.
    if asked.is_some_and(|l| l.hours > 0.0 || l.way == Way::Steps) {
        own.useful.insert(Property::CreepRate);
        own.useful.insert(Property::Relaxation);
    }
    own
}

pub(super) const KIND: Kind = Kind {
    base: "Nonlinear Static",
    family: Family::Structure,
    question: "map_ask_nonlinear",
    command: "ana_case_nonlinear",
    prompt: "prompt_ana_case_nonlinear",
    solution: "ana_tree_nonlinear_solution",
    basis: Basis::Mesh,
    held: Held::Must,
    restraints: |r| !r.is_of_rotor() && !r.is_of_a_cut(),
    loads: Some(|l| l.is_of_structure()),
    needs_load: None,
    has_values: is_elastic,
    needing: |kind| match kind {
        StudyKind::Nonlinear(l) => Some(read(Some(l))),
        _ => Some(read(None)),
    },
    feeds: &[
        Feed {
            what: TEMPERATURE,
            name: "ana_feed_temperature",
            row: "f_ana_feed_temperature",
            needed: None,
            from: |s| gives_temperature(s.kind),
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Moment,
        },
        COURSE_FEED,
    ],
    gives: &OF_YIELDING,
    shows: Shows::Yielding(Beside::NOTHING),
    over_time: true,
    joints_open: true,
    refines: true,
    sensors: &[
        MaxDisplacement,
        MaxVonMises,
        PlasticStrain,
        LoadReached,
        Mass,
        VonMisesAway,
    ],
    first_sensors: 4,
    is_value: |v| matches!(v, Values::Nonlinear(_)),
    is_usable: |kind| matches!(kind, StudyKind::Nonlinear(l) if l.is_usable()),
    settings: |kind| match kind {
        StudyKind::Nonlinear(l) => {
            let mut text = format!(
                "nonlinear {:?} {} {} {} {} ",
                l.way, l.times, l.yields, l.large, l.kept
            );
            if l.hours > 0.0 {
                text += &format!("standing {} ", l.hours);
            }
            if let Some(b) = l.beyond {
                text += &format!("beyond {} {} ", b.down_to, b.step);
            }
            if let Some(b) = l.bent {
                text += &format!("bent {} {} ", b.shape, b.by);
            }
            if l.damped {
                text += "damped ";
            }
            if let Some(f) = l.itself {
                text += &format!("itself {f} ");
            }
            if l.eased {
                text += "eased ";
            }
            if let Some(d) = l.drawn {
                text += &format!("drawn loaded {} {} ", d.within, d.rounds);
            }
            if l.puts_right {
                text += "puts right ";
            }
            text
        }
        _ => String::new(),
    },
    reads_density: false,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loads_go_their_way_in_even_steps() {
        let of = |way| {
            let own = Loading {
                way,
                times: 2.0,
                kept: 2,
                ..Loading::USUAL
            };
            own.factors()
        };
        assert_eq!(of(Way::Up), [1.0, 2.0]);
        assert_eq!(of(Way::UpAndOff), [1.0, 2.0, 1.0, 0.0]);
        assert_eq!(of(Way::ToAndFro), [1.0, 2.0, 0.0, -2.0, 0.0, 2.0]);
    }

    #[test]
    fn the_largest_load_stands_before_it_comes_off() {
        let own = Loading {
            way: Way::UpAndOff,
            kept: 2,
            hours: 100.0,
            ..Loading::USUAL
        };
        let states = own.states();
        let of = |f: fn(&Reach) -> f64| states.iter().map(f).collect::<Vec<_>>();
        assert_eq!(of(|s| s.factor), [0.5, 1.0, 1.0, 1.0, 0.5, 0.0]);
        assert_eq!(of(|s| s.hours), [0.0, 0.0, 25.0, 75.0, 0.0, 0.0]);
        // A load that is looked for cannot stand, nor come off.
        let beyond = Some(Falling::USUAL);
        assert!(own.is_usable() && !Loading { beyond, ..own }.is_usable());
    }

    /// Files saved before have the stamp they had, and what comes off again is
    /// no shape under a load.
    #[test]
    fn a_shape_drawn_under_load_is_the_end_of_the_way() {
        let of = |l| (KIND.settings)(StudyKind::Nonlinear(l));
        assert!(!of(Loading::USUAL).contains("drawn"));
        let drawn = Some(DrawnLoaded::USUAL);
        let up = Loading {
            drawn,
            ..Loading::USUAL
        };
        assert!(up.is_usable() && of(up).ends_with("drawn loaded 0 15 "));
        let way = Way::UpAndOff;
        assert!(!Loading { way, ..up }.is_usable());
    }
}
