// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block Standard Part: a catalogue whose items are the sizes of a
//! family of the standard library (`kangal_standard`), with the solid of the
//! one chosen. The tables of the library are read, not copied: the graph
//! keeps the family and the choice alone.

use super::block::{base, column_port, run_on, shape as column_shape};
use super::{Angles, Catalogue, Cell, Column, Item, Kind};
use crate::artisan_geometry::Shape;
use crate::artisan_nodes::{kplane, num, opt, port, xy};
use glam::DMat3;
use kangal_artisan::node::{Access, Call, Group, NodeDef, PortSpec};
use kangal_artisan::{Node, Value, ValueType as T};
use kangal_base::intern;
use kangal_kernel::transform::Transform;
use kangal_standard::catalogue::{all, family};
use kangal_standard::part::Groove;
use kangal_standard::{Choice, Data, Family};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, PoisonError};

pub const STANDARD: &str = "item.standard@1";
/// The setting that names the family.
pub const FAMILY: &str = "family";
/// The setting for the property class.
pub const CLASS: &str = "class";

const PLANE: &str = "plane";
const LENGTH: &str = "length";
const BODY: &str = "body";
pub(super) const MASS: &str = "mass";

/// The standard hole a screw passes: fine, medium, coarse.
const MEDIUM: usize = 1;

type Known = (&'static str, &'static str, Cell);

/// What is known of a part, column by column: name, unit, value.
fn known(data: &Data) -> Vec<Known> {
    let mm = |name, v: f64| (name, "mm", Cell::Number(v));
    let mut out: Vec<Known> = Vec::new();
    if let Some(t) = &data.thread {
        out.push(("Thread", "", Cell::Text(t.size.name.to_owned())));
    }
    // A length is chosen, not one of the size.
    let own = data.dimensions.iter().filter(|d| d.name != "Length");
    out.extend(own.map(|d| (d.name, d.unit_text(), Cell::Number(d.value))));
    if let Some(t) = &data.thread {
        out.extend(t.clearance.map(|c| mm("Clearance hole", c[MEDIUM])));
        out.push(mm("Tap drill", t.tap_drill));
        let area = Cell::Number(t.stress_area);
        out.push(("Stress area", "mm\u{b2}", area));
    }
    if data.seat.diameter > 0.0 {
        out.push(mm("Seat diameter", data.seat.diameter));
    }
    for g in &data.grooves {
        out.extend(match *g {
            Groove::Round {
                floor,
                width,
                to_end,
            } => [
                mm("Groove diameter", floor),
                mm("Groove width", width),
                mm("Groove to the end of the shaft", to_end),
            ],
            Groove::Keyway { width, shaft, hub } => [
                mm("Keyway width", width),
                mm("Keyway depth in the shaft", shaft),
                mm("Keyway depth in the hub", hub),
            ],
        });
    }
    let ratings = data.ratings.iter();
    out.extend(ratings.map(|r| (r.name, "N", Cell::Number(r.force))));
    out
}

/// The sizes of `f` as a catalogue. A dimension some sizes do not have is
/// not known of these.
fn made(f: &dyn Family) -> Catalogue {
    let about = f.about();
    let mut out = Catalogue {
        name: about.name.to_owned(),
        ..Catalogue::default()
    };
    for size in f.sizes() {
        let Ok(data) = kangal_standard::data(&Choice::new(about.id, size)) else {
            continue;
        };
        let mut cells = vec![None; out.columns.len()];
        for (name, unit, cell) in known(&data) {
            let at = out.columns.iter().position(|c| c.name == name);
            let at = at.unwrap_or_else(|| {
                let kind = match cell {
                    Cell::Number(_) => Kind::Number,
                    Cell::Text(_) => Kind::Text,
                };
                out.columns.push(Column::new(name, kind, unit));
                cells.push(None);
                out.columns.len() - 1
            });
            cells[at] = cells[at].take().or(Some(cell));
        }
        let name = size.to_owned();
        out.items.push(Item { name, cells });
    }
    for i in &mut out.items {
        i.cells.resize(out.columns.len(), None);
    }
    out
}

/// The catalogue of the family `id`, made once.
pub fn of_family(id: &str) -> Result<Arc<Catalogue>, String> {
    static MADE: Mutex<BTreeMap<&'static str, Arc<Catalogue>>> = Mutex::new(BTreeMap::new());
    let own = family(id).ok_or_else(|| match id {
        "" => "choose a family of standard parts".to_owned(),
        _ => format!("there is no family of standard parts '{id}'"),
    })?;
    let mut all = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    let kept = all.entry(own.about().id);
    Ok(kept.or_insert_with(|| Arc::new(made(own))).clone())
}

/// The families by name and standard, for a list to choose from: id, name.
pub fn families() -> impl Iterator<Item = (&'static str, String)> {
    all().iter().map(|f| {
        let a = f.about();
        let group = a.group.name();
        (a.id, format!("{group}: {} {}", a.name, a.standard))
    })
}

fn family_of(node: &Node) -> &str {
    match node.options.get(FAMILY) {
        Some(Value::Text(t)) => t,
        _ => usual_family(),
    }
}

fn usual_family() -> &'static str {
    all().first().map_or("", |f| f.about().id)
}

/// The catalogue the block `node` chooses from.
pub fn of_node(node: &Node) -> Result<Arc<Catalogue>, String> {
    of_family(family_of(node))
}

/// The property classes the block `node` may have, the usual one first.
pub fn classes(node: &Node) -> &'static [&'static str] {
    family(family_of(node)).map_or(&[], |f| f.classes())
}

/// The ports of the family's own values and dimensions.
pub(super) fn shape(node: &Node, def: &mut NodeDef) {
    let id = family_of(node);
    if let Some(f) = family(id) {
        // Every size takes the same values; only the usual ones differ.
        let size = f.sizes().first().copied().unwrap_or_default();
        for i in f.inputs(size) {
            let unit = if i.length { ", in mm" } else { "" };
            let summary = intern::text(&format!("{}{unit}; 0: the usual one of the size.", i.name));
            def.inputs
                .push(port(i.name, T::Number, summary).default(num(0.0)));
        }
    }
    if let Ok(c) = of_family(id) {
        column_shape(node, &c, def);
    }
}

/// The choice of the block in the words of the library.
fn choice(call: &Call, f: &dyn Family, size: &str) -> Result<Choice, String> {
    let mut out = Choice::new(f.about().id, size);
    let length = call.input_named(LENGTH).map_or(Ok(0.0), |i| call.num(i))?;
    if length > 0.0 {
        out.length = Some(length);
    }
    let class = call.option_text(CLASS);
    if !class.trim().is_empty() {
        out.class = Some(class.trim().to_owned());
    }
    for i in f.inputs(size) {
        let given = call
            .input_named(i.name)
            .map_or(Ok(0.0), |at| call.num(at))?;
        if given != 0.0 {
            out = out.with(i.key, given);
        }
    }
    Ok(out)
}

fn run(call: &mut Call) -> Result<(), String> {
    let id = call.option_text(FAMILY);
    let c = of_family(&id)?;
    let f = family(&id).ok_or("there is no such family")?;
    let found = run_on(call, &c, Angles::Radians)?;
    let choice = choice(call, f, &c.items[found.item].name)?;
    let (_, full) = kangal_standard::catalogue::complete(&choice).map_err(|e| e.to_string())?;
    let data = kangal_standard::data(&full).map_err(|e| e.to_string())?;
    // Some dimensions follow the length and the values given.
    for (name, _, cell) in known(&data) {
        let port = call.output_named(&column_port(name));
        if let (Some(port), Cell::Number(v)) = (port, cell) {
            call.set(port, num(v));
        }
    }
    let set = |call: &mut Call, name: &str, v: Value| {
        if let Some(at) = call.output_named(name) {
            call.set(at, v);
        }
    };
    set(call, "designation", Value::Text(data.designation));
    if let Some(length) = full.length {
        set(call, LENGTH, num(length));
    }
    let mass = kangal_standard::mass(&full).map_err(|e| e.to_string())?;
    set(call, MASS, num(mass));
    let at = call.input_named(PLANE).ok_or("the block has no plane")?;
    let plane = kplane(&call.plane(at)?)?;
    let turn = DMat3::from_cols(plane.x, plane.y, plane.normal());
    let place = Transform::from_parts(turn, plane.origin);
    let place = place.ok_or("the plane has no square axes")?;
    let solid = kangal_standard::shape(&full).map_err(|e| e.to_string())?;
    let body = Shape::of_body(solid.solid.transformed(&place))?;
    set(call, BODY, body.into_value());
    Ok(())
}

pub(super) fn block() -> NodeDef {
    let mut def = NodeDef {
        id: STANDARD,
        title: "Standard Part",
        summary: "A screw, a nut, a bearing, a tube or another part of the standard library: its dimensions, holes, mass and solid, for the size chosen or the one that fits a need.",
        group: Group::Items,
        inputs: Vec::new(),
        outputs: Vec::new(),
        options: Vec::new(),
        run,
    };
    base(&mut def);
    def.inputs.push(
        port(
            PLANE,
            T::Plane,
            "Where it stands: its axis is the normal, its seat lies on the plane.",
        )
        .default(xy()),
    );
    def.inputs.push(
        port(
            LENGTH,
            T::Number,
            "Its length in mm, where it has one; 0: a usual one.",
        )
        .default(num(0.0)),
    );
    let out = |name, ty, summary| PortSpec::new(name, ty, Access::Item, summary);
    def.outputs.extend([
        out("designation", T::Text, "As it is written on an order."),
        out(LENGTH, T::Number, "Its length in mm, where it has one."),
        out(MASS, T::Number, "Its mass in kg."),
        out(BODY, T::Body, "Its solid, on the plane."),
    ]);
    let text = |t: &str| Value::Text(t.to_owned());
    def.options.insert(
        0,
        opt(FAMILY, text(usual_family()), "What kind of standard part."),
    );
    def.options.push(opt(
        CLASS,
        text(""),
        "Its property class, where it has some. Empty: the usual one.",
    ));
    def
}
