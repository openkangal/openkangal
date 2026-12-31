// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parts of a model, copied with their full names. What an outer part says
//! of an inner one counts more than what that says of itself.

use super::{below, Entry, Flattener, Is, Of, Scoped, Told, Unknown, MOST};
use crate::tree::{Change, Class, Part, Sort};
use crate::EquationError;
use std::rc::Rc;

/// What is said of a part from outside: its place and the value.
#[derive(Clone, Debug)]
pub struct Saying {
    of: Vec<String>,
    value: Scoped,
}

/// A part with the equations of its class and of those it takes over.
#[derive(Clone, Debug)]
pub struct Own {
    pub scope: String,
    pub classes: Vec<Rc<Class>>,
}

/// The classes around a class, the outermost first.
type Around = Vec<Rc<Class>>;

#[derive(Default)]
struct Gathered {
    /// Class and place of each part in it, what is around it and what was said outside.
    parts: Vec<(Rc<Class>, usize, Around, Rc<Vec<Saying>>)>,
    classes: Vec<Rc<Class>>,
    is_joint: bool,
}

/// What a class comes down to.
enum Kind {
    Basic(Option<Of>),
    Class(Rc<Class>, Around),
}

/// Parts in parts.
const DEEPEST: usize = 50;

fn told(changes: &[Change], scope: &str) -> Vec<Saying> {
    let one = |c: &Change| Saying {
        of: c.of.clone(),
        value: Scoped::new(scope, &c.value),
    };
    changes.iter().map(one).collect()
}

/// `Some(None)`: a text, which does not count. Units of a library of units are
/// numbers.
fn basic(ty: &str) -> Option<Option<Of>> {
    let is_unit = ty.split('.').any(|w| w == "SI");
    Some(match ty {
        "Real" | "Integer" => Some(Of::Number),
        "Boolean" => Some(Of::Truth),
        "String" => None,
        _ if is_unit => Some(Of::Number),
        _ => return None,
    })
}

impl Flattener<'_> {
    /// Finds a class by its name from within `around`.
    fn class(&self, name: &str, around: &Around, line: usize) -> Told<(Rc<Class>, Around)> {
        let mut words = name.split('.');
        let first = words.next().unwrap_or(name);
        let mut found = None;
        self.spend(1 + self.classes.len() / 64)?;
        for depth in (0..around.len()).rev() {
            self.spend(around[depth].own.len() / 64)?;
            let own = around[depth].own.iter().find(|c| c.name == first);
            if let Some(c) = own {
                found = Some((c.clone(), around[..=depth].to_vec()));
                break;
            }
        }
        if found.is_none() {
            let own = self.classes.iter().find(|c| c.name == first);
            found = own.map(|c| (c.clone(), Vec::new()));
        }
        for word in words {
            found = found.and_then(|(c, mut around)| {
                let own = c.own.iter().find(|o| o.name == word).cloned()?;
                around.push(c);
                Some((own, around))
            });
        }
        match found {
            Some(own) => Ok(own),
            None => EquationError::text(
                line,
                format!("the class {name} is not in the text: write it in, or use Real, Integer or Boolean"),
            ),
        }
    }

    /// Follows `type X = Y(...)`; what is said there comes before `said`.
    fn kind(
        &self,
        ty: &str,
        around: &Around,
        line: usize,
        said: &mut Vec<Saying>,
        scope: &str,
    ) -> Told<Kind> {
        let (mut ty, mut around) = (ty.to_owned(), around.clone());
        for _ in 0..DEEPEST {
            if let Some(own) = basic(&ty) {
                return Ok(Kind::Basic(own));
            }
            let (class, outer) = self.class(&ty, &around, line)?;
            let Some((is, changes)) = &class.is else {
                return Ok(Kind::Class(class, outer));
            };
            self.spend(1 + changes.len() + said.len())?;
            said.splice(0..0, told(changes, scope));
            (ty, around) = (is.clone(), outer);
        }
        EquationError::text(line, format!("the type {ty} is itself"))
    }

    fn gather(
        &self,
        class: &Rc<Class>,
        around: &Around,
        scope: &str,
        said: Vec<Saying>,
        deep: usize,
        out: &mut Gathered,
    ) -> Told<()> {
        if deep > DEEPEST {
            return EquationError::model(format!("{} takes itself over", class.name));
        }
        self.spend(1 + class.parts.len())?;
        out.is_joint |= class.is_joint;
        let mut within = around.clone();
        within.push(class.clone());
        for (ty, changes, line) in &class.takes {
            self.spend(1 + changes.len() + said.len())?;
            let mut own = told(changes, scope);
            own.extend(said.iter().cloned());
            match self.kind(ty, &within, *line, &mut own, scope)? {
                Kind::Class(c, outer) => self.gather(&c, &outer, scope, own, deep + 1, out)?,
                Kind::Basic(_) => {
                    return EquationError::text(*line, "a number cannot be taken over");
                }
            }
        }
        let said = Rc::new(said);
        for place in 0..class.parts.len() {
            let own = (class.clone(), place, within.clone(), said.clone());
            out.parts.push(own);
        }
        out.classes.push(class.clone());
        Ok(())
    }

    /// Adds a part `scope` of `class`; is it a joint?
    pub(super) fn part(
        &mut self,
        class: &Rc<Class>,
        scope: &str,
        around: &[Rc<Class>],
        said: Vec<Saying>,
    ) -> Told<bool> {
        self.deep += 1;
        if self.deep > DEEPEST {
            return EquationError::model(format!("{} has itself as a part", class.name));
        }
        let mut all = Gathered::default();
        self.gather(class, &around.to_vec(), scope, said, 0, &mut all)?;
        // Sizes may be made of parameters that stand behind them.
        let is_early = |p: &Part| p.sort == Sort::Parameter && p.sizes.is_empty();
        for early in [true, false] {
            for (class, place, around, said) in &all.parts {
                let p = &class.parts[*place];
                if is_early(p) != early {
                    continue;
                }
                self.spend(1 + said.len() + p.changes.len())?;
                let own = said.iter().filter(|t| t.of.first() == Some(&p.name));
                let from_outside = own.map(|t| Saying {
                    of: t.of[1..].to_vec(),
                    value: t.value.clone(),
                });
                let mut own = told(&p.changes, scope);
                own.extend(from_outside);
                self.one(p, around, scope, own)?;
            }
        }
        self.deep -= 1;
        self.lines.push(Own {
            scope: scope.to_owned(),
            classes: all.classes,
        });
        Ok(all.is_joint)
    }

    fn one(&mut self, p: &Part, around: &Around, scope: &str, said: Vec<Saying>) -> Told<()> {
        let name = below(scope, &p.name);
        self.spend(1 + name.len() / 64)?;
        if self.sizes.contains_key(&name) || self.entries.contains_key(&name) {
            // The same part from two classes that are taken over is one.
            return Ok(());
        }
        let mut sizes = Vec::new();
        for s in &p.sizes {
            let size = self.constant(&Scoped::new(scope, &Rc::new(s.clone())))?;
            if !(0.0..=MOST as f64).contains(&size) || size.fract() != 0.0 {
                return EquationError::text(
                    p.line,
                    format!("{name} has {size} places: that is no size"),
                );
            }
            sizes.push(size as usize);
        }
        if sizes.is_empty() {
            return self.single(p, around, scope, &name, &[], said);
        }
        // Six sizes of 2000 are more than can be counted.
        let count = sizes.iter().try_fold(1usize, |n, s| n.checked_mul(*s));
        let Some(count) = count.filter(|n| *n <= MOST) else {
            return EquationError::text(p.line, format!("{name} has more than {MOST} places"));
        };
        for n in 0..count {
            self.spend(1 + said.len() + name.len() / 64)?;
            let mut at = vec![0; sizes.len()];
            let mut rest = n;
            for (a, s) in at.iter_mut().zip(&sizes).rev() {
                *a = rest % s;
                rest /= s;
            }
            let own = placed(&name, &at);
            self.single(p, around, scope, &own, &at, said.clone())?;
        }
        self.sizes.insert(name, sizes);
        Ok(())
    }

    fn single(
        &mut self,
        p: &Part,
        around: &Around,
        scope: &str,
        name: &str,
        at: &[usize],
        mut said: Vec<Saying>,
    ) -> Told<()> {
        // What is kept of it takes the memory of many steps.
        self.spend(16)?;
        for t in &mut said {
            t.value.pick.extend(at);
        }
        let kind = self.kind(&p.ty, around, p.line, &mut said, scope)?;
        let of = match kind {
            Kind::Class(class, outer) => {
                if p.value.is_some() {
                    return EquationError::text(p.line, format!("{name} is a part, not a number"));
                }
                let is_joint = self.part(&class, name, &outer, said)?;
                if is_joint {
                    self.joints.insert(name.to_owned());
                }
                return Ok(());
            }
            Kind::Basic(None) => return Ok(()),
            Kind::Basic(Some(of)) => of,
        };
        let last = |of: &[&str]| {
            let mut all = said.iter().rev();
            all.find(|t| t.of == of).map(|t| t.value.clone())
        };
        let own = p.value.as_ref().map(|v| Scoped {
            pick: at.to_vec(),
            ..Scoped::new(scope, v)
        });
        let value = last(&[]).or(own);
        let changes = self.changes;
        let guess = changes.found.iter().find(|f| f.0 == name);
        let is = match (p.sort, of, guess) {
            (Sort::Parameter, _, None) => Is::Known,
            (Sort::Parameter, Of::Truth, Some(_)) => {
                return EquationError::model(format!("{name} is a truth: it cannot be found"));
            }
            (Sort::Parameter, _, Some((_, guess))) => {
                let i = self.unknown(name, false)?;
                let own = &mut self.out.unknowns[i];
                (own.start, own.has_start) = (*guess, true);
                Is::Value(i)
            }
            (Sort::Input, ..) if scope.is_empty() => Is::Value(self.unknown(name, true)?),
            (_, Of::Number, _) => Is::Value(self.unknown(name, false)?),
            (_, Of::Truth, _) => Is::Word(None),
        };
        self.entries.insert(
            name.to_owned(),
            Entry {
                is,
                is_flow: p.is_flow,
                line: p.line,
                value,
                start: last(&["start"]),
                fixed: last(&["fixed"]),
            },
        );
        Ok(())
    }

    fn unknown(&mut self, name: &str, is_input: bool) -> Told<usize> {
        let i = self.out.unknowns.len();
        if i >= MOST {
            return EquationError::model(format!("the model has more than {MOST} unknowns"));
        }
        self.out.unknowns.push(Unknown {
            name: name.to_owned(),
            is_input,
            ..Unknown::default()
        });
        Ok(i)
    }
}

/// `a[2,1]`, counted from 1 on.
pub(super) fn placed(name: &str, at: &[usize]) -> String {
    let all: Vec<String> = at.iter().map(|i| (i + 1).to_string()).collect();
    match all.is_empty() {
        true => name.to_owned(),
        false => format!("{name}[{}]", all.join(",")),
    }
}
