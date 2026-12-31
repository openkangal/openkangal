// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks plugins add to Artisan. Those of the plugins that are on when
//! the program starts are there for its whole run: a graph never loses a
//! block under its hands.

use crate::block_script;
use crate::describe::triple;
use crate::keep;
use crate::loaded::{usable, Files};
use crate::manifest::{Block, Manifest, Port, PortKind};
use glam::DVec3;
use kangal_artisan::node::{Access, Call, Group, NodeDef, PortSpec};
use kangal_artisan::{Value, ValueType};
use kangal_script::{Program, Value as Script};
use std::collections::BTreeMap;
use std::sync::{Arc, OnceLock};

struct Ready {
    program: Arc<Program>,
    inputs: Vec<(&'static str, bool)>,
    outputs: Vec<(&'static str, PortKind, bool)>,
}

static READY: OnceLock<BTreeMap<&'static str, Ready>> = OnceLock::new();

/// The node types of every plugin that is on.
pub(crate) fn nodes() -> Vec<NodeDef> {
    let mut defs = Vec::new();
    let mut all = BTreeMap::new();
    for (m, plugin) in usable().filter(|(m, _)| crate::is_on(&m.id)) {
        let files = &plugin.files;
        for b in &m.blocks {
            if let Some((def, ready)) = node(m, b, files) {
                all.insert(def.id, ready);
                defs.push(def);
            }
        }
    }
    let _ = READY.set(all);
    defs
}

fn node(m: &Manifest, b: &Block, files: &Files) -> Option<(NodeDef, Ready)> {
    let shared = crate::describe::shared(m, files).ok()?;
    let program = block_script::compile(files.get(&b.script)?, &shared).ok()?;
    let id = format!("plugin_{}.{}@{}", m.id, b.id, b.version);
    let def = NodeDef {
        id: keep(id),
        title: keep(&b.title),
        summary: keep(format!("{} (plugin {})", b.summary, m.name)),
        group: b.group.unwrap_or(Group::Maths),
        inputs: b.inputs.iter().map(port).collect(),
        outputs: b.outputs.iter().map(port).collect(),
        options: Vec::new(),
        run,
    };
    let ready = Ready {
        program: Arc::new(program),
        inputs: (def.inputs.iter().zip(&b.inputs))
            .map(|(s, p)| (s.name, p.list))
            .collect(),
        outputs: (def.outputs.iter().zip(&b.outputs))
            .map(|(s, p)| (s.name, p.kind, p.list))
            .collect(),
    };
    Some((def, ready))
}

fn port(p: &Port) -> PortSpec {
    let ty = match p.kind {
        PortKind::Number => ValueType::Number,
        PortKind::Integer => ValueType::Integer,
        PortKind::Bool => ValueType::Bool,
        PortKind::Text => ValueType::Text,
        PortKind::Point => ValueType::Point,
        PortKind::Vector => ValueType::Vector,
    };
    let access = if p.list { Access::List } else { Access::Item };
    let about = if p.about.is_empty() {
        &p.name
    } else {
        &p.about
    };
    let spec = PortSpec::new(keep(&p.name), ty, access, keep(about));
    match first(p) {
        Some(v) => spec.default(v),
        None => spec,
    }
}

fn first(p: &Port) -> Option<Value> {
    let at = || triple(&p.value).map(DVec3::from_array);
    Some(match p.kind {
        PortKind::Number => Value::Number(p.value.as_f64()?),
        PortKind::Integer => Value::Integer(p.value.as_i64()?),
        PortKind::Bool => Value::Bool(p.value.as_bool()?),
        PortKind::Text => Value::Text(p.value.as_str()?.to_owned()),
        PortKind::Point => Value::Point(at()?),
        PortKind::Vector => Value::Vector(at()?),
    })
}

/// The run of every block of a plugin: which one, the call knows.
fn run(call: &mut Call) -> Result<(), String> {
    let ready = READY.get().and_then(|all| all.get(call.id()));
    let ready = ready.ok_or("the plugin of this block is not there")?;
    let mut inputs = BTreeMap::new();
    for (i, (name, list)) in ready.inputs.iter().enumerate() {
        let value = if *list {
            let items: Result<Vec<Script>, String> = call.list(i).iter().map(to_script).collect();
            Script::list(items?)?
        } else {
            to_script(call.value(i)?)?
        };
        inputs.insert(*name, value);
    }
    let names = ready.outputs.iter().map(|o| o.0).collect();
    let given = block_script::run(&ready.program, inputs, names, || call.cancelled())?;
    for (o, (name, kind, list)) in ready.outputs.iter().enumerate() {
        let Some(value) = given.get(*name) else {
            continue;
        };
        let wrong = || {
            let is = value.kind();
            format!("the output {name} takes other values than {is}")
        };
        match value.as_list().filter(|_| *list) {
            Some(items) => {
                let items: Option<Vec<Value>> = items.iter().map(|v| to_port(v, *kind)).collect();
                call.set_list(o, items.ok_or_else(wrong)?);
            }
            None => call.set(o, to_port(value, *kind).ok_or_else(wrong)?),
        }
    }
    Ok(())
}

/// Points and vectors are lists of three numbers in a script.
fn to_script(value: &Value) -> Result<Script, String> {
    Ok(match value {
        Value::Number(n) => Script::Number(*n),
        Value::Integer(n) => Script::Number(*n as f64),
        Value::Bool(b) => Script::Bool(*b),
        Value::Text(t) => Script::from(t.as_str()),
        Value::Point(p) | Value::Vector(p) => {
            Script::list(p.to_array().map(Script::Number).to_vec())?
        }
        _ => return Err("a script takes numbers, texts and points only".into()),
    })
}

fn to_port(value: &Script, kind: PortKind) -> Option<Value> {
    let at = || {
        let list = value.as_list().filter(|l| l.len() == 3)?;
        let mut p = [0.0; 3];
        for (to, from) in p.iter_mut().zip(list) {
            *to = from.as_number()?;
        }
        Some(DVec3::from_array(p))
    };
    Some(match kind {
        PortKind::Number => Value::Number(value.as_number()?),
        PortKind::Integer => Value::Integer(value.as_whole()?),
        PortKind::Bool => Value::Bool(value.as_bool()?),
        PortKind::Text => Value::Text(value.as_text()?.to_owned()),
        PortKind::Point => Value::Point(at()?),
        PortKind::Vector => Value::Vector(at()?),
    })
}
