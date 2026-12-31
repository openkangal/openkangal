// SPDX-License-Identifier: AGPL-3.0-or-later
//! The response cases: a part that is shaken, steadily (Harmonic Response study), at
//! random (Random Vibration study), by a shock spectrum (Shock study) or as a
//! table over time says (Motion over Time study); docs/design/response-cases.md.

use super::{is_elastic, Basis, Family, Held, Kind, Repeating, Repeats, Shows, StudyKind};
use crate::analysis::gives::OF_RESPONSE;
use crate::analysis::graph::LOADED_FEED;
use crate::analysis::{ItemId, Load, Restraint, SensorKind::*, Setting, Study, Values};
use serde::{Deserialize, Serialize};
use std::f64::consts::TAU;

/// What shakes a part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ShakenBy {
    /// The loads of the study, all rising and falling together.
    Loads,
    /// What holds it moves along X, Y or Z.
    X,
    Y,
    #[default]
    Z,
}

impl ShakenBy {
    pub const ALL: [ShakenBy; 4] = [ShakenBy::Loads, ShakenBy::X, ShakenBy::Y, ShakenBy::Z];
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "ana_shaken_loads",
        "ana_shaken_x",
        "ana_shaken_y",
        "ana_shaken_z",
    ];

    pub fn index(self) -> usize {
        self.axis().map_or(0, |axis| axis + 1)
    }

    /// The axis its base moves along, 0 to 2; none: the loads swing.
    pub fn axis(self) -> Option<usize> {
        match self {
            ShakenBy::Loads => None,
            ShakenBy::X => Some(0),
            ShakenBy::Y => Some(1),
            ShakenBy::Z => Some(2),
        }
    }
}

/// How the largest values of the motions in a shock make one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Together {
    /// Near ones move together as much as their damping lets them (the
    /// complete quadratic combination).
    #[default]
    ByNearness,
    /// The root of the sum of the squares.
    Squares,
    /// The squares, and the products of those within 10 % of each other.
    Within10,
    /// All at the same time.
    AllAtOnce,
}

impl Together {
    pub const ALL: [Together; 4] = [
        Together::ByNearness,
        Together::Squares,
        Together::Within10,
        Together::AllAtOnce,
    ];
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "ana_sum_nearness",
        "ana_sum_squares",
        "ana_sum_within",
        "ana_sum_all",
    ];

    fn is_usual(&self) -> bool {
        *self == Together::default()
    }
}

/// How the parts of motions much stiffer than the shaking is fast add up with
/// the others in a shock: they go with the ground, at one time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stiff {
    /// As if they came by chance too.
    #[default]
    ByChance,
    /// More and more of them between two frequencies the spectrum has.
    ByFrequency,
    /// The ground's acceleration over that of the motion.
    ByGround,
}

impl Stiff {
    pub const ALL: [Stiff; 3] = [Stiff::ByFrequency, Stiff::ByGround, Stiff::ByChance];
    /// The text keys of their names.
    pub const KEYS: &'static [&'static str] = &[
        "ana_stiff_frequency",
        "ana_stiff_ground",
        "ana_stiff_chance",
    ];

    fn is_by_chance(&self) -> bool {
        *self == Stiff::ByChance
    }
}

/// How the supports of a part shake beside each other. All of them move along
/// the one axis with the same strength.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum SupportsGo {
    /// As one.
    #[default]
    AsOne,
    /// Each by itself, and between every two of them this part in common,
    /// 0 to 1.
    Apart(f64),
    /// A wave runs along the ground from one to the other.
    Wave(Running),
    /// Of a shock, nothing is known of it: what each support does by itself
    /// adds up. Never too low.
    Worst,
}

/// A wave that runs along the ground.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Running {
    /// The axis it runs along, 0 to 2.
    pub along: u8,
    /// So fast it is seen to run, mm/s; negative: against the axis.
    pub speed: f64,
    /// How much of its likeness it loses on the way, 0.2 to 0.4 in soil; 0:
    /// none, as of wheels on one road.
    pub loss: f64,
    /// The speed of shear waves in the ground, mm/s; it counts with the loss.
    pub shear: f64,
}

impl Running {
    /// Firm soil.
    pub const USUAL: Running = Running {
        along: 0,
        speed: 1e6,
        loss: 0.2,
        shear: 3e5,
    };

    fn is_usable(&self) -> bool {
        self.along < 3
            && self.speed.is_finite()
            && self.speed != 0.0
            && (0.0..=10.0).contains(&self.loss)
            && self.shear > 0.0
            && self.shear.is_finite()
    }
}

impl SupportsGo {
    fn is_as_one(&self) -> bool {
        *self == SupportsGo::AsOne
    }

    fn is_usable(&self) -> bool {
        match self {
            SupportsGo::AsOne | SupportsGo::Worst => true,
            SupportsGo::Apart(link) => (0.0..=1.0).contains(link),
            SupportsGo::Wave(w) => w.is_usable(),
        }
    }
}

/// Damping by mass and stiffness: `Shaking::damping` holds at the first of two
/// frequencies and `ratio` at the second.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct TwoDampings {
    /// Hz.
    pub from: f64,
    pub to: f64,
    pub ratio: f64,
}

impl TwoDampings {
    pub const USUAL: TwoDampings = TwoDampings {
        from: 10.0,
        to: 1000.0,
        ratio: 0.02,
    };

    /// The two numbers, 1/s and s, when neither is negative.
    pub fn numbers(&self, first: f64) -> Option<[f64; 2]> {
        let (a, b) = (TAU * self.from, TAU * self.to);
        let beta = 2.0 * (b * self.ratio - a * first) / (b * b - a * a);
        let alpha = 2.0 * a * first - beta * a * a;
        let sound = self.from > 0.0 && self.to > self.from && self.ratio > 0.0 && self.ratio < 1.0;
        (sound && alpha >= 0.0 && beta >= 0.0 && beta.is_finite()).then_some([alpha, beta])
    }
}

/// How a part is shaken; the table that goes with it is `Study::curve`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Shaking {
    pub by: ShakenBy,
    /// So many of its lowest natural motions are taken.
    pub modes: u32,
    /// Of the critical damping, the same for every motion.
    pub damping: f64,
    /// Each motion loses by the materials it strains; `damping` is that of a
    /// material without its own.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_material: bool,
    /// Of a shock.
    #[serde(default, skip_serializing_if = "Together::is_usual")]
    pub sum: Together,
    /// Of supports that shake it only this restraint moves, the others stand
    /// still.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub only: Option<ItemId>,
    /// How much random loads know of each other: 1: they rise and fall
    /// together; 0: each goes its own way.
    #[serde(default = "together")]
    pub link: f64,
    /// Of a shock.
    #[serde(default, skip_serializing_if = "Stiff::is_by_chance")]
    pub stiff: Stiff,
    /// Of a random vibration or a shock of the supports.
    #[serde(default, skip_serializing_if = "SupportsGo::is_as_one")]
    pub beside: SupportsGo,
    /// Of a shock of supports that do not shake as one: the largest way of the
    /// ground, mm; 0: not said yet.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub ground: f64,
    /// `damping` grows or falls with the frequency.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub second: Option<TwoDampings>,
}

fn is_nothing(v: &f64) -> bool {
    *v == 0.0
}

fn together() -> f64 {
    1.0
}

impl Shaking {
    pub const USUAL: Shaking = Shaking {
        by: ShakenBy::Z,
        modes: 20,
        damping: 0.02,
        by_material: false,
        sum: Together::ByNearness,
        only: None,
        link: 1.0,
        // What a new case starts with; a file without it means by chance.
        stiff: Stiff::ByFrequency,
        beside: SupportsGo::AsOne,
        ground: 0.0,
        second: None,
    };
    pub const MOST_MODES: u32 = 100;

    fn is_usable(&self) -> bool {
        (1..=Shaking::MOST_MODES).contains(&self.modes)
            && self.damping > 0.0
            && self.damping < 1.0
            && (0.0..=1.0).contains(&self.link)
            && self.beside.is_usable()
            && self.ground >= 0.0
            && self.ground.is_finite()
            && (self.second).is_none_or(|s| s.numbers(self.damping).is_some())
    }

    /// Do its supports each shake by themselves?
    pub fn is_beside(&self) -> bool {
        self.by.axis().is_some() && self.beside != SupportsGo::AsOne
    }

    fn stamp(&self) -> String {
        let mut text = format!(
            "{:?} {} {} {:?} {} ",
            self.by, self.modes, self.damping, self.only, self.link
        );
        if self.by_material {
            text += "by material ";
        }
        if !self.sum.is_usual() {
            text += &format!("{:?} ", self.sum);
        }
        if !self.stiff.is_by_chance() {
            text += &format!("stiff {:?} ", self.stiff);
        }
        if self.is_beside() {
            text += &format!("beside {:?} {} ", self.beside, self.ground);
        }
        if let Some(own) = self.second {
            text += &format!("damping {own:?} ");
        }
        text
    }
}

/// A steady shaking of one frequency after the other.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sweep {
    pub shaking: Shaking,
    /// Hz.
    pub from: f64,
    pub to: f64,
    /// Worked out by the full equations, with every damper and the loss of
    /// every body as they are, instead of by natural motions.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub full: bool,
    /// Which frequencies are looked at, beside those round each natural one.
    #[serde(default, skip_serializing_if = "Looked::is_usual")]
    pub looked: Looked,
    /// So many octaves it runs through in a minute, up or down; 0: it stays
    /// at a frequency as long as is needed. With it the cycles are kept for
    /// the life.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub rate: f64,
}

/// The frequencies of a sweep.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Looked {
    /// So many even steps.
    Even(u32),
    /// So many in each octave.
    PerOctave(u32),
}

impl Default for Looked {
    fn default() -> Looked {
        Looked::Even(200)
    }
}

impl Looked {
    pub const MOST: u32 = 2000;

    fn is_usual(&self) -> bool {
        *self == Looked::default()
    }

    pub fn count(self) -> u32 {
        match self {
            Looked::Even(n) | Looked::PerOctave(n) => n,
        }
    }
}

impl Sweep {
    /// How long it takes from one end to the other, h; `None`: it does not run.
    pub fn hours(&self) -> Option<f64> {
        let runs = self.rate > 0.0 && self.from > 0.0;
        runs.then(|| (self.to / self.from).log2() / self.rate / 60.0)
    }

    pub const USUAL: Sweep = Sweep {
        shaking: Shaking::USUAL,
        from: 10.0,
        to: 2000.0,
        full: false,
        looked: Looked::Even(200),
        rate: 0.0,
    };

    fn is_usable(&self) -> bool {
        let begins = match self.looked {
            Looked::Even(_) => self.from >= 0.0,
            Looked::PerOctave(_) => self.from > 0.0,
        };
        self.shaking.is_usable()
            && begins
            && self.to > self.from
            && self.to.is_finite()
            && (1..=Looked::MOST).contains(&self.looked.count())
            && self.rate >= 0.0
            && self.rate.is_finite()
            && (self.rate == 0.0 || self.from > 0.0)
    }
}

/// A shaking that its table follows over time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Following {
    pub shaking: Shaking,
    /// s.
    pub end: f64,
}

impl Following {
    pub const USUAL: Following = Following {
        shaking: Shaking::USUAL,
        end: 0.1,
    };

    fn is_usable(&self) -> bool {
        self.shaking.is_usable() && self.end > 0.0 && self.end.is_finite()
    }
}

/// What all four have in common.
const COMMON: Kind = Kind {
    base: "",
    family: Family::Vibration,
    question: "",
    command: "",
    prompt: "",
    solution: "ana_tree_response_solution",
    basis: Basis::Mesh,
    // Its loads can shake it while nothing holds it; see `lacks_base`.
    held: Held::CanFloat,
    restraints: Restraint::holds_or_leads,
    // Warmth does not shake a part.
    loads: Some(|l| l.is_of_structure() && !matches!(l, Load::Temperature(_))),
    needs_load: None,
    has_values: is_elastic,
    needing: |_| None,
    feeds: &[LOADED_FEED],
    gives: &OF_RESPONSE,
    shows: Shows::Largest,
    over_time: false,
    joints_open: false,
    refines: false,
    sensors: &[
        MaxVonMises,
        MaxDisplacement,
        MaxAcceleration,
        Mass,
        VonMisesAway,
    ],
    first_sensors: 3,
    is_value: |v| matches!(v, Values::Response(_)),
    is_usable: |_| false,
    settings: |_| String::new(),
    reads_density: true,
};

pub(super) const HARMONIC: Kind = Kind {
    base: "Harmonic Response",
    question: "map_ask_harmonic",
    command: "ana_case_harmonic",
    prompt: "prompt_ana_case_harmonic",
    is_usable: |kind| matches!(kind, StudyKind::Harmonic(s) if s.is_usable()),
    settings: |kind| match kind {
        StudyKind::Harmonic(s) => {
            let full = if s.full { "full " } else { "" };
            let mut text = format!("harmonic {}{} {} {full}", s.shaking.stamp(), s.from, s.to);
            if !s.looked.is_usual() {
                text += &format!("{:?} ", s.looked);
            }
            if s.rate > 0.0 {
                text += &format!("octaves {} ", s.rate);
            }
            text
        }
        _ => String::new(),
    },
    ..COMMON
};

pub(super) const RANDOM: Kind = Kind {
    base: "Random Vibration",
    question: "map_ask_random",
    command: "ana_case_random",
    prompt: "prompt_ana_case_random",
    is_usable: |kind| matches!(kind, StudyKind::Random(s) if s.is_usable() && s.beside != SupportsGo::Worst),
    settings: |kind| match kind {
        StudyKind::Random(s) => format!("random {}", s.stamp()),
        _ => String::new(),
    },
    ..COMMON
};

pub(super) const SHOCK: Kind = Kind {
    base: "Shock",
    question: "map_ask_shock",
    command: "ana_case_shock",
    prompt: "prompt_ana_case_shock",
    // A shock spectrum is that of a moving base.
    held: Held::Must,
    loads: None,
    is_usable: |kind| matches!(kind, StudyKind::Shock(s) if s.is_usable() && s.by != ShakenBy::Loads),
    settings: |kind| match kind {
        StudyKind::Shock(s) => format!("shock {}", s.stamp()),
        _ => String::new(),
    },
    ..COMMON
};

pub(super) const MOTION: Kind = Kind {
    base: "Motion over Time",
    question: "map_ask_motion",
    command: "ana_case_motion",
    prompt: "prompt_ana_case_motion",
    is_usable: |kind| matches!(kind, StudyKind::MotionOverTime(s) if s.is_usable()),
    settings: |kind| match kind {
        StudyKind::MotionOverTime(s) => format!("motion {}{} ", s.shaking.stamp(), s.end),
        _ => String::new(),
    },
    ..COMMON
};

impl StudyKind {
    /// How a response case is shaken; none for the other kinds.
    pub fn shaking(mut self) -> Option<Shaking> {
        self.shaking_mut().copied()
    }

    pub fn shaking_mut(&mut self) -> Option<&mut Shaking> {
        match self {
            StudyKind::Harmonic(s) => Some(&mut s.shaking),
            StudyKind::MotionOverTime(s) => Some(&mut s.shaking),
            StudyKind::Random(s) | StudyKind::Shock(s) => Some(s),
            _ => None,
        }
    }

    /// Can one of its supports move while the others stand still? A shock
    /// spectrum is that of a base that moves as one.
    pub fn can_move_one(self) -> bool {
        let moves = (self.shaking()).is_some_and(|s| s.by.axis().is_some() && !s.is_beside());
        moves && !matches!(self, StudyKind::Shock(_))
    }

    /// Can its supports shake each by itself?
    pub fn can_shake_beside(self) -> bool {
        let base = self.shaking().is_some_and(|s| s.by.axis().is_some());
        base && self.has_spectrum()
    }

    /// Can each of its loads run ahead of the others?
    pub fn has_phases(self) -> bool {
        matches!(self, StudyKind::Harmonic(s) if s.shaking.by == ShakenBy::Loads)
    }

    /// Is its table read in a diagram with logarithmic axes, and needed?
    pub fn has_spectrum(self) -> bool {
        matches!(self, StudyKind::Random(_) | StudyKind::Shock(_))
    }

    /// The table a described kind asks for with its settings.
    pub fn form_table(self) -> Option<&'static Setting> {
        self.form()?.settings.table()
    }

    /// Can a table go with it?
    pub fn has_table(self) -> bool {
        self.shaking().is_some() || self.loads_by_table() || self.form_table().is_some()
    }

    /// Is it a fatigue case whose loads come and go as a table says?
    fn loads_by_table(self) -> bool {
        matches!(
            self,
            StudyKind::Fatigue(r) if matches!(r.comes, Repeats::Levels(_) | Repeats::History)
        )
    }

    /// Can it be read as a table that goes with this kind?
    pub fn takes_curve(self, curve: &[[f64; 2]]) -> bool {
        if let StudyKind::Fatigue(Repeating {
            comes: Repeats::Levels(_),
            ..
        }) = self
        {
            return super::fatigue::are_levels(curve);
        }
        let least = if self.has_spectrum() {
            f64::MIN_POSITIVE
        } else {
            0.0
        };
        let own = |p: &[f64; 2]| {
            p[0].is_finite() && p[0] >= least && p[1].is_finite() && {
                // Over time a load can pull after it has pushed.
                let over_time = matches!(
                    self,
                    StudyKind::MotionOverTime(_) | StudyKind::Fatigue(_) | StudyKind::Form(_)
                );
                over_time || p[1] >= least
            }
        };
        let rises = curve.windows(2).all(|w| w[0][0] <= w[1][0]);
        curve.is_empty() || (self.has_table() && rises && curve.iter().all(own))
    }
}

impl Study {
    /// Do the loads in it do anything? Not when its base is shaken.
    pub fn loads_count(&self) -> bool {
        let shaking = self.kind.shaking();
        shaking.is_none_or(|s| s.by == ShakenBy::Loads)
    }

    /// Is it without the table it cannot do without?
    pub fn lacks_curve(&self) -> bool {
        let kind = self.kind;
        let needed = kind.has_spectrum() || kind.loads_by_table() || kind.form_table().is_some();
        (needed && self.curve.is_empty()) || self.lacks_course()
    }

    /// Is it to be shaken by what holds it, and nothing does?
    pub fn lacks_base(&self) -> bool {
        let base = self.kind.shaking().is_some_and(|s| s.by.axis().is_some());
        base && self.restraints.iter().all(|r| r.what.is_of_rotor())
    }

    /// Is it to be shaken by its loads, and has none?
    pub fn lacks_shaking_load(&self) -> bool {
        self.kind.shaking().is_some() && self.loads_count() && self.acting_loads().next().is_none()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_table_fits_its_kind() {
        let random = StudyKind::Random(Shaking::USUAL);
        let motion = StudyKind::MotionOverTime(Following::USUAL);
        assert!(random.takes_curve(&[[20.0, 0.01], [80.0, 0.04]]));
        // No logarithm of nothing.
        assert!(!random.takes_curve(&[[0.0, 0.01], [80.0, 0.04]]));
        assert!(!random.takes_curve(&[[20.0, 0.0], [80.0, 0.04]]));
        // A jump, and a pull after the push.
        assert!(motion.takes_curve(&[[0.0, 0.0], [0.0, 1.0], [0.01, -1.0]]));
        assert!(!motion.takes_curve(&[[0.01, 1.0], [0.0, 1.0]]));
        assert!(!StudyKind::Static.takes_curve(&[[1.0, 1.0]]));
        assert!(StudyKind::Static.takes_curve(&[]));
        // Cycles of many sizes, the largest first, and a history.
        let of = |comes| {
            StudyKind::Fatigue(Repeating {
                comes,
                ..Repeating::USUAL
            })
        };
        let levels = of(Repeats::Levels(-1.0));
        assert!(levels.takes_curve(&[[1.0, 10.0], [0.5, 1000.0]]));
        assert!(!levels.takes_curve(&[[1.0, 0.0]]));
        assert!(of(Repeats::History).takes_curve(&[[0.0, 1.0], [1.0, -0.4]]));
        assert!(!of(Repeats::ZeroToMax).takes_curve(&[[0.0, 1.0], [1.0, -0.4]]));
    }
}
