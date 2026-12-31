// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joints that are connected: across them everything is equal, what goes
//! through them adds up to nothing. Seen from a part its own joint lies
//! outside, those of its parts lie inside.

use super::convert::Loops;
use super::parts::placed;
use super::{Flattener, Is, Told};
use crate::expr::{less, number, plus, together, value, E};
use crate::tree::Path;
use crate::EquationError;
use std::collections::BTreeMap;

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct End {
    name: String,
    is_inside: bool,
}

/// Ends that are one, by what stands above each.
#[derive(Default)]
struct Sets {
    above: BTreeMap<End, End>,
}

impl Sets {
    fn root(&self, e: &End) -> End {
        let mut at = e;
        while let Some(up) = self.above.get(at).filter(|u| *u != at) {
            at = up;
        }
        at.clone()
    }

    fn join(&mut self, a: End, b: End) {
        self.above.entry(a.clone()).or_insert_with(|| a.clone());
        self.above.entry(b.clone()).or_insert_with(|| b.clone());
        let (of_a, of_b) = (self.root(&a), self.root(&b));
        // The way up stays short.
        self.above.insert(a, of_b.clone());
        self.above.insert(b, of_b.clone());
        self.above.insert(of_a, of_b);
    }
}

impl Flattener<'_> {
    pub(super) fn end(&mut self, path: &Path, scope: &str, loops: &Loops) -> Told<End> {
        let first = Path(path.0[..1].to_vec());
        let first = self.full(&first, scope, loops)?;
        let name = self.full(path, scope, loops)?;
        let is_outside = self.joints.contains(&first)
            || self.sizes.contains_key(&first) && self.joints.contains(&placed(&first, &[0]));
        Ok(End {
            name,
            is_inside: !is_outside,
        })
    }

    /// Rows of joints are connected place by place.
    pub(super) fn wire(&mut self, [a, b]: [End; 2]) -> Told<()> {
        let sizes = [&a, &b].map(|e| self.sizes.get(&e.name).cloned().unwrap_or_default());
        if sizes[0] != sizes[1] {
            return EquationError::model(format!("{} and {} are not alike", a.name, b.name));
        }
        let count: usize = sizes[0].iter().product();
        for n in 0..count {
            self.spend(1 + (a.name.len() + b.name.len()) / 64)?;
            let mut at = vec![0; sizes[0].len()];
            let mut rest = n;
            for (a, s) in at.iter_mut().zip(&sizes[0]).rev() {
                *a = rest % s;
                rest /= s;
            }
            let own = [&a, &b].map(|e| End {
                name: placed(&e.name, &at),
                is_inside: e.is_inside,
            });
            self.wires.push(own);
        }
        Ok(())
    }

    /// The numbers of a joint: what follows its name, and whether it goes
    /// through.
    fn members(&self, joint: &str) -> Vec<(String, bool)> {
        let own = |(name, e): (&String, &super::Entry)| {
            let rest = name.strip_prefix(joint)?;
            let is_own = rest.is_empty() || rest.starts_with('.');
            (is_own && !matches!(e.is, Is::Known)).then(|| (rest.to_owned(), e.is_flow))
        };
        // Names with the same beginning stand together.
        let all = self.entries.range(joint.to_owned()..);
        let all = all.take_while(|(name, _)| name.starts_with(joint));
        all.filter_map(own).collect()
    }

    pub(super) fn joined(&mut self) -> Told<()> {
        let mut sets = Sets::default();
        for [a, b] in std::mem::take(&mut self.wires) {
            let (of_a, of_b) = (self.members(&a.name), self.members(&b.name));
            self.spend(1 + of_a.len() + of_b.len())?;
            if of_a.is_empty() || of_a != of_b {
                return EquationError::model(format!(
                    "{} cannot be connected with {}: they are not joints of the same kind",
                    a.name, b.name
                ));
            }
            for (rest, _) in of_a {
                let end = |e: &End| End {
                    name: format!("{}{rest}", e.name),
                    is_inside: e.is_inside,
                };
                sets.join(end(&a), end(&b));
            }
        }
        // A joint nothing is connected to lets nothing through.
        for joint in std::mem::take(&mut self.joints) {
            for (rest, _) in self.members(&joint).into_iter().filter(|m| m.1) {
                let name = format!("{joint}{rest}");
                let end = End {
                    name,
                    is_inside: true,
                };
                sets.above.entry(end.clone()).or_insert(end);
            }
        }
        let mut all: BTreeMap<End, Vec<End>> = BTreeMap::new();
        for e in sets.above.keys() {
            all.entry(sets.root(e)).or_default().push(e.clone());
        }
        for own in all.values() {
            self.one_set(own)?;
        }
        Ok(())
    }

    fn one_set(&mut self, ends: &[End]) -> Told<()> {
        let Some(first) = ends.first() else {
            return Ok(());
        };
        let is_flow = |e: &End| self.entries.get(&e.name).is_some_and(|e| e.is_flow);
        let flows = ends.iter().filter(|e| is_flow(e)).count();
        if flows != 0 && flows != ends.len() {
            let name = &first.name;
            return EquationError::model(format!("what is connected at {name} is not alike"));
        }
        let called = format!("the connection at {}", first.name);
        let mut own: Vec<(E, bool)> = Vec::new();
        for e in ends {
            match self.entries.get(&e.name).map(|e| &e.is) {
                Some(Is::Value(i)) => own.push((value(*i), e.is_inside)),
                _ => {
                    let name = &e.name;
                    return EquationError::model(format!("{name} is no number a joint can have"));
                }
            }
        }
        if flows > 0 {
            let sum = |some: &[(E, bool)]| {
                some.iter()
                    .fold(number(0.0), |sum, (e, inside)| match inside {
                        true => plus(sum, e.clone()),
                        false => less(sum, e.clone()),
                    })
            };
            let sums: Vec<E> = own.chunks(100).map(sum).collect();
            let sum = together(&sums, &mut plus);
            self.out.equations.extend(sum.map(|e| (e, called)));
            return Ok(());
        }
        for (e, _) in &own[1..] {
            let same = less(own[0].0.clone(), e.clone());
            // The same number from both sides says nothing.
            if own[0].0 != *e {
                self.out.equations.push((same, called.clone()));
            }
        }
        Ok(())
    }
}
