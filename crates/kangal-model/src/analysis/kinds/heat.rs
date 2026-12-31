// SPDX-License-Identifier: AGPL-3.0-or-later
//! Steady Heat study and Heat over Time: the temperatures of the part when they no
//! longer change, and while they do (docs/design/heat.md).

use super::FlowHeat;
use super::{has_all, Basis, Family, Held, Kind, OverTime, Shows, StudyKind};
use crate::analysis::bearing_feeds::HEAT_FEED;
use crate::analysis::course_feeds::COURSE_FEED;
use crate::analysis::gives::{OF_HEAT, OF_HEATING};
use crate::analysis::graph::{Feed, FeedChoice, FILM, LOSSES, TEMPERATURE};
use crate::analysis::{Load, SensorKind::*, Study, Values};
use kangal_matdata::{Needs, StudyKind as Needing};

impl OverTime {
    /// Ten minutes from room temperature.
    pub const USUAL: OverTime = OverTime {
        end: 600.0,
        start: 20.0,
        accuracy: 0.5,
        kept: 20,
        settles: None,
        until: None,
    };
    /// The fewest and the most moments kept.
    pub const KEPT: [u32; 2] = [2, 200];

    fn is_usable(&self) -> bool {
        let [least, most] = OverTime::KEPT;
        let above = |v: f64| v.is_finite() && v > 0.0;
        above(self.end)
            && above(self.accuracy)
            && self.start.is_finite()
            && self.start > -273.15
            && (least..=most).contains(&self.kept)
            && self.settles.is_none_or(above)
            && self.until.is_none_or(|t| t.is_finite() && t > -273.15)
    }
}

/// What a flow does to the walls it passes.
pub(in crate::analysis) const FILM_FEED: Feed = Feed {
    what: FILM,
    name: "ana_feed_film",
    row: "f_ana_feed_film",
    needed: None,
    from: |s| {
        let of_form = || s.kind.form().is_some_and(|f| f.gives_film());
        s.kind.flowing().is_some_and(|f| f.heat != FlowHeat::None) || of_form()
    },
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::BothWays,
};

/// What an alternating field or a wave loses in the bodies warms them.
const LOSSES_FEED: Feed = Feed {
    what: LOSSES,
    name: "ana_feed_losses",
    row: "f_ana_feed_losses",
    needed: None,
    from: |s| s.kind.form().is_some_and(|f| f.gives_heat()),
    same_mesh: false,
    adds_up: false,
    choice: FeedChoice::Factor,
};

pub(super) const STEADY: Kind = Kind {
    base: "Steady Heat",
    family: Family::Heat,
    question: "map_ask_heat",
    command: "ana_case_heat",
    prompt: "prompt_ana_case_heat",
    solution: "ana_tree_heat_solution",
    basis: Basis::Mesh,
    held: Held::Not,
    restraints: |_| false,
    loads: Some(|l| (l.is_heat() && !l.is_of_heating()) || l.is_heat_wall()),
    needs_load: Some((Load::sets_temperature, "ana_missing_heat")),
    has_values: |m| has_all(Needing::ThermalSteady, m),
    needing: |_| Some(Needs::of(Needing::ThermalSteady)),
    feeds: &[FILM_FEED, LOSSES_FEED, HEAT_FEED, COURSE_FEED],
    gives: &OF_HEAT,
    shows: Shows::Heat,
    over_time: false,
    joints_open: false,
    refines: true,
    sensors: &[Highest, Lowest, HeatIn, Mass],
    first_sensors: 3,
    is_value: |v| matches!(v, Values::Heat(h) if h.moments.is_empty()),
    is_usable: |_| true,
    settings: |_| "heat".into(),
    reads_density: false,
};

pub(super) const OVER_TIME: Kind = Kind {
    base: "Heat over Time",
    question: "map_ask_heating",
    command: "ana_case_heat_time",
    prompt: "prompt_ana_case_heat_time",
    loads: Some(|l| l.is_heat() || l.is_heat_wall()),
    needs_load: None,
    has_values: |m| has_all(Needing::ThermalTransient, m),
    needing: |_| Some(Needs::of(Needing::ThermalTransient)),
    feeds: &[
        Feed {
            what: TEMPERATURE,
            name: "ana_feed_start",
            row: "f_ana_feed_start",
            needed: None,
            from: |s| gives_temperature(s.kind),
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Moment,
        },
        Feed {
            choice: FeedChoice::Whole,
            ..FILM_FEED
        },
        LOSSES_FEED,
        HEAT_FEED,
        COURSE_FEED,
    ],
    gives: &OF_HEATING,
    over_time: true,
    is_value: |v| matches!(v, Values::Heat(h) if !h.moments.is_empty()),
    is_usable: |kind| match kind {
        StudyKind::HeatOverTime(t) => t.is_usable(),
        _ => false,
    },
    // An end that is not asked for changes nothing.
    settings: |kind| format!("{kind:?}").replace(", settles: None, until: None", ""),
    ..STEADY
};

impl Study {
    /// Do temperatures of another study strain its bodies?
    pub fn is_warmed(&self) -> bool {
        matches!(self.kind.about().shows, Shows::Stress | Shows::Yielding(_))
            && self.input(TEMPERATURE).is_some()
    }
}

/// Do temperatures come out of a study of `kind`?
pub(in crate::analysis) fn gives_temperature(kind: StudyKind) -> bool {
    matches!(kind, StudyKind::HeatSteady | StudyKind::HeatOverTime(_))
}
