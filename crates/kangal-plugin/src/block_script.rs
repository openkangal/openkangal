// SPDX-License-Identifier: AGPL-3.0-or-later
//! The script of a block: `value("name")` is an input, `give("name", x)` an
//! output. It has nothing else, so a block gives the same for the same
//! inputs and can be kept from one run to the next.

use kangal_script::{Host, Limits, Machine, Object, Program, Reply, ScriptError, State, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

const FUNCTIONS: [&str; 2] = ["value", "give"];

/// How much work is done between two looks at Cancel.
const SLICE: u64 = 20_000;

/// `shared`: the files of functions it may call, name and text.
pub(crate) fn compile(text: &str, shared: &[(&str, &str)]) -> Result<Program, ScriptError> {
    Program::compile_with(text, shared, &FUNCTIONS)
}

pub(crate) fn check(text: &str, shared: &[(&str, &str)]) -> Result<(), String> {
    compile(text, shared).map(drop).map_err(|e| e.to_string())
}

struct Ports {
    inputs: BTreeMap<&'static str, Value>,
    outputs: BTreeMap<String, Value>,
    /// The names of the outputs.
    known: Vec<&'static str>,
}

impl Host for Ports {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Reply, String> {
        let port = arguments.first().and_then(Value::as_text);
        let port = port.ok_or_else(|| format!("{name} needs the name of a port"))?;
        if name == "give" {
            if !self.known.contains(&port) {
                return Err(format!("there is no output {port}"));
            }
            let value = arguments.get(1).cloned().unwrap_or_default();
            self.outputs.insert(port.to_owned(), value);
            return Ok(Reply::Value(Value::Nil));
        }
        let value = self.inputs.get(port).cloned();
        let value = value.ok_or_else(|| format!("there is no input {port}"))?;
        Ok(Reply::Value(value))
    }

    fn part(&mut self, _of: Object, name: &str) -> Result<Value, String> {
        Err(format!("there is no {name}"))
    }

    fn name(&self, _of: Object) -> String {
        String::new()
    }
}

/// Runs `program`; the outputs by name, or where it stopped and why.
pub(crate) fn run(
    program: &Arc<Program>,
    inputs: BTreeMap<&'static str, Value>,
    known: Vec<&'static str>,
    cancelled: impl Fn() -> bool,
) -> Result<BTreeMap<String, Value>, String> {
    let mut machine = Machine::new(program.clone(), Limits::default());
    let mut ports = Ports {
        inputs,
        outputs: BTreeMap::new(),
        known,
    };
    loop {
        if cancelled() {
            return Err("cancelled".into());
        }
        match machine.run(&mut ports, SLICE) {
            State::Running | State::Paused(_) | State::Waiting => {}
            State::Done(_) => return Ok(ports.outputs),
            State::Failed(e) => return Err(e.to_string()),
        }
    }
}
