// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reading `modelDescription.xml`. Definitions of a document type are refused
//! by the reader of XML: nothing outside the file is fetched. What a file does
//! not say has the value the standard gives it.

use super::{
    Changes, Description, Experiment, Initial, Kind, Role, Sort, Structure, Unknown, Variable,
    Version,
};
use crate::units::{Base, Unit, BASE};
use crate::PackedError;
use roxmltree::{Document, Node};
use std::collections::HashMap;

fn bad(why: impl Into<String>) -> PackedError {
    PackedError::Description(why.into())
}

/// Reads the description and looks whether it holds together.
pub fn read(text: &str) -> Result<Description, PackedError> {
    // A mark of the byte order is no part of the text.
    let text = text.trim_start_matches('\u{feff}');
    let xml = Document::parse(text).map_err(|e| bad(e.to_string()))?;
    let root = xml.root_element();
    if root.tag_name().name() != "fmiModelDescription" {
        return Err(bad("it is of something else"));
    }
    let version = match root.attribute("fmiVersion").unwrap_or_default() {
        "2.0" => Version::Two,
        // 3.0.1 and later ones of the line change no meaning.
        v if v == "3.0" || v.starts_with("3.0.") => Version::Three,
        v => return Err(bad(format!("version '{v}' is not 2.0 or 3.0"))),
    };
    let token = match version {
        Version::Two => "guid",
        Version::Three => "instantiationToken",
    };
    let types = types(root);
    let mut variables = Vec::new();
    let mut slopes = Vec::new();
    for node in elements(child(root, "ModelVariables")) {
        let (own, slope) = match version {
            Version::Two => variable_two(node, &types)?,
            Version::Three => match variable_three(node, &types)? {
                Some(own) => own,
                None => continue,
            },
        };
        variables.push(own);
        slopes.push(slope);
    }
    let places = Places {
        version,
        of: by_reference(&variables),
        count: variables.len(),
    };
    for (v, slope) in variables.iter_mut().zip(slopes) {
        if let Some(of) = slope {
            v.slope_of = Some(places.find(of, &v.name)?);
        }
    }
    let out = Description {
        version,
        name: need(root, "modelName")?.to_owned(),
        token: need(root, token)?.to_owned(),
        text: text_of(root, "description"),
        tool: text_of(root, "generationTool"),
        author: text_of(root, "author"),
        license: text_of(root, "license"),
        in_step: child(root, "CoSimulation").map(kind).transpose()?,
        by_slopes: child(root, "ModelExchange").map(kind).transpose()?,
        indicators: indicators(root, version)?,
        units: units(root)?,
        experiment: experiment(root)?,
        structure: structure(root, &places)?,
        variables,
    };
    out.check()
        .map_err(|fault| bad(fault.to_string()))
        .map(|()| out)
}

fn child<'a, 'i>(of: Node<'a, 'i>, name: &str) -> Option<Node<'a, 'i>> {
    of.children().find(|c| c.tag_name().name() == name)
}

fn elements<'a, 'i>(of: Option<Node<'a, 'i>>) -> impl Iterator<Item = Node<'a, 'i>> {
    of.into_iter()
        .flat_map(|n| n.children())
        .filter(|n| n.is_element())
}

fn need<'a>(of: Node<'a, '_>, name: &str) -> Result<&'a str, PackedError> {
    of.attribute(name)
        .ok_or_else(|| bad(format!("{} has no {name}", of.tag_name().name())))
}

fn text_of(of: Node, name: &str) -> String {
    of.attribute(name).unwrap_or_default().to_owned()
}

/// A number written there; none: nothing is written.
fn number<T: std::str::FromStr>(of: Node, name: &str) -> Result<Option<T>, PackedError> {
    let Some(text) = of.attribute(name) else {
        return Ok(None);
    };
    let read = text.trim().parse().ok();
    let why = || bad(format!("{name} = '{text}' is no such number"));
    read.map(Some).ok_or_else(why)
}

fn is_on(of: Node, name: &str) -> bool {
    matches!(of.attribute(name), Some("true" | "1"))
}

fn kind(of: Node) -> Result<Kind, PackedError> {
    Ok(Kind {
        identifier: need(of, "modelIdentifier")?.to_owned(),
        needs_tool: is_on(of, "needsExecutionTool"),
        any_step: is_on(of, "canHandleVariableCommunicationStepSize"),
        keeps_state: is_on(of, "canGetAndSetFMUstate") || is_on(of, "canGetAndSetFMUState"),
        once: is_on(of, "canBeInstantiatedOnlyOncePerProcess"),
        inner_step: number(of, "fixedInternalStepSize")?,
    })
}

fn indicators(root: Node, version: Version) -> Result<usize, PackedError> {
    Ok(match version {
        Version::Two => number(root, "numberOfEventIndicators")?.unwrap_or(0),
        Version::Three => elements(child(root, "ModelStructure"))
            .filter(|n| n.tag_name().name() == "EventIndicator")
            .count(),
    })
}

fn experiment(root: Node) -> Result<Experiment, PackedError> {
    let Some(own) = child(root, "DefaultExperiment") else {
        return Ok(Experiment::default());
    };
    Ok(Experiment {
        start: number(own, "startTime")?,
        stop: number(own, "stopTime")?,
        tolerance: number(own, "tolerance")?,
        step: number(own, "stepSize")?,
    })
}

fn units(root: Node) -> Result<Vec<Unit>, PackedError> {
    let mut out = Vec::new();
    for own in elements(child(root, "UnitDefinitions")) {
        let base = match child(own, "BaseUnit") {
            None => None,
            Some(b) => {
                let mut base = Base::default();
                for (power, name) in base.powers.iter_mut().zip(BASE) {
                    *power = number(b, name)?.unwrap_or(0);
                }
                base.factor = number(b, "factor")?.unwrap_or(1.0);
                base.offset = number(b, "offset")?.unwrap_or(0.0);
                Some(base)
            }
        };
        let name = need(own, "name")?.to_owned();
        out.push(Unit { name, base });
    }
    Ok(out)
}

/// The unit and the limits a type gives to the variables declared with it.
#[derive(Clone, Default)]
struct Type {
    unit: Option<String>,
    min: Option<f64>,
    max: Option<f64>,
}

type Types = HashMap<String, Type>;

fn types(root: Node) -> Types {
    let mut out = Types::new();
    for own in elements(child(root, "TypeDefinitions")) {
        // 2.0 has the values in an element below, 3.0 in this one.
        let holds = own.children().find(|c| c.is_element());
        let holds = holds.filter(|_| own.tag_name().name() == "SimpleType");
        let holds = holds.unwrap_or(own);
        let read = |name: &str| holds.attribute(name).and_then(|v| v.trim().parse().ok());
        if let Some(name) = own.attribute("name") {
            let of = Type {
                unit: holds.attribute("unit").map(str::to_owned),
                min: read("min"),
                max: read("max"),
            };
            out.insert(name.to_owned(), of);
        }
    }
    out
}

/// A variable and what its slope is of, as the file counts.
type Read = (Variable, Option<u32>);

/// `of` names it, `holds` has its values.
fn variable(
    of: Node,
    holds: Node,
    sort: Sort,
    types: &Types,
    three: bool,
) -> Result<Read, PackedError> {
    let name = need(of, "name")?.to_owned();
    let refuse = |what: &str, v: &str| bad(format!("{name}: {what} '{v}' is not known"));
    let role = match of.attribute("causality").unwrap_or("local") {
        "parameter" => Role::Parameter,
        "calculatedParameter" => Role::CalculatedParameter,
        "structuralParameter" if three => Role::StructuralParameter,
        "input" => Role::Input,
        "output" => Role::Output,
        "local" => Role::Local,
        "independent" => Role::Independent,
        v => return Err(refuse("causality", v)),
    };
    let is_real = matches!(sort, Sort::Float64 | Sort::Float32);
    let usual = match is_real || !three {
        true => "continuous",
        false => "discrete",
    };
    let changes = match of.attribute("variability").unwrap_or(usual) {
        "constant" => Changes::Never,
        "fixed" => Changes::Fixed,
        "tunable" => Changes::Tunable,
        "discrete" => Changes::Discrete,
        "continuous" => Changes::Continuous,
        v => return Err(refuse("variability", v)),
    };
    let initial = match of.attribute("initial") {
        Some("exact") => Some(Initial::Exact),
        Some("approx") => Some(Initial::Approx),
        Some("calculated") => Some(Initial::Calculated),
        Some(v) => return Err(refuse("initial", v)),
        None => match (role, changes) {
            (Role::Independent, _) => None,
            (Role::Input, _) if !three => None,
            (Role::Input | Role::Parameter | Role::StructuralParameter, _) => Some(Initial::Exact),
            (_, Changes::Never) => Some(Initial::Exact),
            _ => Some(Initial::Calculated),
        },
    };
    let declared = holds.attribute("declaredType").and_then(|t| types.get(t));
    let declared = declared.cloned().unwrap_or_default();
    let slope = number(holds, "derivative")?;
    // Texts and bytes begin as elements below in 3.0.
    let below = child(holds, "Start").and_then(|s| s.attribute("value"));
    let out = Variable {
        reference: number(of, "valueReference")?
            .ok_or_else(|| bad(format!("{name} has no valueReference")))?,
        text: text_of(of, "description"),
        sort,
        role,
        changes,
        initial,
        start: holds.attribute("start").or(below).map(str::to_owned),
        unit: holds.attribute("unit").map(str::to_owned).or(declared.unit),
        min: number_or_none(holds, "min", sort)?.or(declared.min),
        max: number_or_none(holds, "max", sort)?.or(declared.max),
        slope_of: None,
        is_list: child(holds, "Dimension").is_some(),
        name,
    };
    Ok((out, slope))
}

/// Limits are of numbers only.
fn number_or_none(of: Node, name: &str, sort: Sort) -> Result<Option<f64>, PackedError> {
    match sort.is_number() {
        true => number(of, name),
        false => Ok(None),
    }
}

fn variable_two(of: Node, types: &Types) -> Result<Read, PackedError> {
    let sorts = [
        ("Real", Sort::Float64),
        ("Integer", Sort::Int32),
        ("Boolean", Sort::Boolean),
        ("Enumeration", Sort::Enumeration),
        ("String", Sort::String),
    ];
    let found = sorts
        .into_iter()
        .find_map(|(name, sort)| Some((child(of, name)?, sort)));
    let (holds, sort) = found.ok_or_else(|| {
        let name = of.attribute("name").unwrap_or("a variable");
        bad(format!("{name} is of no known sort"))
    })?;
    variable(of, holds, sort, types, false)
}

/// None: an element that is no variable.
fn variable_three(of: Node, types: &Types) -> Result<Option<Read>, PackedError> {
    let sort = match of.tag_name().name() {
        "Float64" => Sort::Float64,
        "Float32" => Sort::Float32,
        "Int8" => Sort::Int8,
        "UInt8" => Sort::UInt8,
        "Int16" => Sort::Int16,
        "UInt16" => Sort::UInt16,
        "Int32" => Sort::Int32,
        "UInt32" => Sort::UInt32,
        "Int64" => Sort::Int64,
        "UInt64" => Sort::UInt64,
        "Boolean" => Sort::Boolean,
        "Enumeration" => Sort::Enumeration,
        "String" => Sort::String,
        "Binary" => Sort::Binary,
        "Clock" => Sort::Clock,
        _ => return Ok(None),
    };
    variable(of, of, sort, types, true).map(Some)
}

/// Finds a variable as the structure names it: 2.0 counts the list from 1,
/// 3.0 says the reference.
struct Places {
    version: Version,
    of: HashMap<u32, usize>,
    count: usize,
}

fn by_reference(all: &[Variable]) -> HashMap<u32, usize> {
    let mut out = HashMap::new();
    for (i, v) in all.iter().enumerate() {
        // The first of several names of one value.
        out.entry(v.reference).or_insert(i);
    }
    out
}

impl Places {
    fn find(&self, named: u32, by: &str) -> Result<usize, PackedError> {
        let found = match self.version {
            Version::Two => (named as usize).checked_sub(1).filter(|i| *i < self.count),
            Version::Three => self.of.get(&named).copied(),
        };
        found.ok_or_else(|| bad(format!("{by} names variable {named}, which is not there")))
    }
}

fn structure(root: Node, places: &Places) -> Result<Structure, PackedError> {
    let own = child(root, "ModelStructure");
    let unknown = |n: Node| -> Result<Unknown, PackedError> {
        let name = match places.version {
            Version::Two => "index",
            Version::Three => "valueReference",
        };
        let by = "the structure";
        let named = number(n, name)?.ok_or_else(|| bad(format!("{by} has no {name}")))?;
        let depends = match n.attribute("dependencies") {
            None => None,
            Some(list) => {
                let read = |t: &str| {
                    let id = t.parse().map_err(|_| bad(format!("{by}: '{t}'")))?;
                    places.find(id, by)
                };
                Some(
                    list.split_whitespace()
                        .map(read)
                        .collect::<Result<Vec<_>, _>>()?,
                )
            }
        };
        Ok(Unknown {
            variable: places.find(named, by)?,
            depends,
        })
    };
    let list = |two: &str, three: &str| -> Result<Vec<Unknown>, PackedError> {
        match places.version {
            Version::Two => elements(own.and_then(|n| child(n, two)))
                .map(unknown)
                .collect(),
            Version::Three => elements(own)
                .filter(|n| n.tag_name().name() == three)
                .map(unknown)
                .collect(),
        }
    };
    Ok(Structure {
        outputs: list("Outputs", "Output")?,
        slopes: list("Derivatives", "ContinuousStateDerivative")?,
        at_start: list("InitialUnknowns", "InitialUnknown")?,
    })
}
