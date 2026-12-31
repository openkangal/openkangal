// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rule of the path mapper (docs/design/artisan-core.md §17): from the
//! form of a path, `{a;b}(i)`, to a new one, `{b;a + 1}(i)`. Names stand
//! for indices; the places of the new path are whole-number expressions.

use crate::tree::{Path, Tree};
use crate::value::Value;
use std::collections::BTreeMap;

/// The deepest nesting of brackets in an expression.
const MAX_DEPTH: usize = 32;
/// The longest expression, in characters: `a + b + c` lies in itself as deep as it is
/// long, and a file of a graph may hold one of millions.
const LONGEST: usize = 1000;

#[derive(Clone, Debug, PartialEq)]
enum Expr {
    Number(i64),
    /// A name, by its place among those of the old form.
    Name(usize),
    Binary(char, Box<Expr>, Box<Expr>),
}

impl Expr {
    fn eval(&self, names: &[i64]) -> Result<i64, String> {
        Ok(match self {
            Expr::Number(n) => *n,
            Expr::Name(k) => names[*k],
            Expr::Binary(op, a, b) => {
                let (a, b) = (a.eval(names)?, b.eval(names)?);
                let r = match op {
                    '+' => a.checked_add(b),
                    '-' => a.checked_sub(b),
                    '*' => a.checked_mul(b),
                    '/' => a.checked_div_euclid(b),
                    _ => a.checked_rem_euclid(b),
                };
                r.ok_or_else(|| format!("{a} {op} {b} has no value"))?
            }
        })
    }
}

/// A parsed rule.
#[derive(Clone, Debug, PartialEq)]
pub struct Rule {
    /// How many indices the old paths have.
    depth: usize,
    path: Vec<Expr>,
    /// What the items of a new branch are ordered by.
    order: Option<Expr>,
}

/// `{x;y}(i)` taken apart: the texts in the braces, and in the brackets.
fn parts(text: &str) -> Result<(Vec<&str>, Option<&str>), String> {
    let bad = || format!("'{text}' is not of the form {{a;b}}(i)");
    let rest = text.trim().strip_prefix('{').ok_or_else(bad)?;
    let (inside, rest) = rest.split_once('}').ok_or_else(bad)?;
    let path = inside.split(';').map(str::trim).collect();
    let rest = rest.trim();
    if rest.is_empty() {
        return Ok((path, None));
    }
    let index = rest.strip_prefix('(').and_then(|r| r.strip_suffix(')'));
    Ok((path, Some(index.ok_or_else(bad)?.trim())))
}

impl Rule {
    pub fn parse(from: &str, to: &str) -> Result<Rule, String> {
        let (path, index) = parts(from)?;
        let depth = path.len();
        let mut names = BTreeMap::new();
        for (k, n) in path.into_iter().chain(index).enumerate() {
            let word = n.starts_with(|c: char| c.is_ascii_alphabetic())
                && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
            if !word || names.insert(n, k).is_some() {
                return Err(format!("'{n}' in {from} is not a name used once"));
            }
        }
        let (path, order) = parts(to)?;
        let read = |t: &str| Reader::new(t, &names).whole();
        Ok(Rule {
            depth,
            path: path.into_iter().map(read).collect::<Result<_, _>>()?,
            order: order.map(read).transpose()?,
        })
    }

    /// The tree with every item at its new place, and how many items were
    /// left out because their path has another depth.
    pub fn apply(&self, t: &Tree) -> Result<(Tree, usize), String> {
        let mut missed = 0;
        let mut out: BTreeMap<Path, Vec<(i64, Value)>> = BTreeMap::new();
        for (p, values) in t.branches() {
            if p.0.len() != self.depth {
                missed += values.len();
                continue;
            }
            let mut names: Vec<i64> = p.0.iter().map(|k| i64::from(*k)).collect();
            names.push(0);
            for (i, v) in values.iter().enumerate() {
                names[self.depth] = i as i64;
                let path = self.path.iter().map(|e| {
                    let k = e.eval(&names)?;
                    u32::try_from(k).map_err(|_| format!("a path cannot hold the index {k}"))
                });
                let path = Path(path.collect::<Result<_, _>>()?);
                let order = self.order.as_ref().map_or(Ok(0), |e| e.eval(&names))?;
                out.entry(path).or_default().push((order, v.clone()));
            }
        }
        let mut new = Tree::new();
        for (path, mut items) in out {
            // Stable: items of the same order stay as they came.
            items.sort_by_key(|(order, _)| *order);
            new.append(path, items.into_iter().map(|(_, v)| v));
        }
        Ok((new, missed))
    }
}

/// Reads one expression: sums of products of names, numbers and brackets.
struct Reader<'a> {
    text: &'a str,
    at: usize,
    depth: usize,
    names: &'a BTreeMap<&'a str, usize>,
}

impl<'a> Reader<'a> {
    fn new(text: &'a str, names: &'a BTreeMap<&'a str, usize>) -> Self {
        Reader {
            text,
            at: 0,
            depth: 0,
            names,
        }
    }

    fn next(&mut self) -> Option<char> {
        let rest = &self.text[self.at..];
        self.at += rest.len() - rest.trim_start().len();
        self.text[self.at..].chars().next()
    }

    fn whole(mut self) -> Result<Expr, String> {
        if self.text.len() > LONGEST {
            return Err(format!("an expression is longer than {LONGEST} characters"));
        }
        let e = self.sum()?;
        match self.next() {
            None => Ok(e),
            Some(c) => Err(format!("'{c}' is not expected in '{}'", self.text)),
        }
    }

    fn sum(&mut self) -> Result<Expr, String> {
        self.chain(&['+', '-'], Self::product)
    }

    fn product(&mut self) -> Result<Expr, String> {
        self.chain(&['*', '/', '%'], Self::atom)
    }

    fn chain(
        &mut self,
        ops: &[char],
        part: fn(&mut Self) -> Result<Expr, String>,
    ) -> Result<Expr, String> {
        let mut e = part(self)?;
        while let Some(op) = self.next().filter(|c| ops.contains(c)) {
            self.at += 1;
            e = Expr::Binary(op, Box::new(e), Box::new(part(self)?));
        }
        Ok(e)
    }

    fn atom(&mut self) -> Result<Expr, String> {
        let bad = |t: &str| format!("a name or a whole number is missing in '{t}'");
        let c = self.next().ok_or_else(|| bad(self.text))?;
        if c == '(' {
            self.depth += 1;
            if self.depth > MAX_DEPTH {
                return Err("the brackets are nested too deep".into());
            }
            self.at += 1;
            let e = self.sum()?;
            if self.next() != Some(')') {
                return Err(format!("a ) is missing in '{}'", self.text));
            }
            self.at += 1;
            self.depth -= 1;
            return Ok(e);
        }
        let rest = &self.text[self.at..];
        let word = |c: char| c.is_ascii_alphanumeric() || c == '_';
        let word = &rest[..rest.find(|c| !word(c)).unwrap_or(rest.len())];
        if word.is_empty() {
            return Err(bad(self.text));
        }
        self.at += word.len();
        if let Ok(n) = word.parse() {
            return Ok(Expr::Number(n));
        }
        let name = self.names.get(word);
        name.map(|k| Expr::Name(*k))
            .ok_or_else(|| format!("'{word}' is not a name of the old path"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tree(branches: &[(&[u32], &[i64])]) -> Tree {
        let mut t = Tree::new();
        for (p, v) in branches {
            t.append(Path::new(p), v.iter().map(|i| Value::Integer(*i)));
        }
        t
    }

    #[test]
    fn a_rule_works_out_paths_and_order() {
        let t = tree(&[(&[0], &[1, 2, 3, 4, 5])]);
        // Every second item together.
        let (out, missed) = Rule::parse("{a}(i)", "{i % 2}(i)")
            .unwrap()
            .apply(&t)
            .unwrap();
        assert_eq!(out, tree(&[(&[0], &[1, 3, 5]), (&[1], &[2, 4])]));
        assert_eq!(missed, 0);
        // Chunks of two, each turned round.
        let (out, _) = Rule::parse("{a}(i)", "{a; i / 2}(0 - i)")
            .unwrap()
            .apply(&t)
            .unwrap();
        assert_eq!(
            out,
            tree(&[(&[0, 0], &[2, 1]), (&[0, 1], &[4, 3]), (&[0, 2], &[5])])
        );
    }

    #[test]
    fn an_endless_rule_is_refused() {
        let long = |n: usize| format!("{{{}}}", vec!["a"; n].join("+"));
        assert!(Rule::parse("{a}", &long(400)).is_ok());
        let e = Rule::parse("{a}", &long(500_000)).unwrap_err();
        assert!(e.contains("longer"), "{e}");
    }

    #[test]
    fn a_path_of_another_depth_is_counted_and_bad_rules_say_why() {
        let t = tree(&[(&[0, 1], &[1, 2]), (&[3], &[4])]);
        let (out, missed) = Rule::parse("{a}(i)", "{a}").unwrap().apply(&t).unwrap();
        assert_eq!((out, missed), (tree(&[(&[3], &[4])]), 2));
        for (from, to, why) in [
            ("a;b", "{a}", "form"),
            ("{a;a}", "{a}", "once"),
            ("{a}", "{b}", "not a name"),
            ("{a}", "{a +}", "missing"),
            ("{a}", "{(a}", ")"),
        ] {
            let e = Rule::parse(from, to).unwrap_err();
            assert!(e.contains(why), "{from} {to}: {e}");
        }
        let e = Rule::parse("{a}", "{a - 9}")
            .unwrap()
            .apply(&t)
            .unwrap_err();
        assert!(e.contains("-6"), "{e}");
        let e = Rule::parse("{a}", "{1 / 0}")
            .unwrap()
            .apply(&t)
            .unwrap_err();
        assert!(e.contains("no value"), "{e}");
    }
}
