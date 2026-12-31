// SPDX-License-Identifier: AGPL-3.0-or-later
//! From the tree to steps of the machine. Every name is looked up here.

use crate::ast::{Block, Expr, ExprKind, Function, Script, Stmt, StmtKind};
use crate::builtins;
use crate::code::{FunctionCode, Op, Program};
use crate::error::{Pos, ScriptError};
use crate::value::Value;
use std::sync::Arc;

pub(crate) type Compiled = Result<(), ScriptError>;

/// The most variables a function may have at the same time.
const MAX_SLOTS: usize = 500;
const MAX_ARGUMENTS: usize = 32;

/// Functions the compiler itself knows: they need the machine.
pub(crate) const SPECIAL: [&str; 3] = ["print", "to_string", "fail"];

#[derive(Clone, Debug)]
pub(crate) struct Variable {
    pub name: String,
    pub slot: u16,
    pub constant: bool,
}

/// The jumps out of a loop that wait for their goal.
#[derive(Default)]
struct Loop {
    breaks: Vec<usize>,
    continues: Vec<usize>,
}

pub(crate) struct Compiler<'a> {
    host: &'a [&'a str],
    pub out: Program,
    /// The blocks round this place with their variables, the inner one last.
    scopes: Vec<Vec<Variable>>,
    /// The constants of the script, for its functions.
    pub globals: Vec<Variable>,
    next_slot: usize,
    most_slots: usize,
    loops: Vec<Loop>,
    /// The functions called so far, by number.
    pub called: Vec<usize>,
}

/// `shared` are files of functions the script may call, each with its name.
pub(crate) fn compile(
    script: &Script,
    shared: &[(&str, Script)],
    host: &[&str],
) -> Result<Program, ScriptError> {
    let mut c = Compiler {
        called: Vec::new(),
        host,
        out: Program::default(),
        scopes: vec![Vec::new()],
        globals: Vec::new(),
        next_slot: 0,
        most_slots: 0,
        loops: Vec::new(),
    };
    for f in &script.functions {
        c.declare(f)?;
    }
    for (file, script) in shared {
        if let Some(stmt) = script.body.first() {
            let message = "a shared file holds functions only";
            return Err(ScriptError::at(stmt.pos, message).in_file(file));
        }
        for f in &script.functions {
            c.declare(f).map_err(|e| e.in_file(file))?;
        }
    }
    c.body(&script.body, Pos::default())?;
    c.out.slots = c.most_slots;
    let own = c.scopes.pop().unwrap_or_default();
    c.globals = own.into_iter().filter(|v| v.constant).collect();
    for (i, f) in script.functions.iter().enumerate() {
        c.function(i, f)?;
    }
    c.shared(shared, script.functions.len())?;
    Ok(c.out)
}

impl Compiler<'_> {
    pub fn emit(&mut self, pos: Pos, op: Op) -> usize {
        self.out.ops.push(op);
        self.out.places.push(pos);
        self.out.ops.len() - 1
    }

    fn here(&self) -> u32 {
        self.out.ops.len() as u32
    }

    /// Sends the jump at `at` to the next step.
    fn land(&mut self, at: usize) {
        let to = self.here();
        match &mut self.out.ops[at] {
            Op::Jump(t)
            | Op::JumpIfNot(t)
            | Op::And(t)
            | Op::Or(t)
            | Op::NextItem { end: t, .. } => *t = to,
            _ => {}
        }
    }

    // ---- functions ------------------------------------------------------------

    fn declare(&mut self, f: &Function) -> Compiled {
        let taken = |what: &str| {
            let message = format!("{} is already {what}", f.name);
            Err(ScriptError::at(f.pos, message))
        };
        if self.out.functions.iter().any(|o| o.name == f.name) {
            return taken("a function of this script");
        }
        // A function of the host may have the name: the script's own goes
        // before it, so a script keeps its meaning when the host gets more.
        if builtins::find(&f.name).is_some() || SPECIAL.contains(&f.name.as_str()) {
            return taken("a function of the language; choose another name");
        }
        if f.parameters.len() > MAX_ARGUMENTS {
            return Err(ScriptError::at(f.pos, "too many parameters"));
        }
        self.out.functions.push(FunctionCode {
            name: f.name.clone(),
            parameters: f.parameters.len(),
            start: 0,
            slots: 0,
        });
        Ok(())
    }

    pub fn function(&mut self, i: usize, f: &Function) -> Compiled {
        self.next_slot = 0;
        self.most_slots = 0;
        self.scopes = vec![Vec::new()];
        for parameter in &f.parameters {
            self.bind(f.pos, parameter, false)?;
        }
        self.out.functions[i].start = self.out.ops.len();
        self.body(&f.body, f.pos)?;
        self.out.functions[i].slots = self.most_slots;
        Ok(())
    }

    /// The statements of a function, or of the script, and what they give.
    fn body(&mut self, body: &Block, pos: Pos) -> Compiled {
        let (last, before) = match body.split_last() {
            Some((last, before)) if matches!(last.kind, StmtKind::Expr { given: true, .. }) => {
                (Some(last), before)
            }
            _ => (None, body.as_slice()),
        };
        for s in before {
            self.statement(s)?;
        }
        match last {
            Some(Stmt {
                pos,
                kind: StmtKind::Expr { value, .. },
            }) => {
                self.emit(*pos, Op::Statement);
                self.expression(value)?;
            }
            _ => {
                self.emit(pos, Op::Nil);
            }
        }
        self.emit(pos, Op::Return);
        Ok(())
    }

    // ---- variables ------------------------------------------------------------

    fn new_slot(&mut self, pos: Pos) -> Result<u16, ScriptError> {
        if self.next_slot >= MAX_SLOTS {
            return Err(ScriptError::at(pos, "too many variables; use a list"));
        }
        let slot = self.next_slot as u16;
        self.next_slot += 1;
        self.most_slots = self.most_slots.max(self.next_slot);
        Ok(slot)
    }

    fn bind(&mut self, pos: Pos, name: &str, constant: bool) -> Result<u16, ScriptError> {
        let slot = self.new_slot(pos)?;
        let variable = Variable {
            name: name.to_owned(),
            slot,
            constant,
        };
        if let Some(scope) = self.scopes.last_mut() {
            scope.push(variable);
        }
        Ok(slot)
    }

    pub fn variable(&self, name: &str) -> Option<&Variable> {
        self.scopes
            .iter()
            .rev()
            .flat_map(|s| s.iter().rev())
            .find(|v| v.name == name)
    }

    pub fn unknown(&self, pos: Pos, what: &str, name: &str) -> ScriptError {
        let variables = self
            .scopes
            .iter()
            .flatten()
            .chain(&self.globals)
            .map(|v| v.name.as_str());
        let own = self.out.functions.iter().map(|f| f.name.as_str());
        let mut functions: Vec<&str> = own.collect();
        for n in builtins::names() {
            functions.push(n);
        }
        for n in SPECIAL.iter().chain(self.host) {
            functions.push(n);
        }
        let near = if what == "variable" {
            closest(name, variables)
        } else {
            closest(name, functions.into_iter())
        };
        let hint = near.map_or_else(String::new, |n| format!("; did you mean {n}?"));
        ScriptError::at(pos, format!("there is no {what} {name}{hint}"))
    }

    // ---- statements -----------------------------------------------------------

    fn block(&mut self, body: &Block) -> Compiled {
        let slot = self.next_slot;
        self.scopes.push(Vec::new());
        for s in body {
            self.statement(s)?;
        }
        self.scopes.pop();
        self.next_slot = slot;
        Ok(())
    }

    fn statement(&mut self, s: &Stmt) -> Compiled {
        if !matches!(s.kind, StmtKind::Block(_)) {
            self.emit(s.pos, Op::Statement);
        }
        match &s.kind {
            StmtKind::Let {
                name,
                value,
                constant,
            } => {
                match value {
                    Some(value) => self.expression(value)?,
                    None => {
                        self.emit(s.pos, Op::Nil);
                    }
                }
                let slot = self.bind(s.pos, name, *constant)?;
                self.emit(s.pos, Op::Store(slot));
            }
            StmtKind::Assign { place, op, value } => self.assign(place, *op, value)?,
            StmtKind::Expr { value, .. } => {
                self.expression(value)?;
                self.emit(s.pos, Op::Pop);
            }
            StmtKind::If {
                branches,
                otherwise,
            } => {
                let mut ends = Vec::new();
                for (condition, body) in branches {
                    self.expression(condition)?;
                    let past = self.emit(condition.pos, Op::JumpIfNot(0));
                    self.block(body)?;
                    ends.push(self.emit(s.pos, Op::Jump(0)));
                    self.land(past);
                }
                if let Some(body) = otherwise {
                    self.block(body)?;
                }
                for end in ends {
                    self.land(end);
                }
            }
            StmtKind::While { condition, body } => {
                let start = self.here();
                let out = match condition {
                    Some(condition) => {
                        self.expression(condition)?;
                        Some(self.emit(condition.pos, Op::JumpIfNot(0)))
                    }
                    None => None,
                };
                self.loop_body(body, s.pos, start)?;
                if let Some(out) = out {
                    self.land(out);
                }
            }
            StmtKind::For { item, list, body } => self.for_loop(s.pos, item, list, body)?,
            StmtKind::Break | StmtKind::Continue => {
                let at = self.emit(s.pos, Op::Jump(0));
                let Some(round) = self.loops.last_mut() else {
                    let message = "this stands outside of a loop";
                    return Err(ScriptError::at(s.pos, message));
                };
                if matches!(s.kind, StmtKind::Break) {
                    round.breaks.push(at);
                } else {
                    round.continues.push(at);
                }
            }
            StmtKind::Return(value) => {
                match value {
                    Some(value) => self.expression(value)?,
                    None => {
                        self.emit(s.pos, Op::Nil);
                    }
                }
                self.emit(s.pos, Op::Return);
            }
            StmtKind::Block(body) => self.block(body)?,
        }
        Ok(())
    }

    /// The body of a loop that goes back to step `start`; `break` leads
    /// behind it.
    fn loop_body(&mut self, body: &Block, pos: Pos, start: u32) -> Compiled {
        self.loops.push(Loop::default());
        self.block(body)?;
        let done = self.loops.pop().unwrap_or_default();
        for at in done.continues {
            self.land(at);
        }
        self.emit(pos, Op::Jump(start));
        for at in done.breaks {
            self.land(at);
        }
        Ok(())
    }

    fn for_loop(&mut self, pos: Pos, item: &str, list: &Expr, body: &Block) -> Compiled {
        self.expression(list)?;
        let kept = self.next_slot;
        self.scopes.push(Vec::new());
        let slot = self.new_slot(pos)?;
        let count = self.new_slot(pos)?;
        self.emit(pos, Op::Store(slot));
        let zero = self.constant(Value::Number(0.0));
        self.emit(pos, Op::Constant(zero));
        self.emit(pos, Op::Store(count));
        let item = self.bind(pos, item, false)?;
        let start = self.here();
        let next = self.emit(pos, Op::NextItem { slot, item, end: 0 });
        self.loop_body(body, pos, start)?;
        self.land(next);
        // What it went through is not kept until the function ends.
        self.emit(pos, Op::Nil);
        self.emit(pos, Op::Store(slot));
        self.scopes.pop();
        self.next_slot = kept;
        Ok(())
    }

    // ---- expressions ----------------------------------------------------------

    fn constant(&mut self, value: Value) -> u32 {
        let known = self.out.constants.iter().position(|c| *c == value);
        let at = known.unwrap_or_else(|| {
            self.out.constants.push(value);
            self.out.constants.len() - 1
        });
        at as u32
    }

    pub fn expression(&mut self, e: &Expr) -> Compiled {
        let pos = e.pos;
        match &e.kind {
            ExprKind::Nil => {
                self.emit(pos, Op::Nil);
            }
            ExprKind::Bool(b) => {
                self.emit(pos, Op::Bool(*b));
            }
            ExprKind::Number(n) => {
                let at = self.constant(Value::Number(*n));
                self.emit(pos, Op::Constant(at));
            }
            ExprKind::Text(t) => {
                let at = self.constant(Value::Text(t.clone()));
                self.emit(pos, Op::Constant(at));
            }
            ExprKind::Joined(parts) => {
                self.expressions(parts)?;
                self.emit(pos, Op::Join(parts.len() as u32));
            }
            ExprKind::List(items) => {
                self.expressions(items)?;
                self.emit(pos, Op::List(items.len() as u32));
            }
            ExprKind::Map(entries) => {
                let mut keys: Vec<Arc<str>> = Vec::new();
                for (key, value) in entries {
                    keys.push(key.clone());
                    self.expression(value)?;
                }
                self.out.keys.push(keys);
                let at = self.out.keys.len() as u32 - 1;
                self.emit(pos, Op::Map(at));
            }
            ExprKind::Name(name) => self.name(pos, name)?,
            ExprKind::Unary(op, of) => {
                self.expression(of)?;
                self.emit(pos, Op::Unary(*op));
            }
            ExprKind::Binary(op, a, b) => {
                self.expression(a)?;
                self.expression(b)?;
                self.emit(pos, Op::Binary(*op));
            }
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.expression(a)?;
                let settled = if matches!(e.kind, ExprKind::And(..)) {
                    Op::And(0)
                } else {
                    Op::Or(0)
                };
                let at = self.emit(a.pos, settled);
                self.expression(b)?;
                self.emit(b.pos, Op::NeedBool);
                self.land(at);
            }
            ExprKind::Range {
                from,
                to,
                with_last,
            } => {
                self.expression(from)?;
                self.expression(to)?;
                let with_last = *with_last;
                self.emit(pos, Op::Range { with_last });
            }
            ExprKind::Index(of, index) => {
                self.expression(of)?;
                self.expression(index)?;
                self.emit(pos, Op::Index);
            }
            ExprKind::Call(name, arguments) => {
                self.expressions(arguments)?;
                self.call(pos, name, arguments.len())?;
            }
            ExprKind::Method(of, name, arguments) => {
                if self.change(pos, of, name, arguments)? {
                    return Ok(());
                }
                self.expression(of)?;
                self.expressions(arguments)?;
                self.call(pos, name, arguments.len() + 1)?;
            }
        }
        Ok(())
    }

    pub fn expressions(&mut self, list: &[Expr]) -> Compiled {
        for e in list {
            self.expression(e)?;
        }
        Ok(())
    }

    fn name(&mut self, pos: Pos, name: &str) -> Compiled {
        let op = if let Some(v) = self.variable(name) {
            Op::Load(v.slot)
        } else if let Some(v) = self.globals.iter().find(|v| v.name == name) {
            Op::LoadGlobal(v.slot)
        } else if name == "PI" {
            Op::Constant(self.constant(Value::Number(std::f64::consts::PI)))
        } else {
            return Err(self.unknown(pos, "variable", name));
        };
        self.emit(pos, op);
        Ok(())
    }

    /// Calls `name` on the values on the stack.
    fn call(&mut self, pos: Pos, name: &str, count: usize) -> Compiled {
        if count > MAX_ARGUMENTS {
            return Err(ScriptError::at(pos, "too many values for one call"));
        }
        let arguments = count as u8;
        let wants = |least: usize, most: usize| {
            if (least..=most).contains(&count) {
                return Ok(());
            }
            let takes = if least == most {
                format!("{least}")
            } else {
                format!("{least} to {most}")
            };
            let message = format!("{name} takes {takes} values, here are {count}");
            Err(ScriptError::at(pos, message))
        };
        if let Some(i) = self.out.functions.iter().position(|f| f.name == name) {
            self.called.push(i);
            let parameters = self.out.functions[i].parameters;
            wants(parameters, parameters)?;
            let Ok(function) = u16::try_from(i) else {
                return Err(ScriptError::at(pos, "too many functions"));
            };
            self.emit(pos, Op::Call { function });
        } else if let Some((f, least, most)) = builtins::find(name) {
            wants(least, most)?;
            self.emit(pos, Op::Builtin { f, arguments });
        } else if SPECIAL.contains(&name) {
            wants(1, 1)?;
            let op = match name {
                "print" => Op::Print,
                "fail" => Op::Fail,
                _ => Op::Join(1),
            };
            self.emit(pos, op);
        } else if self.host.contains(&name) {
            let known = self.out.names.iter().position(|n| n == name);
            let at = known.unwrap_or_else(|| {
                self.out.names.push(name.to_owned());
                self.out.names.len() - 1
            });
            let name = at as u32;
            self.emit(pos, Op::Host { name, arguments });
        } else if crate::mutate::find(name).is_some() {
            let message = format!("{name} changes a variable: write `list.{name}(...)`");
            return Err(ScriptError::at(pos, message));
        } else {
            return Err(self.unknown(pos, "function", name));
        }
        Ok(())
    }
}

/// The name of `names` a slip of the hand away from `name`.
fn closest<'n>(name: &str, names: impl Iterator<Item = &'n str>) -> Option<String> {
    let most = 1 + name.chars().count() / 4;
    names
        .map(|n| (distance(name, n), n))
        .filter(|(d, _)| *d <= most)
        .min_by_key(|(d, _)| *d)
        .map(|(_, n)| n.to_owned())
}

/// How many letters differ, are too many or missing.
fn distance(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    // The same letters in another order are one slip.
    let sorted = |word: &[char]| {
        let mut word = word.to_vec();
        word.sort_unstable();
        word
    };
    if a != b && sorted(&a) == sorted(&b) {
        return 1;
    }
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.iter().enumerate() {
        let mut corner = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let changed = corner + usize::from(x != y);
            corner = row[j + 1];
            row[j + 1] = changed.min(corner + 1).min(row[j] + 1);
        }
    }
    row[b.len()]
}
