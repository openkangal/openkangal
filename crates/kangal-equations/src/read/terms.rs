// SPDX-License-Identifier: AGPL-3.0-or-later
//! Expressions, by what binds closest.

use super::{Reader, Told};
use crate::text::Word;
use crate::tree::{Path, Said, Sign};

fn two(sign: Sign, a: Said, b: Said) -> Said {
    Said::Two(sign, Box::new(a), Box::new(b))
}

impl Reader {
    pub(super) fn said(&mut self) -> Told<Said> {
        self.deeper(Reader::said_here)
    }

    /// One more stands around those that were read, the highest of them `before` or the
    /// last one.
    fn higher(&mut self, before: usize) -> Told<()> {
        self.high = self.high.max(before) + 1;
        match self.high > super::HIGHEST {
            true => self.wrong(
                "an expression has more than 400 parts in a row or in each other: give some of \
                 them a name of their own",
            ),
            false => Ok(()),
        }
    }

    fn said_here(&mut self) -> Told<Said> {
        if self.takes_name("if") {
            let (mut ways, mut high) = (Vec::new(), 0);
            loop {
                let when = self.said()?;
                high = high.max(self.high);
                self.must_name("then")?;
                ways.push((when, self.said()?));
                high = high.max(self.high);
                if !self.takes_name("elseif") {
                    break;
                }
            }
            self.must_name("else")?;
            let other = self.said()?;
            self.higher(high)?;
            return Ok(Said::If(ways, Box::new(other)));
        }
        let first = self.either()?;
        if !self.takes(":") {
            return Ok(first);
        }
        let high = self.high;
        let last = self.either()?;
        self.higher(high)?;
        if self.is(":") {
            return self.wrong("a range has two ends here, no step between them");
        }
        Ok(Said::From(Box::new(first), Box::new(last)))
    }

    fn either(&mut self) -> Told<Said> {
        let mut out = self.both()?;
        while self.takes_name("or") {
            let high = self.high;
            let next = self.both()?;
            self.higher(high)?;
            out = two(Sign::Or, out, next);
        }
        Ok(out)
    }

    fn both(&mut self) -> Told<Said> {
        let mut out = self.negated()?;
        while self.takes_name("and") {
            let high = self.high;
            let next = self.negated()?;
            self.higher(high)?;
            out = two(Sign::And, out, next);
        }
        Ok(out)
    }

    fn negated(&mut self) -> Told<Said> {
        if self.takes_name("not") {
            let own = self.compared()?;
            self.higher(0)?;
            return Ok(Said::Not(Box::new(own)));
        }
        self.compared()
    }

    fn compared(&mut self) -> Told<Said> {
        let a = self.sum()?;
        let all = [
            ("<", Sign::Less),
            ("<=", Sign::LessOrSame),
            (">", Sign::More),
            (">=", Sign::MoreOrSame),
            ("==", Sign::Same),
            ("<>", Sign::Other),
        ];
        match all.iter().find(|(s, _)| self.is(s)) {
            Some((_, sign)) => {
                self.at += 1;
                let high = self.high;
                let b = self.sum()?;
                self.higher(high)?;
                Ok(two(*sign, a, b))
            }
            None => Ok(a),
        }
    }

    fn sum(&mut self) -> Told<Said> {
        let minus = self.takes("-");
        if !minus {
            self.takes("+");
        }
        let first = self.product()?;
        let mut out = match minus {
            true => {
                self.higher(0)?;
                Said::Minus(Box::new(first))
            }
            false => first,
        };
        loop {
            let sign = match () {
                _ if self.takes("+") || self.takes(".+") => Sign::Plus,
                _ if self.takes("-") || self.takes(".-") => Sign::Minus,
                _ => return Ok(out),
            };
            let high = self.high;
            let next = self.product()?;
            self.higher(high)?;
            out = two(sign, out, next);
        }
    }

    fn product(&mut self) -> Told<Said> {
        let mut out = self.power()?;
        loop {
            if self.is(".*") {
                return self.wrong("products place by place are not read here: use a for loop");
            }
            let sign = match () {
                _ if self.takes("*") => Sign::Times,
                _ if self.takes("/") || self.takes("./") => Sign::Over,
                _ => return Ok(out),
            };
            let high = self.high;
            let next = self.power()?;
            self.higher(high)?;
            out = two(sign, out, next);
        }
    }

    fn power(&mut self) -> Told<Said> {
        let base = self.single()?;
        if self.takes("^") || self.takes(".^") {
            let high = self.high;
            let by = self.single()?;
            self.higher(high)?;
            return Ok(two(Sign::Power, base, by));
        }
        Ok(base)
    }

    fn single(&mut self) -> Told<Said> {
        if self.takes("(") {
            let own = self.said()?;
            self.must(")")?;
            return Ok(own);
        }
        if self.takes("{") {
            let own = self.list("}")?;
            self.higher(0)?;
            return Ok(Said::Row(own));
        }
        // Of what is read here without others in it.
        self.high = 1;
        match self.now().clone() {
            Word::Number(v) => {
                self.at += 1;
                Ok(Said::Number(v))
            }
            Word::Text(t) => {
                self.at += 1;
                Ok(Said::Text(t))
            }
            Word::Name(n) if n == "true" || n == "false" => {
                self.at += 1;
                Ok(Said::Truth(n == "true"))
            }
            Word::Name(n) if n == "initial" && self.behind() == &Word::Sign("(") => {
                self.at += 2;
                self.must(")")?;
                Ok(Said::Call(n, Vec::new()))
            }
            Word::Name(_) => {
                let path = self.path()?;
                self.higher(0)?;
                if self.takes("(") {
                    let Path(own) = &path;
                    // Functions of a library of maths are known by their last
                    // word.
                    let name = own.last().map_or(String::new(), |p| p.0.clone());
                    let own = self.list(")")?;
                    self.higher(0)?;
                    return Ok(Said::Call(name, own));
                }
                Ok(Said::Name(path))
            }
            _ => self.wrong(format!("an expression is missing before {}", self.shown())),
        }
    }
}
