// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rules and checks as data (docs/design/design-table.md §6). A rule is
//! statements `name = formula` and `if condition { .. } else { .. }`; a
//! check is a condition that must hold, with what to say when it does not.
//! Both are stored as text with references by id, like a formula.

use super::condition::{self, comparison, is_stored_ref, top_level, Cond};
use super::expr::{self, Expr, FormulaError, ValOf};
use super::{ParamId, ParamRef};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// How deep `if` blocks may nest.
const MAX_NESTING: usize = 16;

/// A rule (the Rule feature): conditions that set parameters.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rule {
    pub id: ParamId,
    pub name: String,
    /// The statements in their stored form (references by id).
    pub body: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deactivated: bool,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// How a violated check speaks up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum CheckKind {
    /// Only the tree shows it.
    Silent,
    /// A note.
    Information,
    #[default]
    Warning,
}

impl CheckKind {
    pub const ALL: [CheckKind; 3] = [
        CheckKind::Silent,
        CheckKind::Information,
        CheckKind::Warning,
    ];
}

/// A check (the Check feature): a condition that should hold.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Check {
    pub id: ParamId,
    pub name: String,
    #[serde(default)]
    pub kind: CheckKind,
    /// The condition in its stored form.
    pub condition: String,
    /// What is said when it does not hold.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub message: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deactivated: bool,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// One statement of a rule.
#[derive(Clone, Debug, PartialEq)]
pub enum Stmt {
    Set(ParamRef, Expr),
    /// `if` and `else if` branches, then the `else` block.
    If(Vec<(Cond, Vec<Stmt>)>, Vec<Stmt>),
}

/// Why a rule cannot be read.
pub type RuleError = FormulaError;

struct Reader<'a> {
    text: &'a str,
    at: usize,
    resolve: &'a dyn Fn(&str) -> Option<ParamRef>,
}

impl Reader<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn skip(&mut self) {
        let r = self.rest();
        let n = r.len()
            - r.trim_start_matches(|c: char| c.is_whitespace() || c == ';')
                .len();
        self.at += n;
    }

    fn word(&mut self, word: &str) -> bool {
        self.skip();
        let r = self.rest();
        let found = r
            .get(..word.len())
            .is_some_and(|w| w.eq_ignore_ascii_case(word))
            && !r[word.len()..]
                .chars()
                .next()
                .is_some_and(|c| c.is_alphanumeric() || matches!(c, '_' | '.' | '\\'));
        if found {
            self.at += word.len();
        }
        found
    }

    fn expected(&self, what: &'static str) -> FormulaError {
        FormulaError::Expected {
            at: self.text[..self.at].chars().count(),
            what,
        }
    }

    /// The text up to the block's `{` (a stored reference is no block).
    fn condition(&mut self) -> Result<Cond, FormulaError> {
        let r = self.rest();
        let end = top_level(r)
            .into_iter()
            .find(|&(i, c)| c == '{' && !is_stored_ref(&r[i..]))
            .map(|p| p.0)
            .ok_or_else(|| self.expected("fx_block"))?;
        let cond = condition::parse(&r[..end], self.resolve)?;
        self.at += end;
        Ok(cond)
    }

    fn block(&mut self, depth: usize) -> Result<Vec<Stmt>, FormulaError> {
        self.skip();
        if !self.rest().starts_with('{') {
            return Err(self.expected("fx_block"));
        }
        self.at += 1;
        let out = self.statements(depth + 1)?;
        self.skip();
        if !self.rest().starts_with('}') {
            return Err(self.expected("fx_block_end"));
        }
        self.at += 1;
        Ok(out)
    }

    fn statements(&mut self, depth: usize) -> Result<Vec<Stmt>, FormulaError> {
        if depth > MAX_NESTING {
            return Err(FormulaError::TooDeep);
        }
        let mut out = Vec::new();
        loop {
            self.skip();
            if self.rest().is_empty() || self.rest().starts_with('}') {
                return Ok(out);
            }
            if self.word("if") {
                let mut branches = vec![(self.condition()?, self.block(depth)?)];
                let mut otherwise = Vec::new();
                loop {
                    if !self.word("else") {
                        break;
                    }
                    if self.word("if") {
                        branches.push((self.condition()?, self.block(depth)?));
                    } else {
                        otherwise = self.block(depth)?;
                        break;
                    }
                }
                out.push(Stmt::If(branches, otherwise));
            } else {
                out.push(self.set()?);
            }
        }
    }

    /// `name = formula`, up to the end of the line, a `;` or a `}`.
    fn set(&mut self) -> Result<Stmt, FormulaError> {
        let r = self.rest();
        let end = top_level(r)
            .into_iter()
            .find(|&(i, c)| matches!(c, '\n' | ';') || (c == '}' && !is_stored_ref(&r[i..])))
            .map_or(r.len(), |p| p.0);
        let line = &r[..end];
        let equals = top_level(line)
            .into_iter()
            .find(|&(i, c)| c == '=' && comparison(line).is_none_or(|p| p.0 != i))
            .map(|p| p.0)
            .ok_or_else(|| self.expected("fx_assignment"))?;
        let name = line[..equals].trim();
        let target = stored_target(name)
            .or_else(|| (self.resolve)(name.trim_matches('`')))
            .ok_or_else(|| FormulaError::UnknownName(name.to_owned()))?;
        let value = expr::parse(&line[equals + 1..], self.resolve)?;
        self.at += end;
        Ok(Stmt::Set(target, value))
    }
}

/// The parameter of a stored reference written as a statement's target.
fn stored_target(name: &str) -> Option<ParamRef> {
    if !is_stored_ref(name) {
        return None;
    }
    match expr::parse(name, &|_| None) {
        Ok(Expr::Ref(r)) => Some(r),
        _ => None,
    }
}

/// Parses a rule's statements; names are looked up with `resolve`.
pub fn parse(
    text: &str,
    resolve: &dyn Fn(&str) -> Option<ParamRef>,
) -> Result<Vec<Stmt>, FormulaError> {
    if text.len() > expr::MAX_LENGTH {
        return Err(FormulaError::TooLong);
    }
    let mut r = Reader {
        text,
        at: 0,
        resolve,
    };
    let out = r.statements(0)?;
    if !r.rest().is_empty() {
        return Err(r.expected("fx_operator"));
    }
    if out.is_empty() {
        return Err(FormulaError::Empty);
    }
    Ok(out)
}

/// The rule as text, one statement a line, parameters written by `name`.
pub fn print(statements: &[Stmt], name: &dyn Fn(&ParamRef) -> String) -> String {
    let mut out = String::new();
    print_into(&mut out, statements, name, 0);
    out.trim_end().to_owned()
}

fn print_into(
    out: &mut String,
    statements: &[Stmt],
    name: &dyn Fn(&ParamRef) -> String,
    depth: usize,
) {
    let pad = "  ".repeat(depth);
    for s in statements {
        match s {
            Stmt::Set(t, e) => {
                out.push_str(&format!("{pad}{} = {}\n", name(t), e.print(name)));
            }
            Stmt::If(branches, otherwise) => {
                for (i, (cond, body)) in branches.iter().enumerate() {
                    let head = if i == 0 { "if" } else { "} else if" };
                    out.push_str(&format!("{pad}{head} {} {{\n", cond.print(name)));
                    print_into(out, body, name, depth + 1);
                }
                if !otherwise.is_empty() {
                    out.push_str(&format!("{pad}}} else {{\n"));
                    print_into(out, otherwise, name, depth + 1);
                }
                out.push_str(&format!("{pad}}}\n"));
            }
        }
    }
}

/// The parameters the statements can set, in order of appearance.
pub fn targets(statements: &[Stmt]) -> Vec<ParamRef> {
    let mut out = Vec::new();
    walk_targets(statements, &mut out);
    out
}

fn walk_targets(statements: &[Stmt], out: &mut Vec<ParamRef>) {
    for s in statements {
        match s {
            Stmt::Set(t, _) => {
                if !out.contains(t) {
                    out.push(t.clone());
                }
            }
            Stmt::If(branches, otherwise) => {
                branches.iter().for_each(|b| walk_targets(&b.1, out));
                walk_targets(otherwise, out);
            }
        }
    }
}

/// What the value of `target` depends on: the formulas assigned to it and
/// the conditions that choose between them.
pub fn reads(statements: &[Stmt], target: &ParamRef) -> Vec<ParamRef> {
    let mut out = Vec::new();
    for s in statements {
        match s {
            Stmt::Set(t, e) if t == target => out.extend(e.refs()),
            Stmt::Set(..) => {}
            Stmt::If(branches, otherwise) => {
                if !targets(std::slice::from_ref(s)).contains(target) {
                    continue;
                }
                for (cond, body) in branches {
                    out.extend(cond.refs());
                    out.extend(reads(body, target));
                }
                out.extend(reads(otherwise, target));
            }
        }
    }
    let mut unique = Vec::new();
    for r in out {
        if !unique.contains(&r) {
            unique.push(r);
        }
    }
    unique
}

/// All the statements read, in conditions and formulas.
pub fn all_refs(statements: &[Stmt]) -> Vec<ParamRef> {
    let mut out = Vec::new();
    walk_refs(statements, &mut out);
    out
}

fn walk_refs(statements: &[Stmt], out: &mut Vec<ParamRef>) {
    for s in statements {
        match s {
            Stmt::Set(_, e) => e.collect_refs(out),
            Stmt::If(branches, otherwise) => {
                for (cond, body) in branches {
                    cond.collect_refs(out);
                    walk_refs(body, out);
                }
                walk_refs(otherwise, out);
            }
        }
    }
}

/// The statements with `f` of every reference they read in its place; what
/// they set stays.
pub fn with_refs(statements: &[Stmt], f: &dyn Fn(&ParamRef) -> Expr) -> Vec<Stmt> {
    let of = |s: &Stmt| match s {
        Stmt::Set(t, e) => Stmt::Set(t.clone(), e.with_refs(f)),
        Stmt::If(branches, otherwise) => {
            let branches = branches.iter();
            Stmt::If(
                branches
                    .map(|(cond, body)| (cond.with_refs(f), with_refs(body, f)))
                    .collect(),
                with_refs(otherwise, f),
            )
        }
    };
    statements.iter().map(of).collect()
}

/// The formula the rule assigns to `target` now (the last one on the path
/// taken); `None` when this path does not set it.
pub fn assignment<'a>(
    statements: &'a [Stmt],
    target: &ParamRef,
    value: ValOf<'_>,
) -> Result<Option<&'a Expr>, FormulaError> {
    let mut found = None;
    for s in statements {
        match s {
            Stmt::Set(t, e) if t == target => found = Some(e),
            Stmt::Set(..) => {}
            Stmt::If(branches, otherwise) => {
                if !targets(std::slice::from_ref(s)).contains(target) {
                    continue;
                }
                let mut body = otherwise;
                for (cond, b) in branches {
                    if cond.eval_any(value)? {
                        body = b;
                        break;
                    }
                }
                found = assignment(body, target, value)?.or(found);
            }
        }
    }
    Ok(found)
}
