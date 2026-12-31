// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a name stands for. Cells in a row, pieces of a pipe and bars make chains of
//! parameters, each defined by the next, as long as the model: they are worked out from
//! their end, so that neither depth nor stack grow with the chain.

use super::{Flattener, Is, Told};
use crate::expr::{node, number, value, Ex, E};
use crate::EquationError;

/// Names that are worked out one inside the other, and expressions in each other on the
/// way. A name farther down is worked out first, by itself, and then what asked for it is
/// begun again: with a few at once little is done twice.
const TOGETHER: usize = 16;
const FAR: usize = 60;

impl Flattener<'_> {
    /// What the full name `name` stands for.
    pub(super) fn named(&mut self, name: &str, line: usize) -> Told<E> {
        if let Some(own) = self.known.get(name) {
            return Ok(own.clone());
        }
        match self.entries.get(name).map(|e| &e.is) {
            None => return EquationError::model(format!("there is no {name}")),
            Some(Is::Value(i)) => return Ok(value(*i)),
            Some(Is::Kept(i)) => return Ok(node(Ex::Kept(*i))),
            Some(_) => {}
        }
        if self.asked.is_empty() {
            return self.from_its_end(name, line);
        }
        if self.asked.len() >= TOGETHER || self.deep >= self.begun + FAR {
            // Goes back to `from_its_end` as a refusal, which is not told to anybody.
            self.needed = Some(name.to_owned());
            return EquationError::model(format!("{name} has to be known first"));
        }
        self.worked_out(name, line)
    }

    /// Works out `name` after all that lies farther down.
    fn from_its_end(&mut self, name: &str, line: usize) -> Told<E> {
        self.begun = self.deep;
        // Each hangs on the one behind it.
        let mut way = vec![(name.to_owned(), line)];
        while let Some((name, line)) = way.last().cloned() {
            self.spend(1)?;
            let own = self.worked_out(&name, line);
            if let Some(first) = self.needed.take() {
                if way.iter().any(|w| w.0 == first) {
                    let line = self.entries.get(&first).map_or(line, |e| e.line);
                    return itself(&first, line);
                }
                way.push((first, 0));
                continue;
            }
            let own = own?;
            way.pop();
            if way.is_empty() {
                return Ok(own);
            }
        }
        EquationError::model(format!("there is no {name}"))
    }

    fn worked_out(&mut self, name: &str, line: usize) -> Told<E> {
        let Some(entry) = self.entries.get(name).cloned() else {
            return EquationError::model(format!("there is no {name}"));
        };
        let is_known = matches!(entry.is, Is::Known);
        let from = match entry.is {
            Is::Value(i) => return Ok(value(i)),
            Is::Kept(i) => return Ok(node(Ex::Kept(i))),
            Is::Known => {
                let given = self.changes.values.iter().find(|v| v.0 == name);
                if let Some((_, v)) = given {
                    return Ok(number(*v));
                }
                entry.value.or(entry.start)
            }
            Is::Word(own) => own,
        };
        let line = if line == 0 { entry.line } else { line };
        let Some(from) = from else {
            return EquationError::text(line, format!("nothing says what {name} is"));
        };
        if self.asked.iter().any(|a| a == name) {
            return itself(name, line);
        }
        self.asked.push(name.to_owned());
        let own = self.scoped(&from);
        self.asked.pop();
        let own = own?;
        if is_known && own.known().is_none() {
            return EquationError::text(line, format!("{name} is not known before the run"));
        }
        self.known.insert(name.to_owned(), own.clone());
        Ok(own)
    }
}

fn itself<T>(name: &str, line: usize) -> Told<T> {
    EquationError::text(line, format!("{name} is made of itself"))
}
