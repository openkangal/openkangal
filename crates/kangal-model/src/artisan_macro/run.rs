// SPDX-License-Identifier: AGPL-3.0-or-later
//! Running the macro of a block. Its inputs are variables that are there
//! from the start, its outputs variables without a value; both are declared
//! in front of its first line, so that a mistake is named at its own line.

use super::names::{self, Output};
use super::{values, INPUTS, OUTPUTS, TEXT};
use crate::kept::{Kept, Read};
use kangal_artisan::node::Call;
use kangal_script::{Host, Limits, Machine, Object, Program, Reply, ScriptError, State, Value};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The functions that hand values in and out. Their names cannot be typed by
/// accident, and nothing else of the program is there.
const GIVE: &str = "graph__input";
const TAKE: &str = "graph__output";

const LIMITS: Limits = Limits {
    work: 20_000_000,
    values: 1_000_000,
    calls: 200,
    lines: 100,
    printed: 20_000,
};
/// Steps between two looks at the clock and at Cancel.
const SLICE: u64 = 20_000;
/// The longest one item may take, in milliseconds.
const LONGEST: f64 = 5_000.0;

const ONLY_COMPUTES: &str = "a macro in a graph only computes values: commands that change the part or files, reading the part and questions are not there. Give it values by its inputs, or run it from Tools > Macros";

/// What tells one macro from another.
pub(super) fn source(inputs: &str, outputs: &str, text: &str) -> String {
    [inputs, outputs, text].join("\u{0}")
}

static LAST: Kept<Program> = Kept::new(16);

/// The macro of [`source`], ready to run.
pub(super) fn program(source: &str) -> Read<Program> {
    LAST.get(source, |source| {
        let mut of = source.splitn(3, '\u{0}');
        let mut next = || of.next().unwrap_or_default();
        compile(next(), next(), next())
    })
}

fn compile(inputs: &str, outputs: &str, text: &str) -> Result<Program, String> {
    let inputs = names::inputs(inputs).map_err(|e| format!("inputs: {e}"))?;
    let outputs = names::outputs(outputs).map_err(|e| format!("outputs: {e}"))?;
    let mut before = String::new();
    for i in &inputs {
        before += &format!("let {0} = {GIVE}(\"{0}\"); ", i.name);
    }
    // An output called as an input is that input, changed.
    let own = |o: &&Output| inputs.iter().all(|i| i.name != o.name);
    for o in outputs.iter().filter(own) {
        before += &format!("let {}; ", o.name);
    }
    let mut after = String::from("\n;");
    for o in &outputs {
        after += &format!(" {TAKE}(\"{0}\", {0});", o.name);
    }
    let host = [GIVE, TAKE];
    // A name that cannot be a variable is no mistake of the text.
    Program::compile(&before, &host).map_err(|e| format!("inputs and outputs: {}", e.message))?;
    let lines = text.lines().count().max(1) as u32;
    Program::compile(&format!("{before}{text}{after}"), &host).map_err(|e| said(&e, lines))
}

/// The mistake with its line, one of the text's own `lines`.
fn said(e: &ScriptError, lines: u32) -> String {
    let line = e.line.clamp(1, lines);
    let more = match e.message.starts_with("there is no function") {
        true => format!(" ({ONLY_COMPUTES})"),
        false => String::new(),
    };
    format!("line {line}: {}{more}", e.message)
}

/// The values of the block, by name.
#[derive(Default)]
struct Ports {
    given: BTreeMap<String, Value>,
    taken: BTreeMap<String, Value>,
}

impl Host for Ports {
    fn call(&mut self, name: &str, arguments: &[Value]) -> Result<Reply, String> {
        let port = arguments.first().and_then(Value::as_text);
        let port = port.unwrap_or_default();
        if name == TAKE {
            let value = arguments.get(1).cloned().unwrap_or_default();
            self.taken.insert(port.to_owned(), value);
            return Ok(Reply::Value(Value::Nil));
        }
        let value = self.given.get(port).cloned();
        value
            .map(Reply::Value)
            .ok_or_else(|| ONLY_COMPUTES.to_owned())
    }

    fn part(&mut self, _: Object, _: &str) -> Result<Value, String> {
        Err(ONLY_COMPUTES.to_owned())
    }

    fn name(&self, _: Object) -> String {
        String::new()
    }
}

/// Carries `machine` to its end, or to the end of the time it has.
fn finish(call: &Call, machine: &mut Machine, ports: &mut Ports, lines: u32) -> Result<(), String> {
    let start = kangal_base::platform::now_ms();
    loop {
        match machine.run(ports, SLICE) {
            State::Done(_) => return Ok(()),
            State::Failed(e) => return Err(said(&e, lines)),
            State::Waiting => return Err(ONLY_COMPUTES.to_owned()),
            State::Running | State::Paused(_) => {}
        }
        if call.cancelled() {
            return Err("stopped".into());
        }
        let now = kangal_base::platform::now_ms();
        if now
            .zip(start)
            .is_some_and(|(now, start)| now - start > LONGEST)
        {
            let line = machine.line().clamp(1, lines);
            let seconds = LONGEST / 1000.0;
            return Err(format!(
                "line {line}: the macro was stopped after {seconds} s (an endless loop?)"
            ));
        }
    }
}

pub(super) fn run(call: &mut Call) -> Result<(), String> {
    let [inputs, outputs, text] = [INPUTS, OUTPUTS, TEXT].map(|name| call.option_text(name));
    let program = program(&source(&inputs, &outputs, &text))?;
    let mut ports = Ports::default();
    for i in names::inputs(&inputs)? {
        let Some(at) = call.input_named(&i.name) else {
            return Err(format!("there is no input '{}'", i.name));
        };
        let value = match i.is_list {
            true => {
                let all = call.list(at);
                let all = all.iter().map(|v| values::given(&i.name, v));
                Value::list(all.collect::<Result<_, _>>()?)?
            }
            false => values::given(&i.name, call.value(at)?)?,
        };
        ports.given.insert(i.name, value);
    }
    let mut machine = Machine::new(Arc::clone(&program), LIMITS);
    let lines = text.lines().count().max(1) as u32;
    finish(call, &mut machine, &mut ports, lines)?;
    for (line, text) in machine.printed() {
        call.warn(format!("line {line} says: {text}"));
    }
    for o in names::outputs(&outputs)? {
        let Some(at) = call.output_named(&o.name) else {
            continue;
        };
        let Some(v) = ports.taken.get(&o.name) else {
            return Err("the macro ends with 'return' before its outputs are read".into());
        };
        let mut values = values::taken(&o.name, o.is_point, v)?;
        match (
            v.as_list().is_some() && !(o.is_point && values.len() == 1),
            values.len(),
        ) {
            (false, 1) => call.set(at, values.remove(0)),
            (false, 0) => call.warn(format!("the macro gave '{}' no value", o.name)),
            _ => call.set_list(at, values),
        }
    }
    Ok(())
}
