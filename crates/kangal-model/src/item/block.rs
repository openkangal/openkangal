// SPDX-License-Identifier: AGPL-3.0-or-later
//! The block Catalogue: the items of one kind, and the one the design uses.
//! It has an output for each column and an input for each value its need
//! names (artisan-core.md §3, "Ports of a block's own"). Another item keeps
//! the wires.

use super::choose::{choose, Chosen, Order};
use super::need::{Need, Question};
use super::{store, Angles, Catalogue, Cell, Column, Kind};
use crate::artisan_nodes::opt;
use kangal_artisan::node::{Access, Call, Group, NodeDef, PortSpec};
use kangal_artisan::registry::ShapeFn;
use kangal_artisan::{Node, Registry, Value, ValueType as T};
use kangal_base::intern;

pub use store::CATALOGUE as DATA;

pub const CATALOGUE: &str = "item.catalogue@1";
/// The setting of a design graph that leaves the choice to its search.
pub const SEARCH: &str = "search";

/// The input and output that say how many of the item are used.
pub const COUNT: &str = "count";

/// The most different names of ports a program run keeps: far above what a
/// person types, and a file cannot fill the memory with them.
const MOST_NAMES: usize = 200_000;

/// The outputs every block of items has, before those of the columns.
const ITEM: usize = 0;
const FITS: usize = 1;
const SMALLER: usize = 2;
const LARGER: usize = 3;

/// The output with all values of a column.
pub fn list_port(column: &str) -> String {
    format!("all {column}")
}

/// The outputs a column may not be called.
const TAKEN: [&str; 5] = ["item", "fits", "next smaller", "next larger", COUNT];

/// The output of the column `name`.
pub fn column_port(name: &str) -> String {
    match TAKEN.contains(&name) {
        true => format!("{name} (column)"),
        false => name.to_owned(),
    }
}

/// Adds the port `name` unless one is called so already, or no name is left.
pub(crate) fn add(list: &mut Vec<PortSpec>, name: &str, ty: T, access: Access, summary: &str) {
    let name = intern::text_within(name, MOST_NAMES);
    let summary = intern::text_within(summary, MOST_NAMES).unwrap_or_default();
    if let Some(name) = name.filter(|n| list.iter().all(|p| p.name != *n)) {
        list.push(PortSpec::new(name, ty, access, summary));
    }
}

/// What the output of a column gives, in words.
fn says(c: &Column) -> String {
    match c.unit_in_graph() {
        "" => format!("{} of the item. Nothing: not known.", c.name),
        unit => format!("{} of the item, in {unit}. Nothing: not known.", c.name),
    }
}

fn ty(c: &Column) -> T {
    match c.kind {
        Kind::Number => T::Number,
        Kind::Text => T::Text,
    }
}

/// The ports the columns of `c` and the need of `node` ask for.
pub(super) fn shape(node: &Node, c: &Catalogue, def: &mut NodeDef) {
    let text = |name: &str| match node.options.get(name) {
        Some(Value::Text(t)) => t.as_str(),
        _ => "",
    };
    if let Ok(need) = Need::parse(text("need"), c) {
        for name in &need.inputs {
            let summary = "A value the need names.";
            add(&mut def.inputs, name, T::Any, Access::Item, summary);
        }
    }
    for column in &c.columns {
        let name = column_port(&column.name);
        add(
            &mut def.outputs,
            &name,
            ty(column),
            Access::Item,
            &says(column),
        );
    }
    if node.options.get("lists") == Some(&Value::Bool(true)) {
        for column in &c.columns {
            let name = list_port(&column.name);
            let summary =
                "The column of the whole catalogue, without the values that are not known.";
            add(&mut def.outputs, &name, ty(column), Access::List, summary);
        }
    }
}

fn shape_catalogue(node: &Node, def: &mut NodeDef) {
    if let Ok(c) = store::of_node(node) {
        shape(node, &c, def);
    }
}

/// The options and inputs of every block that chooses an item.
pub(super) fn base(def: &mut NodeDef) {
    let any = |name, summary| PortSpec::new(name, T::Any, Access::Item, summary);
    let text = |name, summary| PortSpec::new(name, T::Text, Access::Item, summary);
    def.inputs = vec![any(
        "item",
        "The item to use: its name, its order number, or its number from 1. Without one the item chosen in the block, else the best that fits the need.",
    )
    .default(Value::Text(String::new())),
    PortSpec::new(
        COUNT,
        T::Number,
        Access::Item,
        "How many of it go into the part list, or how much of one sold by the metre. 0: it is not bought here.",
    )
    .default(Value::Number(1.0))];
    def.outputs = vec![
        text("item", "The name of the item."),
        PortSpec::new(
            "fits",
            T::Text,
            Access::List,
            "The names of all items that fit the need, the best first.",
        ),
        text(
            "next smaller",
            "The item with the next lower value in the column of 'best'; without one the item before.",
        ),
        text(
            "next larger",
            "The item with the next higher value in the column of 'best'; without one the item after.",
        ),
        PortSpec::new(
            COUNT,
            T::Number,
            Access::Item,
            "How many of it are in the part list.",
        ),
    ];
    def.options = vec![
        opt(
            "chosen",
            Value::Text(String::new()),
            "The item used when the input 'item' has none. Empty: the best that fits the need.",
        ),
        opt(
            "need",
            Value::Text(String::new()),
            "What the item must keep: mass <= 160 and bore = 5 and maker <> \"X\". A number without a unit is in mm, in degrees, or in the unit of the column. A name that is no column becomes an input.",
        ),
        opt(
            "best",
            Value::Text(String::new()),
            "The column that decides between several items that fit. Empty: the first of them.",
        ),
        opt(
            "highest",
            Value::Bool(false),
            "The highest value is the best; off: the lowest.",
        ),
        opt(
            "lists",
            Value::Bool(false),
            "An output for each whole column too.",
        ),
        opt(
            SEARCH,
            Value::Bool(false),
            "Goal Search tries the items that fit the need and nothing else. The one chosen here is then not used.",
        ),
    ];
}

/// Puts what was chosen from `c` on the outputs, and gives the choice.
pub(super) fn run_on(call: &mut Call, c: &Catalogue, angles: Angles) -> Result<Chosen, String> {
    let need = Need::parse(&call.option_text("need"), c)?;
    let given: Vec<Value> = need
        .inputs
        .iter()
        .map(|n| given(call, n))
        .collect::<Result<_, _>>()?;
    let question = Question {
        need: &need,
        catalogue: c,
        given: &given,
        angles,
    };
    let best = call.option_text("best");
    let order = Order::of(&best, call.option_bool("highest"), c)?;
    let is_some = |v: &Value| !matches!(v, Value::Text(t) if t.trim().is_empty());
    let wired = call.value(0)?.clone();
    let searched = call.option_bool(SEARCH);
    let own = match searched {
        true => String::new(),
        false => call.option_text("chosen"),
    };
    let own = Value::Text(own);
    let wanted = [&wired, &own].into_iter().find(|v| is_some(v));
    let found = choose(&question, order, wanted)?;
    if searched && !found.fits.contains(&found.item) {
        // It names the item too: a list of them may be wired.
        return Err(found.warnings.join("; "));
    }
    let name = |i: usize| Value::Text(c.items[i].name.clone());
    call.set(ITEM, name(found.item));
    let count = call.input_named(COUNT).map_or(Ok(1.0), |i| call.num(i))?;
    if !count.is_finite() || count < 0.0 {
        return Err(format!("the count is {count}: give 0 or more"));
    }
    if let Some(at) = call.output_named(COUNT) {
        call.set(at, Value::Number(count));
    }
    call.set_list(FITS, found.fits.iter().map(|i| name(*i)).collect());
    for (port, item) in [(SMALLER, found.smaller), (LARGER, found.larger)] {
        if let Some(i) = item {
            call.set(port, name(i));
        }
    }
    for w in &found.warnings {
        call.warn(w.clone());
    }
    columns(call, c, &found, is_some(&wired) && !searched, angles);
    Ok(found)
}

/// The value given for the name `name` of a need.
fn given(call: &Call, name: &str) -> Result<Value, String> {
    match call.input_named(name) {
        Some(i) => call.value(i).cloned(),
        // Two inputs of one name: the need speaks of 'item' itself.
        None => Err(format!("the need names '{name}', which is no column")),
    }
}

/// The values of `item`, and the whole columns where they are asked for.
/// What is missing would shift the values behind it against those of other
/// columns: it is said where there may be several.
fn columns(call: &mut Call, c: &Catalogue, found: &Chosen, one_of_many: bool, angles: Angles) {
    let item = found.item;
    let value = |column: &Column, cell: &Cell| match cell {
        Cell::Number(v) => Value::Number(column.in_graph(*v, angles)),
        Cell::Text(t) => Value::Text(t.clone()),
    };
    for (k, column) in c.columns.iter().enumerate() {
        match (
            call.output_named(&column_port(&column.name)),
            c.cell(item, k),
        ) {
            (Some(port), Some(cell)) => call.set(port, value(column, cell)),
            (Some(_), None) if one_of_many => {
                let name = &c.items[item].name;
                call.warn(format!("{} is not known of {name}", column.name));
            }
            _ => {}
        }
        if let Some(port) = call.output_named(&list_port(&column.name)) {
            let all = (0..c.items.len()).filter_map(|i| c.cell(i, k));
            let all: Vec<Value> = all.map(|cell| value(column, cell)).collect();
            let missing = c.items.len() - all.len();
            if missing > 0 {
                let list = list_port(&column.name);
                call.warn(format!("'{list}' leaves out {missing} items: not known"));
            }
            call.set_list(port, all);
        }
    }
}

fn run(call: &mut Call) -> Result<(), String> {
    let c = store::kept(&call.option_text(DATA))?;
    run_on(call, &c, Angles::Radians).map(|_| ())
}

/// As [`run`], for a design graph.
fn run_in_degrees(call: &mut Call) -> Result<(), String> {
    let c = store::kept(&call.option_text(DATA))?;
    run_on(call, &c, Angles::Degrees).map(|_| ())
}

/// The block Catalogue of a design graph, whose wires carry degrees.
pub fn for_design() -> (NodeDef, ShapeFn) {
    let run = run_in_degrees;
    let mut def = NodeDef { run, ..catalogue() };
    // Such a graph is of no part: nothing is bought for it.
    def.inputs.retain(|p| p.name != COUNT);
    def.outputs.retain(|p| p.name != COUNT);
    (def, shape_catalogue)
}

fn catalogue() -> NodeDef {
    let mut def = NodeDef {
        id: CATALOGUE,
        title: "Catalogue",
        summary: "Items one can buy, of one kind, with what is known of them: gives the values of the one the design uses.",
        group: Group::Items,
        inputs: Vec::new(),
        outputs: Vec::new(),
        options: Vec::new(),
        run,
    };
    base(&mut def);
    def.options.push(opt(
        DATA,
        Value::Text(String::new()),
        "The items, as they are saved.",
    ));
    def
}

/// Adds the blocks of items to `r`.
pub fn register(r: &mut Registry) {
    r.add_shaped(catalogue(), shape_catalogue);
    r.add_shaped(super::standard::block(), super::standard::shape);
}
