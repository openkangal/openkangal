// SPDX-License-Identifier: AGPL-3.0-or-later
//! The machine that carries a compiled script out. It runs in slices and
//! holds everything it needs between them, so a run can be stopped, shown
//! line by line, or wait for an answer without a thread of its own.

use crate::ast::BinaryOp;
use crate::builtins::{self, check_length};
use crate::code::{Op, Program};
use crate::error::ScriptError;
use crate::mutate;
use crate::operators;
use crate::value::{Object, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// What a function of the host answers.
pub enum Reply {
    Value(Value),
    /// Not yet (a question is open): the machine rests and asks again with
    /// the same values when it goes on.
    Wait,
}

/// What stands round a script: the functions beyond counting.
pub trait Host {
    /// Calls function `name`, one of those given to [`Program::compile`].
    /// The error is said at the line and ends the run.
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Reply, String>;

    /// Part `name` of object `of` (`feature.name`).
    fn part(&mut self, of: Object, name: &str) -> Result<Value, String>;

    /// Object `of` in a text.
    fn name(&self, of: Object) -> String;
}

/// Where a script is stopped whatever it does.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limits {
    /// Steps of the machine; large values count for more.
    pub work: u64,
    /// Values held at the same time.
    pub values: usize,
    /// Functions waiting for each other.
    pub calls: usize,
    /// Lines printed.
    pub lines: usize,
    /// Bytes printed, all lines together.
    pub printed: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            work: 50_000_000,
            values: 3_000_000,
            calls: 200,
            lines: 10_000,
            printed: 4_000_000,
        }
    }
}

/// How a slice of a run ended.
#[derive(Clone, Debug, PartialEq)]
pub enum State {
    /// The slice is used up; there is more to do.
    Running,
    /// Before the statement at this line (runs line by line only).
    Paused(u32),
    /// The host waits for an answer.
    Waiting,
    Done(Value),
    Failed(ScriptError),
}

struct Frame {
    /// The step to go on with after the call.
    back: usize,
    /// Where its variables begin.
    base: usize,
}

/// Steps a call of the host counts for.
const HOST_WORK: u64 = 100;
/// The longest message `fail` ends a run with, in characters.
const LONGEST_MESSAGE: usize = 2_000;
/// So many values made between two looks at how many are held.
const LOOK_EVERY: usize = 500_000;

pub struct Machine {
    program: Arc<Program>,
    limits: Limits,
    at: usize,
    stack: Vec<Value>,
    variables: Vec<Value>,
    frames: Vec<Frame>,
    work: u64,
    /// Values made since the last look.
    made: usize,
    /// Pause before every statement.
    by_line: bool,
    /// The pause before the statement at `at` was made already.
    paused: bool,
    ended: Option<State>,
    printed: Vec<(u32, String)>,
    printed_bytes: usize,
}

impl Machine {
    pub fn new(program: Arc<Program>, limits: Limits) -> Machine {
        let variables = vec![Value::Nil; program.slots];
        Machine {
            program,
            limits,
            at: 0,
            stack: Vec::new(),
            variables,
            frames: vec![Frame { back: 0, base: 0 }],
            work: 0,
            made: 0,
            by_line: false,
            paused: false,
            ended: None,
            printed: Vec::new(),
            printed_bytes: 0,
        }
    }

    /// After the script itself is done: makes function `name` the next to
    /// run, on `arguments`. False when there is no such function or the
    /// script did not come to its end.
    pub fn call(&mut self, name: &str, arguments: Vec<Value>) -> bool {
        let done = matches!(self.ended, Some(State::Done(_)));
        let found = self.program.functions.iter().position(|f| f.name == name);
        let Some(i) = found.filter(|_| done) else {
            return false;
        };
        if self.program.functions[i].parameters != arguments.len() {
            return false;
        }
        self.ended = None;
        self.stack = arguments;
        self.enter(i, 0);
        true
    }

    /// Pauses before every statement from now on, or no longer.
    pub fn set_by_line(&mut self, on: bool) {
        self.by_line = on;
    }

    /// The line it is at.
    pub fn line(&self) -> u32 {
        self.program.places.get(self.at).map_or(0, |p| p.line)
    }

    /// What `print` wrote, with the lines it stands on.
    pub fn printed(&self) -> &[(u32, String)] {
        &self.printed
    }

    /// The user stopped it: it ends as failed with `message`.
    pub fn stop(&mut self, message: &str) {
        if self.ended.is_none() {
            self.fail(message.to_owned());
        }
    }

    /// Goes on for at most `slice` steps.
    pub fn run(&mut self, host: &mut dyn Host, slice: u64) -> State {
        if let Some(state) = &self.ended {
            return state.clone();
        }
        let until = self.work.saturating_add(slice);
        let program = Arc::clone(&self.program);
        while self.work < until {
            if self.work >= self.limits.work {
                let message = "the script was stopped: it did too much work (an endless loop?)";
                return self.fail(message.into());
            }
            let Some(op) = program.ops.get(self.at).copied() else {
                return self.fail("the script has no end".into());
            };
            self.work += 1;
            match self.step(&program, op, host) {
                Ok(None) => {}
                Ok(Some(state)) => {
                    if matches!(state, State::Done(_)) {
                        self.ended = Some(state.clone());
                    }
                    return state;
                }
                Err(message) => return self.fail(message),
            }
        }
        State::Running
    }

    fn fail(&mut self, message: String) -> State {
        let pos = self.program.places.get(self.at).copied();
        let mut error = ScriptError::at(pos.unwrap_or_default(), message);
        // The words of the script's own `fail` stay as they are.
        let own_words = self.program.ops.get(self.at) == Some(&Op::Fail);
        if let Some(file) = self.program.file_of(self.at).filter(|_| !own_words) {
            error = error.in_file(file);
        }
        let state = State::Failed(error);
        self.ended = Some(state.clone());
        self.stack.clear();
        state
    }

    // ---- the stack ------------------------------------------------------------

    fn pop(&mut self) -> Value {
        self.stack.pop().unwrap_or_default()
    }

    /// The upper `count` values, the lowest of them first.
    fn take(&mut self, count: usize) -> Vec<Value> {
        let from = self.stack.len().saturating_sub(count);
        self.stack.split_off(from)
    }

    fn push(&mut self, value: Value) -> Result<(), String> {
        self.count(value.size())?;
        self.stack.push(value);
        Ok(())
    }

    /// `size` values more were made: now and then looks at how many are held.
    fn count(&mut self, size: usize) -> Result<(), String> {
        self.made = self.made.saturating_add(size);
        if self.made < LOOK_EVERY {
            return Ok(());
        }
        self.made = 0;
        let all = self.stack.iter().chain(&self.variables);
        let held = all.fold(0usize, |n, v| n.saturating_add(v.size()));
        self.work += (self.stack.len() + self.variables.len()) as u64 / 8;
        if held > self.limits.values {
            return Err("the script was stopped: it holds too many values".into());
        }
        Ok(())
    }

    fn base(&self) -> usize {
        self.frames.last().map_or(0, |f| f.base)
    }

    fn variable(&mut self, slot: u16) -> &mut Value {
        let at = self.base() + usize::from(slot);
        if at >= self.variables.len() {
            self.variables.resize(at + 1, Value::Nil);
        }
        &mut self.variables[at]
    }

    /// Enters function `i`, whose values are the upper ones of the stack.
    fn enter(&mut self, i: usize, back: usize) {
        let program = Arc::clone(&self.program);
        let f = &program.functions[i];
        let arguments = self.take(f.parameters);
        let base = self.variables.len();
        self.variables.extend(arguments);
        self.variables
            .resize(base + f.slots.max(f.parameters), Value::Nil);
        self.frames.push(Frame { back, base });
        self.at = f.start;
    }

    // ---- the steps ------------------------------------------------------------

    /// Carries out one step. A step that fails or waits leaves `at` where it
    /// is: the message names its place, a waiting call is made again.
    fn step(
        &mut self,
        program: &Program,
        op: Op,
        host: &mut dyn Host,
    ) -> Result<Option<State>, String> {
        let mut next = self.at + 1;
        match op {
            Op::Statement => {
                if self.by_line && !self.paused {
                    self.paused = true;
                    return Ok(Some(State::Paused(self.line())));
                }
                self.paused = false;
            }
            Op::Constant(i) => self.push(program.constants[i as usize].clone())?,
            Op::Nil => self.push(Value::Nil)?,
            Op::Bool(b) => self.push(Value::Bool(b))?,
            Op::Load(slot) => {
                let value = self.variable(slot).clone();
                self.push(value)?;
            }
            Op::LoadGlobal(slot) => {
                let value = self.variables.get(usize::from(slot)).cloned();
                self.push(value.unwrap_or_default())?;
            }
            Op::Store(slot) => {
                let value = self.pop();
                *self.variable(slot) = value;
            }
            Op::StorePart { slot, depth, op } => self.store_part(slot, depth, op)?,
            Op::Change {
                f,
                slot,
                depth,
                arguments,
            } => {
                let arguments = self.take(usize::from(arguments));
                let path = self.take(usize::from(depth));
                let mut cost = 0;
                let root = self.variable(slot);
                cost += root.size() as u64 / 1024;
                let mut own = 0;
                let made = mutate::with_part(root, &path, &mut cost, &mut |part| {
                    own += mutate::cost(f, part);
                    mutate::apply(f, part, &arguments)
                })?;
                self.work += cost + own;
                self.count(copied_values(cost) + arguments.iter().map(Value::size).sum::<usize>())?;
                self.push(made)?;
            }
            Op::List(count) => {
                let items = self.take(count as usize);
                self.push(Value::list(items)?)?;
            }
            Op::Map(i) => {
                let keys = &program.keys[i as usize];
                let values = self.take(keys.len());
                let entries: BTreeMap<_, _> = keys.iter().cloned().zip(values).collect();
                self.push(Value::map(entries)?)?;
            }
            Op::Join(count) => {
                let parts = self.take(count as usize);
                let text = self.join(&parts, host)?;
                self.push(text)?;
            }
            Op::Unary(op) => {
                let of = self.pop();
                self.push(operators::unary(op, &of)?)?;
            }
            Op::Binary(op) => {
                let (b, a) = (self.pop(), self.pop());
                let made = self.binary(op, a, b, host)?;
                self.push(made)?;
            }
            Op::Range { with_last } => {
                let (to, from) = (self.pop(), self.pop());
                self.push(operators::range(&from, &to, with_last)?)?;
            }
            Op::Index => {
                let (index, of) = (self.pop(), self.pop());
                let made = match (&of, &index) {
                    (Value::Object(o), Value::Text(name)) => host.part(*o, name)?,
                    _ => {
                        if let Value::Text(t) = &of {
                            self.work += t.len() as u64 / 64;
                        }
                        operators::index(&of, &index)?
                    }
                };
                self.push(made)?;
            }
            Op::Jump(to) => next = to as usize,
            Op::JumpIfNot(to) => {
                if !truth(&self.pop())? {
                    next = to as usize;
                }
            }
            Op::And(to) | Op::Or(to) => {
                let settles = matches!(op, Op::Or(_));
                let value = truth(self.stack.last().unwrap_or(&Value::Nil))?;
                if value == settles {
                    next = to as usize;
                } else {
                    self.pop();
                }
            }
            Op::NeedBool => {
                truth(self.stack.last().unwrap_or(&Value::Nil))?;
            }
            Op::NextItem { slot, item, end } => {
                let count = self.variable(slot + 1).as_whole().unwrap_or(0);
                // The keys of a map are walked to from its first.
                if matches!(self.variable(slot), Value::Map(_)) {
                    self.work += count as u64 / 16;
                }
                let found = operators::item(self.variable(slot), count as usize)?;
                match found {
                    Some(value) => {
                        *self.variable(slot + 1) = Value::Number((count + 1) as f64);
                        *self.variable(item) = value;
                    }
                    None => next = end as usize,
                }
            }
            Op::Call { function } => {
                if self.frames.len() > self.limits.calls {
                    return Err("functions call each other without end".into());
                }
                self.enter(usize::from(function), next);
                return Ok(None);
            }
            Op::Builtin { f, arguments } => {
                let arguments = self.take(usize::from(arguments));
                let size: usize = arguments.iter().map(Value::size).sum();
                self.work += size as u64 / 8;
                let name = |o: Object| host.name(o);
                let made = builtins::call(f, &arguments, &name)?;
                self.push(made)?;
            }
            Op::Host { name, arguments } => {
                self.work += HOST_WORK;
                let from = self.stack.len().saturating_sub(usize::from(arguments));
                match host.call(&program.names[name as usize], &self.stack[from..])? {
                    Reply::Wait => return Ok(Some(State::Waiting)),
                    Reply::Value(value) => {
                        self.stack.truncate(from);
                        self.push(value)?;
                    }
                }
            }
            Op::Print => {
                let value = self.pop();
                self.work += value.size() as u64 / 4;
                if self.printed.len() >= self.limits.lines {
                    return Err("the script was stopped: it prints too many lines".into());
                }
                let text = value.try_written(&|o| host.name(o))?;
                self.printed_bytes = self.printed_bytes.saturating_add(text.len());
                if self.printed_bytes > self.limits.printed {
                    return Err("the script was stopped: it prints too much".into());
                }
                let line = self.line();
                self.printed.push((line, text));
                self.push(Value::Nil)?;
            }
            Op::Fail => {
                let value = self.pop();
                let text = value.written(&|o| host.name(o));
                return Err(text.chars().take(LONGEST_MESSAGE).collect());
            }
            Op::Pop => {
                self.pop();
            }
            Op::Return => {
                let value = self.pop();
                if self.frames.len() <= 1 {
                    return Ok(Some(State::Done(value)));
                }
                if let Some(frame) = self.frames.pop() {
                    self.variables.truncate(frame.base);
                    // Called by the host after the script's end.
                    if self.frames.len() == 1 && frame.back == 0 {
                        return Ok(Some(State::Done(value)));
                    }
                    next = frame.back;
                }
                self.push(value)?;
            }
        }
        self.at = next;
        Ok(None)
    }

    fn store_part(&mut self, slot: u16, depth: u8, op: Option<BinaryOp>) -> Result<(), String> {
        let value = self.pop();
        let path = self.take(usize::from(depth));
        self.count(value.size())?;
        let mut cost = 0;
        if let Some((last, path)) = path.split_last() {
            let root = self.variable(slot);
            mutate::with_part(root, path, &mut cost, &mut |part| {
                mutate::set(part, last, op, &value)
            })?;
        }
        self.work += cost;
        self.count(copied_values(cost))
    }

    fn binary(
        &mut self,
        op: BinaryOp,
        a: Value,
        b: Value,
        host: &dyn Host,
    ) -> Result<Value, String> {
        self.work += (a.size() + b.size()) as u64 / 16;
        let text = matches!(a, Value::Text(_)) || matches!(b, Value::Text(_));
        if op == BinaryOp::Add && text {
            return self.join(&[a, b], host);
        }
        operators::binary(op, &a, &b)
    }

    fn join(&mut self, parts: &[Value], host: &dyn Host) -> Result<Value, String> {
        let mut out = String::new();
        for part in parts {
            self.work += part.size() as u64 / 4;
            out.push_str(&part.try_written(&|o| host.name(o))?);
            check_length(out.len())?;
        }
        Ok(Value::text(out))
    }
}

/// About how many values were copied for `cost` ([`mutate::with_part`]).
fn copied_values(cost: u64) -> usize {
    usize::try_from(cost).unwrap_or(usize::MAX / 8) * 4
}

fn truth(value: &Value) -> Result<bool, String> {
    value
        .as_bool()
        .ok_or_else(|| format!("a condition is true or false, here is {}", value.kind()))
}
