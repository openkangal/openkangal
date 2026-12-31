// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flow can be asked for beside its speeds and pressures: its course
//! over time, and small grains in it.

use super::flow_sprays::GrainActs;
use super::flow_steps::{FlowListener, FlowPace};
use serde::{Deserialize, Serialize};

/// Cells the flow may cross in a step, usually.
const CROSSED: f64 = 5.0;

fn usual_crossed() -> f64 {
    CROSSED
}

fn is_usual_crossed(v: &f64) -> bool {
    *v == CROSSED
}

fn is_even(v: &FlowPace) -> bool {
    *v == FlowPace::Even
}

/// How a flow is followed over time.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowOverTime {
    /// s.
    pub runs: f64,
    pub steps: u32,
    /// Moments kept for pictures.
    pub kept: u32,
    /// It begins at rest, not from the steady flow.
    pub from_rest: bool,
    /// Where heat runs through the bodies: how warm they are at the start, °C. Absent: as
    /// the steady flow makes them, or from rest as warm as what flows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bodies_at: Option<f64>,
    /// How long the steps are. Of steps that are found `steps` tells only where they begin to
    /// be looked for.
    #[serde(default, skip_serializing_if = "is_even")]
    pub pace: FlowPace,
    /// Cells the flow may cross in a step that is found.
    #[serde(default = "usual_crossed", skip_serializing_if = "is_usual_crossed")]
    pub crossed: f64,
    /// Means and swings are taken from here on, s. Absent: over the later half.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub means_from: Option<f64>,
    /// How far the pressure swings at this frequency, Hz, is shown everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tone: Option<f64>,
    /// Pressure and speed are followed at this place, mm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<[f64; 3]>,
    /// Around bodies: who hears the force that swings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listener: Option<FlowListener>,
}

impl FlowOverTime {
    pub const USUAL: FlowOverTime = FlowOverTime {
        runs: 1.0,
        steps: 200,
        kept: 20,
        from_rest: false,
        bodies_at: None,
        pace: FlowPace::Even,
        crossed: CROSSED,
        means_from: None,
        tone: None,
        place: None,
        listener: None,
    };
    pub const STEPS: [u32; 2] = [2, 100_000];
    pub const KEPT: [u32; 2] = [1, 60];

    pub(super) fn is_usable(&self) -> bool {
        let within = |v: u32, [least, most]: [u32; 2]| (least..=most).contains(&v);
        self.runs.is_finite()
            && self.runs > 0.0
            && within(self.steps, FlowOverTime::STEPS)
            && within(self.kept, FlowOverTime::KEPT)
            && (self.bodies_at).is_none_or(|t| t.is_finite() && t > -273.15)
            && self.crossed.is_finite()
            && self.crossed > 0.0
            && (self.means_from).is_none_or(|t| t.is_finite() && t >= 0.0)
            && self.tone.is_none_or(|f| f.is_finite() && f > 0.0)
            && (self.place).is_none_or(|p| p.iter().all(|v| v.is_finite()))
            && self.listener.is_none_or(|l| l.is_usable())
    }
}

/// What a wall does with a grain that hits it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum GrainAtWall {
    /// It stays there.
    #[default]
    Sticks,
    /// It keeps these parts of its speed square to the wall and along it, 0 to 1.
    Bounces { square: f64, along: f64 },
    /// Hard grains on metal, by how steeply they hit.
    HardOnMetal,
    /// Drops join a film on it; of those that hit harder than the Weber number `splashes` the
    /// part `thrown`, 0 to 1, comes back.
    Wets { splashes: f64, thrown: f64 },
}

impl GrainAtWall {
    pub const KEYS: &'static [&'static str] = &[
        "ana_grain_sticks",
        "ana_grain_bounces",
        "ana_grain_hard_on_metal",
        "ana_grain_wets",
    ];
    /// The Weber number a drop splashes from, and the part thrown back, in the window: orders
    /// of size no open source confirms.
    pub const SPLASH: [f64; 2] = [1000.0, 0.5];
    /// Parts of the speed a bounce begins with in the window.
    pub const KEEPS: [f64; 2] = [0.5, 0.8];

    /// Its place in [`GrainAtWall::KEYS`].
    pub fn index(self) -> usize {
        match self {
            GrainAtWall::Sticks => 0,
            GrainAtWall::Bounces { .. } => 1,
            GrainAtWall::HardOnMetal => 2,
            GrainAtWall::Wets { .. } => 3,
        }
    }

    pub fn of_index(index: usize) -> GrainAtWall {
        let [square, along] = GrainAtWall::KEEPS;
        let [splashes, thrown] = GrainAtWall::SPLASH;
        match index {
            1 => GrainAtWall::Bounces { square, along },
            2 => GrainAtWall::HardOnMetal,
            3 => GrainAtWall::Wets { splashes, thrown },
            _ => GrainAtWall::Sticks,
        }
    }

    fn is_usable(self) -> bool {
        let part = |v: f64| (0.0..=1.0).contains(&v);
        match self {
            GrainAtWall::Bounces { square, along } => part(square) && part(along),
            GrainAtWall::Wets { splashes, thrown } => {
                splashes.is_finite() && splashes >= 0.0 && part(thrown)
            }
            _ => true,
        }
    }
}

/// Grains of many sizes, after Rosin and Rammler: of the mass `exp(-(d / diameter)^evenness)`
/// is coarser than `d`.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GrainSpread {
    pub evenness: f64,
    /// None is smaller or larger, micrometres.
    pub least: f64,
    pub most: f64,
}

impl GrainSpread {
    pub const EVENNESS: [f64; 2] = [0.3, 20.0];

    /// Dust from a mill about `diameter`.
    pub fn about(diameter: f64) -> GrainSpread {
        GrainSpread {
            evenness: 1.5,
            least: 0.05 * diameter,
            most: 4.0 * diameter,
        }
    }

    fn is_usable(self) -> bool {
        let [low, high] = GrainSpread::EVENNESS;
        (low..=high).contains(&self.evenness)
            && self.least > 0.0
            && self.least < self.most
            && self.most.is_finite()
    }
}

fn is_nothing(seed: &u32) -> bool {
    *seed == 0
}

fn is_sticky(at: &GrainAtWall) -> bool {
    *at == GrainAtWall::Sticks
}

/// Small grains or drops the flow carries.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FlowGrains {
    /// Micrometres; of a spread the size 36.8 % of the mass is coarser than.
    pub diameter: f64,
    /// They differ in size.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spread: Option<GrainSpread>,
    /// kg/m³.
    pub density: f64,
    /// How many are followed.
    pub count: u32,
    /// They sink by their weight.
    pub sinks: bool,
    /// The eddies of a turbulent flow throw them about; no: they feel the mean flow alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub eddies: bool,
    /// What walls do with them that no load says more of.
    #[serde(default, skip_serializing_if = "is_sticky")]
    pub at_walls: GrainAtWall,
    /// Another one gives another run of chance.
    #[serde(default, skip_serializing_if = "is_nothing")]
    pub seed: u32,
    /// What they do beside flying. Absent: they go along and nothing feels them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub acts: Option<GrainActs>,
}

impl FlowGrains {
    /// Fine sand.
    pub const USUAL: FlowGrains = FlowGrains {
        diameter: 50.0,
        spread: None,
        density: 2650.0,
        count: 200,
        sinks: true,
        eddies: true,
        at_walls: GrainAtWall::Sticks,
        seed: 0,
        acts: None,
    };
    pub const SEED: [u32; 2] = [0, 9999];
    pub const COUNT: [u32; 2] = [1, 5000];

    pub(super) fn is_usable(&self) -> bool {
        let good = |v: f64| v.is_finite() && v > 0.0;
        let [least, most] = FlowGrains::COUNT;
        good(self.diameter)
            && good(self.density)
            && (least..=most).contains(&self.count)
            && self.spread.is_none_or(|s| s.is_usable())
            && self.at_walls.is_usable()
            && self.acts.is_none_or(|a| a.is_usable())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A file from before the eddies were followed opens as it was computed.
    #[test]
    fn grains_of_an_older_file_feel_the_mean_flow() {
        let old = r#"{"diameter":50.0,"density":2650.0,"count":200,"sinks":true}"#;
        let g: FlowGrains = serde_json::from_str(old).unwrap();
        assert!(!g.eddies && g.spread.is_none() && g.at_walls == GrainAtWall::Sticks);
        assert!(g.is_usable());
        assert_eq!(serde_json::to_string(&g).unwrap(), old);
    }

    #[test]
    fn a_spread_has_an_order_and_a_bounce_loses_speed() {
        let mut g = FlowGrains::USUAL;
        g.spread = Some(GrainSpread::about(g.diameter));
        assert!(g.is_usable());
        g.spread = Some(GrainSpread {
            most: 1.0,
            ..GrainSpread::about(g.diameter)
        });
        assert!(!g.is_usable());
        g.spread = None;
        for (square, good) in [(0.5, true), (1.2, false), (f64::NAN, false)] {
            g.at_walls = GrainAtWall::Bounces { square, along: 1.0 };
            assert_eq!(g.is_usable(), good, "{square}");
        }
        for k in 0..GrainAtWall::KEYS.len() {
            assert_eq!(GrainAtWall::of_index(k).index(), k);
        }
    }
}
