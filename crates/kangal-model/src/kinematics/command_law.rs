// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of a mechanism over time (docs/design/kinematics.md
//! "Laws"): each joint's law is a formula of `t` in seconds, or a table, that
//! gives the value of its command.

use super::time_table::TimeTable;
use super::{Mechanism, Motion};
use crate::doc::Document;
use crate::law::{Compiled, FormalKind, LawExpr};
use crate::params::expr::FormulaError;
use crate::params::ParamKind;
use serde::{Deserialize, Serialize};

pub use kangal_motion::Law;

impl std::fmt::Debug for Laws {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Laws({})", self.laws.len())
    }
}

/// A law ready to evaluate.
enum Ready {
    Formula(Compiled),
    /// One that knows its speed and its acceleration.
    Table(Law),
}

impl Ready {
    fn at(&self, t: f64) -> Result<f64, FormulaError> {
        match self {
            Ready::Formula(f) => f.at(t),
            Ready::Table(law) => Ok(law.at(t)[0]),
        }
    }
}

/// The laws of a mechanism's commands, ready to evaluate.
pub struct Laws {
    /// For each law the number of its command in `Machine::commands`.
    laws: Vec<(usize, Ready)>,
    written: Vec<WrittenLaw>,
}

/// A law with the values it reads, for a process that has no document
/// ([`Laws::written`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WrittenLaw {
    command: usize,
    law: LawExpr,
    motion: Motion,
    /// In place of `law`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    table: Option<TimeTable>,
}

fn kind(motion: Motion) -> ParamKind {
    match motion {
        Motion::Angle => ParamKind::Angle,
        Motion::Length => ParamKind::Length,
    }
}

/// `law` ready to give values of `motion`; the error of a formula that does
/// not give one.
fn ready(law: &LawExpr, motion: Motion) -> Result<Compiled, FormulaError> {
    let made = law.compile(FormalKind::Real, kind(motion))?;
    made.at(0.0)?;
    Ok(made)
}

/// The law `text` of a command that drives `motion`, checked at `t` = 0.
pub fn parse(doc: &Document, text: &str, motion: Motion) -> Result<LawExpr, FormulaError> {
    let law = LawExpr::parse(doc, text)?;
    ready(&law, motion)?;
    Ok(law)
}

impl Laws {
    /// Those of mechanism `m` of `doc`, with the parameters as they are
    /// now; `None` when no command has one over the time.
    pub fn of(doc: &Document, m: &Mechanism) -> Result<Option<Laws>, FormulaError> {
        let driven = m.joints.iter().filter(|j| j.command.is_some());
        let mut written = Vec::new();
        for (i, j) in driven.enumerate() {
            let Some(drive) = j.command else { continue };
            let law = match (&j.table, &j.law) {
                // It follows another command, not the time.
                (Some(table), _) if table.over.is_some() => continue,
                (Some(_), _) => LawExpr::default(),
                (None, Some(law)) => {
                    let mut law = law.clone();
                    law.refresh(doc)?;
                    law
                }
                (None, None) => continue,
            };
            written.push(WrittenLaw {
                command: i,
                law,
                motion: drive.motion,
                table: j.table.clone(),
            });
        }
        let laws = Laws::from_written(written)?;
        Ok((!laws.laws.is_empty()).then_some(laws))
    }

    /// The laws with all they read.
    pub fn written(&self) -> &[WrittenLaw] {
        &self.written
    }

    /// Those [`Laws::written`] gave.
    pub fn from_written(written: Vec<WrittenLaw>) -> Result<Laws, FormulaError> {
        let mut laws = Vec::new();
        for w in &written {
            let law = match &w.table {
                Some(table) => Ready::Table(table.law().map_err(|_| FormulaError::Empty)?),
                None => Ready::Formula(ready(&w.law, w.motion)?),
            };
            laws.push((w.command, law));
        }
        Ok(Laws { laws, written })
    }

    /// The first and the second derivative of each law at `t` seconds, from
    /// its values a hundredth of `step` around; a table knows its own. (At the
    /// start the place is moved on by as much: a formula need not hold before 0.)
    pub fn rates(&self, t: f64, step: f64) -> Result<Vec<(usize, [f64; 2])>, FormulaError> {
        let e = (step * 1e-2).max(1e-6);
        let now = t;
        let t = t.max(e);
        self.laws
            .iter()
            .map(|(i, law)| {
                if let Ready::Table(law) = law {
                    let [_, speed, more] = law.at(now);
                    return Ok((*i, [speed, more]));
                }
                let [a, b, c] = [law.at(t - e)?, law.at(t)?, law.at(t + e)?];
                Ok((*i, [(c - a) / (2.0 * e), (a - 2.0 * b + c) / (e * e)]))
            })
            .collect()
    }

    /// The law of command `i` with its exact derivatives, when it is a table.
    pub fn table_of(&self, i: usize) -> Option<&Law> {
        self.laws.iter().find_map(|(k, law)| match law {
            Ready::Table(law) if *k == i => Some(law),
            _ => None,
        })
    }

    /// The time of the last row of the longest table.
    pub fn lasts(&self) -> Option<f64> {
        let tables = self.written.iter().filter_map(|w| w.table.as_ref());
        let ends = tables.filter_map(|t| t.points.last());
        ends.map(|p| p[0]).filter(|t| *t > 0.0).reduce(f64::max)
    }

    /// The value of each command with a law at `t` seconds.
    pub fn at(&self, t: f64) -> Result<Vec<(usize, f64)>, FormulaError> {
        self.laws
            .iter()
            .map(|(i, law)| Ok((*i, law.at(t)?)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What goes to another process gives the same values there.
    #[test]
    fn a_written_law_gives_the_same_values() {
        let law = parse(&Document::new(), "30deg * sin(2rad * t)", Motion::Angle).unwrap();
        let written = vec![WrittenLaw {
            command: 1,
            law,
            motion: Motion::Angle,
            table: None,
        }];
        let laws = Laws::from_written(written).unwrap();
        let text = serde_json::to_string(laws.written()).unwrap();
        let there = Laws::from_written(serde_json::from_str(&text).unwrap()).unwrap();
        for t in [0.0, 0.3, 7.1] {
            assert_eq!(laws.at(t).unwrap(), there.at(t).unwrap());
        }
        assert!(laws.at(0.3).unwrap()[0].1 > 0.1);
    }

    /// A table goes over as well, and tells its speed at the very start.
    #[test]
    fn a_table_is_a_law() {
        let table = TimeTable::first(Motion::Length, [0.0, 40.0]);
        let written = vec![WrittenLaw {
            command: 2,
            law: LawExpr::default(),
            motion: Motion::Length,
            table: Some(table),
        }];
        let text = serde_json::to_string(&written).unwrap();
        let laws = Laws::from_written(serde_json::from_str(&text).unwrap()).unwrap();
        assert_eq!(laws.at(0.5).unwrap(), [(2, 20.0)]);
        assert_eq!(laws.rates(0.0, 0.1).unwrap(), [(2, [0.0, 0.0])]);
        let (_, [speed, _]) = laws.rates(0.5, 0.1).unwrap()[0];
        assert!((speed - 75.0).abs() < 1e-9);
        assert!(laws.table_of(2).is_some() && laws.table_of(0).is_none());
        assert_eq!(laws.lasts(), Some(1.0));
    }
}
