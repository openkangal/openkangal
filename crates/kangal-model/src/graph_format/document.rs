// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: the envelope, the documents named and the graph with its
//! feedback wires (docs/format/kgraph.md).

use crate::format::{opt, req, unit, value, Shape, Ty, TypeDef};

pub(super) const DOCUMENT: &[TypeDef] = &[
    TypeDef {
        name: "Envelope",
        doc: "The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the design graph. The envelope members are those of a part file.",
        shape: Shape::Object(&[
            req("format", Ty::Str, "Always `\"kgraph\"`. A file with another value is not an OpenKangal design graph."),
            req("version", Ty::Uint, "The format version the file was written in. This specification describes version 1."),
            opt("id", Ty::Str, "The permanent id of the document: a UUID in text form, given when the graph is created and never changed by Save."),
            opt("origin", Ty::Str, "The `id` of the document this one was copied from. Absent for a document that is not a copy."),
            opt("written_by", Ty::Obj("WrittenBy"), "The program that wrote the file. Informational."),
            opt("created", Ty::Str, "When the document was created: RFC 3339 UTC. Absent when the creating platform had no clock."),
            opt("modified", Ty::Str, "When the file was last written, in the same form."),
            opt("revision", Ty::Obj("Revision"), "Reserved for a data management system. Readers keep it verbatim and never interpret it."),
            req("document", Ty::Obj("DesignGraph"), "The design graph."),
        ]),
    },
    TypeDef {
        name: "WrittenBy",
        doc: "The program that wrote the file.",
        shape: Shape::Object(&[
            req("application", Ty::Str, "Program name, `OpenKangal` for this program."),
            req("version", Ty::Str, "Program version."),
        ]),
    },
    TypeDef {
        name: "Revision",
        doc: "Revision metadata, reserved for a data management system; every member is optional text, kept verbatim.",
        shape: Shape::Object(&[
            opt("label", Ty::Str, "Revision label."),
            opt("author", Ty::Str, "Who made the revision."),
            opt("date", Ty::Str, "When, RFC 3339."),
            opt("comment", Ty::Str, "Change comment."),
            opt("content_hash", Ty::Str, "Hash of the document content. Reserved."),
        ]),
    },
    TypeDef {
        name: "DesignGraph",
        doc: "The design graph: the documents it names, its blocks and wires, and the rounds that were run.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The graph's name. A reader that opens the file names the graph after the file instead."),
            opt("part_number", Ty::Str, "The document's number, when it is not the name."),
            opt("description", Ty::Str, "A description."),
            opt("properties", Ty::Map(&Ty::Str), "User properties (name to text). Default: none."),
            opt("units", Ty::Str, "The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen."),
            opt("documents", Ty::Arr(&Ty::Obj("Link")), "The analyses its blocks name, each once. Default: none."),
            req("graph", Ty::Obj("Blocks"), "The blocks and wires."),
            opt("history", Ty::Obj("History"), "The rounds that were run. Default: none; a reader may drop it, since it is computed again."),
            opt("same", Ty::Obj("Same"), "Which states of the documents the rounds are of. Default: none known."),
        ]),
    },
    TypeDef {
        name: "Link",
        doc: "A document blocks name. Its identity is `id`; `path` only says where it was last found (the product file's link).",
        shape: Shape::Object(&[
            req("id", Ty::Str, "The permanent `id` of its file."),
            req("kind", Ty::Obj("LinkKind"), "What the document is."),
            req("name", Ty::Str, "Its name when the graph was last saved (its file name without the extension)."),
            opt("part_number", Ty::Str, "Its part number when it is not `name`."),
            opt("path", Ty::Str, "Where the file was when the graph was last saved: relative to the folder of the graph's file, with `/` between folders; absolute only when no relative path exists. Absent while the document was never saved."),
            opt("revision", Ty::Obj("LinkRevision"), "The revision the graph was saved against, as in the product file's link. Written by a vault at check-in."),
        ]),
    },
    TypeDef {
        name: "LinkKind",
        doc: "What a document is.",
        shape: Shape::Choice(&[
            unit("analysis", "An analysis (`.kanalysis`): the only kind this version writes."),
            unit("part", "A part (`.kpart`)."),
            unit("product", "A product (`.kproduct`)."),
        ]),
    },
    TypeDef {
        name: "LinkRevision",
        doc: "The revision a link was saved against.",
        shape: Shape::Object(&[
            req("label", Ty::Str, "The revision and iteration label of the document pointed to: `B.2`."),
            opt("content_hash", Ty::Str, "The content hash of that document then, with its algorithm prefix."),
        ]),
    },
    TypeDef {
        name: "Blocks",
        doc: "The blocks with their wires. Without the feedback wires the graph has no circle (section 2).",
        shape: Shape::Object(&[
            req("graph", Ty::Obj("ArtisanGraph"), "The blocks (nodes) and wires. `outputs` is empty: a design graph publishes nothing."),
            opt("layout", Ty::Obj("ArtisanLayout"), "Where the blocks are drawn, their groups, names and colours. Absent: nothing placed."),
            opt("feedback", Ty::Arr(&Ty::Obj("Feedback")), "The feedback wires. Default: none."),
        ]),
    },
    TypeDef {
        name: "Feedback",
        doc: "A wire that carries the values of the round before.",
        shape: Shape::Object(&[
            req("from", Ty::Obj("ArtisanPort"), "The output."),
            req("to", Ty::Obj("ArtisanPort"), "The input."),
            req("start", Ty::Arr(&Ty::Obj("Value")), "The values of the first round."),
        ]),
    },
    TypeDef {
        name: "Value",
        doc: "One value on a port. Lengths are mm; angles in the units the blocks state.",
        shape: Shape::Choice(&[
            value("Number", Ty::Num, "A number."),
            value("Integer", Ty::Int, "A whole number."),
            value("Bool", Ty::Bool, "An answer."),
            value("Text", Ty::Str, "A text."),
            value("Point", Ty::Vec3, "A point."),
            value("Vector", Ty::Vec3, "A vector."),
            value("Plane", Ty::Obj("ValuePlane"), "A plane."),
            value("Domain", Ty::Obj("ValueDomain"), "An interval of numbers."),
            value("Handle", Ty::Obj("Handle"), "A result that is not in the file."),
        ]),
    },
    TypeDef {
        name: "ValuePlane",
        doc: "A plane: its origin and two unit axes at right angles.",
        shape: Shape::Object(&[
            req("origin", Ty::Vec3, "Its origin."),
            req("x", Ty::Vec3, "Its first axis."),
            req("y", Ty::Vec3, "Its second axis."),
        ]),
    },
    TypeDef {
        name: "ValueDomain",
        doc: "An interval of numbers, either way round.",
        shape: Shape::Object(&[
            req("start", Ty::Num, "Where it begins."),
            req("end", Ty::Num, "Where it ends."),
        ]),
    },
    TypeDef {
        name: "Handle",
        doc: "Stands for a whole result, such as the temperatures of a study at all its nodes. The result is computed again when the program no longer holds it.",
        shape: Shape::Object(&[
            req("of", Ty::Str, "What it came out of, in words."),
            req("what", Ty::Str, "Which of its results."),
            req("stamp", Ty::Uint, "The same only for the same result (64 bits)."),
            opt("state", Ty::Uint, "Which of the states computed under this stamp, counted from 0. Default: 0."),
        ]),
    },
];
