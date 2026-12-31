// SPDX-License-Identifier: AGPL-3.0-or-later
//! From words to classes, by the public grammar of the language. What of it is
//! not read here is refused by its name.

mod terms;

use crate::text::{words, Word};
use crate::tree::{Change, Class, Equation, Line, Part, Path, Said, Sort};
use crate::EquationError;
use std::rc::Rc;

/// Brackets and classes in each other.
const DEEPEST: usize = 100;
/// Expressions in each other: `a + b + c` has two, the first sum stands in the second.
/// What walks through them, also what throws them away, does so by calls of itself.
const HIGHEST: usize = 400;

const KINDS: [&str; 7] = [
    "model",
    "block",
    "class",
    "connector",
    "record",
    "package",
    "type",
];

/// What the language has and this reader has not.
const REFUSED: [&str; 14] = [
    "function",
    "operator",
    "algorithm",
    "external",
    "redeclare",
    "replaceable",
    "constrainedby",
    "stream",
    "inner",
    "outer",
    "import",
    "expandable",
    "while",
    "terminate",
];

struct Reader {
    words: Vec<(Word, usize)>,
    at: usize,
    deep: usize,
    /// How many stand in each other in the expression that was read last.
    high: usize,
}

type Told<T> = Result<T, EquationError>;

/// The classes of a text. The last one is the model that is computed.
pub fn read(text: &str) -> Told<Vec<Rc<Class>>> {
    let mut r = Reader {
        words: words(text)?,
        at: 0,
        deep: 0,
        high: 0,
    };
    let mut out = Vec::new();
    if r.takes_name("within") {
        while !r.takes(";") {
            r.any()?;
        }
    }
    while r.now() != &Word::End {
        r.takes_name("final");
        out.push(Rc::new(r.class()?));
        r.must(";")?;
    }
    match out.is_empty() {
        true => EquationError::model("there is no model in the text yet"),
        false => Ok(out),
    }
}

impl Reader {
    fn now(&self) -> &Word {
        &self.words[self.at.min(self.words.len() - 1)].0
    }

    fn behind(&self) -> &Word {
        &self.words[(self.at + 1).min(self.words.len() - 1)].0
    }

    fn line(&self) -> usize {
        self.words[self.at.min(self.words.len() - 1)].1
    }

    fn wrong<T>(&self, why: impl Into<String>) -> Told<T> {
        EquationError::text(self.line(), why)
    }

    fn any(&mut self) -> Told<Word> {
        let own = self.now().clone();
        if own == Word::End {
            return self.wrong("the text ends too early");
        }
        self.at += 1;
        Ok(own)
    }

    fn is(&self, sign: &str) -> bool {
        matches!(self.now(), Word::Sign(s) if *s == sign)
    }

    fn is_name(&self, name: &str) -> bool {
        matches!(self.now(), Word::Name(n) if n == name)
    }

    fn takes(&mut self, sign: &str) -> bool {
        let is = self.is(sign);
        self.at += usize::from(is);
        is
    }

    fn takes_name(&mut self, name: &str) -> bool {
        let is = self.is_name(name);
        self.at += usize::from(is);
        is
    }

    fn must(&mut self, sign: &str) -> Told<()> {
        match self.takes(sign) {
            true => Ok(()),
            false => self.wrong(format!("a {sign} is missing before {}", self.shown())),
        }
    }

    fn must_name(&mut self, name: &str) -> Told<()> {
        match self.takes_name(name) {
            true => Ok(()),
            false => self.wrong(format!("{name} is missing before {}", self.shown())),
        }
    }

    fn shown(&self) -> String {
        match self.now() {
            Word::Name(n) => n.clone(),
            Word::Number(v) => v.to_string(),
            Word::Text(_) => "a text".into(),
            Word::Sign(s) => (*s).to_owned(),
            Word::End => "the end of the text".into(),
        }
    }

    fn name(&mut self) -> Told<String> {
        if let Word::Name(n) = self.now() {
            if REFUSED.contains(&n.as_str()) {
                let why = format!("{n} is a part of the language that is not read here");
                return self.wrong(why);
            }
        }
        match self.now().clone() {
            Word::Name(n) => {
                self.at += 1;
                Ok(n)
            }
            _ => self.wrong(format!("a name is missing before {}", self.shown())),
        }
    }

    /// A name of a class, `a.b.C`.
    fn dotted(&mut self) -> Told<String> {
        let mut out = self.name()?;
        while self.takes(".") {
            out.push('.');
            out.push_str(&self.name()?);
        }
        Ok(out)
    }

    /// Runs `f` one level deeper.
    fn deeper<T>(&mut self, f: impl FnOnce(&mut Reader) -> Told<T>) -> Told<T> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return self.wrong("things stand in each other more than a hundred deep");
        }
        let out = f(self);
        self.deep -= 1;
        out
    }

    /// Words for a person and for a drawing: they do not count.
    fn remark(&mut self) -> Told<()> {
        while matches!(self.now(), Word::Text(_)) {
            self.at += 1;
            if !self.takes("+") {
                break;
            }
        }
        if self.takes_name("annotation") {
            self.must("(")?;
            let mut open = 1;
            while open > 0 {
                match self.any()? {
                    Word::Sign("(") => open += 1,
                    Word::Sign(")") => open -= 1,
                    _ => {}
                }
            }
        }
        Ok(())
    }

    fn begins_class(&self) -> bool {
        let is = |w: &Word| matches!(w, Word::Name(n) if KINDS.contains(&n.as_str()));
        let before = ["partial", "encapsulated"].iter().any(|n| self.is_name(n));
        is(self.now()) || (before && is(self.behind()))
    }

    fn class(&mut self) -> Told<Class> {
        self.deeper(Reader::class_here)
    }

    fn class_here(&mut self) -> Told<Class> {
        while self.takes_name("partial") || self.takes_name("encapsulated") {}
        let kind = self.name()?;
        if !KINDS.contains(&kind.as_str()) {
            self.at -= 1;
            return self.wrong(format!("a model begins with the word model, not {kind}"));
        }
        let mut out = Class {
            name: self.name()?,
            is_joint: kind == "connector",
            ..Class::default()
        };
        if self.takes("=") {
            let sorts = ["input", "output"];
            while sorts.iter().any(|s| self.takes_name(s)) {}
            let of = self.dotted()?;
            out.is = Some((of, self.changes()?));
            self.remark()?;
            return Ok(out);
        }
        self.remark()?;
        loop {
            if self.takes_name("end") {
                let name = self.name()?;
                if name != out.name {
                    return self.wrong(format!("{} ends with the name {name}", out.name));
                }
                return Ok(out);
            }
            if self.takes_name("public") || self.takes_name("protected") {
                continue;
            }
            if self.is_name("annotation") {
                self.remark()?;
                self.must(";")?;
            } else if self.takes_name("equation") {
                self.equations(&mut out.equations)?;
            } else if self.is_name("initial")
                && matches!(self.behind(), Word::Name(n) if n == "equation")
            {
                self.at += 2;
                self.equations(&mut out.first)?;
            } else if self.takes_name("extends") {
                let line = self.line();
                let of = self.dotted()?;
                let changes = self.changes()?;
                out.takes.push((of, changes, line));
                self.remark()?;
                self.must(";")?;
            } else if self.begins_class() {
                out.own.push(Rc::new(self.class()?));
                self.must(";")?;
            } else {
                self.parts(&mut out.parts)?;
            }
        }
    }

    /// `parameter Real m = 2, l = 1 "way";`
    fn parts(&mut self, out: &mut Vec<Part>) -> Told<()> {
        let line = self.line();
        let (mut sort, mut is_flow, mut is_discrete) = (Sort::Free, false, false);
        loop {
            let Word::Name(n) = self.now() else { break };
            match n.as_str() {
                "final" => {}
                "flow" => is_flow = true,
                "discrete" => is_discrete = true,
                "parameter" | "constant" => sort = Sort::Parameter,
                "input" => sort = Sort::Input,
                "output" => sort = Sort::Output,
                _ => break,
            }
            self.at += 1;
        }
        let ty = self.dotted()?;
        let of_all = self.sizes()?;
        loop {
            let name = self.name()?;
            let mut sizes = self.sizes()?;
            sizes.extend(of_all.iter().cloned());
            let changes = self.changes()?;
            let has_value = self.takes("=");
            let value = has_value.then(|| self.said().map(Rc::new)).transpose()?;
            if self.is_name("if") {
                return self.wrong("a part that is there only on a condition is not read here");
            }
            out.push(Part {
                line,
                sort,
                is_flow,
                is_discrete,
                ty: ty.clone(),
                name,
                sizes,
                changes,
                value,
            });
            self.remark()?;
            if !self.takes(",") {
                return self.must(";");
            }
        }
    }

    fn sizes(&mut self) -> Told<Vec<Said>> {
        match self.takes("[") {
            true => self.list("]"),
            false => Ok(Vec::new()),
        }
    }

    /// Expressions with commas between them up to `end`.
    fn list(&mut self, end: &str) -> Told<Vec<Said>> {
        let (mut out, mut high) = (Vec::new(), 0);
        if self.takes(end) {
            self.high = 0;
            return Ok(out);
        }
        loop {
            out.push(self.said()?);
            high = high.max(self.high);
            if !self.takes(",") {
                self.must(end)?;
                self.high = high;
                return Ok(out);
            }
        }
    }

    fn changes(&mut self) -> Told<Vec<Change>> {
        let mut out = Vec::new();
        if self.takes("(") {
            self.deeper(|r| r.changes_of(&[], &mut out))?;
        }
        Ok(out)
    }

    fn changes_of(&mut self, before: &[String], out: &mut Vec<Change>) -> Told<()> {
        if self.takes(")") {
            return Ok(());
        }
        loop {
            while self.takes_name("each") || self.takes_name("final") {}
            let mut of = before.to_vec();
            of.push(self.name()?);
            while self.takes(".") {
                of.push(self.name()?);
            }
            if self.takes("(") {
                self.deeper(|r| r.changes_of(&of, out))?;
            }
            if self.takes("=") {
                let value = Rc::new(self.said()?);
                out.push(Change { of, value });
            }
            self.remark()?;
            if !self.takes(",") {
                return self.must(")");
            }
        }
    }

    /// Equations up to a word that ends them, which stays.
    fn equations(&mut self, out: &mut Vec<Line>) -> Told<()> {
        const ENDS: [&str; 10] = [
            "end",
            "else",
            "elseif",
            "elsewhen",
            "equation",
            "initial",
            "public",
            "protected",
            "annotation",
            "algorithm",
        ];
        while !ENDS.iter().any(|e| self.is_name(e)) {
            let line = self.line();
            let own = self.deeper(Reader::equation)?;
            self.remark()?;
            self.must(";")?;
            out.push((line, own));
        }
        Ok(())
    }

    fn block(&mut self) -> Told<Vec<Line>> {
        let mut out = Vec::new();
        self.equations(&mut out)?;
        Ok(out)
    }

    fn equation(&mut self) -> Told<Equation> {
        if self.takes_name("connect") {
            self.must("(")?;
            let a = self.path()?;
            self.must(",")?;
            let b = self.path()?;
            self.must(")")?;
            return Ok(Equation::Join(a, b));
        }
        if self.takes_name("if") {
            let mut ways = Vec::new();
            loop {
                let when = self.said()?;
                self.must_name("then")?;
                ways.push((when, self.block()?));
                if !self.takes_name("elseif") {
                    break;
                }
            }
            let has_other = self.takes_name("else");
            let other = if has_other { self.block()? } else { Vec::new() };
            self.must_name("end")?;
            self.must_name("if")?;
            return Ok(Equation::If(ways, other));
        }
        if self.takes_name("when") {
            let mut ways = Vec::new();
            loop {
                let when = self.said()?;
                self.must_name("then")?;
                ways.push((when, self.block()?));
                if !self.takes_name("elsewhen") {
                    break;
                }
            }
            self.must_name("end")?;
            self.must_name("when")?;
            return Ok(Equation::When(ways));
        }
        if self.takes_name("for") {
            let name = self.name()?;
            self.must_name("in")?;
            let over = self.said()?;
            self.must_name("loop")?;
            let own = self.block()?;
            self.must_name("end")?;
            self.must_name("for")?;
            return Ok(Equation::For(name, over, own));
        }
        if self.is_name("reinit") {
            self.at += 1;
            self.must("(")?;
            let of = self.path()?;
            self.must(",")?;
            let to = self.said()?;
            self.must(")")?;
            return Ok(Equation::Begin(of, to));
        }
        if self.is_name("assert") {
            self.at += 1;
            self.must("(")?;
            let mut own = self.list(")")?.into_iter();
            return match (own.next(), own.next()) {
                (Some(held), Some(Said::Text(why))) => Ok(Equation::Assert(held, why)),
                _ => self.wrong("assert takes a condition and a text"),
            };
        }
        let a = self.said()?;
        if !self.takes("=") {
            return self.wrong(format!("an equation needs its = before {}", self.shown()));
        }
        Ok(Equation::Same(a, Rc::new(self.said()?)))
    }

    fn path(&mut self) -> Told<Path> {
        let (mut out, mut high) = (Vec::new(), 0);
        self.takes(".");
        loop {
            let name = self.name()?;
            self.high = 0;
            out.push((name, self.sizes()?));
            high = high.max(self.high);
            if !self.takes(".") {
                self.high = high;
                return Ok(Path(out));
            }
        }
    }
}

#[cfg(test)]
#[path = "read_tests.rs"]
mod tests;
