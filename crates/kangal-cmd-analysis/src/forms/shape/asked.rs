// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is wanted of the shape, as the engine takes it.

use super::made::Made;
use crate::analysis::{Settings, Study, SHAPE};
use kangal_analysis::AnalysisError;
use kangal_topology::{Goal, Limit, Over};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Aim {
    /// With this part of the material left.
    Stiffest(f64),
    /// At most so many times as soft as the full body.
    Soft(f64),
    /// With at most this stress, MPa.
    Stress(f64),
    /// With this part of the material left.
    Tone(f64),
}

#[derive(Clone, Debug)]
pub(super) struct Asked {
    aim: Aim,
    /// All loads act at once.
    pub(super) together: bool,
    over: Over,
    pub(super) made: Made,
}

impl Asked {
    pub(super) fn of(study: &Study) -> Result<Asked, AnalysisError> {
        let own = study.kind.form().filter(|f| f.of.id == SHAPE.id);
        let own = own.ok_or(AnalysisError::BadInput("the settings of the shape"))?;
        Ok(Asked::read(&own.settings))
    }

    fn read(s: &Settings) -> Asked {
        let volume = s.get("volume") / 100.0;
        Asked {
            aim: match s.count("goal") {
                1 => Aim::Soft(s.get("times")),
                2 => Aim::Stress(s.get("stress")),
                3 => Aim::Tone(volume),
                _ => Aim::Stiffest(volume),
            },
            together: s.count("cases") == 0,
            over: match s.count("cases") {
                2 => Over::Worst,
                _ => Over::All,
            },
            made: Made::read(s),
        }
    }

    /// Are natural frequencies wanted, and no load cases?
    pub(super) fn swings(&self) -> bool {
        matches!(self.aim, Aim::Tone(_))
    }

    /// `full`: the compliance of the full body under each load; `per_volume`
    /// and `carried`: the mass of its material, t/mm³, and of what it carries.
    pub(super) fn goal(&self, full: &[f64], per_volume: f64, carried: Vec<(usize, f64)>) -> Goal {
        let limits = |of: &dyn Fn(usize) -> Limit| Goal::Lightest {
            limits: (0..full.len()).map(of).collect(),
        };
        match self.aim {
            Aim::Stiffest(volume) => Goal::Stiffest {
                volume,
                over: self.over,
            },
            Aim::Soft(times) => limits(&|load| Limit::Compliance {
                load,
                at_most: times * full[load],
            }),
            Aim::Stress(at_most) => limits(&|load| Limit::Stress { load, at_most }),
            Aim::Tone(volume) => Goal::Highest {
                volume,
                per_volume,
                carried,
            },
        }
    }

    /// The stress asked for, MPa.
    pub(super) fn stress(&self) -> Option<f64> {
        match self.aim {
            Aim::Stress(v) => Some(v),
            _ => None,
        }
    }
}

/// How much each load case counts, so that all count the same whatever their
/// size.
pub(super) fn weights(full: &[f64]) -> Vec<f64> {
    let largest = full.iter().copied().fold(0.0, f64::max);
    let of = |own: &f64| if *own > 0.0 { largest / own } else { 1.0 };
    full.iter().map(of).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Filled;

    fn asked(set: &[(&str, f64)]) -> Asked {
        let usual = Filled::usual(&SHAPE);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Asked::read(&all.settings)
    }

    #[test]
    fn the_settings_become_a_goal() {
        let soft = asked(&[("goal", 1.0), ("times", 3.0)]);
        let Goal::Lightest { limits } = soft.goal(&[2.0, 5.0], 1e-9, Vec::new()) else {
            panic!("a limit was asked for");
        };
        assert_eq!(limits[1].at_most(), 15.0);
        let tone = asked(&[("goal", 3.0), ("volume", 25.0)]);
        assert!(tone.swings() && !soft.swings());
        let goal = tone.goal(&[], 1e-9, vec![(4, 0.5)]);
        assert_eq!(goal.volume(), Some(0.25));
        assert_eq!(weights(&[2.0, 8.0, 0.0]), [4.0, 1.0, 1.0]);
    }
}
