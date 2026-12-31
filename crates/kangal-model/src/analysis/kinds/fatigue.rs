// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fatigue study: how often the loads of a static or combined case can come
//! and go before the part cracks (docs/design/study-kinds.md, "Fatigue").

use super::as_made::AsMade;
use super::heat::gives_temperature;
use super::judging::{BelowCurve, CountedStress, Judging, MeanRule, Reserve, StrainMeanRule};
use super::notch::{EventsMeet, NotchRule};
use super::{is_elastic, Basis, Family, Held, Kind, Shows, StudyKind};
use crate::analysis::burst::WARMTH;
use crate::analysis::forms::{FieldForm, FRAME, THIN};
use crate::analysis::gives::OF_LIFE;
use crate::analysis::graph::{Feed, FeedChoice, RESIDUAL_FEED, SOLUTION};
use crate::analysis::{SensorKind::*, Study, Values};
use crate::units::Quantity;
use kangal_matdata::{Needs, Property, StudyKind as Needing};
use serde::{Deserialize, Serialize};

/// How the loads come and go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Repeats {
    /// From nothing to the case and back.
    #[default]
    ZeroToMax,
    /// From the case to its opposite and back.
    Reversed,
    /// Between the case and so many times of it, below 1.
    Ratio(f64),
    /// Cycles of many sizes: the table of the study says how large and how
    /// many in one repeat, each down to so many times its size.
    Levels(f64),
    /// As the table of the study says, moment after moment.
    History,
    /// From the case to a second one and back.
    Between,
    /// As the Load Events of the study say, each so many times.
    Events,
}

impl Repeats {
    pub const KEYS: &'static [&'static str] = &[
        "ana_comes_zero",
        "ana_comes_reversed",
        "ana_comes_ratio",
        "ana_comes_levels",
        "ana_comes_history",
        "ana_comes_between",
        "ana_comes_events",
    ];

    pub fn index(self) -> usize {
        match self {
            Repeats::ZeroToMax => 0,
            Repeats::Reversed => 1,
            Repeats::Ratio(_) => 2,
            Repeats::Levels(_) => 3,
            Repeats::History => 4,
            Repeats::Between => 5,
            Repeats::Events => 6,
        }
    }

    /// Do two or more cases take part, whose directions can differ?
    pub fn has_several(self) -> bool {
        matches!(self, Repeats::Between | Repeats::Events)
    }

    /// The one of row `index`, with its usual value.
    pub fn of_index(index: usize) -> Repeats {
        match index {
            1 => Repeats::Reversed,
            2 => Repeats::Ratio(0.1),
            3 => Repeats::Levels(-1.0),
            4 => Repeats::History,
            5 => Repeats::Between,
            6 => Repeats::Events,
            _ => Repeats::ZeroToMax,
        }
    }

    /// Lowest over highest load, where one number says it.
    pub fn ratio(self) -> Option<f64> {
        match self {
            Repeats::Ratio(r) | Repeats::Levels(r) => Some(r),
            _ => None,
        }
    }

    pub fn ratio_mut(&mut self) -> Option<&mut f64> {
        match self {
            Repeats::Ratio(r) | Repeats::Levels(r) => Some(r),
            _ => None,
        }
    }
}

/// What a fatigue case is asked.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Repeating {
    pub comes: Repeats,
    /// The repeats the part has to stand.
    pub wanted: f64,
    /// By local strains, for few cycles and yielding at notches; else by the
    /// S-N curve of the material.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_strain: bool,
    /// How the part differs from the bars its curve was measured with.
    #[serde(default, skip_serializing_if = "AsMade::is_usual")]
    pub made: AsMade,
    /// By which rules stresses and cycles count.
    #[serde(default, skip_serializing_if = "Judging::is_usual")]
    pub judged: Judging,
    /// The stress that counts at a sharp notch; not by local strains, which
    /// have a rule of their own.
    #[serde(default, skip_serializing_if = "NotchRule::is_usual")]
    pub notch: NotchRule,
    /// What the Load Events do to each other.
    #[serde(default, skip_serializing_if = "EventsMeet::is_usual")]
    pub meet: EventsMeet,
    /// Of a history: turns smaller than this part of its whole range are left
    /// out, 0 to 0.5.
    #[serde(default, skip_serializing_if = "is_none_left_out")]
    pub clean: f64,
}

fn is_none_left_out(part: &f64) -> bool {
    *part == 0.0
}

impl Repeating {
    pub const USUAL: Repeating = Repeating {
        comes: Repeats::ZeroToMax,
        wanted: 1e6,
        by_strain: false,
        made: AsMade::USUAL,
        judged: Judging {
            stress: CountedStress::Proposed,
            mean: MeanRule::Proposed,
            strain_mean: StrainMeanRule::LargestStress,
            below: BelowCurve::AsCurve,
            reserve: Reserve::Loads,
        },
        notch: NotchRule::Peak,
        meet: EventsMeet::Worst,
        clean: 0.0,
    };
    /// The largest part of a history that may be left out as small.
    pub const LARGEST_CLEAN: f64 = 0.5;

    /// Without what says nothing beside the rest.
    pub fn fitting(self) -> Repeating {
        let mut out = self;
        out.judged = self.judged.fitting(self.by_strain);
        if self.by_strain {
            out.notch = NotchRule::Peak;
        }
        // How the stress falls below the skin is counted there.
        if out.notch != NotchRule::Peak {
            out.made.size = None;
        }
        if self.comes != Repeats::Events {
            out.meet = EventsMeet::Worst;
        }
        if self.comes != Repeats::History {
            out.clean = 0.0;
        }
        out
    }

    fn is_usable(&self) -> bool {
        let ratio = (self.comes.ratio()).is_none_or(|r| r.is_finite() && r < 1.0);
        let rules = self.made.is_usable() && self.judged.is_usable(self.by_strain);
        let clean = (0.0..=Repeating::LARGEST_CLEAN).contains(&self.clean);
        let later = clean && self.notch.is_usable() && self.fitting() == *self;
        ratio && rules && later && self.wanted.is_finite() && self.wanted >= 1.0
    }
}

/// The stresses of a second case the loads go on to.
pub const SECOND: &str = "second";

/// Those of two more cases that Load Events can be made of.
pub const THIRD: &str = "third";
pub const FOURTH: &str = "fourth";

/// The stresses of a case that is always there: a tightened bolt, weight.
pub const CONSTANT: &str = "constant";

/// How far the direction of the largest pull turns while the loads come and
/// go: only of a solution in which it can.
pub static LIFE_TURN: FieldForm = FieldForm {
    id: "fatigue_direction_turn",
    name: "ana_life_turn",
    quantity: Quantity::Angle,
    is_size: true,
    is_directed: false,
    small_is_bad: false,
};

/// Does a study give the stresses of thin parts or frames, on their skin?
/// Those of plies are of many layers, not of one skin.
fn gives_wall_stress(s: &Study) -> bool {
    s.kind.form().is_some_and(|f| {
        let walls = [THIN.id, FRAME.id].contains(&f.of.id);
        let plies = f.of.id == THIN.id && f.settings.chosen("walls") == "layup";
        walls && !plies && f.settings.chosen("seeks") == "stresses"
    })
}

/// A case whose stresses grow with its loads.
fn grows(s: &Study) -> bool {
    s.stress_follows_loads() || gives_wall_stress(s)
}

/// Of another case with stresses, and what it is for.
const fn also(what: &'static str, name: &'static str, row: &'static str) -> Feed {
    Feed {
        what,
        name,
        row,
        needed: None,
        from: |s| s.gives_stress() || gives_wall_stress(s),
        same_mesh: false,
        adds_up: false,
        choice: FeedChoice::Whole,
    }
}

fn settings(kind: StudyKind) -> String {
    let StudyKind::Fatigue(r) = kind else {
        return String::new();
    };
    // What is usual is not said.
    let mut text = format!(
        "Fatigue(Repeating {{ comes: {:?}, wanted: {:?}, by_strain: {:?} }})",
        r.comes, r.wanted, r.by_strain
    );
    if !r.made.is_usual() {
        text += &r.made.stamp();
    }
    if !r.judged.is_usual() {
        text += &format!("{:?}", r.judged);
    }
    if !r.notch.is_usual() {
        text += &format!("notch {:?}", r.notch);
    }
    if !r.meet.is_usual() {
        text += &format!("events {:?}", r.meet);
    }
    if r.clean != 0.0 {
        text += &format!("clean {}", r.clean);
    }
    text
}

pub(super) const KIND: Kind = Kind {
    base: "Fatigue",
    family: Family::Life,
    question: "map_ask_fatigue",
    command: "ana_case_fatigue",
    prompt: "prompt_ana_case_fatigue",
    solution: "ana_tree_fatigue_solution",
    basis: Basis::Solutions,
    held: Held::ByInputs,
    restraints: |_| false,
    loads: None,
    needs_load: None,
    // What is missing for its curve is said by name when it is computed.
    has_values: is_elastic,
    needing: |kind| match kind {
        StudyKind::Fatigue(r) if r.by_strain => Some(Needs::of(Needing::StrainFatigue)),
        StudyKind::Fatigue(r) => {
            let mut needs = Needs::of(Needing::Fatigue);
            // The rule reads a strength the others do without.
            if r.judged.mean == MeanRule::Soderberg {
                needs = needs.require(Property::YieldStrength);
            }
            // The length of the material is made of its threshold.
            if r.notch.length() == Some(0.0) {
                needs.refining.insert(Property::CrackGrowth);
            }
            Some(needs)
        }
        _ => Some(Needs::of(Needing::Fatigue)),
    },
    feeds: &[
        Feed {
            needed: Some("ana_missing_stresses"),
            choice: FeedChoice::Factor,
            from: grows,
            ..also(SOLUTION, "ana_feed_solution", "f_ana_feed_stresses")
        },
        Feed {
            from: grows,
            ..also(SECOND, "ana_feed_second", "f_ana_feed_second")
        },
        Feed {
            from: grows,
            ..also(THIRD, "ana_feed_third", "f_ana_feed_third")
        },
        Feed {
            from: grows,
            ..also(FOURTH, "ana_feed_fourth", "f_ana_feed_fourth")
        },
        also(CONSTANT, "ana_feed_constant", "f_ana_feed_constant"),
        RESIDUAL_FEED,
        Feed {
            from: |s| gives_temperature(s.kind),
            choice: FeedChoice::Moment,
            ..also(WARMTH, "ana_feed_warmth", "f_ana_feed_warmth")
        },
    ],
    gives: &OF_LIFE,
    shows: Shows::Life,
    over_time: false,
    joints_open: false,
    refines: false,
    sensors: &[FatigueSafety, FatigueLife],
    first_sensors: 2,
    is_value: |v| matches!(v, Values::Fatigue(_)),
    is_usable: |kind| matches!(kind, StudyKind::Fatigue(r) if r.is_usable()),
    settings,
    reads_density: false,
};

/// Does `curve` say how large cycles are and how many: any order, all above
/// zero?
pub(super) fn are_levels(curve: &[[f64; 2]]) -> bool {
    let fits = |v: f64| v.is_finite() && v > 0.0;
    curve
        .iter()
        .all(|[size, cycles]| fits(*size) && fits(*cycles))
}
