// SPDX-License-Identifier: AGPL-3.0-or-later
//! The file with the limits of a person or a firm.

use crate::Stress;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// Groups of loads with two factors: all sums of their low and high ends are
/// made, two to the power of this at the most.
pub(crate) const MOST_ENDS: usize = 6;
/// Names and texts longer than this are not taken.
const LONGEST: usize = 400;
/// Entries of one list.
const MOST: usize = 200;

/// How the six components become one number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum OneNumber {
    #[default]
    Mises,
    /// The largest principal stress less the smallest.
    Shear,
}

impl OneNumber {
    pub fn of(self, s: &Stress) -> f64 {
        match self {
            OneNumber::Mises => kangal_post::von_mises(s),
            OneNumber::Shear => kangal_post::tresca(s),
        }
    }
}

/// Which components have a bending part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Bending {
    /// The two stresses in the wall and the two shears through it.
    #[default]
    Strict,
    All,
}

impl Bending {
    /// `s` without the components that do not bend.
    pub fn of(self, s: &Stress) -> Stress {
        let [_, yy, zz, _, xz, xy] = *s;
        match self {
            Bending::Strict => [0.0, yy, zz, 0.0, xz, xy],
            Bending::All => *s,
        }
    }
}

/// The stress a material may bear, over the temperature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Strength {
    /// °C, rising.
    #[serde(rename = "T")]
    pub celsius: Vec<f64>,
    /// MPa.
    #[serde(rename = "S")]
    pub stress: Vec<f64>,
}

impl Strength {
    /// Straight between the rows; `None` outside them.
    pub fn at(&self, celsius: f64) -> Option<f64> {
        let (t, s) = (&self.celsius, &self.stress);
        let next = t.iter().position(|row| *row >= celsius)?;
        if t[next] == celsius {
            return Some(s[next]);
        }
        let before = next.checked_sub(1)?;
        let part = (celsius - t[before]) / (t[next] - t[before]);
        Some(s[before] + part * (s[next] - s[before]))
    }

    fn is_usable(&self) -> bool {
        let rising = self.celsius.windows(2).all(|w| w[0] < w[1]);
        let finite = self.celsius.iter().all(|t| t.is_finite());
        let real = self.stress.iter().all(|s| s.is_finite() && *s > 0.0);
        let same = self.celsius.len() == self.stress.len();
        same && !self.celsius.is_empty() && self.celsius.len() <= MOST && rising && finite && real
    }
}

/// A kind of case, such as design or test, and how much more it may bear.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    pub k: f64,
}

/// What is held against a limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Take {
    /// The mean of loads that must be borne, far from changes of shape.
    Pm,
    /// The same at a change of shape.
    #[serde(rename = "PL")]
    Pl,
    /// With the bending of these loads, far from changes of shape.
    #[serde(rename = "PL+Pb")]
    PlPb,
    /// Mean and bending of all loads, warmth and forced ways too.
    #[serde(rename = "P+Q")]
    Pq,
}

impl Take {
    /// As the file has it.
    pub fn name(self) -> &'static str {
        match self {
            Take::Pm => "Pm",
            Take::Pl => "PL",
            Take::PlPb => "PL+Pb",
            Take::Pq => "P+Q",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Check {
    /// Absent: what it takes.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub take: Take,
    /// A formula of `S` and `k`.
    pub limit: String,
    /// Not the stress itself but how far it swings between two states.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub range: bool,
}

impl Check {
    pub fn title(&self) -> &str {
        match self.name.trim() {
            "" => self.take.name(),
            name => name,
        }
    }
}

/// How many times a group of loads counts.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Factor {
    One(f64),
    /// A load that helps or hurts: with the one and with the other.
    Either([f64; 2]),
}

/// A sum of groups of loads.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sum {
    pub name: String,
    pub factors: BTreeMap<String, Factor>,
    /// The check it is for, by its title; `all`: every one.
    #[serde(rename = "for", default = "all")]
    pub of: String,
}

fn all() -> String {
    "all".into()
}

impl Sum {
    pub(crate) fn is_for(&self, check: &str) -> bool {
        self.of == "all" || self.of == check
    }
}

/// A check with formulas of one's own on both sides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OwnCheck {
    pub name: String,
    pub value: String,
    pub limit: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Rules {
    pub name: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub edition: String,
    #[serde(default)]
    pub number: OneNumber,
    #[serde(default)]
    pub bending: Bending,
    /// By the name of the material.
    #[serde(rename = "S")]
    pub strengths: BTreeMap<String, Strength>,
    #[serde(default)]
    pub cases: Vec<Case>,
    #[serde(default)]
    pub checks: Vec<Check>,
    #[serde(default)]
    pub sums: Vec<Sum>,
    #[serde(default)]
    pub own: Vec<OwnCheck>,
}

/// Why a file cannot be used.
#[derive(Clone, Debug, PartialEq)]
pub enum RulesError {
    /// It cannot be read: what the reader says.
    Text(String),
    /// The rows of this material are not of one length, do not rise or are
    /// not above zero.
    Strength(String),
    /// This case has no name or a factor that is not above zero.
    Case(String),
    /// No check at all.
    NoCheck,
    /// Two have this name.
    Twice(String),
    /// A sum for a check there is not.
    SumFor(String),
    /// A factor of this sum is no number.
    Factor(String),
    /// Too many groups of this sum have two factors.
    TooManyEnds(String),
    /// A name or text is empty or too long, or a list is.
    Size,
}

impl fmt::Display for RulesError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            RulesError::Text(why) => write!(f, "the file cannot be read: {why}"),
            RulesError::Strength(of) => write!(
                f,
                "the strengths of \"{of}\" need as many temperatures as stresses, \
                 rising temperatures and stresses above zero"
            ),
            RulesError::Case(of) => {
                write!(f, "the case \"{of}\" needs a name and a k above zero")
            }
            RulesError::NoCheck => write!(f, "the file has no check"),
            RulesError::Twice(name) => write!(f, "\"{name}\" is there twice"),
            RulesError::SumFor(name) => {
                write!(f, "a sum is for \"{name}\", and there is no such check")
            }
            RulesError::Factor(sum) => write!(f, "a factor of the sum \"{sum}\" is no number"),
            RulesError::TooManyEnds(sum) => write!(
                f,
                "more than {MOST_ENDS} loads of the sum \"{sum}\" have two factors"
            ),
            RulesError::Size => write!(f, "a name, a formula or a list is empty or too long"),
        }
    }
}

impl std::error::Error for RulesError {}

fn twice<'a>(names: impl Iterator<Item = &'a str>) -> Result<(), RulesError> {
    let mut seen = std::collections::BTreeSet::new();
    for name in names {
        if !seen.insert(name) {
            return Err(RulesError::Twice(name.to_owned()));
        }
    }
    Ok(())
}

impl Rules {
    /// Reads the text of a file and checks it.
    pub fn read(text: &str) -> Result<Rules, RulesError> {
        let text = text.trim_start_matches('\u{feff}');
        let rules: Rules =
            serde_json::from_str(text).map_err(|e| RulesError::Text(e.to_string()))?;
        rules.check()?;
        Ok(rules)
    }

    fn check(&self) -> Result<(), RulesError> {
        if self.checks.is_empty() && self.own.is_empty() {
            return Err(RulesError::NoCheck);
        }
        let good = |t: &str| !t.trim().is_empty() && t.len() <= LONGEST;
        let texts = (self.checks.iter().map(|c| c.limit.as_str()))
            .chain(self.own.iter().flat_map(|o| [&*o.name, &o.value, &o.limit]))
            .chain(self.sums.iter().map(|s| s.name.as_str()))
            .chain([self.name.as_str()]);
        let lengths = [
            self.checks.len(),
            self.own.len(),
            self.sums.len(),
            self.cases.len(),
        ];
        if !texts.into_iter().all(good) || lengths.iter().any(|n| *n > MOST) {
            return Err(RulesError::Size);
        }
        if let Some((name, _)) = self.strengths.iter().find(|s| !s.1.is_usable()) {
            return Err(RulesError::Strength(name.clone()));
        }
        let bad = |c: &&Case| !good(&c.name) || !c.k.is_finite() || c.k <= 0.0;
        if let Some(c) = self.cases.iter().find(bad) {
            return Err(RulesError::Case(c.name.clone()));
        }
        twice(self.cases.iter().map(|c| c.name.as_str()))?;
        let checks = self.checks.iter().map(Check::title);
        twice(checks.chain(self.own.iter().map(|o| o.name.as_str())))?;
        for sum in &self.sums {
            let title = |name: &str| self.checks.iter().any(|c| c.title() == name);
            let own = |name: &str| self.own.iter().any(|o| o.name == name);
            if sum.of != "all" && !title(&sum.of) && !own(&sum.of) {
                return Err(RulesError::SumFor(sum.of.clone()));
            }
            let real = |f: &Factor| match f {
                Factor::One(v) => v.is_finite(),
                Factor::Either(v) => v.iter().all(|v| v.is_finite()),
            };
            if !sum.factors.values().all(real) {
                return Err(RulesError::Factor(sum.name.clone()));
            }
            let either = sum.factors.values();
            let either = either.filter(|f| matches!(f, Factor::Either(_)));
            if either.count() > MOST_ENDS {
                return Err(RulesError::TooManyEnds(sum.name.clone()));
            }
        }
        Ok(())
    }

    /// The factor of the case called `name`; 1 when the file has no cases.
    pub fn k_of(&self, name: &str) -> Option<f64> {
        if self.cases.is_empty() {
            return Some(1.0);
        }
        let own = self.cases.iter().find(|c| c.name == name);
        own.map(|c| c.k)
    }

    /// A file to begin with. Its numbers are made up, which it says itself.
    pub fn example() -> &'static str {
        include_str!("example.json")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_can_be_read_and_says_that_it_is_made_up() {
        let r = Rules::read(Rules::example()).unwrap();
        assert!(r.name.contains("made up"));
        let text = serde_json::to_string(&r).unwrap();
        assert_eq!(Rules::read(&text).unwrap(), r);
        assert_eq!(r.k_of("test"), Some(1.2));
        assert_eq!(r.k_of("none"), None);
    }

    #[test]
    fn a_strength_is_straight_between_its_rows_and_unknown_outside() {
        let s = Strength {
            celsius: vec![20.0, 100.0, 200.0, 300.0],
            stress: vec![167.0, 160.0, 148.0, 133.0],
        };
        assert!((s.at(150.0).unwrap() - 154.0).abs() < 1e-12);
        assert_eq!(s.at(20.0), Some(167.0));
        assert_eq!(s.at(300.0), Some(133.0));
        assert_eq!((s.at(19.9), s.at(340.0)), (None, None));
        assert_eq!(s.at(f64::NAN), None);
    }

    fn with(more: &str) -> Result<Rules, RulesError> {
        Rules::read(&format!(
            "{{\"name\": \"x\", \"S\": {{\"steel\": {{\"T\": [20], \"S\": [100]}}}}, {more}}}"
        ))
    }

    #[test]
    fn what_cannot_be_meant_is_refused_by_name() {
        let checks = "\"checks\": [{\"take\": \"Pm\", \"limit\": \"k*S\"}]";
        assert!(with(checks).is_ok());
        assert_eq!(with("\"checks\": []"), Err(RulesError::NoCheck));
        let double = "\"checks\": [{\"take\": \"Pm\", \"limit\": \"S\"}, \
                      {\"take\": \"Pm\", \"limit\": \"2*S\"}]";
        assert_eq!(with(double), Err(RulesError::Twice("Pm".into())));
        let sum = |of: &str, factor: &str| {
            with(&format!(
                "{checks}, \"sums\": [{{\"name\": \"s\", \"factors\": {{\"a\": {factor}}}, \
                 \"for\": \"{of}\"}}]"
            ))
        };
        assert!(sum("Pm", "[0.9, 1.35]").is_ok());
        assert_eq!(sum("P+Q", "1"), Err(RulesError::SumFor("P+Q".into())));
        assert!(matches!(sum("all", "\"much\""), Err(RulesError::Text(_))));
        assert!(matches!(with("\"colour\": 1"), Err(RulesError::Text(_))));
        let falling = "{\"name\": \"x\", \"S\": {\"steel\": {\"T\": [20, 10], \"S\": [1, 1]}}, \
                       \"checks\": [{\"take\": \"Pm\", \"limit\": \"S\"}]}";
        assert_eq!(
            Rules::read(falling),
            Err(RulesError::Strength("steel".into()))
        );
    }
}
