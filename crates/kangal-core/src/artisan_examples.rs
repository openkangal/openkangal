// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ready Artisan graphs that open from the workbench's start page
//! (docs/design/artisan-core.md §16): each makes a valid solid and shows a
//! way of working. They are written as a graph is drawn: blocks by column
//! and row, then wires.

use crate::artisan::{ArtisanEdit, Fragment, EXPRESSION, OUTPUT};
use crate::doc::FeatureId;
use crate::session::Session;
use kangal_artisan::graph::Group;
use kangal_artisan::{Node, NodeId, PortRef, Value, Wire};

mod market;
mod parts;
mod shapes;

/// A ready graph.
pub struct Example {
    pub key: &'static str,
    pub title: &'static str,
    /// What it shows, in one line.
    pub summary: &'static str,
    make: fn(&mut Draft),
}

pub const EXAMPLES: &[Example] = &[
    Example {
        key: "flange",
        title: "Bolt circle flange",
        summary: "Holes at the points of a divided circle, cut with the outline in one extrusion.",
        make: parts::flange,
    },
    Example {
        key: "vase",
        title: "Vase",
        summary: "Circles stacked along an axis, their radii from a profile curve, lofted.",
        make: parts::vase,
    },
    Example {
        key: "wheel",
        title: "Toothed wheel",
        summary: "Points on two circles in turns, chosen by a condition, joined to one outline.",
        make: shapes::wheel,
    },
    Example {
        key: "panel",
        title: "Perforated panel",
        summary: "A grid of openings that grow with their distance from a point.",
        make: shapes::panel,
    },
    Example {
        key: "stair",
        title: "Spiral stair",
        summary: "One step copied, turned and raised by its number, joined to a column.",
        make: shapes::stair,
    },
    Example {
        key: "stand",
        title: "Phone stand",
        summary:
            "A profile whose corners follow from the lean and the wall, and a hole for the cable.",
        make: shapes::stand,
    },
    Example {
        key: "housing",
        title: "Bearing housing",
        summary: "The smallest standard bearing for a shaft, and a housing that fits it.",
        make: market::housing,
    },
    Example {
        key: "gear",
        title: "Gear from a catalogue",
        summary:
            "The smallest gear of a series with teeth enough, its involute teeth from the table.",
        make: market::gear,
    },
];

impl Example {
    /// The graph as a fragment to paste into an empty graph.
    pub fn fragment(&self) -> Fragment {
        let mut d = Draft::default();
        (self.make)(&mut d);
        d.0
    }
}

impl Session {
    /// Opens the example `key` as a new graph of the part.
    pub fn open_artisan_example(&mut self, key: &str) -> Result<FeatureId, String> {
        let example = EXAMPLES
            .iter()
            .find(|e| e.key == key)
            .ok_or_else(|| format!("there is no example '{key}'"))?;
        if !self.run("artisan_create") {
            return Err("a graph cannot be made now".into());
        }
        let id = self.graphs().last().map(|g| g.0).ok_or("no graph")?;
        let edit = ArtisanEdit::Paste {
            fragment: example.fragment(),
            offset: [0.0, 0.0],
        };
        self.artisan_edit(id, &edit)?;
        Ok(id)
    }
}

/// The spacing of the blocks of an example, with room for wires between
/// two columns.
const COLUMN: f32 = 240.0;
const ROW: f32 = 90.0;

/// A graph being written.
#[derive(Default)]
struct Draft(Fragment);

/// An output of a block of the draft.
type Out = (NodeId, &'static str);

impl Draft {
    fn node(&mut self, ty: &str, column: f32, row: f32) -> NodeId {
        let id = NodeId(self.0.nodes.len() as u32 + 1);
        self.0.nodes.push(Node::new(id, ty));
        self.0.positions.insert(id, [column * COLUMN, row * ROW]);
        id
    }

    /// A named slider from `lo` to `hi` at `v`, in the first column.
    fn slider(&mut self, name: &str, row: f32, [lo, v, hi]: [f64; 3], whole: bool) -> Out {
        let id = self.node("input.slider@1", 0.0, row);
        for (option, x) in [("min", lo), ("max", hi), ("soft_min", lo), ("soft_max", hi)] {
            self.option(id, option, Value::Number(x));
        }
        self.option(id, "integer", Value::Bool(whole));
        self.set(id, "value", v);
        self.0.names.insert(id, name.to_owned());
        (id, "value")
    }

    fn formula(&mut self, text: &str, column: f32, row: f32, inputs: &[Out]) -> Out {
        let id = self.node(EXPRESSION, column, row);
        self.option(id, "expression", Value::Text(text.to_owned()));
        for (from, to) in inputs.iter().zip(["a", "b", "c", "d"]) {
            self.wire(*from, id, to);
        }
        (id, "result")
    }

    fn output(&mut self, column: f32, row: f32, from: Out) {
        let id = self.node(OUTPUT, column, row);
        self.wire(from, id, "geometry");
    }

    fn last(&mut self, id: NodeId) -> &mut Node {
        &mut self.0.nodes[id.0 as usize - 1]
    }

    fn option(&mut self, id: NodeId, name: &str, v: Value) {
        self.last(id).options.insert(name.to_owned(), v);
    }

    fn set(&mut self, id: NodeId, port: &str, v: f64) {
        self.value(id, port, Value::Number(v));
    }

    fn value(&mut self, id: NodeId, port: &str, v: Value) {
        self.last(id).constants.insert(port.to_owned(), vec![v]);
    }

    fn wire(&mut self, from: Out, to: NodeId, port: &str) {
        self.0.wires.push(Wire {
            from: PortRef::new(from.0, from.1),
            to: PortRef::new(to, port),
        });
    }

    fn group(&mut self, name: &str, colour: [u8; 3], nodes: &[NodeId]) {
        self.0.groups.push(Group {
            name: name.to_owned(),
            nodes: nodes.to_vec(),
            colour: Some(colour),
        });
    }
}
