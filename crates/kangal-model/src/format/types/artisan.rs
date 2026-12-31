// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Artisan graphs (docs/design/artisan-core.md).

use super::super::{opt, req, Shape, Ty, TypeDef};
use super::UINT;

pub(crate) const ARTISAN: &[TypeDef] = &[
    TypeDef {
        name: "Artisan",
        doc: "A node graph (docs/design/artisan-core.md): the semantic layer `graph`, all that evaluation needs, and the layout layer `layout`, where nodes are drawn. What it evaluates to is not stored.",
        shape: Shape::Object(&[
            req("graph", Ty::Obj("ArtisanGraph"), "The nodes, wires and published outputs."),
            opt("layout", Ty::Obj("ArtisanLayout"), "Where the nodes are drawn, their groups and colours. Absent: nothing placed (a reader lays the nodes out)."),
        ]),
    },
    TypeDef {
        name: "ArtisanGraph",
        doc: "The semantic layer of an Artisan graph. Wires go from an output port to an input port and make no cycle; an input takes at most one wire.",
        shape: Shape::Object(&[
            req("nodes", Ty::Arr(&Ty::Obj("ArtisanNode")), "The nodes, in the order they were added."),
            req("wires", Ty::Arr(&Ty::Obj("ArtisanWire")), "The wires."),
            req("outputs", Ty::Arr(&Ty::Obj("ArtisanOutput")), "The published outputs."),
            req("next_id", Ty::Uint, "The id the next node or output gets; ids are never reused."),
        ]),
    },
    TypeDef {
        name: "ArtisanNode",
        doc: "A node: an instance of a node type. A type this program does not know is kept as it is, with its data, and reported as missing; only what depends on it fails.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the graph."),
            req("type", Ty::Str, "The node type and its version, `namespace.name@version` (`math.add@1`)."),
            opt("constants", Ty::Map(&Ty::Arr(&Ty::Any)), "Values typed into inputs, by input name: a list of values such as `{\"Number\": 2.0}`, `{\"Integer\": 6}`, `{\"Bool\": true}`, `{\"Text\": \"a\"}`, `{\"Point\": [x, y, z]}`. A wired input does not use its constant. Default: none."),
            opt("options", Ty::Map(&Ty::Any), "The node's settings, by name, each one value as in `constants`. A part parameter node's `parameter` is the stored reference of the parameter it reads (`{u:1}`, `{f:5:FirstLimit\\Length}`). Default: none."),
            opt("flags", Ty::Map(&Ty::Obj("ArtisanFlags")), "The data modifiers of inputs, by input name. Default: none."),
            opt("matching", Ty::Str, "How the items of paired lists pair up: `longest` (the default; shorter lists repeat their last item), `shortest` or `cross` (every combination)."),
            opt("by_order", Ty::Bool, "Branches pair up by their order rather than by their path. Default false."),
        ]),
    },
    TypeDef {
        name: "ArtisanFlags",
        doc: "What an input does to its data before the node runs, in this order: simplify, flatten, graft, reverse. Each is written only when true.",
        shape: Shape::Object(&[
            opt("graft", Ty::Bool, "Every item into a branch of its own."),
            opt("flatten", Ty::Bool, "All branches into one."),
            opt("simplify", Ty::Bool, "The path indices every branch shares removed."),
            opt("reverse", Ty::Bool, "Every branch reversed."),
        ]),
    },
    TypeDef {
        name: "ArtisanPort",
        doc: "A port of a node: the node's id and the port's name.",
        shape: Shape::Object(&[
            req("node", Ty::Uint, "The node's id."),
            req("port", Ty::Str, "The input or output name."),
        ]),
    },
    TypeDef {
        name: "ArtisanWire",
        doc: "A wire: data from an output to an input.",
        shape: Shape::Object(&[
            req("from", Ty::Obj("ArtisanPort"), "The output."),
            req("to", Ty::Obj("ArtisanPort"), "The input."),
        ]),
    },
    TypeDef {
        name: "ArtisanOutput",
        doc: "A published output: values that leave the graph.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, never reused: the names of the points it gives are made from it, so renaming it keeps their references."),
            req("name", Ty::Str, "Its name: a number output is the parameter `Artisan.N\\name` (`name.1`, `name.2`, ... for several values)."),
            req("kind", Ty::Str, "`number` or `point`."),
            req("from", Ty::Obj("ArtisanPort"), "The output port whose values it publishes."),
        ]),
    },
    TypeDef {
        name: "ArtisanLayout",
        doc: "The layout layer of an Artisan graph: nothing in it changes what the graph gives. Each member is written only when not empty.",
        shape: Shape::Object(&[
            opt("positions", Ty::Map(&Ty::Vec2), "Where each node is drawn, by node id."),
            opt("groups", Ty::Arr(&Ty::Obj("ArtisanGroup")), "Groups of nodes."),
            opt("colours", Ty::Map(&Ty::Arr(UINT)), "A node's colour, `[r, g, b]`, by node id."),
            opt("names", Ty::Map(&Ty::Str), "The names given to nodes, by node id, shown instead of their types' titles."),
            opt("notes", Ty::Arr(&Ty::Obj("ArtisanNote")), "Texts on the canvas."),
            opt("hidden", Ty::Arr(UINT), "The ids of the nodes whose geometry is not shown in the 3D view."),
        ]),
    },
    TypeDef {
        name: "ArtisanNote",
        doc: "A text on the canvas of an Artisan graph.",
        shape: Shape::Object(&[
            req("text", Ty::Str, "The text."),
            req("at", Ty::Vec2, "Where it is, in the units of `positions`."),
        ]),
    },
    TypeDef {
        name: "ArtisanGroup",
        doc: "A group of nodes on the canvas.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its title."),
            req("nodes", Ty::Arr(UINT), "The ids of its nodes."),
            opt("colour", Ty::Arr(UINT), "Its colour, `[r, g, b]`. Absent: the default."),
        ]),
    },
];
