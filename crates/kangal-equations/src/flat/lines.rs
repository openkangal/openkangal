// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of all parts, each with full names.

use super::convert::Loops;
use super::{Act, Flattener, Is, Scoped, Told, When};
use crate::expr::{choice, less, value, E};
use crate::tree::{Equation, Line, Path, Said};
use crate::EquationError;
use std::rc::Rc;

/// Equations in all, and times a loop goes round.
const MOST_LINES: usize = 20_000;

/// Equations with what they are called.
type Named = Vec<(E, String)>;

fn called(line: usize, scope: &str) -> String {
    match scope.is_empty() {
        true => format!("the equation in line {line}"),
        false => format!("the equation in line {line}, of {scope}"),
    }
}

/// Puts the line in front of a reason that has none.
fn at_line<T>(own: Told<T>, line: usize) -> Told<T> {
    own.map_err(|e| match e {
        EquationError::Model(why) => EquationError::Text { line, why },
        e => e,
    })
}

impl Flattener<'_> {
    /// Finds what is set only in a `when`, and what each truth is.
    pub(super) fn look_for_events(&mut self) -> Told<()> {
        for entry in self.entries.values_mut() {
            if let Is::Word(own @ None) = &mut entry.is {
                own.clone_from(&entry.value);
            }
        }
        let all = std::mem::take(&mut self.lines);
        for own in &all {
            for class in &own.classes {
                self.look_into(&class.equations, &own.scope, &Loops::new(), false)?;
            }
        }
        self.lines = all;
        Ok(())
    }

    fn look_into(&mut self, lines: &[Line], scope: &str, loops: &Loops, in_when: bool) -> Told<()> {
        for (line, e) in lines {
            self.spend(1 + scope.len() / 64)?;
            match e {
                Equation::Same(Said::Name(path), b) => {
                    let name = at_line(self.full(path, scope, loops), *line)?;
                    self.set_by(&name, in_when, || Scoped {
                        loops: loops.clone(),
                        ..Scoped::new(scope, b)
                    });
                }
                Equation::When(ways) => {
                    for (_, own) in ways {
                        self.look_into(own, scope, loops, true)?;
                    }
                }
                Equation::For(name, over, own) => {
                    for v in at_line(self.places(over, scope, loops), *line)? {
                        let mut inner = loops.clone();
                        inner.push((name.clone(), v));
                        self.look_into(own, scope, &inner, in_when)?;
                    }
                }
                Equation::If(ways, other) => {
                    // Only where it is known which way is taken.
                    let mut taken = Some(other);
                    for (when, own) in ways {
                        let when = self.expression(when, scope, loops);
                        match when.ok().and_then(|w| w.known()) {
                            Some(v) if v == 0.0 => continue,
                            Some(_) => taken = Some(own),
                            None => taken = None,
                        }
                        break;
                    }
                    if let Some(own) = taken {
                        self.look_into(own, scope, loops, in_when)?;
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    fn set_by(&mut self, name: &str, in_when: bool, own: impl FnOnce() -> Scoped) {
        let Some(entry) = self.entries.get_mut(name) else {
            return;
        };
        match (&mut entry.is, in_when) {
            (Is::Value(i), true) => self.out.unknowns[*i].is_gone = true,
            (Is::Word(_), true) => {}
            (Is::Word(of @ None), false) => {
                *of = Some(own());
                return;
            }
            _ => return,
        }
        entry.is = Is::Kept(self.out.kept.len());
        self.out.kept.push((name.to_owned(), 0.0));
    }

    /// The numbers a loop goes over.
    fn places(&mut self, over: &Said, scope: &str, loops: &Loops) -> Told<Vec<f64>> {
        let known = |f: &mut Self, s: &Said| -> Told<f64> {
            match f.expression(s, scope, loops)?.known() {
                Some(v) if v.abs() < 1e9 => Ok(v),
                _ => EquationError::model("the ends of a loop have to be known before the run"),
            }
        };
        match over {
            Said::From(a, b) => {
                let (a, b) = (known(self, a)?, known(self, b)?);
                let count = (b - a + 1.0).floor().max(0.0);
                if count > MOST_LINES as f64 {
                    return EquationError::model("a loop goes round too often");
                }
                self.spend(count as usize)?;
                Ok((0..count as usize).map(|i| a + i as f64).collect())
            }
            Said::Row(all) => all.iter().map(|s| known(self, s)).collect(),
            _ => EquationError::model("a loop goes over a range such as 1:n"),
        }
    }

    pub(super) fn equations(&mut self) -> Told<()> {
        let all = std::mem::take(&mut self.lines);
        for own in &all {
            let mut out = Vec::new();
            for class in &own.classes {
                self.lines_of(&class.equations, &own.scope, &Loops::new(), &mut out)?;
            }
            self.out.equations.append(&mut out);
            for class in &own.classes {
                self.lines_of(&class.first, &own.scope, &Loops::new(), &mut out)?;
            }
            self.out.first.append(&mut out);
        }
        // Numbers whose value stands where they are named.
        let with_value: Vec<_> = (self.entries.iter())
            .filter_map(|(name, e)| match (&e.is, &e.value) {
                (Is::Value(i), Some(v)) => Some((name.clone(), *i, v.clone(), e.line)),
                _ => None,
            })
            .collect();
        for (name, i, from, line) in with_value {
            let is_found = self.changes.found.iter().any(|f| f.0 == name);
            if self.out.unknowns[i].is_input || is_found {
                continue;
            }
            let own = at_line(self.scoped(&from), line)?;
            let called = format!("the value of {name} in line {line}");
            self.out.equations.push((less(value(i), own), called));
        }
        // What is to be found stays as it is.
        for (name, _) in &self.changes.found {
            if let Some(Is::Value(i)) = self.entries.get(name).map(|e| e.is.clone()) {
                let own = super::slope_of(&mut self.out.unknowns, i)?;
                self.out.equations.push((own, format!("that {name} stays")));
            }
        }
        Ok(())
    }

    fn lines_of(
        &mut self,
        lines: &[Line],
        scope: &str,
        loops: &Loops,
        out: &mut Named,
    ) -> Told<()> {
        for (line, e) in lines {
            self.spend(1 + scope.len() / 64)?;
            at_line(self.line_of(*line, e, scope, loops, out), *line)?;
            if out.len() > MOST_LINES {
                return EquationError::text(*line, "the model has too many equations");
            }
        }
        Ok(())
    }

    fn line_of(
        &mut self,
        line: usize,
        e: &Equation,
        scope: &str,
        loops: &Loops,
        out: &mut Named,
    ) -> Told<()> {
        match e {
            Equation::Same(a, b) => {
                if let Said::Name(path) = a {
                    if self.says_a_truth(path, b, scope, loops)? {
                        return Ok(());
                    }
                }
                let (a, b) = (self.shape(a, scope, loops)?, self.shape(b, scope, loops)?);
                let mut all = Vec::new();
                a.with(b, &less)?.flat(&mut all);
                out.extend(all.into_iter().map(|e| (e, called(line, scope))));
            }
            Equation::Join(a, b) => {
                let own = [self.end(a, scope, loops)?, self.end(b, scope, loops)?];
                self.wire(own)?;
            }
            Equation::For(name, over, own) => {
                for v in self.places(over, scope, loops)? {
                    let mut inner = loops.clone();
                    inner.push((name.clone(), v));
                    self.lines_of(own, scope, &inner, out)?;
                }
            }
            Equation::If(ways, other) => {
                let mut open = Vec::new();
                let mut last = None;
                for (when, own) in ways {
                    let when = self.expression(when, scope, loops)?;
                    match when.known() {
                        Some(v) if v == 0.0 => {}
                        Some(_) => {
                            last = Some(own);
                            break;
                        }
                        None => open.push((when, own)),
                    }
                }
                let mut rest = Vec::new();
                self.lines_of(last.unwrap_or(other), scope, loops, &mut rest)?;
                for (when, own) in open.into_iter().rev() {
                    let mut then = Vec::new();
                    self.lines_of(own, scope, loops, &mut then)?;
                    if then.len() != rest.len() {
                        return EquationError::model(
                            "both ways of an if need as many equations as each other",
                        );
                    }
                    let both = then.into_iter().zip(rest);
                    let one = |((a, name), (b, _))| (choice(when.clone(), a, b), name);
                    rest = both.map(one).collect();
                }
                out.append(&mut rest);
            }
            Equation::When(ways) => {
                let mut all = When::default();
                for (when, own) in ways {
                    let mut conditions = Vec::new();
                    self.shape(when, scope, loops)?.flat(&mut conditions);
                    let mut acts = Vec::new();
                    self.acts(own, scope, loops, &mut acts)?;
                    all.ways.push((conditions, acts));
                }
                self.out.whens.push(all);
            }
            Equation::Assert(held, why) => {
                let own = self.expression(held, scope, loops)?;
                self.out.held.push((own, why.clone()));
            }
            Equation::Begin(..) => {
                return EquationError::model("reinit stands only within a when");
            }
        }
        Ok(())
    }

    /// Is this the equation that says what a truth is?
    fn says_a_truth(
        &mut self,
        path: &Path,
        b: &Rc<Said>,
        scope: &str,
        loops: &Loops,
    ) -> Told<bool> {
        let name = self.full(path, scope, loops)?;
        let own = self.entries.get(&name).map(|e| &e.is);
        let Some(Is::Word(Some(from))) = own else {
            return Ok(false);
        };
        let is_same = Rc::ptr_eq(&from.said, b) || from.said == *b;
        match from.scope == scope && is_same && from.loops == *loops {
            true => Ok(true),
            false => EquationError::model(format!("{name} is said twice")),
        }
    }

    fn acts(&mut self, lines: &[Line], scope: &str, loops: &Loops, out: &mut Vec<Act>) -> Told<()> {
        for (line, e) in lines {
            self.spend(1 + scope.len() / 64)?;
            let own = self.act(e, scope, loops, out);
            at_line(own, *line)?;
        }
        Ok(())
    }

    fn act(&mut self, e: &Equation, scope: &str, loops: &Loops, out: &mut Vec<Act>) -> Told<()> {
        match e {
            Equation::Same(Said::Name(path), b) => {
                let name = self.full(path, scope, loops)?;
                let own = self.expression(b, scope, loops)?;
                match self.entries.get(&name).map(|e| &e.is) {
                    Some(Is::Kept(i)) => out.push(Act::Keep(*i, own)),
                    _ => return EquationError::model(format!("{name} cannot be set in a when")),
                }
            }
            Equation::Begin(path, to) => {
                let name = self.full(path, scope, loops)?;
                let own = self.expression(to, scope, loops)?;
                match self.entries.get(&name).map(|e| &e.is) {
                    Some(Is::Value(i)) => out.push(Act::Begin(*i, own)),
                    _ => return EquationError::model(format!("{name} has no value to begin with")),
                }
            }
            Equation::For(name, over, own) => {
                for v in self.places(over, scope, loops)? {
                    let mut inner = loops.clone();
                    inner.push((name.clone(), v));
                    self.acts(own, scope, &inner, out)?;
                }
            }
            _ => {
                return EquationError::model(
                    "a when sets names (n = ...) and new beginnings (reinit), nothing else",
                );
            }
        }
        Ok(())
    }
}
