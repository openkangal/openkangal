// SPDX-License-Identifier: AGPL-3.0-or-later
//! Node types: ports, options and the function that runs
//! (artisan-core.md §3).
//!
//! A node type is fixed per version: its ports, options and behaviour never
//! change under the same id. A change makes `<name>@<n+1>`
//! beside the old one.

use crate::angle::AngleUnit;
use crate::tree::Tree;
use crate::value::{convert, Value, ValueType};
use crate::CancelToken;
use glam::DVec3;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How a port takes its data.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
    /// One value per run; the node runs once per item.
    Item,
    /// A whole branch per run.
    List,
    /// The whole tree; the node runs once.
    Tree,
}

/// The modifiers of an input, applied in this order: simplify, flatten,
/// graft, reverse.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PortFlags {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub graft: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flatten: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub simplify: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reverse: bool,
}

impl PortFlags {
    pub fn is_empty(&self) -> bool {
        *self == PortFlags::default()
    }

    pub fn apply(&self, t: &Tree) -> Tree {
        let mut t = t.clone();
        if self.simplify {
            t = t.simplify();
        }
        if self.flatten {
            t = t.flatten();
        }
        if self.graft {
            t = t.graft();
        }
        if self.reverse {
            t = t.reverse();
        }
        t
    }
}

/// How the items of paired branches pair up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Matching {
    /// As many runs as the longest list; shorter lists repeat their last
    /// item.
    #[default]
    Longest,
    /// As many runs as the shortest list.
    Shortest,
    /// Every combination: the first input changes slowest.
    Cross,
}

/// A port of a node type.
#[derive(Clone, Debug)]
pub struct PortSpec {
    pub name: &'static str,
    pub ty: ValueType,
    pub access: Access,
    /// The value an input takes with no wire and no constant. An input
    /// without one must get data, or the node warns and gives nothing.
    pub default: Option<Value>,
    /// With no wire and no constant it gives no data, and the node runs
    /// all the same.
    pub optional: bool,
    /// What it is, for help and agents. That of an angle names its unit,
    /// "in radians" ([`crate::angle`]).
    pub summary: &'static str,
}

impl PortSpec {
    pub fn new(name: &'static str, ty: ValueType, access: Access, summary: &'static str) -> Self {
        PortSpec {
            name,
            ty,
            access,
            default: None,
            optional: false,
            summary,
        }
    }

    pub fn default(mut self, v: Value) -> Self {
        self.default = Some(v);
        self
    }

    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }

    /// The unit of its numbers when they are angles.
    pub fn angle(&self) -> Option<AngleUnit> {
        AngleUnit::said(self.ty, self.summary)
    }

    /// `v` as the port takes it.
    pub fn read(&self, v: &Value) -> Result<Value, String> {
        crate::angle::read(v, self.ty, self.summary)
    }
}

/// A setting of a node type.
#[derive(Clone, Debug)]
pub struct OptionSpec {
    pub name: &'static str,
    pub default: Value,
    pub summary: &'static str,
}

impl OptionSpec {
    /// The unit of its number when it is an angle.
    pub fn angle(&self) -> Option<AngleUnit> {
        AngleUnit::said(self.default.ty(), self.summary)
    }

    /// `v` as the setting takes it.
    pub fn read(&self, v: &Value) -> Result<Value, String> {
        crate::angle::read(v, self.default.ty(), self.summary)
    }
}

/// The palette group of a node type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Group {
    Input,
    Maths,
    Sequences,
    Lists,
    Trees,
    Vectors,
    Output,
    /// Curves: made, divided, evaluated (artisan-core.md §12).
    Curves,
    /// Solids: extruded, revolved, combined.
    Solids,
    /// Measures of geometry: length, area, volume, closest points.
    Analysis,
    /// Moves, turns, mirrors and scales of geometry.
    Transform,
    /// Surfaces: extruded, swept, piped and divided (artisan-core.md §13).
    Surfaces,
    /// The parts of a body and where geometry meets: faces, edges,
    /// vertices, intersections.
    Topology,
    /// Textures as fields and their meshes (artisan-core.md §20).
    Fields,
    /// Things one can buy (docs/design/market-items.md).
    Items,
    /// Controllers, switches, sensors (docs/design/block-diagrams.md).
    Control,
    /// Shafts and rods with what stands on them.
    Machines,
    /// What stores and passes heat on.
    Heat,
}

/// What a node does with one run's data.
pub type RunFn = fn(&mut Call) -> Result<(), String>;

/// A node type.
#[derive(Clone, Debug)]
pub struct NodeDef {
    /// `"<namespace>.<name>@<version>"`.
    pub id: &'static str,
    pub title: &'static str,
    /// What it does, in one line (help and agents).
    pub summary: &'static str,
    pub group: Group,
    pub inputs: Vec<PortSpec>,
    pub outputs: Vec<PortSpec>,
    pub options: Vec<OptionSpec>,
    pub run: RunFn,
}

impl NodeDef {
    pub fn input(&self, name: &str) -> Option<&PortSpec> {
        self.inputs.iter().find(|p| p.name == name)
    }

    pub fn output(&self, name: &str) -> Option<&PortSpec> {
        self.outputs.iter().find(|p| p.name == name)
    }

    /// Does any input take the whole tree (the node runs once)?
    pub fn takes_trees(&self) -> bool {
        self.inputs.iter().any(|p| p.access == Access::Tree)
    }
}

/// The data of one input in one run.
#[derive(Clone, Debug)]
pub enum Input {
    Item(Value),
    List(Vec<Value>),
    Tree(Tree),
}

/// What one run gives on one output.
#[derive(Clone, Debug, Default)]
pub enum Output {
    #[default]
    None,
    Item(Value),
    List(Vec<Value>),
    Tree(Tree),
}

/// One run of a node: its inputs, converted to the port types, and where
/// it puts its outputs.
pub struct Call<'a> {
    pub(crate) def: &'a NodeDef,
    pub(crate) inputs: Vec<Input>,
    pub(crate) outputs: Vec<Output>,
    pub(crate) options: &'a BTreeMap<String, Value>,
    pub(crate) warnings: &'a mut Vec<String>,
    pub(crate) cancel: &'a CancelToken,
}

impl<'a> Call<'a> {
    /// A call outside an executor (tests, other front ends).
    pub fn new(
        def: &'a NodeDef,
        inputs: Vec<Input>,
        options: &'a BTreeMap<String, Value>,
        warnings: &'a mut Vec<String>,
        cancel: &'a CancelToken,
    ) -> Call<'a> {
        Call {
            def,
            outputs: vec![Output::None; def.outputs.len()],
            inputs,
            options,
            warnings,
            cancel,
        }
    }

    pub fn into_outputs(self) -> Vec<Output> {
        self.outputs
    }

    /// The id of the node type that runs.
    pub fn id(&self) -> &'static str {
        self.def.id
    }

    /// The name of input `i`, for messages.
    pub fn port(&self, i: usize) -> &'static str {
        self.def.inputs.get(i).map_or("?", |p| p.name)
    }

    /// The place of the input `name`, of a block with ports of its own.
    pub fn input_named(&self, name: &str) -> Option<usize> {
        self.def.inputs.iter().position(|p| p.name == name)
    }

    /// The place of the output `name`.
    pub fn output_named(&self, name: &str) -> Option<usize> {
        self.def.outputs.iter().position(|p| p.name == name)
    }

    /// The option `name` of the node itself, which its type need not know: a
    /// host hands values over this way.
    pub fn handed(&self, name: &str) -> Option<Value> {
        self.options.get(name).cloned()
    }

    /// How many outputs the block has.
    pub fn output_count(&self) -> usize {
        self.outputs.len()
    }

    pub fn value(&self, i: usize) -> Result<&Value, String> {
        match self.inputs.get(i) {
            Some(Input::Item(v)) => Ok(v),
            Some(Input::List(l)) => l
                .first()
                .ok_or_else(|| format!("input '{}' is empty", self.port(i))),
            Some(Input::Tree(t)) => t
                .values()
                .next()
                .ok_or_else(|| format!("input '{}' is empty", self.port(i))),
            None => Err(format!("no input {i}")),
        }
    }

    pub fn num(&self, i: usize) -> Result<f64, String> {
        match convert(self.value(i)?, ValueType::Number)? {
            Value::Number(v) => Ok(v),
            _ => unreachable!("converted to a number"),
        }
    }

    pub fn int(&self, i: usize) -> Result<i64, String> {
        match convert(self.value(i)?, ValueType::Integer)? {
            Value::Integer(v) => Ok(v),
            _ => unreachable!("converted to an integer"),
        }
    }

    pub fn bool(&self, i: usize) -> Result<bool, String> {
        match convert(self.value(i)?, ValueType::Bool)? {
            Value::Bool(v) => Ok(v),
            _ => unreachable!("converted to a bool"),
        }
    }

    pub fn text(&self, i: usize) -> Result<String, String> {
        match convert(self.value(i)?, ValueType::Text)? {
            Value::Text(v) => Ok(v),
            _ => unreachable!("converted to text"),
        }
    }

    /// A point or a vector's coordinates.
    pub fn vec3(&self, i: usize) -> Result<DVec3, String> {
        match self.value(i)? {
            Value::Point(p) | Value::Vector(p) => Ok(*p),
            v => match convert(v, ValueType::Point)? {
                Value::Point(p) => Ok(p),
                _ => unreachable!("converted to a point"),
            },
        }
    }

    pub fn plane(&self, i: usize) -> Result<crate::value::Plane, String> {
        match convert(self.value(i)?, ValueType::Plane)? {
            Value::Plane(p) => Ok(p),
            _ => unreachable!("converted to a plane"),
        }
    }

    pub fn domain(&self, i: usize) -> Result<crate::value::Domain, String> {
        match convert(self.value(i)?, ValueType::Domain)? {
            Value::Domain(d) => Ok(d),
            _ => unreachable!("converted to a domain"),
        }
    }

    /// The curve, surface or body on input `i`.
    pub fn geometry(&self, i: usize) -> Result<crate::value::Geometry, String> {
        match self.value(i)? {
            Value::Geometry(g) => Ok(g.clone()),
            v => Err(format!(
                "input '{}' gives {}, not a curve, surface or body",
                self.port(i),
                v.ty().name()
            )),
        }
    }

    /// The list on a list input (a single item is a list of one).
    pub fn list(&self, i: usize) -> Vec<Value> {
        match self.inputs.get(i) {
            Some(Input::Item(v)) => vec![v.clone()],
            Some(Input::List(l)) => l.clone(),
            Some(Input::Tree(t)) => t.values().cloned().collect(),
            None => Vec::new(),
        }
    }

    /// The tree on a tree input.
    pub fn tree(&self, i: usize) -> Tree {
        match self.inputs.get(i) {
            Some(Input::Item(v)) => Tree::item(v.clone()),
            Some(Input::List(l)) => Tree::list(l.clone()),
            Some(Input::Tree(t)) => t.clone(),
            None => Tree::new(),
        }
    }

    /// Option `name`, or its default.
    pub fn option(&self, name: &str) -> Value {
        self.options
            .get(name)
            .cloned()
            .or_else(|| {
                self.def
                    .options
                    .iter()
                    .find(|o| o.name == name)
                    .map(|o| o.default.clone())
            })
            .unwrap_or(Value::Bool(false))
    }

    pub fn option_num(&self, name: &str) -> f64 {
        self.option(name).as_number().unwrap_or(0.0)
    }

    pub fn option_bool(&self, name: &str) -> bool {
        matches!(
            convert(&self.option(name), ValueType::Bool),
            Ok(Value::Bool(true))
        )
    }

    pub fn option_text(&self, name: &str) -> String {
        self.option(name).to_string()
    }

    pub fn set(&mut self, o: usize, v: Value) {
        self.outputs[o] = Output::Item(v);
    }

    pub fn set_list(&mut self, o: usize, v: Vec<Value>) {
        self.outputs[o] = Output::List(v);
    }

    pub fn set_tree(&mut self, o: usize, t: Tree) {
        self.outputs[o] = Output::Tree(t);
    }

    pub fn warn(&mut self, text: impl Into<String>) {
        let text = text.into();
        if !self.warnings.contains(&text) {
            self.warnings.push(text);
        }
    }

    /// Has the run been cancelled? Long nodes ask per iteration and stop.
    pub fn cancelled(&self) -> bool {
        self.cancel.is_cancelled()
    }
}
