// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a ply lies, said by a rule in place of a drawn contour
//! (docs/design/composites.md, "Regions by rule").
//!
//! `tube(0,0,0; 0,0,1; 30) and not slab(0,0,0; 1,0,0; 20)`: the numbers are
//! millimetres, a direction may have any length.
//!
//! - `ball(point; radius)`
//! - `tube(point; direction; radius)`: round the axis through the point
//! - `slab(point; direction; width)`: between two planes square to the
//!   direction, the point half way between them
//!
//! They are joined by `and`, `or`, `not` and brackets; `and` binds more than
//! `or`.

use glam::DVec3;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum Rule {
    Ball {
        middle: DVec3,
        radius: f64,
    },
    /// `along` has unit length.
    Tube {
        through: DVec3,
        along: DVec3,
        radius: f64,
    },
    Slab {
        middle: DVec3,
        along: DVec3,
        half: f64,
    },
    And(Box<Rule>, Box<Rule>),
    Or(Box<Rule>, Box<Rule>),
    Not(Box<Rule>),
}

/// A rule that cannot be read: where (in characters, from 0) and why.
#[derive(Clone, Debug, PartialEq)]
pub struct RuleError {
    pub at: usize,
    pub why: &'static str,
}

impl fmt::Display for RuleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "at character {}: {}", self.at + 1, self.why)
    }
}

impl Rule {
    /// At most 0 inside, above it outside; near the border about the distance
    /// from it in mm.
    pub fn value(&self, p: DVec3) -> f64 {
        match self {
            Rule::Ball { middle, radius } => p.distance(*middle) - radius,
            Rule::Tube {
                through,
                along,
                radius,
            } => (p - *through).reject_from_normalized(*along).length() - radius,
            Rule::Slab {
                middle,
                along,
                half,
            } => (p - *middle).dot(*along).abs() - half,
            Rule::And(a, b) => a.value(p).max(b.value(p)),
            Rule::Or(a, b) => a.value(p).min(b.value(p)),
            Rule::Not(a) => -a.value(p),
        }
    }

    pub fn read(text: &str) -> Result<Rule, RuleError> {
        let chars: Vec<char> = text.chars().collect();
        let mut r = Reader {
            text: &chars,
            at: 0,
            deep: 0,
        };
        let own = r.any()?;
        match r.peek() {
            None => Ok(own),
            Some(_) => r.error("this does not belong to a rule"),
        }
    }
}

/// Brackets within brackets that are followed.
const DEEPEST: usize = 64;

struct Reader<'a> {
    text: &'a [char],
    at: usize,
    deep: usize,
}

impl Reader<'_> {
    fn error<T>(&self, why: &'static str) -> Result<T, RuleError> {
        Err(RuleError { at: self.at, why })
    }

    fn peek(&mut self) -> Option<char> {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn take(&mut self, c: char, why: &'static str) -> Result<(), RuleError> {
        if self.peek() != Some(c) {
            return self.error(why);
        }
        self.at += 1;
        Ok(())
    }

    /// Reads the next word when it is `wanted`.
    fn word(&mut self, wanted: &str) -> bool {
        self.peek();
        let rest = &self.text[self.at..];
        let own: String = rest.iter().take_while(|c| c.is_alphabetic()).collect();
        let same = own.eq_ignore_ascii_case(wanted);
        if same {
            self.at += wanted.len();
        }
        same
    }

    fn any(&mut self) -> Result<Rule, RuleError> {
        let mut out = self.all()?;
        while self.word("or") {
            out = Rule::Or(Box::new(out), Box::new(self.all()?));
        }
        Ok(out)
    }

    fn all(&mut self) -> Result<Rule, RuleError> {
        let mut out = self.one()?;
        while self.word("and") {
            out = Rule::And(Box::new(out), Box::new(self.one()?));
        }
        Ok(out)
    }

    fn one(&mut self) -> Result<Rule, RuleError> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return self.error("too many brackets within each other");
        }
        let out = self.shape();
        self.deep -= 1;
        out
    }

    fn shape(&mut self) -> Result<Rule, RuleError> {
        if self.word("not") {
            return Ok(Rule::Not(Box::new(self.one()?)));
        }
        if self.peek() == Some('(') {
            self.at += 1;
            let inner = self.any()?;
            self.take(')', "the bracket is not closed")?;
            return Ok(inner);
        }
        let kinds = ["ball", "tube", "slab"];
        let Some(kind) = kinds.into_iter().position(|k| self.word(k)) else {
            return self.error("ball, tube, slab, not or a bracket is expected");
        };
        self.take('(', "a bracket with the numbers is expected")?;
        let point = self.vector()?;
        self.take(';', "a semicolon is expected")?;
        let along = match kind {
            0 => DVec3::ZERO,
            _ => {
                let from = self.at;
                let own = self.vector()?.try_normalize();
                let Some(own) = own else {
                    self.at = from;
                    return self.error("a direction has a length");
                };
                self.take(';', "a semicolon is expected")?;
                own
            }
        };
        let from = self.at;
        let size = self.number()?;
        if size <= 0.0 {
            self.at = from;
            return self.error("a size above 0 is expected");
        }
        self.take(')', "the bracket is not closed")?;
        Ok(match kind {
            0 => Rule::Ball {
                middle: point,
                radius: size,
            },
            1 => Rule::Tube {
                through: point,
                along,
                radius: size,
            },
            _ => Rule::Slab {
                middle: point,
                along,
                half: 0.5 * size,
            },
        })
    }

    fn vector(&mut self) -> Result<DVec3, RuleError> {
        let x = self.number()?;
        self.take(',', "three numbers with commas are expected")?;
        let y = self.number()?;
        self.take(',', "three numbers with commas are expected")?;
        Ok(DVec3::new(x, y, self.number()?))
    }

    fn number(&mut self) -> Result<f64, RuleError> {
        self.peek();
        let rest = &self.text[self.at..];
        let own = |c: &&char| c.is_ascii_digit() || matches!(c, '+' | '-' | '.' | 'e' | 'E');
        let word: String = rest.iter().take_while(own).collect();
        match word.parse::<f64>() {
            Ok(v) if v.is_finite() => {
                self.at += word.len();
                Ok(v)
            }
            _ => self.error("a number is expected"),
        }
    }
}
