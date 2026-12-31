// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models written as equations, as they are drawn. Their ports are the inputs
//! and outputs of the text and the names a person asks for.

use super::never;
use crate::models::{Beside, Equations, Spread};
use crate::part::Part;
use crate::BlockError;
use kangal_artisan::node::{Access, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::value::{convert, Value, ValueType};
use kangal_artisan::{Node, Registry};
use kangal_base::intern;
use kangal_equations::{ports, read, Changes, Model};

pub(super) const EQUATIONS: &str = "time.equations@1";
pub(super) const TWIN: &str = "time.twin@1";

/// The option that holds a text of many lines.
pub const LONG_TEXT: &str = "model";

const MOST_NAMES: usize = 20_000;
const MOST_PORTS: usize = 64;

/// What the outputs of a twin are called that are not of its model.
const SURPRISE: (&str, &str) = (
    "surprise",
    "The mean square of what was not expected, over what was: near 1 when model and sensors are as told",
);
const LEFT_OUT: (&str, &str) = ("left_out", "Values that were too far off to count");

const FALLING: &str = "model Cooling
  // Heat into a body that cools to the room.
  input Real heat \"W\";
  output Real T(start = 20, fixed = true) \"degrees C\";
  parameter Real C = 1000 \"J/K\";
  parameter Real R = 0.5 \"K/W\";
equation
  C*der(T) = heat - (T - 20)/R;
end Cooling;";

pub(super) fn register(r: &mut Registry) {
    let option = |name, default: Value, summary| OptionSpec {
        name,
        default,
        summary,
    };
    let text = |t: &str| Value::Text(t.to_owned());
    let model = || {
        option(
            LONG_TEXT,
            text(FALLING),
            "The text of the model, in the open equation language; its last class is computed",
        )
    };
    let values = || {
        option(
            "values",
            text(""),
            "Values for its parameters: C = 800; a.R = 2",
        )
    };
    let block = |id, title, summary, options| NodeDef {
        id,
        title,
        summary,
        group: Group::Control,
        inputs: Vec::new(),
        outputs: Vec::new(),
        options,
        run: never,
    };
    let own = block(
        EQUATIONS,
        "Equations",
        "A model written as equations, in any order: parts with joints, conditions, events. Its inputs and outputs are ports. What cannot be solved as it stands is differentiated.",
        vec![
            model(),
            values(),
            option("outputs", text(""), "More numbers of it that come out, with semicolons between them: R; a.v"),
        ],
    );
    r.add_shaped(own, shape);
    let twin = block(
        TWIN,
        "Twin",
        "A model written as equations that runs beside a machine: measured values correct its states, and parameters nobody can measure are found. Give it the measured courses by Table over Time.",
        vec![
            model(),
            values(),
            option("measured", text("T"), "What the sensors measure, with semicolons between the names; each is an input"),
            option("sensors", text("0.5"), "How much each sensor trembles (standard deviation), with semicolons"),
            option("find", text(""), "Parameters to be found, each with a first guess: R = 0.3"),
            option("doubt", text(""), "How far states and found parameters may be off at the start: T = 5; R = 0.2. Usual: a tenth of their size"),
            option("missing", text(""), "What the model misses of them in a beat: T = 0.1. Usual: 0.0001 of their size"),
            option("outputs", text(""), "More numbers of it that come out: R"),
            option("beat", Value::Number(1.0), "From one measured value to the next, s"),
            option("steps", Value::Number(10.0), "Steps of the model within a beat"),
        ],
    );
    r.add_shaped(twin, shape);
}

fn text(node: &Node, name: &str) -> String {
    match node.options.get(name) {
        Some(v) => v.to_string(),
        // As it comes.
        None if name == LONG_TEXT => FALLING.to_owned(),
        None if node.ty == TWIN && name == "measured" => "T".to_owned(),
        None if node.ty == TWIN && name == "sensors" => "0.5".to_owned(),
        None => String::new(),
    }
}

fn names(node: &Node, option: &str) -> Vec<String> {
    let text = text(node, option);
    let all = text.split([';', '\n']).map(str::trim);
    let all = all.filter(|n| !n.is_empty());
    all.take(MOST_PORTS).map(str::to_owned).collect()
}

/// What comes out of the model: the outputs of its text and more names, each
/// once.
fn shown(node: &Node, mut outputs: Vec<String>) -> Vec<String> {
    for n in names(node, "outputs") {
        if !outputs.contains(&n) {
            outputs.push(n);
        }
    }
    outputs
}

/// `measured_T`: a name of the model can be an input of it too.
fn measured_port(name: &str) -> String {
    format!("measured_{name}")
}

fn shape(node: &Node, def: &mut NodeDef) {
    let port = |name: &str, what| {
        let name = intern::text_within(name, MOST_NAMES)?;
        Some(PortSpec::new(name, ValueType::Number, Access::Item, what))
    };
    // What is wrong with the text is told when it runs.
    let [inputs, outputs] = match read(&text(node, LONG_TEXT)) {
        Ok(all) => ports(&all),
        Err(_) => Default::default(),
    };
    let outputs = shown(node, outputs);
    let inputs = inputs.iter().take(MOST_PORTS);
    let what = "An input of the model, in its own unit";
    def.inputs.extend(inputs.filter_map(|n| port(n, what)));
    let what = "A number of the model, in its own unit";
    let all = outputs.iter().take(MOST_PORTS);
    def.outputs.extend(all.filter_map(|n| port(n, what)));
    if node.ty == TWIN {
        let measured = names(node, "measured");
        let what = "What the sensor shows, in the unit of the model";
        let all = measured.iter().map(|n| measured_port(n));
        def.inputs.extend(all.filter_map(|n| port(&n, what)));
        let own = [SURPRISE, LEFT_OUT];
        def.outputs
            .extend(own.iter().filter_map(|(n, what)| port(n, what)));
    }
}

/// `a = 2; b.c = 3`.
fn pairs(node: &Node, option: &str, name: &str) -> Result<Vec<(String, f64)>, BlockError> {
    let mut out: Vec<(String, f64)> = Vec::new();
    for own in names(node, option) {
        let pair = own.split_once('=');
        let pair = pair.and_then(|(n, v)| Some((n.trim().to_owned(), v.trim().parse().ok()?)));
        match pair {
            Some((n, v)) if f64::is_finite(v) && out.iter().all(|o| o.0 != n) => out.push((n, v)),
            _ => {
                return BlockError::drawn(format!(
                    "{name}: {option} are written as a = 2; b.c = 0.5, each name once"
                ));
            }
        }
    }
    Ok(out)
}

fn number(node: &Node, option: &str, usual: f64, name: &str) -> Result<f64, BlockError> {
    let Some(v) = node.options.get(option) else {
        return Ok(usual);
    };
    match convert(v, ValueType::Number) {
        Ok(Value::Number(v)) if v.is_finite() => Ok(v),
        _ => BlockError::drawn(format!("{name}: {option} is no number")),
    }
}

/// The block `node` is, when it is one of these.
pub(super) fn part(node: &Node, name: &str) -> Result<Option<Box<dyn Part>>, BlockError> {
    let is_twin = match node.ty.as_str() {
        EQUATIONS => false,
        TWIN => true,
        _ => return Ok(None),
    };
    let told = |e: kangal_equations::EquationError| BlockError::Drawn(format!("{name}: {e}"));
    let classes = read(&text(node, LONG_TEXT)).map_err(told)?;
    let found = match is_twin {
        true => pairs(node, "find", name)?,
        false => Vec::new(),
    };
    let changes = Changes {
        values: pairs(node, "values", name)?,
        found,
    };
    let mut model = Model::new(&classes, &changes).map_err(told)?;
    let [_, own] = ports(&classes);
    let first = own.len();
    let outputs = shown(node, own);
    for n in &outputs[first..] {
        model.watch(n).map_err(told)?;
    }
    if outputs.len() > MOST_PORTS || model.inputs().len() > MOST_PORTS {
        return BlockError::drawn(format!("{name}: a block has {MOST_PORTS} ports at most"));
    }
    let named = |e: BlockError| match e {
        BlockError::Drawn(why) => BlockError::Drawn(format!("{name}: {why}")),
        e => e,
    };
    if !is_twin {
        let own = Equations::new(model).map_err(named)?;
        return Ok(Some(Box::new(own)));
    }
    let mut measured = Vec::new();
    for n in names(node, "measured") {
        measured.push(model.watch(&n).map_err(told)?);
    }
    let trembles: Option<Vec<f64>> = names(node, "sensors")
        .iter()
        .map(|n| n.parse().ok())
        .collect();
    let Some(sensors) = trembles.filter(|s| s.len() == measured.len()) else {
        return BlockError::drawn(format!(
            "{name}: sensors are numbers with semicolons between them, one for each that is measured"
        ));
    };
    let spread = Spread {
        sensors,
        doubt: pairs(node, "doubt", name)?,
        missing: pairs(node, "missing", name)?,
    };
    let steps = number(node, "steps", 10.0, name)?;
    let every = number(node, "beat", 1.0, name)?;
    let outputs = (0..outputs.len()).collect();
    let own = Beside::new(model, measured, outputs, &spread, every, steps as usize);
    Ok(Some(Box::new(own.map_err(named)?)))
}
