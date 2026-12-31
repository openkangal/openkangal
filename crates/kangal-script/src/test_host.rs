// SPDX-License-Identifier: AGPL-3.0-or-later
//! A host for the tests: it notes what is called.

use crate::{Host, Limits, Machine, Object, Program, Reply, ScriptError, State, Value};
use std::sync::Arc;

#[derive(Default)]
pub(crate) struct Notes {
    pub calls: Vec<String>,
    /// The answer to `ask`, once there is one.
    pub answer: Option<Value>,
}

pub(crate) const NAMES: [&str; 4] = ["note", "ask", "thing", "refuse"];

impl Host for Notes {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Reply, String> {
        let text: Vec<String> = arguments
            .iter()
            .map(|v| v.written(&|o| self.name(o)))
            .collect();
        match name {
            "ask" => {
                return Ok(match self.answer.take() {
                    Some(v) => Reply::Value(v),
                    None => Reply::Wait,
                })
            }
            "thing" => {
                let id = 7;
                let kind = "thing";
                return Ok(Reply::Value(Value::Object(Object { kind, id })));
            }
            "refuse" => return Err("refused".into()),
            _ => self.calls.push(text.join(",")),
        }
        Ok(Reply::Value(Value::Nil))
    }

    fn part(&mut self, of: Object, name: &str) -> Result<Value, String> {
        match name {
            "id" => Ok(Value::Number(of.id as f64)),
            _ => Err(format!("a thing has no {name}")),
        }
    }

    fn name(&self, of: Object) -> String {
        format!("Thing.{}", of.id)
    }
}

pub(crate) fn machine(text: &str) -> Result<Machine, ScriptError> {
    let program = Program::compile(text, &NAMES)?;
    Ok(Machine::new(Arc::new(program), Limits::default()))
}

/// Runs `text` to its end: what it gives, as a text.
pub(crate) fn result(text: &str) -> Result<String, ScriptError> {
    match machine(text)?.run(&mut Notes::default(), u64::MAX) {
        State::Done(v) => Ok(v.written(&|o| format!("Thing.{}", o.id))),
        State::Failed(e) => Err(e),
        other => panic!("{other:?}"),
    }
}
