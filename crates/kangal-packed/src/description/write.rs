// SPDX-License-Identifier: AGPL-3.0-or-later
//! Writing `modelDescription.xml`, of either version from the one form.

use super::{
    is_c_name, Changes, Description, Initial, Kind, Role, Sort, Unknown, Variable, Version,
};
use crate::units::BASE;
use crate::PackedError;
use std::fmt::Write as _;

/// The text of the file. Refused is what we have no use for: lists, texts,
/// bytes and clocks, and names of libraries that are none in C.
pub fn write(of: &Description) -> Result<String, PackedError> {
    let bad = |why: String| PackedError::Description(why);
    of.check().map_err(|fault| bad(fault.to_string()))?;
    for kind in of.in_step.iter().chain(&of.by_slopes) {
        if !is_c_name(&kind.identifier) {
            return Err(bad(format!(
                "'{}' is no name for a library",
                kind.identifier
            )));
        }
    }
    for v in &of.variables {
        let known = of.version == Version::Three || element_two(v.sort).is_some();
        if v.is_list || !v.sort.is_number() || !known {
            return Err(bad(format!("{} is not of a sort we give out", v.name)));
        }
    }
    let two = of.version == Version::Two;
    let mut out = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let mut root = Element::new(0, "fmiModelDescription");
    root.text("fmiVersion", if two { "2.0" } else { "3.0" });
    root.text("modelName", &of.name);
    root.text(if two { "guid" } else { "instantiationToken" }, &of.token);
    root.some("description", &of.text);
    root.some("author", &of.author);
    root.some("license", &of.license);
    root.some("generationTool", &of.tool);
    if two && of.indicators > 0 {
        root.text("numberOfEventIndicators", &of.indicators.to_string());
    }
    root.open(&mut out);
    // The order of the elements is part of the standard.
    if let Some(k) = &of.by_slopes {
        kind(&mut out, "ModelExchange", k, of.version);
    }
    if let Some(k) = &of.in_step {
        kind(&mut out, "CoSimulation", k, of.version);
    }
    units(&mut out, of);
    let mut experiment = Element::new(1, "DefaultExperiment");
    let e = of.experiment;
    experiment.number("startTime", e.start);
    experiment.number("stopTime", e.stop);
    experiment.number("tolerance", e.tolerance);
    experiment.number("stepSize", e.step);
    if experiment.has_any() {
        experiment.close(&mut out);
    }
    out.push_str("  <ModelVariables>\n");
    for v in &of.variables {
        variable(&mut out, of, v);
    }
    out.push_str("  </ModelVariables>\n  <ModelStructure>\n");
    structure(&mut out, of);
    out.push_str("  </ModelStructure>\n</fmiModelDescription>\n");
    Ok(out)
}

/// An element in the making: its place and its attributes.
struct Element {
    text: String,
    start: usize,
}

impl Element {
    fn new(depth: usize, name: &str) -> Element {
        let text = format!("{}<{name}", "  ".repeat(depth));
        let start = text.len();
        Element { text, start }
    }

    fn has_any(&self) -> bool {
        self.text.len() > self.start
    }

    fn text(&mut self, name: &str, value: &str) {
        let _ = write!(self.text, " {name}=\"{}\"", escaped(value));
    }

    /// Nothing when it is empty.
    fn some(&mut self, name: &str, value: &str) {
        if !value.is_empty() {
            self.text(name, value);
        }
    }

    /// Every digit of it.
    fn number(&mut self, name: &str, value: Option<f64>) {
        if let Some(v) = value {
            self.text(name, &v.to_string());
        }
    }

    fn on(&mut self, name: &str, value: bool) {
        if value {
            self.text(name, "true");
        }
    }

    fn open(self, out: &mut String) {
        out.push_str(&self.text);
        out.push_str(">\n");
    }

    fn close(self, out: &mut String) {
        out.push_str(&self.text);
        out.push_str("/>\n");
    }
}

/// Line ends too: a reader makes them spaces otherwise.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' => out.push_str("&#10;"),
            '\t' => out.push_str("&#9;"),
            // XML has no other control characters at all.
            c if c.is_control() => out.push(' '),
            c => out.push(c),
        }
    }
    out
}

fn kind(out: &mut String, name: &str, of: &Kind, version: Version) {
    let mut own = Element::new(1, name);
    own.text("modelIdentifier", &of.identifier);
    own.on("needsExecutionTool", of.needs_tool);
    own.on("canBeInstantiatedOnlyOncePerProcess", of.once);
    let state = match version {
        Version::Two => "canGetAndSetFMUstate",
        Version::Three => "canGetAndSetFMUState",
    };
    own.on(state, of.keeps_state);
    if name == "CoSimulation" {
        own.on("canHandleVariableCommunicationStepSize", of.any_step);
        // 2.0 has no such attribute.
        if version == Version::Three {
            own.number("fixedInternalStepSize", of.inner_step);
        }
    }
    own.close(out);
}

fn units(out: &mut String, of: &Description) {
    if of.units.is_empty() {
        return;
    }
    out.push_str("  <UnitDefinitions>\n");
    for unit in &of.units {
        let mut own = Element::new(2, "Unit");
        own.text("name", &unit.name);
        let Some(b) = &unit.base else {
            own.close(out);
            continue;
        };
        own.open(out);
        let mut base = Element::new(3, "BaseUnit");
        for (power, name) in b.powers.iter().zip(BASE) {
            if *power != 0 {
                base.text(name, &power.to_string());
            }
        }
        base.number("factor", Some(b.factor).filter(|f| *f != 1.0));
        base.number("offset", Some(b.offset).filter(|o| *o != 0.0));
        base.close(out);
        out.push_str("    </Unit>\n");
    }
    out.push_str("  </UnitDefinitions>\n");
}

/// The name of a sort in 2.0, which has fewer.
fn element_two(sort: Sort) -> Option<&'static str> {
    Some(match sort {
        Sort::Float64 => "Real",
        Sort::Int32 => "Integer",
        Sort::Boolean => "Boolean",
        Sort::Enumeration => "Enumeration",
        _ => return None,
    })
}

fn element_three(sort: Sort) -> &'static str {
    match sort {
        Sort::Float64 => "Float64",
        Sort::Float32 => "Float32",
        Sort::Int8 => "Int8",
        Sort::UInt8 => "UInt8",
        Sort::Int16 => "Int16",
        Sort::UInt16 => "UInt16",
        Sort::Int32 => "Int32",
        Sort::UInt32 => "UInt32",
        Sort::Int64 => "Int64",
        Sort::UInt64 => "UInt64",
        Sort::Boolean => "Boolean",
        Sort::Enumeration => "Enumeration",
        Sort::String => "String",
        Sort::Binary => "Binary",
        Sort::Clock => "Clock",
    }
}

/// How the structure and the slopes name a variable.
fn named(of: &Description, place: usize) -> String {
    match of.version {
        Version::Two => (place + 1).to_string(),
        Version::Three => of.variables[place].reference.to_string(),
    }
}

fn variable(out: &mut String, of: &Description, v: &Variable) {
    let two = of.version == Version::Two;
    let mut own = match two {
        true => Element::new(2, "ScalarVariable"),
        false => Element::new(2, element_three(v.sort)),
    };
    own.text("name", &v.name);
    own.text("valueReference", &v.reference.to_string());
    own.some("description", &v.text);
    let role = match v.role {
        Role::Parameter => "parameter",
        Role::CalculatedParameter => "calculatedParameter",
        Role::StructuralParameter => "structuralParameter",
        Role::Input => "input",
        Role::Output => "output",
        Role::Local => "local",
        Role::Independent => "independent",
    };
    own.text("causality", role);
    let changes = match v.changes {
        Changes::Never => "constant",
        Changes::Fixed => "fixed",
        Changes::Tunable => "tunable",
        Changes::Discrete => "discrete",
        Changes::Continuous => "continuous",
    };
    own.text("variability", changes);
    match v.initial {
        // An input of 2.0 must not have one.
        _ if two && v.role == Role::Input => {}
        Some(Initial::Exact) => own.text("initial", "exact"),
        Some(Initial::Approx) => own.text("initial", "approx"),
        Some(Initial::Calculated) => own.text("initial", "calculated"),
        None => {}
    }
    // Of these three sorts 3.0 has the values in the variable itself, 2.0 in
    // an element below.
    if !two {
        values(&mut own, of, v);
        own.close(out);
        return;
    }
    own.open(out);
    let mut holds = Element::new(3, element_two(v.sort).unwrap_or("Real"));
    values(&mut holds, of, v);
    holds.close(out);
    out.push_str("    </ScalarVariable>\n");
}

fn values(own: &mut Element, of: &Description, v: &Variable) {
    if let Some(unit) = &v.unit {
        own.text("unit", unit);
    }
    own.number("min", v.min);
    own.number("max", v.max);
    if let Some(start) = &v.start {
        own.text("start", start);
    }
    if let Some(place) = v.slope_of {
        own.text("derivative", &named(of, place));
    }
}

fn structure(out: &mut String, of: &Description) {
    let two = of.version == Version::Two;
    let own = &of.structure;
    let lists = [
        ("Outputs", "Output", &own.outputs),
        ("Derivatives", "ContinuousStateDerivative", &own.slopes),
        ("InitialUnknowns", "InitialUnknown", &own.at_start),
    ];
    for (list, one, unknowns) in lists {
        if two && !unknowns.is_empty() {
            let _ = writeln!(out, "    <{list}>");
        }
        for u in unknowns {
            unknown(out, of, if two { "Unknown" } else { one }, u);
        }
        if two && !unknowns.is_empty() {
            let _ = writeln!(out, "    </{list}>");
        }
    }
}

fn unknown(out: &mut String, of: &Description, name: &str, u: &Unknown) {
    let two = of.version == Version::Two;
    let mut own = Element::new(if two { 3 } else { 2 }, name);
    let key = if two { "index" } else { "valueReference" };
    own.text(key, &named(of, u.variable));
    if let Some(depends) = &u.depends {
        let list: Vec<String> = depends.iter().map(|d| named(of, *d)).collect();
        own.text("dependencies", &list.join(" "));
    }
    own.close(out);
}
