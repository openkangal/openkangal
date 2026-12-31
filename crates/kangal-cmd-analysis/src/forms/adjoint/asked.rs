// SPDX-License-Identifier: AGPL-3.0-or-later
//! The settings of the study.

use super::refuse;
use super::tolerance::Class;
use crate::analysis::{Settings, Study, ADJOINT};
use crate::engines::adjoint::Sought;
use glam::DVec3;
use kangal_analysis::AnalysisError;
use kangal_field::Sensitivity;

/// A hump spans at least so many pieces of the skin to each side, and usually
/// so many.
const LEAST: f64 = 2.0;
const USUAL: f64 = 3.0;
/// And usually this part of the size of the bodies: on a fine mesh a smaller
/// one shows more than anyone could make.
const OF_SIZE: f64 = 1.0 / 40.0;

/// What is done with a second result.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Beside {
    /// It stays as it is.
    Held,
    /// So many times it is added to the first.
    Added(f64),
}

pub(super) struct Asked {
    pub(super) sought: Sought,
    pub(super) second: Option<(Sought, Beside)>,
    /// Should the result become larger?
    pub(super) larger: bool,
    /// mm; 0: found from the skin.
    pub(super) radius: f64,
    /// So many parameters are looked at, at most.
    pub(super) parameters: usize,
    /// So many of them are computed again with a real step.
    pub(super) checked: usize,
    /// Are the loads and the material looked at too?
    pub(super) others: bool,
    pub(super) tolerance: Class,
}

/// The radius of the hump, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Radius {
    pub(super) taken: f64,
    /// Was a smaller one asked for, which spans too few pieces?
    pub(super) grown: bool,
}

/// What is looked at, in the middle of a sentence.
pub(super) fn name(sought: Sought) -> &'static str {
    match sought {
        Sought::Stress => "largest stress",
        Sought::StressNear { .. } => "largest stress of the region",
        Sought::Reaction { .. } => "force of the support",
        Sought::LoadFactor(_) => "load factor of buckling",
        Sought::MeanTemperature => "mean temperature",
        Sought::Unevenness => "unevenness of the outflow",
        Sought::Displacement(_) => "displacement",
        Sought::Compliance => "compliance",
        Sought::Mass => "mass",
        Sought::HighestTemperature => "highest temperature",
        Sought::Temperature(_) => "temperature",
        Sought::Frequency(_) => "frequency",
        Sought::PressureLoss => "pressure loss",
        Sought::WallForce(_) => "force on the walls",
        Sought::Swirl => "swirl of the outflow",
        Sought::WallMoment { .. } => "moment on the walls",
        Sought::OutflowTemperature => "temperature of the outflow",
        Sought::UnevenTemperature => "unevenness of the temperature of the outflow",
        Sought::HottestWall => "hottest place of the walls",
        Sought::WallHeat => "heat from the walls",
    }
}

impl Asked {
    pub(super) fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == ADJOINT.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the adjoint"))?;
        Asked::read(&own.settings)
    }

    fn read(s: &Settings) -> Result<Asked, AnalysisError> {
        let point = || {
            let [x, y, z] = ["place_x", "place_y", "place_z"].map(|id| s.get(id));
            DVec3::new(x, y, z)
        };
        let place = || (s.chosen("place") == "given").then(point);
        let way = |ids: [&str; 3]| {
            let [x, y, z] = ids.map(|id| s.get(id));
            let way = DVec3::new(x, y, z).try_normalize();
            way.ok_or_else(|| refuse("the way of the force or of the axis has no length"))
        };
        // The place and the mode are the same for both, the way is not.
        let read = |id: &str, ways: [&str; 3]| -> Result<Sought, AnalysisError> {
            Ok(match s.chosen(id) {
                "stress" => Sought::Stress,
                "displacement" => Sought::Displacement(place()),
                "temperature" => Sought::Temperature(place()),
                "highest_temperature" => Sought::HighestTemperature,
                "frequency" => Sought::Frequency(s.count("mode")),
                "compliance" => Sought::Compliance,
                "pressure_loss" => Sought::PressureLoss,
                "wall_force" => Sought::WallForce(way(ways)?),
                "stress_near" => Sought::StressNear {
                    at: place(),
                    radius: s.get("near"),
                },
                "reaction" => Sought::Reaction {
                    at: place(),
                    way: way(ways)?,
                },
                "load_factor" => Sought::LoadFactor(s.count("mode")),
                "mean_temperature" => Sought::MeanTemperature,
                "unevenness" => Sought::Unevenness,
                "swirl" => Sought::Swirl,
                "wall_moment" => Sought::WallMoment {
                    at: point(),
                    way: way(ways)?,
                },
                "outflow_temperature" => Sought::OutflowTemperature,
                "uneven_temperature" => Sought::UnevenTemperature,
                "hottest_wall" => Sought::HottestWall,
                "wall_heat" => Sought::WallHeat,
                _ => Sought::Mass,
            })
        };
        let beside = match s.chosen("beside") {
            "held" => Some(Beside::Held),
            "added" => Some(Beside::Added(s.get("weight"))),
            _ => None,
        };
        let second = match beside {
            Some(b) => Some((read("second", ["second_x", "second_y", "second_z"])?, b)),
            None => None,
        };
        Ok(Asked {
            sought: read("result", ["way_x", "way_y", "way_z"])?,
            second,
            larger: s.chosen("aim") == "larger",
            radius: s.get("radius"),
            parameters: s.count("parameters"),
            checked: s.count("checked"),
            others: s.is_on("others"),
            tolerance: match s.chosen("tolerance") {
                "fine" => Class::Fine,
                "coarse" => Class::Coarse,
                _ => Class::Medium,
            },
        })
    }

    #[cfg(test)]
    pub(super) fn usual() -> Asked {
        let usual = crate::analysis::Filled::usual(&ADJOINT);
        Asked::read(&usual.settings).expect("the usual settings")
    }

    /// The hump for `change` on bodies `size` mm large.
    pub(super) fn radius(&self, change: &Sensitivity, size: f64) -> Radius {
        let least = LEAST * change.spacing();
        if self.radius == 0.0 {
            return Radius {
                taken: (USUAL * change.spacing()).max(OF_SIZE * size),
                grown: false,
            };
        }
        Radius {
            taken: self.radius.max(least),
            grown: self.radius < least,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;
    use kangal_field::WallPiece;

    fn asked(set: &[(&str, f64)]) -> Result<Asked, AnalysisError> {
        let usual = Filled::usual(&ADJOINT);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Asked::read(&all.settings)
    }

    #[test]
    fn a_displacement_has_a_place() {
        let of = |place| [("result", 1.0), ("place", place), ("place_y", 4.0)];
        let sought = |place| asked(&of(place)).unwrap().sought;
        assert_eq!(sought(0.0), Sought::Displacement(None));
        assert_eq!(sought(1.0), Sought::Displacement(Some(DVec3::Y * 4.0)));
    }

    /// Every choice is read as what it is called.
    #[test]
    fn the_names_agree_with_the_engines() {
        let result = ADJOINT.settings.iter().find(|s| s.id == "result").unwrap();
        let crate::analysis::Takes::Choice { ids, .. } = result.takes else {
            panic!("no choice");
        };
        for (n, id) in ids.iter().enumerate() {
            assert_eq!(asked(&[("result", n as f64)]).unwrap().sought.id(), *id);
        }
    }

    #[test]
    fn the_force_needs_a_way() {
        let along = asked(&[("result", 8.0), ("way_x", 0.0), ("way_z", -4.0)]).unwrap();
        assert_eq!(along.sought, Sought::WallForce(DVec3::NEG_Z));
        assert!(asked(&[("result", 8.0), ("way_x", 0.0)]).is_err());
        // Without the force nobody asks for one.
        assert!(asked(&[("way_x", 0.0)]).is_ok());
    }

    #[test]
    fn a_second_result_has_a_way_of_its_own() {
        assert_eq!(asked(&[("second", 8.0)]).unwrap().second, None);
        let drag = [("result", 8.0), ("second", 8.0), ("beside", 1.0)];
        let held = asked(&drag).unwrap();
        assert_eq!(held.sought, Sought::WallForce(DVec3::X));
        let lift = Sought::WallForce(DVec3::Y);
        assert_eq!(held.second, Some((lift, Beside::Held)));
        let added = asked(&[("beside", 2.0), ("weight", -0.5)]).unwrap();
        assert_eq!(added.second, Some((Sought::Mass, Beside::Added(-0.5))));
        assert!(asked(&[("beside", 1.0), ("second", 8.0), ("second_y", 0.0)]).is_err());
    }

    #[test]
    fn a_hump_spans_some_pieces() {
        let piece = WallPiece {
            body: 0,
            face: 0,
            centre: [0.0; 3],
            area: [0.0, 0.0, 4.0],
        };
        let change = Sensitivity {
            pieces: vec![piece; 5],
            raw: vec![1.0; 5],
            ..Sensitivity::default()
        };
        let of = |radius, size| asked(&[("radius", radius)]).unwrap().radius(&change, size);
        let taken = |taken, grown| Radius { taken, grown };
        assert_eq!(of(0.0, 100.0), taken(6.0, false));
        assert_eq!(of(0.0, 400.0), taken(10.0, false));
        assert_eq!(of(5.0, 400.0), taken(5.0, false));
        assert_eq!(of(1.0, 400.0), taken(4.0, true));
    }
}
