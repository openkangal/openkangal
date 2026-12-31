// SPDX-License-Identifier: AGPL-3.0-or-later
//! A compiled script: a flat list of small steps, so that the machine can
//! stop between any two of them and go on later.

use crate::ast::{BinaryOp, UnaryOp};
use crate::error::{Pos, ScriptError};
use crate::value::Value;
use std::collections::BTreeSet;
use std::sync::Arc;

/// One step of the machine. It works on a stack of values and on the
/// variables of the running function, which are numbered.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Op {
    Constant(u32),
    Nil,
    Bool(bool),
    Load(u16),
    /// A constant of the script, seen from a function.
    LoadGlobal(u16),
    Store(u16),
    /// Gives the part of variable `slot` that the `depth` indexes on the
    /// stack lead to the value above them.
    StorePart {
        slot: u16,
        depth: u8,
        op: Option<BinaryOp>,
    },
    /// Calls changing function `f` on a part of variable `slot`: on the
    /// stack stand the indexes, then the arguments.
    Change {
        f: u16,
        slot: u16,
        depth: u8,
        arguments: u8,
    },
    List(u32),
    /// The keys are `Program::keys`.
    Map(u32),
    /// Writes so many values as one text.
    Join(u32),
    Unary(UnaryOp),
    Binary(BinaryOp),
    Range {
        with_last: bool,
    },
    Index,
    Jump(u32),
    JumpIfNot(u32),
    /// Jumps and keeps the value when it settles `&&` (`||`).
    And(u32),
    Or(u32),
    NeedBool,
    /// Puts the next item of the list in `slot` into variable `item`; the
    /// count stands in the slot after it. Jumps to `end` after the last.
    NextItem {
        slot: u16,
        item: u16,
        end: u32,
    },
    Call {
        function: u16,
    },
    /// Function `f` of `builtins.rs`.
    Builtin {
        f: u16,
        arguments: u8,
    },
    /// The function `Program::names[name]` of the host.
    Host {
        name: u32,
        arguments: u8,
    },
    Print,
    Fail,
    Pop,
    Return,
    /// A statement begins.
    Statement,
}

/// A function of the script.
#[derive(Clone, Debug)]
pub(crate) struct FunctionCode {
    pub name: String,
    pub parameters: usize,
    pub start: usize,
    /// How many variables it has at the same time.
    pub slots: usize,
}

/// A script ready to run.
#[derive(Clone, Debug, Default)]
pub struct Program {
    pub(crate) ops: Vec<Op>,
    /// Where each step stands in the text.
    pub(crate) places: Vec<Pos>,
    pub(crate) constants: Vec<Value>,
    pub(crate) keys: Vec<Vec<Arc<str>>>,
    pub(crate) names: Vec<String>,
    pub(crate) functions: Vec<FunctionCode>,
    pub(crate) slots: usize,
    /// From which step on the steps are of which shared file; those before
    /// the first are the script's own.
    pub(crate) files: Vec<(usize, String)>,
}

/// The longest text of a script, in bytes.
const LONGEST: usize = 1_000_000;

impl Program {
    /// Compiles `text`; `host` are the functions the host has. A name that
    /// is no variable and no function is an error here, not while running.
    pub fn compile(text: &str, host: &[&str]) -> Result<Program, ScriptError> {
        Program::compile_with(text, &[], host)
    }

    /// [`Self::compile`] of a script that may call the functions of the
    /// files `shared` (name and text). A file holds functions only; those
    /// that are not called are read, but not looked at further.
    pub fn compile_with(
        text: &str,
        shared: &[(&str, &str)],
        host: &[&str],
    ) -> Result<Program, ScriptError> {
        let read = |text: &str| {
            if text.len() > LONGEST {
                let message = format!("the script is longer than {LONGEST} bytes");
                return Err(ScriptError::at(Default::default(), message));
            }
            crate::parse::parse(text)
        };
        let script = read(text)?;
        let mut files = Vec::new();
        for (name, text) in shared {
            files.push((*name, read(text).map_err(|e| e.in_file(name))?));
        }
        crate::compile::compile(&script, &files, host)
    }

    /// The shared file step `at` is of; `None`: the script itself.
    pub(crate) fn file_of(&self, at: usize) -> Option<&str> {
        let before = self.files.iter().take_while(|(start, _)| *start <= at);
        before.last().map(|(_, file)| file.as_str())
    }

    /// The names of its functions, with the number of their parameters.
    pub fn functions(&self) -> impl Iterator<Item = (&str, usize)> {
        self.functions
            .iter()
            .map(|f| (f.name.as_str(), f.parameters))
    }

    /// The functions of the host it calls.
    pub fn host_calls(&self) -> impl Iterator<Item = &str> {
        self.names.iter().map(String::as_str)
    }

    /// The calls of host function `name` whose values all stand in the text
    /// as numbers, texts, true or false: their lines and values. What a
    /// macro will ask for can be shown before it runs.
    pub fn plain_calls(&self, name: &str) -> Vec<(u32, Vec<Value>)> {
        let mut out = Vec::new();
        for (i, op) in self.ops.iter().enumerate() {
            let Op::Host { name: n, arguments } = op else {
                continue;
            };
            if self.names[*n as usize] != name {
                continue;
            }
            let from = i.saturating_sub(usize::from(*arguments));
            let values: Option<Vec<Value>> = self.ops[from..i]
                .iter()
                .map(|op| match op {
                    Op::Constant(c) => Some(self.constants[*c as usize].clone()),
                    Op::Bool(b) => Some(Value::Bool(*b)),
                    _ => None,
                })
                .collect();
            if let Some(values) = values.filter(|v| v.len() == usize::from(*arguments)) {
                out.push((self.places[i].line, values));
            }
        }
        out
    }

    /// The lines a statement begins on: where a run can pause.
    pub fn lines(&self) -> BTreeSet<u32> {
        let own = self.files.first().map_or(self.ops.len(), |f| f.0);
        self.ops[..own]
            .iter()
            .zip(&self.places)
            .filter(|(op, _)| **op == Op::Statement)
            .map(|(_, pos)| pos.line)
            .collect()
    }
}
