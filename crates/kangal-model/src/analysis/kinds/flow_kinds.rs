// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow through a Part and Flow around a Part: their own settings, and what the
//! document and the dialogs know of the two kinds (docs/design/flow-case.md).

use super::flow::Flowing;
use super::flow_choices::FlowHeat;
use super::flow_medium::Medium;
use super::{has_all, Basis, Family, Held, Kind, Shows, StudyKind, Toward};
use crate::analysis::gives::OF_FLOW;
use crate::analysis::graph::{Feed, FeedChoice, BEGUN_FEED, TEMPERATURE};
use crate::analysis::{
    Load, SensorKind::*, Values, BLADED_DISC, BLOWING, GASES_IN, GRAIN_WALL, ICE_HEATER,
    MOVED_PART, SHINING_WALL, SPRAY_NOZZLE,
};
use crate::material::Material;
use kangal_matdata::{Needs, StudyKind as Needing};
use serde::{Deserialize, Serialize};

/// A flow through the hollow of the bodies.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ThroughFlow {
    pub flow: Flowing,
    /// The body is not the wall but the fluid itself.
    pub is_fluid: bool,
}

impl ThroughFlow {
    pub const USUAL: ThroughFlow = ThroughFlow {
        flow: Flowing {
            medium: Medium::Water,
            ..Flowing::USUAL
        },
        is_fluid: false,
    };
}

/// What the bodies in a stream stand on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum StandsOn {
    /// Nothing: the stream is all around.
    #[default]
    Nothing,
    /// A floor that is still, as under a building.
    Floor,
    /// A floor that goes with the stream, as the road under a car.
    Road,
}

impl StandsOn {
    pub const ALL: [StandsOn; 3] = [StandsOn::Nothing, StandsOn::Floor, StandsOn::Road];
    pub const KEYS: &'static [&'static str] =
        &["ana_stands_nothing", "ana_stands_floor", "ana_stands_road"];
}

/// A stream around the bodies.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct StreamAround {
    pub flow: Flowing,
    /// m/s; 0: only warm fluid that rises moves.
    pub speed: f64,
    pub toward: Toward,
    pub stands_on: StandsOn,
    /// How far its way is turned from `toward`, degrees: up, away from `down`, and then to
    /// the left of who goes with it and has `down` below.
    #[serde(default, skip_serializing_if = "is_straight")]
    pub angles: [f64; 2],
    /// The bodies are one half; the other is their mirror image beyond this side of them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<Toward>,
}

fn is_straight(angles: &[f64; 2]) -> bool {
    *angles == [0.0; 2]
}

impl StreamAround {
    pub const USUAL: StreamAround = StreamAround {
        flow: Flowing::USUAL,
        speed: 10.0,
        toward: Toward::X,
        stands_on: StandsOn::Nothing,
        angles: [0.0; 2],
        mirror: None,
    };

    /// Up for the stream: against `down`. One that goes along that has the next axis for it.
    pub fn up(&self) -> [f64; 3] {
        let down = self.flow.down;
        if self.toward.index() % 3 == down.index() % 3 {
            let mut out = [0.0; 3];
            out[(down.index() + 1) % 3] = 1.0;
            return out;
        }
        down.direction().map(|d| if d == 0.0 { 0.0 } else { -d })
    }

    /// The way it goes, of length one.
    pub fn way(&self) -> [f64; 3] {
        let (ahead, up) = (self.toward.direction(), self.up());
        let left: [f64; 3] = std::array::from_fn(|k| {
            let (i, j) = ((k + 1) % 3, (k + 2) % 3);
            up[i] * ahead[j] - up[j] * ahead[i]
        });
        let [climb, turn] = self.angles.map(|a| a.to_radians().sin_cos());
        std::array::from_fn(|k| climb.1 * (turn.1 * ahead[k] + turn.0 * left[k]) + climb.0 * up[k])
    }

    /// Can its angles and its mirror be?
    fn is_even(&self) -> bool {
        let good = |a: &f64| a.is_finite() && a.abs() < 90.0;
        let floor = self.stands_on != StandsOn::Nothing;
        let Some(side) = self.mirror.map(|m| m.index() % 3) else {
            return self.angles.iter().all(good) && !(floor && self.angles[0] != 0.0);
        };
        // The halves are alike when nothing goes, falls or stands across the mirror.
        let falls = floor || self.flow.heat == FlowHeat::Rising;
        self.angles.iter().all(good)
            && !(floor && self.angles[0] != 0.0)
            && self.way()[side].abs() < 1e-9
            && !(falls && self.flow.down.index() % 3 == side)
    }

    fn is_usable(&self) -> bool {
        let along = self.toward.index() % 3 == self.flow.down.index() % 3;
        let blows = self.speed > 0.0 || self.flow.heat == FlowHeat::Rising;
        let stands = self.stands_on == StandsOn::Nothing || !along;
        let burns = self.flow.burns.is_some();
        self.flow.is_usable()
            && !burns
            && !self.flow.age
            && self.flow.people.is_none()
            && self.speed.is_finite()
            && self.speed >= 0.0
            && blows
            && stands
            && self.is_even()
    }
}

/// Do the fluid and the bodies have what the settings ask for? Only heat in the
/// bodies asks something of their material (see [`StudyKind::reads_material`]).
fn conducts(m: &Material) -> bool {
    has_all(Needing::ThermalSteady, m)
}

/// What stands in a flow of either kind.
fn meets_flow(l: &Load) -> bool {
    let own = [
        BLADED_DISC.id,
        BLOWING.id,
        GASES_IN.id,
        GRAIN_WALL.id,
        ICE_HEATER.id,
        MOVED_PART.id,
        SHINING_WALL.id,
        SPRAY_NOZZLE.id,
    ];
    l.is_at_wall() || l.is_zone() || own.iter().any(|id| l.is_form(id))
}

const COMMON: Kind = Kind {
    base: "",
    family: Family::Flow,
    question: "",
    command: "",
    prompt: "",
    solution: "ana_tree_flow_solution",
    basis: Basis::Own,
    held: Held::Not,
    restraints: |_| false,
    loads: None,
    needs_load: None,
    has_values: conducts,
    needing: |kind| {
        let warms = kind.flowing().is_some_and(|f| f.warms_solid());
        warms.then(|| Needs::of(Needing::ThermalSteady))
    },
    feeds: &[
        Feed {
            what: TEMPERATURE,
            name: "ana_feed_walls",
            row: "f_ana_feed_walls",
            needed: None,
            from: |s| super::heat::gives_temperature(s.kind),
            same_mesh: false,
            adds_up: false,
            choice: FeedChoice::Moment,
        },
        BEGUN_FEED,
    ],
    gives: &OF_FLOW,
    shows: Shows::Flow,
    over_time: false,
    joints_open: false,
    refines: false,
    sensors: &[],
    first_sensors: 0,
    is_value: |v| matches!(v, Values::Flow(_)),
    is_usable: |_| false,
    settings: |kind| format!("{kind:?}"),
    reads_density: false,
};

pub(super) const THROUGH: Kind = Kind {
    base: "Flow through a Part",
    question: "map_ask_flow_through",
    command: "ana_case_flow_through",
    prompt: "prompt_ana_case_flow_through",
    loads: Some(|l| l.is_of_flow() || meets_flow(l)),
    needs_load: Some((Load::is_of_flow, "ana_missing_opening")),
    sensors: &[PressureLoss, FlowRate, Fastest, HeatIn],
    first_sensors: 3,
    is_usable: |kind| matches!(kind, StudyKind::FlowThrough(p) if p.flow.is_usable()),
    ..COMMON
};

pub(super) const AROUND: Kind = Kind {
    base: "Flow around a Part",
    question: "map_ask_flow_around",
    command: "ana_case_flow_around",
    prompt: "prompt_ana_case_flow_around",
    loads: Some(meets_flow),
    sensors: &[FlowForce, DragNumber, Fastest, HeatIn],
    first_sensors: 3,
    is_usable: |kind| matches!(kind, StudyKind::FlowAround(a) if a.is_usable()),
    ..COMMON
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stream_does_not_blow_into_its_floor() {
        let mut a = StreamAround {
            stands_on: StandsOn::Road,
            ..StreamAround::USUAL
        };
        assert!(a.is_usable());
        a.toward = Toward::Z;
        assert!(!a.is_usable());
        a.stands_on = StandsOn::Nothing;
        assert!(a.is_usable());
        // Still air moves only by its warmth.
        a.speed = 0.0;
        assert!(!a.is_usable());
        a.flow.heat = FlowHeat::Rising;
        assert!(a.is_usable());
    }

    #[test]
    fn a_stream_is_turned_up_and_to_its_left() {
        let mut a = StreamAround {
            angles: [30.0, 0.0],
            ..StreamAround::USUAL
        };
        let near = |v: [f64; 3], w: [f64; 3]| (0..3).all(|k| (v[k] - w[k]).abs() < 1e-12);
        let (s, c) = 30f64.to_radians().sin_cos();
        assert!(near(a.way(), [c, 0.0, s]), "{:?}", a.way());
        a.angles = [0.0, 30.0];
        assert!(near(a.way(), [c, s, 0.0]), "{:?}", a.way());
        a.angles = [30.0, 30.0];
        assert!((a.way().iter().map(|v| v * v).sum::<f64>() - 1.0).abs() < 1e-12);
        assert!(a.is_usable());
        a.stands_on = StandsOn::Floor;
        assert!(!a.is_usable(), "it would blow out of the floor");
    }

    #[test]
    fn a_mirror_stands_along_the_stream() {
        let mut a = StreamAround {
            mirror: Some(Toward::NegY),
            angles: [10.0, 0.0],
            ..StreamAround::USUAL
        };
        assert!(a.is_usable());
        a.angles = [0.0, 10.0];
        assert!(!a.is_usable());
        a.angles = [0.0; 2];
        a.mirror = Some(Toward::X);
        assert!(!a.is_usable());
        a.mirror = Some(Toward::Z);
        assert!(a.is_usable());
        a.stands_on = StandsOn::Road;
        assert!(!a.is_usable());
    }

    #[test]
    fn the_material_counts_only_for_heat_in_the_bodies() {
        let mut p = ThroughFlow::USUAL;
        assert!(!StudyKind::FlowThrough(p).reads_material());
        p.flow.in_solid = true;
        assert!(!StudyKind::FlowThrough(p).reads_material());
        p.flow.heat = FlowHeat::Carried;
        assert!(StudyKind::FlowThrough(p).reads_material());
        assert!(StudyKind::Static.reads_material());
    }
}
