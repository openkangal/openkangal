// SPDX-License-Identifier: AGPL-3.0-or-later
//! The written form of a laminate: `[45/-45/0_2/~90]s`.
//!
//! Angles are separated by `/`, the first lies on the tool. `±45` or `+-45` are
//! two layers, `_3` repeats an angle or a bracket, `s` mirrors the whole and
//! `~` before the last angle keeps it single there. `0:2` takes material 2 of
//! the list (counted from 1) instead of the preset one.
//!
//! A stack that has a name stands where an angle may: `[skin/0/skin]`, and
//! `skin@30` is turned by 30 degrees. A name is made of letters and digits and
//! begins with a letter.

use crate::error::CompositeError;
use crate::stack::{direction, Layer, Stack};
use serde::{Deserialize, Serialize};

/// More layers than anybody lays: a slip of the finger in a repeat.
const MOST: usize = 10_000;

/// A laminate with a name, that others are written with.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NamedStack {
    pub name: String,
    /// As it is written; it may name others.
    pub laminate: String,
}

/// Can a stack have this name in a written laminate?
pub fn is_name(text: &str) -> bool {
    text.starts_with(char::is_alphabetic) && text.chars().all(char::is_alphanumeric)
}

struct Reader<'a> {
    text: &'a [char],
    at: usize,
    material: usize,
    named: &'a [NamedStack],
    /// The names whose stacks are being read.
    open: &'a [&'a str],
}

impl Reader<'_> {
    fn error<T>(&self, why: &'static str) -> Result<T, CompositeError> {
        Err(CompositeError::Written { at: self.at, why })
    }

    fn peek(&mut self) -> Option<char> {
        while self.text.get(self.at).is_some_and(|c| c.is_whitespace()) {
            self.at += 1;
        }
        self.text.get(self.at).copied()
    }

    fn take(&mut self, c: char) -> bool {
        let there = self.peek() == Some(c);
        self.at += usize::from(there);
        there
    }

    fn number(&mut self) -> Result<f64, CompositeError> {
        self.peek();
        let from = self.at;
        while let Some(c) = self.text.get(self.at) {
            let sign = self.at == from && matches!(c, '+' | '-');
            if !(c.is_ascii_digit() || *c == '.' || sign) {
                break;
            }
            self.at += 1;
        }
        let word: String = self.text[from..self.at].iter().collect();
        word.parse().or_else(|_| {
            self.at = from;
            self.error("an angle is expected")
        })
    }

    fn count(&mut self) -> Result<usize, CompositeError> {
        match self.number()? {
            n if n >= 1.0 && n.fract() == 0.0 && n <= MOST as f64 => Ok(n as usize),
            _ => self.error("a whole number from 1 up is expected"),
        }
    }

    fn both_signs(&mut self) -> bool {
        if self.take('±') {
            return true;
        }
        let two = self.peek() == Some('+') && self.text.get(self.at + 1) == Some(&'-');
        self.at += 2 * usize::from(two);
        two
    }

    /// The layers of a named stack.
    fn stack(&mut self) -> Result<Vec<Layer>, CompositeError> {
        let from = self.at;
        while self.text.get(self.at).is_some_and(|c| c.is_alphanumeric()) {
            self.at += 1;
        }
        let name: String = self.text[from..self.at].iter().collect();
        let own = self.named.iter().find(|n| n.name == name);
        let own = own.ok_or_else(|| CompositeError::UnknownStack(name.clone()))?;
        if self.open.contains(&name.as_str()) {
            return Err(CompositeError::Ring(name));
        }
        let mut open = self.open.to_vec();
        open.push(&own.name);
        let mut stack = read(&own.laminate, self.material, self.named, &open)?;
        if self.take('@') {
            stack = stack.turned(self.number()?);
        }
        Ok(stack.layers)
    }

    /// One angle, a named stack or a bracket, with its repeat.
    fn item(&mut self) -> Result<Vec<Layer>, CompositeError> {
        let mut layers = if self.take('(') {
            let inner = self.list()?;
            if !self.take(')') {
                return self.error("the bracket is not closed");
            }
            inner
        } else if self.peek().is_some_and(char::is_alphabetic) {
            self.stack()?
        } else {
            let both = self.both_signs();
            let angle = self.number()?;
            let material = if self.take(':') {
                self.count()? - 1
            } else {
                self.material
            };
            let mut own = vec![Layer::new(material, angle)];
            if both {
                own.push(Layer::new(material, -angle));
            }
            own
        };
        if self.take('_') {
            let times = self.count()?;
            if times * layers.len() > MOST {
                return self.error("too many layers");
            }
            layers = layers.repeat(times);
        }
        Ok(layers)
    }

    fn list(&mut self) -> Result<Vec<Layer>, CompositeError> {
        let mut out = self.item()?;
        while self.take('/') {
            out.extend(self.item()?);
        }
        Ok(out)
    }
}

fn read(
    text: &str,
    material: usize,
    named: &[NamedStack],
    open: &[&str],
) -> Result<Stack, CompositeError> {
    let chars: Vec<char> = text.chars().collect();
    let mut r = Reader {
        text: &chars,
        at: 0,
        material,
        named,
        open,
    };
    let bracket = r.take('[');
    let mut out = Stack::default();
    let single = loop {
        let single = r.take('~');
        out.layers.extend(r.item()?);
        if single || !r.take('/') {
            break single;
        }
    };
    if bracket && !r.take(']') {
        return r.error(if single {
            "only the last angle can stay single"
        } else {
            "the bracket is not closed"
        });
    }
    if bracket && r.take('_') {
        out = out.repeated(r.count()?);
    }
    if r.take('s') || r.take('S') {
        out = out.mirrored(single);
    } else if single {
        return r.error("a single middle layer belongs to a mirrored laminate");
    }
    if r.peek().is_some() {
        return r.error("this does not belong to a laminate");
    }
    if out.layers.len() > MOST {
        return r.error("too many layers");
    }
    Ok(out)
}

impl Stack {
    /// Reads the written form. `material`: the preset one of the layers.
    pub fn read(text: &str, material: usize) -> Result<Stack, CompositeError> {
        Stack::read_with(text, material, &[])
    }

    /// The same where stacks with names may stand in the text.
    pub fn read_with(
        text: &str,
        material: usize,
        named: &[NamedStack],
    ) -> Result<Stack, CompositeError> {
        read(text, material, named, &[])
    }

    /// The written form; the shortest one of a symmetric laminate. Thicknesses
    /// of single layers are not in it. `material` as in [`Stack::read`].
    pub fn written(&self, material: usize) -> String {
        let n = self.layers.len();
        let symmetric = n > 1 && self.is_symmetric();
        let shown = if symmetric { n.div_ceil(2) } else { n };
        let middle = symmetric && n % 2 == 1;
        let word = |l: &Layer| {
            // To a hundredth of a degree, and no "-0".
            let a = (direction(l.angle) * 100.0).round() / 100.0 + 0.0;
            let mut word = format!("{a}");
            if l.material != material {
                word += &format!(":{}", l.material + 1);
            }
            word
        };
        let mut words: Vec<String> = Vec::new();
        let mut i = 0;
        let grouped = shown - usize::from(middle);
        while i < grouped {
            let same = |j: usize| self.layers[j].same(&self.layers[i]);
            let end = (i..grouped).find(|j| !same(*j)).unwrap_or(grouped);
            let own = word(&self.layers[i]);
            words.push(match end - i {
                1 => own,
                times => format!("{own}_{times}"),
            });
            i = end;
        }
        if middle {
            words.push(format!("~{}", word(&self.layers[grouped])));
        }
        format!("[{}]{}", words.join("/"), if symmetric { "s" } else { "" })
    }
}
