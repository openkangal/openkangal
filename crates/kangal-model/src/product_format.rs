// SPDX-License-Identifier: AGPL-3.0-or-later
//! The description of the `.kproduct` file (docs/format/kproduct.md):
//! one table of types, from which the field reference of the specification
//! and the JSON Schema are generated (with the machinery of `format/`),
//! and against which tests check what the program writes.

use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use crate::product::{FORMAT_NAME, FORMAT_VERSION};
use crate::product_format_held as held;
use crate::product_format_welds as welds;
use serde_json::Value;

/// The specification and the schema as committed.
pub const SPEC_MD: &str = include_str!("../../../docs/format/kproduct.md");
pub const SCHEMA_JSON: &str = include_str!("../../../docs/format/kproduct.schema.json");

/// The envelope is the first entry; the others follow in reading order.
pub const TYPES: &[TypeDef] = &[
    TypeDef {
        name: "Envelope",
        doc: "The whole file: a JSON object. `format` and `version` tell a reader what it holds; the rest is about the file; `document` is the product. The envelope members are those of a part file.",
        shape: Shape::Object(&[
            req("format", Ty::Str, "Always `\"kproduct\"`. A file with another value is not an OpenKangal product."),
            req("version", Ty::Uint, "The format version the file was written in. This specification describes version 1."),
            opt("id", Ty::Str, "The permanent id of the document: a UUID in text form, given when the product is created and never changed by Save or Save As. Products that point to this one name it by this id."),
            opt("origin", Ty::Str, "The `id` of the document this one was copied from. Absent for a document that is not a copy."),
            opt("written_by", Ty::Obj("WrittenBy"), "The program that wrote the file. Informational."),
            opt("created", Ty::Str, "When the document was created: RFC 3339 UTC. Absent when the creating platform had no clock."),
            opt("modified", Ty::Str, "When the file was last written, in the same form."),
            opt("revision", Ty::Obj("Revision"), "Reserved for a data management system. Readers keep it verbatim and never interpret it."),
            req("document", Ty::Obj("Product"), "The product."),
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
        name: "Product",
        doc: "The product: the documents it points to, its components and its assembly constraints.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The product's name. A reader that opens the file names the product after the file instead."),
            opt("part_number", Ty::Str, "The product's part number when it is not its name: what the trees of the products holding it show, and what their instances of it are named after. Absent: the name (for a file opened, the file name)."),
            req("next_id", Ty::Uint, "The id the next component, constraint, mechanism, joint, cut, weld or feature gets; greater than every such id in use."),
            opt("documents", Ty::Arr(&Ty::Obj("Link")), "The documents the components are instances of, each once. Default: none."),
            opt("components", Ty::Arr(&Ty::Obj("Component")), "The components at the top of the product, in tree order. Default: none."),
            opt("numbers", Ty::Map(&Ty::Str), "Every number Generate Numbering has given, by what it is of: the document's id, or `#` and the name of a component of the product's own; below a sub-product with that component's id and `/` in front. The entry of a part that is gone stays, so that its number goes to no other part and comes back with it. Default: none."),
            opt("versions", Ty::Obj("Versions"), "The versions of the product. The rest of the file is the product as the active one: a reader that knows no versions reads that one. Absent: it has none."),
            opt("cards", Ty::Map(&Ty::Obj("Card")), "What is known of each document without opening it, as it was when the product was last saved with the document open, by the id of what a component shows. A reader that opens every document needs none of them. Default: none."),
            opt("load_rule", Ty::Obj("LoadRule"), "The rule that last said which components are loaded. It is offered again; it does nothing by itself. Absent: none was given."),
            opt("constraints", Ty::Arr(&Ty::Obj("Constraint")), "The assembly constraints, in tree order. Update moves the components just below each constraint's product (`owner`) so that the active ones hold, the deepest sub-products first; a sub-product moves as one rigid body at the level above. Default: none."),
            opt("mechanisms", Ty::Arr(&Ty::Obj("Mechanism")), "The mechanisms: joints between components and the commands that move them. Default: none."),
            opt("cuts", Ty::Arr(&Ty::Obj("ProductCut")), "Holes drilled through the parts of the product. The files of the parts do not have them. Default: none."),
            opt("welds", Ty::Arr(&Ty::Obj("Weld")), "The welds between the parts of the product. Default: none."),
            opt("next_weld", Ty::Uint, "The number the next weld gets, at least. Default: 0, none was ever made."),
            opt("features", Ty::Arr(&Ty::Obj("ProductFeature")), "Rows of copies and mirrored components that follow what they are made after, in tree order. Default: none."),
            opt("clash", Ty::Obj("KeptCheck"), "A clash check kept with the product, the first one when there are several. Default: none."),
            opt("more_checks", Ty::Arr(&Ty::Obj("KeptCheck")), "More clash checks. Default: none."),
            opt("explosions", Ty::Arr(&Ty::Obj("Explosion")), "Ways of taking the product apart, step by step. They move nothing: the components stand where `components` says. Default: none."),
            opt("sections", Ty::Arr(&Ty::Obj("KeptCut")), "Cuts through the product kept by name. They change nothing. Default: none."),
            opt("description", Ty::Str, "A description."),
            opt("nomenclature", Ty::Str, "The nomenclature: the generic name of the product."),
            opt("revision", Ty::Str, "The revision label."),
            opt("definition", Ty::Str, "What the document is, in a sentence."),
            opt("source", Ty::Obj("SourceKind"), "Where it comes from. Default: `Unknown`."),
            opt("custom", Ty::Map(&Ty::Str), "Any other key / value properties. Default: none."),
            opt("units", Ty::Str, "The units the document is shown and typed in: `mm`, `m`, `cm`, `in` or `ft-in` (feet with inches). The numbers of the file do not follow it: lengths are always mm. Absent: a program shows it in the units its user has chosen."),
            opt("parameters", Ty::Obj("Parameters"), "User parameters and formulas of the product. A formula may drive the value of an Offset or Angle constraint. Absent when none was ever made."),
            opt("views", Ty::Arr(&Ty::Obj("NamedView")), "The views kept with the product under a name, in the order they were made. Default: none."),
            opt("shop", Ty::Obj("ShopNotes"), "What the shop was told. Absent when nothing was."),
        ]),
    },
    TypeDef {
        name: "ShopNotes",
        doc: "What the shop was told of the product. It changes nothing of it.",
        shape: Shape::Object(&[
            opt("ordered", Ty::Arr(&Ty::Obj("OrderedPiece")), "The sheet metal pieces cut files were written of. Default: none."),
        ]),
    },
    TypeDef {
        name: "OrderedPiece",
        doc: "A sheet metal piece as it was when its cut file was last written.",
        shape: Shape::Object(&[
            req("part", Ty::Str, "The permanent id of its part."),
            req("body", Ty::Uint, "The id of its body in that part."),
            req("print", Ty::Str, "A fingerprint of what is cut and bent: another one, and the piece changed since."),
        ]),
    },
    TypeDef {
        name: "ProductCut",
        doc: "Holes alike, drilled through some parts of a product after they were put together. A reader takes them out of the parts at `path` where these are now; other instances of the same documents stay whole.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Unique among the ids of the product."),
            req("name", Ty::Str, "`Drilling.1`, ..."),
            req("points", Ty::Arr(&Ty::Vec3), "Where the holes begin, mm, in the frame of the product. Nothing before them is cut."),
            req("direction", Ty::Vec3, "The way they go, unit."),
            opt("targets", Ty::Arr(&Ty::Obj("CutTarget")), "The parts that are drilled. Default: none."),
            opt("screw", Ty::Str, "The screw whose sizes were taken: `M8`. Only said."),
            opt("tapped", Ty::Bool, "The last part has the hole for the thread. Default `false`. Only said."),
        ]),
    },
    TypeDef {
        name: "CutTarget",
        doc: "What a cut does to one part.",
        shape: Shape::Object(&[
            req("path", Ty::Arr(&Ty::Uint), "The part: the instances of documents from the product down to it, each by its id in the document that holds it."),
            req("diameter", Ty::Num, "mm."),
            opt("depth", Ty::Num, "How deep, mm, from where the drill touches the part, with a point of 118 degrees beyond. Absent: through the part."),
            opt("head", Ty::Vec2, "The seat of a screw head: its diameter and depth, mm. Absent: none."),
            opt("at", Ty::Obj("Placement"), "Where the part was in the product when it was drilled. Default: at its origin."),
        ]),
    },
    held::HELD,
    held::RENEWAL,
    held::PLANE,
    held::BODY,
    welds::WELD,
    welds::BEAD,
    welds::SIZE,
    welds::GROOVE,
    welds::PIECES,
    TypeDef {
        name: "ProductFeature",
        doc: "Components that an Update brings to places worked out from others. The components themselves are written like any other, with the placement they had last: a reader that does not know features shows the product as it is.",
        shape: Shape::Choice(&[
            crate::format::value("Row", Ty::Obj("Row"), "Copies of components at a number of places."),
            crate::format::value("Twin", Ty::Obj("Twin"), "A component that is the mirror image of another."),
        ]),
    },
    TypeDef {
        name: "Row",
        doc: "Copies of components that follow a number and a pitch or the pattern of a part.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Unique among the ids of the product."),
            req("name", Ty::Str, "`Pattern.1`, ..., unique among the features."),
            req("of", Ty::Arr(&Ty::Uint), "The ids of the originals; they go together to each place."),
            req("motion", Ty::Obj("RowMotion"), "Where the places come from."),
            opt("copies", Ty::Arr(&Ty::Obj("RowCopy")), "The copies there are. Default: none."),
            opt("left_out", Ty::Arr(&Ty::Arr(&Ty::Uint)), "The places without a copy, each two whole numbers as `place` of a copy. Default: none."),
        ]),
    },
    TypeDef {
        name: "RowCopy",
        doc: "The copies at one place of a row.",
        shape: Shape::Object(&[
            req("place", Ty::Arr(&Ty::Uint), "Two whole numbers: how many steps along the row and how many across it from the originals, which are at 0, 0; on a pattern the number of the pattern's copy, and 0. It never depends on the other copies."),
            req("components", Ty::Arr(&Ty::Uint), "The ids of the copies, in the order of `of`."),
        ]),
    },
    TypeDef {
        name: "RowMotion",
        doc: "Where the places of a row come from.",
        shape: Shape::Choice(&[
            crate::format::value("Spaced", Ty::Obj("Spaced"), "A number and a pitch of its own."),
            crate::format::value("Pattern", Ty::Obj("OnPattern"), "The pattern of a feature in a part of the product: a copy for each of its copies that is not mirrored."),
        ]),
    },
    TypeDef {
        name: "Spaced",
        doc: "A number and a pitch, in the frame of the product that holds the originals.",
        shape: Shape::Object(&[
            req("settings", Ty::Obj("RowSettings"), "The numbers."),
            opt("line", Ty::Obj("ElementRef"), "The element that gives the direction or the axis in place of `axis`: an edge, the axis of a round face, the normal of a planar one."),
        ]),
    },
    TypeDef {
        name: "RowSettings",
        doc: "The numbers of a row. A formula may drive `count`, `spacing`, `angle`, `rows` and `row_spacing`, under the paths `Count`, `Spacing`, `Angle`, `Rows` and `RowSpacing` of the row's id.",
        shape: Shape::Object(&[
            opt("layout", Ty::Obj("RowLayout"), "Default: `Line`."),
            opt("count", Ty::Uint, "The copies beside the original; in a grid those of the first row. Default: 2."),
            crate::format::f("spacing", Ty::Num, false, "mm", "From one to the next. Default: 100."),
            opt("axis", Ty::Uint, "0, 1 or 2: along or about X, Y or Z. Default: 0."),
            opt("reverse", Ty::Bool, "The other way. Default: false."),
            opt("total", Ty::Bool, "`spacing`, `row_spacing` and `angle` are for the whole row, shared out. Default: false."),
            opt("rows", Ty::Uint, "In a grid: the rows beside the first. Default: 1."),
            crate::format::f("row_spacing", Ty::Num, false, "mm", "In a grid: from one row to the next. Default: 100."),
            opt("row_axis", Ty::Uint, "In a grid: 0, 1 or 2, along X, Y or Z. Default: 1."),
            opt("row_reverse", Ty::Bool, "The other way. Default: false."),
            crate::format::f("angle", Ty::Num, false, "rad", "Around an axis: from one to the next, or as `total` the whole. Default: a full turn."),
            opt("turned", Ty::Bool, "Around an axis: the copies turn with it. Default: true."),
        ]),
    },
    TypeDef {
        name: "RowLayout",
        doc: "How the places of a row lie.",
        shape: Shape::Choice(&[
            unit("Line", "One after the other."),
            unit("Grid", "Rows along a second direction too."),
            unit("Around", "Around an axis."),
        ]),
    },
    TypeDef {
        name: "OnPattern",
        doc: "The pattern a row follows.",
        shape: Shape::Object(&[
            req("component", Ty::Uint, "The id of the component that shows the part."),
            opt("path", Ty::Arr(&Ty::Uint), "For a component that is a product document: the ids of the components that lead to the part, as in `ElementRef`. Default: the component is the part."),
            req("pattern", Ty::Uint, "The id of the pattern feature in the part."),
            req("base", Ty::Uint, "The number of the copy the originals sit on; 1 is what the pattern copies."),
        ]),
    },
    TypeDef {
        name: "Twin",
        doc: "A component whose place follows that of its original over a plane.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Unique among the ids of the product."),
            req("name", Ty::Str, "`Symmetry.1`, ..., unique among the features."),
            req("of", Ty::Uint, "The id of the original."),
            req("image", Ty::Uint, "The id of the component that is its image."),
            req("way", Ty::Obj("TwinWay"), "How the image is made."),
            req("origin", Ty::Vec3, "A point of the plane, mm, in the frame of the product at the top."),
            req("normal", Ty::Vec3, "The plane's normal."),
            opt("on", Ty::Obj("ElementRef"), "The planar face the plane is read from again; `origin` and `normal` then say where it was when the twin was made."),
        ]),
    },
    TypeDef {
        name: "TwinWay",
        doc: "How the image of a component is made.",
        shape: Shape::Choice(&[
            unit("Mirrored", "The image is another part: the original mirrored about its own yz plane."),
            unit("Turned", "The image is the same part, turned: the part is its own mirror image."),
            unit("Moved", "The image is the same part at the mirrored place, its third axis turned back: no mirror image."),
        ]),
    },
    TypeDef {
        name: "KeptCheck",
        doc: "A clash check and what it found. It says how the components lay when it was made; a reader need not make it again.",
        shape: Shape::Object(&[
            opt("id", Ty::Uint, "Its id, from the same counter as the components; 0 for the first check of a product. Default: 0."),
            opt("name", Ty::Str, "Its name. Default: empty."),
            req("scope", Ty::Obj("ClashScope"), "Which pairs were checked."),
            opt("one", Ty::Uint, "The component of the first selection. Absent: none was needed, or it is the product itself."),
            opt("two", Ty::Uint, "The component of the second selection, the same way."),
            opt("rules", Ty::Arr(&Ty::Obj("ClashRule")), "What is done with some of the pairs: the first rule that fits a pair, either way round, counts. Default: none, all pairs are checked alike."),
            opt("as_drawn", Ty::Bool, "A screw in its thread is told as a clash: both are drawn as plain cylinders. Default: false, it is none."),
            opt("without_hidden", Ty::Bool, "Hidden components were left out. Default: false."),
            opt("made_of", Ty::Str, "A text that changes with the parts and their places, as they were when it was made. Absent: not known."),
            opt("clearance", Ty::Num, "Pairs nearer than this, mm, are listed too. Absent: only contacts and clashes."),
            opt("conflicts", Ty::Arr(&Ty::Obj("KeptConflict")), "The pairs with something to report. Default: none."),
            opt("not_checked", Ty::Arr(&Ty::Obj("NotChecked")), "The components the check could not look at: nothing is said of their pairs. Default: none, the check took in all of them."),
        ]),
    },
    TypeDef {
        name: "NotChecked",
        doc: "A component a clash check could not look at.",
        shape: Shape::Object(&[
            req("component", Ty::Str, r"Its instance name when the check was made, below those of the sub-products it is in: `Pump.1\Shaft.1`."),
            req("reason", Ty::Str, "Why, in words, in the language the program had: its file was not found, it has no body."),
        ]),
    },
    TypeDef {
        name: "ClashScope",
        doc: "Which pairs of parts a clash check takes.",
        shape: Shape::Choice(&[
            unit("BetweenAll", "Every two parts of the product."),
            unit("InsideOne", "Every two parts of one selection."),
            unit("AgainstAll", "The parts of one selection with all the others."),
            unit("BetweenTwo", "The parts of one selection with those of another."),
        ]),
    },
    TypeDef {
        name: "KeptConflict",
        doc: "Two parts that clash, touch or come near each other.",
        shape: Shape::Object(&[
            req("a", Ty::Uint, "The first part: the id of its component, plus 2^46 times the number of the part among those of a sub-product's document."),
            req("b", Ty::Uint, "The second part, the same way."),
            req("kind", Ty::Obj("ClashKind"), "What they do."),
            req("value", Ty::Num, "mm: minus the penetration depth of a clash, the distance of a clearance, else 0."),
            opt("volume", Ty::Num, "The volume they share, mm3. Default: 0."),
            opt("accuracy", Ty::Num, "How far off the lengths may be, mm: the check took them from the triangles of the parts, not from their faces. Of an `Unknown` one: how far apart the two are at most. Absent: exact, or not known."),
            opt("late", Ty::Bool, "Of an `Unknown` one: its time was over before it was decided. Absent, the check was cancelled. Default: false."),
            opt("status", Ty::Obj("ClashStatus"), "What the user said of it. Default: `NotInspected`."),
            opt("comment", Ty::Str, "What the user wrote about it. Default: empty."),
            opt("paths", Ty::Arr(&Ty::Arr(&Ty::Uint)), "Two lists: the ids of the components from the top of the product down to `a` and to `b`. They count before the numbers in `a` and `b`, which change with the order of the parts of a sub-product. Absent: only the numbers are known."),
            opt("place", Ty::Arr(&Ty::Num), "The middle of what they share or of the closest points, x, y, z in mm in the axes of `a`."),
            opt("change", Ty::Obj("ClashChange"), "How it stood to the check before. Absent: there was none."),
            opt("was", Ty::Obj("ClashStatus"), "The status it had before it changed. Default: `NotInspected`."),
        ]),
    },
    TypeDef {
        name: "ClashRule",
        doc: "What a clash check does with the pairs of two kinds of parts.",
        shape: Shape::Object(&[
            req("a", Ty::Obj("ClashSide"), "The one part of the pair."),
            req("b", Ty::Obj("ClashSide"), "The other one."),
            req("action", Ty::Obj("ClashAction"), "What is done."),
        ]),
    },
    TypeDef {
        name: "ClashSide",
        doc: "Which parts one side of a rule means.",
        shape: Shape::Choice(&[
            unit("Any", "Every part."),
            value("Component", Ty::Uint, "A component, by its id, and all that is below it."),
            value("Named", Ty::Str, "Parts whose instance name, or that of a sub-product they are in, or part number is this; `*` stands for any letters, large and small ones are the same."),
            unit("Standard", "Parts of the library of standard parts."),
            fields("Property", &[
                req("name", Ty::Str, "The name of a property; `Material` is the material."),
                req("value", Ty::Str, "What it is; `*` as above."),
            ], "Parts with a property."),
            unit("SameProduct", "Parts that are in the same sub-product as the other side."),
        ]),
    },
    TypeDef {
        name: "ClashAction",
        doc: "What is done with the pairs a rule fits.",
        shape: Shape::Choice(&[
            unit("LeaveOut", "They are not checked."),
            value("Clearance", Ty::Num, "Nearer than this, mm, is told too."),
            value("Fit", Ty::Num, "They may touch and cross by up to this, mm."),
        ]),
    },
    TypeDef {
        name: "ClashChange",
        doc: "How a conflict stands to the check before.",
        shape: Shape::Choice(&[
            unit("New", "It was not there."),
            unit("Kind", "It did something else."),
            unit("Worse", "It is deeper, or nearer."),
            unit("Less", "It is less deep, or further."),
            unit("Place", "As much, at another place."),
            unit("Unknown", "The pair was not looked at this time."),
            unit("Gone", "It is no more."),
            unit("Same", "As before."),
        ]),
    },
    TypeDef {
        name: "Explosion",
        doc: "A way of taking the product apart.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the same counter as the components."),
            req("name", Ty::Str, "Its name."),
            opt("steps", Ty::Arr(&Ty::Obj("ExplosionStep")), "The steps in the order the parts come off; put together, the last one is first. Default: none."),
            opt("with", Ty::Map(&Ty::Uint), "For the id of a component the id of the one it goes along with in every later step. Default: each part moves in its own steps only."),
        ]),
    },
    TypeDef {
        name: "ExplosionStep",
        doc: "Parts that leave together.",
        shape: Shape::Object(&[
            req("parts", Ty::Arr(&Ty::Uint), "The ids of the components. One that is gone is passed over."),
            req("along", Ty::Arr(&Ty::Num), "The way they go: x, y, z in the axes of the product, one unit long."),
            req("by", Ty::Num, "How far, mm."),
            opt("seconds", Ty::Num, "How long it takes when it is played. Default: 1."),
            opt("turn", Ty::Obj("ExplosionTurn"), "How the parts turn meanwhile. Default: they do not."),
        ]),
    },
    TypeDef {
        name: "ExplosionTurn",
        doc: "A turn made evenly with the way of its step.",
        shape: Shape::Object(&[
            req("axis", Ty::Arr(&Ty::Num), "What it is about: x, y, z in the axes of the product, one unit long; right-handed."),
            req("about", Ty::Arr(&Ty::Num), "A point of the axis where the step begins, mm, in the axes of the product. It goes along with the step."),
            req("angle", Ty::Num, "How far, radians."),
        ]),
    },
    TypeDef {
        name: "KeptCut",
        doc: "A cut through the product, kept by name.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the same counter as the components."),
            req("name", Ty::Str, "Its name."),
            req("across", Ty::Obj("CutAcross"), "What the plane is square to."),
            req("at", Ty::Num, "How far along that direction the plane is, mm: from the origin of the product, or from the element."),
            opt("tilt", Ty::Arr(&Ty::Num), "The plane turned about its first and then its second direction, radians. Default: 0, 0."),
            opt("planes", Ty::Uint, "How many planes. Default: 1."),
            opt("step", Ty::Num, "The distance from one plane to the next, mm. Default: 0."),
            opt("open", Ty::Bool, "The view is cut open at the first plane. Default: false."),
            opt("flip", Ty::Bool, "The side the direction points away from is taken away, not the other. Default: false."),
            opt("slice", Ty::Num, "Only a slice this thick, mm, is left of the view. Default: 0, all behind the plane."),
            opt("held", Ty::Obj("HeldCut"), "Its picture, when it does not follow the plane and the parts. Absent: it follows."),
        ]),
    },
    TypeDef {
        name: "CutAcross",
        doc: "What the plane of a cut is square to.",
        shape: Shape::Choice(&[
            value("Axis", Ty::Uint, "An axis of the product: 0 X, 1 Y, 2 Z."),
            value("Element", Ty::Obj("ElementRef"), "An element of a part: a face, an edge or an axis. The cut follows it."),
        ]),
    },
    TypeDef {
        name: "ClashKind",
        doc: "What two parts do.",
        shape: Shape::Choice(&[
            unit("Clash", "They go into each other."),
            unit("Contact", "They touch."),
            unit("Clearance", "They are nearer than the clearance."),
            unit("Unknown", "Not decided: the check was cancelled, or, with `late`, its time was over."),
        ]),
    },
    TypeDef {
        name: "ClashStatus",
        doc: "What the user said of a conflict.",
        shape: Shape::Choice(&[
            unit("NotInspected", "Nothing yet."),
            unit("Relevant", "To be repaired."),
            unit("Irrelevant", "Meant to be so."),
        ]),
    },
    TypeDef {
        name: "NamedView",
        doc: "A view of the product under a name, as in a part file (docs/format/kpart.md); with `arrangement` a scene.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "The view's name, one of its own in the product."),
            req("target", Ty::Vec3, "The point in the middle of the view, mm."),
            req("rotation", Ty::Arr(&Ty::Num), "The rotation from the product's axes to the view's axes (x right, y up, z towards the viewer): a unit quaternion `[x, y, z, w]`."),
            req("height", Ty::Num, "How much of the product the view takes in from top to bottom at the target, mm; greater than 0."),
            opt("perspective", Ty::Bool, "A perspective view. Default `false`: parallel."),
            opt("cuts", Ty::Arr(&Ty::Obj("ViewCut")), "The planes of the section that was on, at most three. Absent: no section."),
            opt("corner", Ty::Bool, "`true`: the planes take away only what all of them would take away. Default `false`."),
            opt("arrangement", Ty::Obj("Arrangement"), "Where the components were. Absent: the view leaves them where they are."),
        ]),
    },
    TypeDef {
        name: "ViewCut",
        doc: "A cutting plane of a named view: the picture leaves out what lies on the side `normal` points to.",
        shape: Shape::Object(&[
            req("origin", Ty::Vec3, "A point of the plane, mm."),
            req("normal", Ty::Vec3, "Unit direction square to the plane."),
        ]),
    },
    TypeDef {
        name: "Arrangement",
        doc: "The places and the visibility of the components of a product, kept with a named view.",
        shape: Shape::Object(&[
            req("places", Ty::Arr(&Ty::Obj("Member")), "The components, each with its placement (`at`) in the frame of the product that holds each. One that no longer exists is passed over."),
            opt("hidden", Ty::Arr(&Ty::Uint), "The components that were hidden; the others of `places` are shown. Default: none."),
            opt("looks", Ty::Arr(&Ty::Obj("InstanceLook")), "The instances with a colour or a clearness of their own; the others of `places` have none. Absent: the looks stay as they are."),
        ]),
    },
    TypeDef {
        name: "InstanceLook",
        doc: "The look an instance had in a kept view.",
        shape: Shape::Object(&[
            req("component", Ty::Uint, "Its id."),
            opt("color", Ty::Arr(&Ty::Uint), "`[r, g, b]`, each 0 to 255. Absent: none of its own."),
            opt("opacity", Ty::Uint, "Percent. Absent: none of its own."),
        ]),
    },
    TypeDef {
        name: "Constraint",
        doc: "An assembly constraint (`owner`). Nothing in the file says whether it holds: a reader works that out from the placements and the parts.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, from the same counter as the components (`next_id`), never reused."),
            req("name", Ty::Str, "Its name in the tree (`Coincidence.1`), unique in the product."),
            req("kind", Ty::Obj("ConstraintKind"), "What it asks."),
            opt("elements", Ty::Arr(&Ty::Obj("ElementRef")), "The elements it relates, in the order they were picked (two; three for a Planar angle, the axis last; three or four for a Middle); absent for `Fix` and `FixTogether`."),
            opt("active", Ty::Bool, "A deactivated constraint is kept but not applied. Default: true (written only when false)."),
            opt("owner", Ty::Uint, "The product it belongs to: the `id` of a component of the product's own (one with `components`), the product that was active when the constraint was made. Its elements lie below that component, and it moves the components just below it. Absent: the product at the top."),
            opt("members", Ty::Arr(&Ty::Obj("Member")), "For `FixTogether`: the components it holds together, two or more, each with its placement when the constraint was made. Absent for the other kinds."),
            opt("limits", Ty::Arr(&Ty::Num), "For an Offset, or an Angle with a value: the least and the greatest value it may have, in the unit of its kind and, for an angle, as shown in `sector`; the first below the second. Between them the value is free and the `distance` or `angle` of the kind is not used; Update brings a value past one back to it. Absent: the value is the one the kind gives."),
            opt("tangent", Ty::Obj("Tangent"), "For a `Contact` of round faces: they touch along a line or at a point. Absent: a cylinder in a bore of its size, on one axis; other pairs touch as their kind says."),
        ]),
    },
    TypeDef {
        name: "ConstraintKind",
        doc: "The kind of a constraint and its values.",
        shape: Shape::Choice(&[
            crate::format::fields("Coincidence", &[
                opt("orientation", Ty::Obj("Orientation"), "For two planes: how their normals point. Default: `Undefined`."),
            ], "The elements coincide: axis / axis, plane / plane, point / point, point / line, point / plane, line / plane. A cylindrical or conical face stands for its axis, a circular edge for the axis of its circle, a sphere for its centre."),
            unit("Contact", "Two planar faces touch, facing each other; a cylinder or a sphere touches a planar face; two cylinders of equal radius share their axis; two cones of one angle share their tip, a ball rests in a cone."),
            crate::format::fields("Offset", &[
                crate::format::f("distance", Ty::Num, true, "mm", "The signed distance of the first element from the second plane, along that plane's normal."),
                opt("orientation", Ty::Obj("Orientation"), "For two planes: how their normals point. Default: `Undefined`."),
            ], "Two planes, or a point and a plane, at a distance."),
            crate::format::fields("Angle", &[
                opt("mode", Ty::Obj("AngleMode"), "Default: `Angle`."),
                crate::format::f("angle", Ty::Num, false, "rad", "The angle between the normals of planes or the directions of lines (axes), for `mode` `Angle` and `Planar`, as shown in `sector`. Default 0."),
                crate::format::f("sector", Ty::Uint, false, "", "The angular sector, 0 to 3, `angle` is given in: the same placement reads as a, a + pi, pi - a and 2 pi - a. Default 0."),
            ], "The angle between two planes or lines. `Planar` takes a third element, the axis (a line or a cylinder of the first or the second element's component), and turns the first element's direction from the second's about it, signed."),
            crate::format::fields("Middle", &[
                opt("orientation", Ty::Obj("Orientation"), "Between two middle planes: how their normals point. Default: `Undefined`."),
            ], "The first element lies on the plane halfway between two planar faces of one other component: `elements` are the first one, the two faces, and if the first component gives a middle plane too, the other face of that one. The plane halfway has the same signed distance from both faces along their outward normals."),
            unit("Frame", "Two axis systems lie on one another: origin on origin, axes along axes."),
            crate::format::fields("Fix", &[
                req("component", Ty::Uint, "The id of the component that keeps its place."),
                opt("at", Ty::Obj("Placement"), "Fix in space: where the component was when fixed, in the frame of the product at the top. A move may take it away; the next Update puts it back there. Absent: a relative fix, the component stays wherever it is."),
            ], "A component keeps its place: Update does not move it (and the components holding it); the others move to it."),
            unit("FixTogether", "Fix Together: the components of `members` keep the places they had relative to each other, as written in their `at`, and move as one body. Its `elements` are absent."),
        ]),
    },
    TypeDef {
        name: "Tangent",
        doc: "Which side of each other two round faces in contact are on.",
        shape: Shape::Choice(&[
            unit("Outside", "Beside each other: their axes (or centres) lie the sum of the radii apart."),
            unit("Inside", "The smaller rolls inside the larger: the difference of the radii apart."),
        ]),
    },
    TypeDef {
        name: "Member",
        doc: "A component of a Fix Together.",
        shape: Shape::Object(&[
            req("component", Ty::Uint, "The id of the component."),
            req("at", Ty::Obj("Placement"), "Its placement in the frame of the product at the top when the constraint was made: the members keep these places relative to each other."),
        ]),
    },
    TypeDef {
        name: "Mechanism",
        doc: "A mechanism: parts joined so that they can move against each other. A joint is held by assembly constraints of the product.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Unique among the ids of the product."),
            req("name", Ty::Str, "`Mechanism.1`, ..."),
            opt("owner", Ty::Uint, "The product whose components it moves, as a constraint's `owner`. Absent: the product at the top."),
            opt("fixed", Ty::Uint, "The component that stays where it is. Absent: none chosen yet."),
            opt("joints", Ty::Arr(&Ty::Obj("Joint")), "Its joints, in the order they were made. Default: none."),
        ]),
    },
    TypeDef {
        name: "Joint",
        doc: "A joint of a mechanism.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Unique among the ids of the product."),
            req("name", Ty::Str, "`Revolute.1`, ..., unique in the mechanism."),
            req("kind", Ty::Obj("JointKind"), "What it lets its parts do."),
            opt("constraints", Ty::Arr(&Ty::Uint), "The ids of the constraints that hold it. Absent for a gear, a rack, a cable, a belt and a joint on curves."),
            opt("parts", Ty::Arr(&Ty::Uint), "The ids of the two components it joins: its values are of the second one relative to the first. Absent for a gear, a rack, a cable and a belt."),
            opt("zero", Ty::Obj("Placement"), "The placement of the second component in the frame of the first where the joint's angle and length are 0. Default: the identity."),
            opt("reversed", Ty::Bool, "The values count against the axis. Default: false."),
            opt("on", Ty::Arr(&Ty::Obj("ElementRef")), "For `PointCurve` and `Rolling`: an element of the first part (a vertex, the middle of a ball or a round edge; an edge) and an edge of the second. An edge stands for all that go on from it smoothly. Absent for the other kinds."),
            opt("wheels", Ty::Arr(&Ty::Obj("BeltWheel")), "The wheels of a belt after the first two, in the order it runs over them. Default: none."),
            opt("command", Ty::Obj("Drive"), "The motion a simulation drives. Absent: none."),
            opt("stops", Ty::Arr(&Ty::Obj("Drive")), "How far the joint goes in motions no command drives: a simulation stops there. Default: none."),
            opt("law", Ty::Obj("LawExpr"), "The value of the command over time, a formula of `t` in seconds. Absent: none."),
            opt("table", Ty::Obj("TimeTable"), "The value of the command over time by rows, in place of `law`. Absent: none."),
            opt("turned", Ty::Num, "Its angle at the last position kept, radians, whole turns counted (the placements give it only up to a turn). Default: 0."),
        ]),
    },
    TypeDef {
        name: "Drive",
        doc: "The command of a joint.",
        shape: Shape::Object(&[
            req("motion", Ty::Obj("Motion"), "What it drives."),
            req("lower", Ty::Num, "The least value, radians or mm."),
            req("upper", Ty::Num, "The greatest value, greater than `lower`."),
        ]),
    },
    TypeDef {
        name: "LawExpr",
        doc: "A formula of the time `t`, as in a part file (docs/format/kpart.md).",
        shape: Shape::Object(&[
            req("formula", Ty::Str, "The formula in its stored form, references by id, `{u:0}` for `t`."),
            opt("values", Ty::Arr(&Ty::Obj("LawValue")), "The parameters it reads. Written only when not empty."),
        ]),
    },
    TypeDef {
        name: "LawValue",
        doc: "The value of a parameter a formula of `t` reads, as last seen.",
        shape: Shape::Object(&[
            req("param", Ty::Obj("ParamRef"), "The parameter."),
            crate::format::f("value", Ty::Num, true, "", "Its value (mm, radians, or the number)."),
            req("kind", Ty::Obj("ParamKind"), "What it holds."),
        ]),
    },
    TypeDef {
        name: "BeltWheel",
        doc: "A wheel of a belt after its first two.",
        shape: Shape::Object(&[
            req("joint", Ty::Uint, "The id of a revolute joint of the mechanism that has a component in common with the first one of the belt."),
            req("radius", Ty::Num, "Its radius, mm, or its teeth, in the measure of the first two."),
            opt("outside", Ty::Bool, "It presses on the belt from outside and turns the other way. Default: false."),
            opt("phase", Ty::Num, "The sum of the first angle of the belt and the ratio times that of this wheel, radians. Default: 0."),
        ]),
    },
    TypeDef {
        name: "TimeTable",
        doc: "The value of a command over time, or over the command of another joint, by rows. Before the first row and after the last it stands still there.",
        shape: Shape::Object(&[
            req("points", Ty::Arr(&Ty::Arr(&Ty::Num)), "The rows, two at least: the time in seconds or the value of the other command in radians or mm, rising, and the value in radians or mm."),
            opt("over", Ty::Obj("MotionLead"), "What it goes over in place of the time. Absent: the time."),
            opt("between", Ty::Obj("MotionBetween"), "How it goes from one row to the next. Default: `Rest`."),
            opt("again", Ty::Bool, "It begins anew after the last row, which has the value of the first. Default: false."),
        ]),
    },
    TypeDef {
        name: "MotionLead",
        doc: "The command of another joint that a table goes over.",
        shape: Shape::Object(&[
            req("joint", Ty::Uint, "The id of a joint of the same mechanism with a command that is no such table itself."),
            req("motion", Ty::Obj("Motion"), "What that command drives."),
        ]),
    },
    TypeDef {
        name: "MotionBetween",
        doc: "How a motion goes from one row of its table to the next.",
        shape: Shape::Choice(&[
            unit("Rest", "It rests at every row; between two the part done is `u^3 (10 - 15 u + 6 u^2)` of the part `u` of the time."),
            unit("Steady", "Cubic pieces through the rows that never go beyond them (Fritsch and Carlson 1980)."),
            unit("Smooth", "The cubic spline through the rows, straight at its ends, or closed when it begins anew."),
        ]),
    },
    TypeDef {
        name: "Motion",
        doc: "What the command of a joint drives.",
        shape: Shape::Choice(&[
            unit("Angle", "The angle about the joint's axis, radians."),
            unit("Length", "The length along it, mm."),
        ]),
    },
    TypeDef {
        name: "JointKind",
        doc: "What a joint lets its two components do.",
        shape: Shape::Choice(&[
            unit("Revolute", "They turn about an axis."),
            unit("Prismatic", "They slide along a direction."),
            unit("Cylindrical", "They turn about an axis and slide along it."),
            unit("Rigid", "They move as one."),
            unit("Spherical", "They turn about a common point ."),
            unit("Planar", "They slide and turn on a common plane."),
            unit("Universal", "They turn about two axes that cross at a right angle."),
            crate::format::fields("Even", &[
                req("shafts", Ty::Arr(&Ty::Arr(&Ty::Num)), "The directions of the two shafts, each in the frame of its own component: two times x, y, z."),
            ], "Two shafts that meet in a point and turn alike however they are bent (a constant-velocity joint), as they stood in `zero`. Its constraint brings the points together."),
            crate::format::fields("Screw", &[
                req("pitch", Ty::Num, "mm along the axis per turn, not 0; negative: a left-hand thread."),
            ], "They turn about an axis and move along it by the pitch."),
            crate::format::fields("Rack", &[
                req("turn", Ty::Uint, "The id of a revolute joint of the mechanism: the pinion."),
                req("slide", Ty::Uint, "The id of a prismatic joint: the rack."),
                req("travel", Ty::Num, "mm the rack moves per turn, not 0; negative: the other way."),
                req("phase", Ty::Num, "The length less what the angle has moved it, mm."),
            ], "A turn of one joint moves the other along."),
            crate::format::fields("Cable", &[
                req("first", Ty::Uint, "The id of a prismatic joint of the mechanism."),
                req("second", Ty::Uint, "The id of another one."),
                req("ratio", Ty::Num, "How many times as far the second moves, not 0; negative: the other way."),
                req("phase", Ty::Num, "The second length less `ratio` times the first, mm."),
            ], "The lengths of two prismatic joints keep a ratio."),
            crate::format::fields("Gear", &[
                req("first", Ty::Uint, "The id of a revolute joint of the mechanism."),
                req("second", Ty::Uint, "The id of another one that has a component in common with it."),
                req("sizes", Ty::Arr(&Ty::Num), "The teeth or pitch radii of the wheel of each joint, two positive numbers: only their ratio counts."),
                req("internal", Ty::Bool, "One wheel is inside the other: seen from the common component they turn the same way; else opposite ways."),
                req("phase", Ty::Num, "The sum of the first angle and the ratio times the second (signed as above) that the gear keeps, radians."),
            ], "The angles of two revolute joints keep a ratio."),
            crate::format::fields("Belt", &[
                req("first", Ty::Uint, "The id of a revolute joint of the mechanism."),
                req("second", Ty::Uint, "The id of another one that has a component in common with it."),
                req("radii", Ty::Arr(&Ty::Num), "The radius of the wheel of each joint, mm, or the teeth of two chain wheels: two positive numbers."),
                req("crossed", Ty::Bool, "The belt is crossed: seen from the common component the wheels turn opposite ways; else the same way."),
                req("phase", Ty::Num, "The sum of the first angle and the ratio times the second (signed as above) that the belt keeps, radians."),
            ], "A belt or a chain runs over the wheels of two revolute joints, and of more of them in `wheels`."),
            unit("PointCurve", "A point of the first part stays on a curve of the second: `on` has both."),
            crate::format::fields("Rolling", &[
                req("slips", Ty::Bool, "They may slip on each other; else they roll from where they stand."),
            ], "Curves of the two parts in parallel planes touch: `on` has both."),
        ]),
    },
    TypeDef {
        name: "Orientation",
        doc: "How the normals of two planes of a constraint point.",
        shape: Shape::Choice(&[
            unit("Undefined", "Whichever is nearer when Update solves."),
            unit("Same", "The same way."),
            unit("Opposite", "Opposite ways."),
        ]),
    },
    TypeDef {
        name: "AngleMode",
        doc: "The sub-modes of an Angle constraint.",
        shape: Shape::Choice(&[
            unit("Angle", "At `angle`."),
            unit("Parallel", "Parallel (either way)."),
            unit("Perpendicular", "Perpendicular."),
            unit("Planar", "At `angle` about an axis, the third element (Planar angle)."),
        ]),
    },
    TypeDef {
        name: "ElementRef",
        doc: "An element of a component: the component and the element's stable topological name in the part it shows, never an index. A name that no longer resolves makes the constraint broken (it is kept, not applied).",
        shape: Shape::Object(&[
            req("component", Ty::Uint, "The id of the component the element is shown under (for an element inside a sub-product, the sub-product's instance in this product)."),
            opt("path", Ty::Arr(&Ty::Uint), "For a component that is a product document: the component ids that lead from that document down to the part the element is in. It tells two instances of one part apart, whatever the order of the parts. Default: none (the component is a part)."),
            req("name", Ty::Any, "The element's `SubName`, as in the part format (docs/format/kpart.md): `{\"Face\": FaceName}`, `{\"Edge\": ...}` or `{\"Vertex\": ...}`. Or a plane, line, axis or point of the part: `{\"Datum\": {\"feature\": id}}` for reference element `id`, `{\"Datum\": {\"feature\": id, \"part\": p}}` for part `p` (`Origin`, `X`, `Y`, `Z`, `Xy`, `Yz`, `Zx`) of axis system `id`, `{\"Datum\": {\"part\": p}}` for the part's origin."),
        ]),
    },
    TypeDef {
        name: "Link",
        doc: "A document the product points to. Its identity is `id`; `path` only says where it was last found.",
        shape: Shape::Object(&[
            req("id", Ty::Str, "The permanent `id` of the part or product file."),
            req("kind", Ty::Obj("LinkKind"), "What the document is."),
            req("name", Ty::Str, "The document's name when the product was last saved (its file name without the extension)."),
            opt("part_number", Ty::Str, "The document's part number when the product was last saved, when it is not `name`. The tree shows it while the document is not open; instances are named after it. Absent: `name`."),
            opt("path", Ty::Str, "Where the file was when the product was last saved: relative to the folder of the product file, with `/` between folders (`Bolt.kpart`, `../parts/Bolt.kpart`); absolute only when no relative path exists. Absent while the document was never saved. A reader looks there first, then for a file with this `id` among the part and product files next to the product."),
            opt("revision", Ty::Obj("LinkRevision"), "The revision of the document the product was saved against, written by a vault at check-in; a program without a vault keeps it as it is and writes none. The identity of the link stays `id`: a document whose content hash differs is the same document, changed since."),
        ]),
    },
    TypeDef {
        name: "Card",
        doc: "What a product knows of a document it does not open.",
        shape: Shape::Object(&[
            opt("bounds", Ty::Arr(&Ty::Vec3), "The box of what it shows, in its own frame: the lowest and the highest corner, mm. Absent: it shows nothing."),
            opt("mass", Ty::Num, "kg. Absent: not known, a body has no material."),
            opt("description", Ty::Str, "Its description, as lists show it. Default: none."),
            opt("nomenclature", Ty::Str, "Its nomenclature. Default: none."),
            opt("revision", Ty::Str, "Its revision label. Default: none."),
            opt("material", Ty::Str, "What it is made of. Default: none."),
            opt("custom", Ty::Map(&Ty::Str), "The other key / value properties of the document. Default: none."),
        ]),
    },
    TypeDef {
        name: "LoadRule",
        doc: "Which components are loaded: those that meet every condition given, and those nothing is known of.",
        shape: Shape::Object(&[
            opt("name", Ty::Str, "The name of the instance or of its document has this in it, upper and lower case alike. Default: any."),
            opt("size", Ty::Num, "The longest side of the box in the document's own frame is as long, mm. Absent: any."),
            opt("near", Ty::Obj("LoadNear"), "It stands near others. Absent: anywhere."),
            opt("most", Ty::Uint, "So many at the most, the largest first. Absent: all."),
        ]),
    },
    TypeDef {
        name: "LoadNear",
        doc: "Near some components, by the boxes.",
        shape: Shape::Object(&[
            req("of", Ty::Arr(&Ty::Uint), "The ids of the components it is near to."),
            req("distance", Ty::Num, "How far the boxes may be apart, mm."),
        ]),
    },
    TypeDef {
        name: "LinkRevision",
        doc: "The revision a link was saved against.",
        shape: Shape::Object(&[
            req("label", Ty::Str, "The revision and iteration label of the document pointed to: `B.2`."),
            opt("content_hash", Ty::Str, "The content hash of that document then, with its algorithm prefix (`sha256:` and hex; docs/format/kpart.md, Content hash)."),
        ]),
    },
    TypeDef {
        name: "LinkKind",
        doc: "The kind of a pointed document.",
        shape: Shape::Choice(&[
            unit("part", "A part file (`.kpart`)."),
            unit("product", "A product file (`.kproduct`)."),
        ]),
    },
    TypeDef {
        name: "Component",
        doc: "One instance in the product.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "The component's id, unique among all components of the file (nested ones included), never reused."),
            req("instance", Ty::Str, "The instance name (`Bolt.1`), unique among the components of the same parent."),
            opt("placement", Ty::Obj("Placement"), "Where the instance is, in the frame of the product or component that holds it. Default: where the document is (no rotation, no translation)."),
            req("source", Ty::Obj("Source"), "What it is an instance of."),
            opt("number", Ty::Str, "The number Generate Numbering gave it: `1`, `2`, ... or `A`, `B`, ...; every instance of one reference below one product has the same. Absent: none."),
            opt("color", Ty::Arr(&Ty::Uint), "The colour this instance shows in the product, over its document's own: `[r, g, b]`, each 0 to 255. Absent: the document's colours."),
            opt("opacity", Ty::Uint, "How much of its faces is there in the product, 0 to 100 percent, times what its document says. Absent: 100."),
            opt("hidden", Ty::Bool, "Hide/Show in this product: true, the instance and what it holds are not drawn; its constraints hold. Default: false."),
            opt("off", Ty::Bool, "Switched off: the component and what it holds are not drawn, not checked, not solved, not written to files of other formats, not listed and not weighed; its constraints rest. Default: false."),
            opt("unloaded", Ty::Bool, "Its document is not opened: the view shows the box of its card, lists and masses go by the card, and constraints on its faces rest. Default: false."),
            opt("not_listed", Ty::Bool, "Lists, balloons and costs leave it out, though it is drawn: a jig, or a part of the customer. Default: false."),
            opt("weightless", Ty::Bool, "Masses leave it out. Default: false."),
            opt("lifted", Ty::Bool, "It is never put together as such: lists count its parts one level up, in its place. Default: false."),
            f("mass", Ty::Num, false, "kg", "The mass typed for the instance, in place of what its solids weigh. Absent: none typed."),
            opt("which", Ty::Obj("Which"), "What the instance shows of its document in place of the document as it stands: a row of the part's design table, or a version of the product. Absent: the document as it stands."),
            opt("flexible", Ty::Bool, "For an instance of a product document: true, the components at the top of that document move apart from it in this product, held by the document's own constraints; the document does not change. Default: false, the instance is one rigid body."),
            opt("inner", Ty::Arr(&Ty::Obj("Member")), "For a flexible instance: where it has each component at the top of its document, by the component's id there, in the frame of the instance (not of the product at the top, as in a Fix Together). A component not listed is where the document has it. Default: none."),
        ]),
    },
    TypeDef {
        name: "Which",
        doc: "One row of the design table of a part, or one version of a product.",
        shape: Shape::Choice(&[
            fields("Row", &[
                req("table", Ty::Uint, "The id of the design table in the part."),
                req("row", Ty::Uint, "The lasting number of the row (`row_ids` of the table), not its place."),
                req("name", Ty::Str, "What the row was called when it was chosen, to say what is meant once it is gone."),
            ], "The part with the values of that row."),
            fields("Version", &[
                req("id", Ty::Uint, "The id of the version in the product."),
                req("name", Ty::Str, "What the version was called when it was chosen."),
            ], "The product as that version, its components where they were when it was last in use."),
        ]),
    },
    TypeDef {
        name: "Versions",
        doc: "Versions of the product: which components are there, in which size, with which values and where.",
        shape: Shape::Object(&[
            req("next", Ty::Uint, "The id the next version gets; none is used twice."),
            req("active", Ty::Uint, "The version the file stands as."),
            opt("alone", Ty::Bool, "Whether a change of the product itself goes to the active version alone, and not to every version that says nothing else. Default: false."),
            req("list", Ty::Arr(&Ty::Obj("Version")), "The versions. The first has a cell for everything any other one sets."),
        ]),
    },
    TypeDef {
        name: "Version",
        doc: "A version of the product: cells laid over those of the version it comes from.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id, unique among the versions."),
            req("name", Ty::Str, "Its name, unique among the versions."),
            opt("parent", Ty::Uint, "The version it comes from. Absent for the first one alone."),
            opt("part_number", Ty::Str, "Its part number. Absent: the product's, a dash and its name."),
            opt("description", Ty::Str, "Its description. Absent: the product's."),
            opt("cells", Ty::Arr(&Ty::Obj("Cell")), "What it sets, each thing once. What it does not set is as in the version it comes from. Default: none."),
            opt("places", Ty::Arr(&Ty::Obj("Member")), "Where the components were when it was left, each in the frame of what holds it. Absent for the active one, and for one never in use. Default: none."),
        ]),
    },
    TypeDef {
        name: "Cell",
        doc: "One thing a version sets.",
        shape: Shape::Choice(&[
            fields("On", &[
                req("component", Ty::Uint, "The component."),
                req("on", Ty::Bool, "Whether it is there (the contrary of `off` of the component)."),
            ], "A component that is there or not."),
            fields("Holds", &[
                req("constraint", Ty::Uint, "The constraint."),
                req("on", Ty::Bool, "Whether it is active."),
            ], "A constraint that holds or rests."),
            fields("Shows", &[
                req("component", Ty::Uint, "The component."),
                opt("which", Ty::Obj("Which"), "What it shows of its document. Absent: the document as it stands."),
            ], "The size or version a component shows."),
            fields("Value", &[
                req("parameter", Ty::Obj("ParamRef"), "The parameter; of a constraint its id."),
                opt("value", Ty::Num, "The value in mm, radians, 1 or 0, or the number. Default: 0."),
                opt("text", Ty::Str, "The words of a text or a choice. Written only when not empty."),
            ], "The value of a parameter of the product."),
        ]),
    },
    TypeDef {
        name: "SourceKind",
        doc: "Where a product comes from.",
        shape: Shape::Choice(&[
            unit("Unknown", "Not said."),
            unit("Made", "Made in the company."),
            unit("Bought", "Bought from a supplier."),
        ]),
    },
    TypeDef {
        name: "Parameters",
        doc: "The parameter table of the product, as in a part file (docs/format/kpart.md, Parameters): user parameters and relations (formulas).",
        shape: Shape::Object(&[
            opt("user", Ty::Arr(&Ty::Obj("UserParam")), "The user parameters, in the order they were made. Written only when not empty."),
            opt("relations", Ty::Arr(&Ty::Obj("Relation")), "The relations; at most one drives a parameter. Written only when not empty."),
            opt("next_id", Ty::Uint, "The id the next user parameter or relation gets. Default 1."),
            opt("counters", Ty::Map(&Ty::Uint), "Per base name, how many were made. Written only when not empty."),
        ]),
    },
    TypeDef {
        name: "UserParam",
        doc: "A user parameter: a named value of the product.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table."),
            req("name", Ty::Str, "Its name, unique among the parameters and relations."),
            req("kind", Ty::Obj("ParamKind"), "What it holds."),
            crate::format::f("value", Ty::Num, true, "mm / rad", "Its value: mm for a length, radians for an angle, a whole number for an integer, 1 or 0 for yes or no, else the unit of its kind; 0 for a text or a choice."),
            opt("text", Ty::Str, "The words of a `Text` or a `Choice`. Written only when not empty."),
            opt("options", Ty::Arr(&Ty::Str), "The words a `Choice` is out of, in their order. Written only when not empty."),
            opt("shown", Ty::Bool, "Important: a program lists it first. Written only when set."),
            opt("folder", Ty::Str, "The folder it is listed in, by name. Written only when not empty."),
            opt("comment", Ty::Str, "Free text. Written only when not empty."),
            opt("limits", Ty::Obj("ParamLimits"), "The values it may have. Written only when there are limits."),
        ]),
    },
    TypeDef {
        name: "ParamLimits",
        doc: "The values a user parameter may have, in its unit (mm, radians). A relation, table or rule that gives another value fails.",
        shape: Shape::Object(&[
            opt("min", Ty::Num, "The smallest value. Absent: none."),
            opt("max", Ty::Num, "The greatest value. Absent: none."),
            opt("values", Ty::Arr(&Ty::Num), "The only values it may have. Written only when not empty."),
            opt("locked", Ty::Bool, "It keeps the value it has until it is unlocked. Written only when set."),
        ]),
    },
    TypeDef {
        name: "ParamKind",
        doc: "The kind of a parameter.",
        shape: Shape::Choice(&[
            unit("Length", "A length, mm."),
            unit("Angle", "An angle, radians."),
            unit("Real", "A number without unit."),
            unit("Integer", "A whole number."),
            unit("Truth", "Yes or no; the value is 1 or 0."),
            unit("Text", "A text, in `text`; the value is 0."),
            unit("Choice", "One of the words in `options`, in `text`; the value is 0."),
            unit("Area", "An area, mm²."),
            unit("Volume", "A volume, mm³."),
            unit("Mass", "A mass, kg."),
            unit("Force", "A force, N."),
        ]),
    },
    TypeDef {
        name: "Relation",
        doc: "A relation: drives one parameter with a formula over others.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table."),
            req("name", Ty::Str, "Its name (`Formula.1`, ...)."),
            req("target", Ty::Obj("ParamRef"), "The parameter it drives."),
            req("formula", Ty::Str, "The formula in its stored form, as in a part file: references by id, `{u:3}` for user parameter 3, `{f:12:Offset}` for the value of constraint 12."),
            opt("deactivated", Ty::Bool, "A deactivated relation does not drive its target. Written only when set."),
        ]),
    },
    TypeDef {
        name: "ParamRef",
        doc: "A parameter of the product: a user parameter or the value of a constraint.",
        shape: Shape::Choice(&[
            crate::format::value("User", Ty::Uint, "A user parameter, by id."),
            crate::format::fields("Feature", &[
                req("feature", Ty::Uint, "The `id` of the constraint (a deleted one is a broken reference the evaluation reports)."),
                req("path", Ty::Str, "`Offset` for an Offset constraint's distance, `Angle` for an Angle constraint's angle."),
            ], "The value of a constraint."),
        ]),
    },
    TypeDef {
        name: "Placement",
        doc: "A rigid placement: a point `p` of the instance is at `rotation * p + translation` in the frame that holds it.",
        shape: Shape::Object(&[
            req("rotation", Ty::Arr(&Ty::Vec3), "The rows of a 3 x 3 rotation matrix: orthonormal, determinant +1 (within 1e-9); a mirror is not a placement."),
            crate::format::f("translation", Ty::Vec3, true, "mm", "The translation."),
        ]),
    },
    TypeDef {
        name: "Source",
        doc: "What a component is an instance of.",
        shape: Shape::Choice(&[
            crate::format::value("Document", Ty::Str, "A part or product document: the `id` of one of the product's `documents`."),
            crate::format::fields("Component", &[
                req("name", Ty::Str, "Its name (part number): `Product2`."),
                req("components", Ty::Arr(&Ty::Obj("Component")), "The components below it."),
            ], "A component of this product that has no file of its own, stored here with its components."),
        ]),
    },
];

/// The JSON Schema (draft 2020-12) of the product files this version
/// writes.
pub fn schema() -> Value {
    crate::format::schema_for(
        TYPES,
        FORMAT_NAME,
        FORMAT_VERSION,
        &format!("OpenKangal product file (.kproduct), format version {FORMAT_VERSION}"),
    )
}

/// The schema as committed.
pub fn schema_text() -> String {
    crate::format::pretty(&schema())
}

/// The field reference of the specification.
pub fn reference_markdown() -> String {
    crate::format::reference_markdown_for(TYPES)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::doc::Document;
    use crate::product::{Link, LinkKind, Placement, Product};
    use crate::test_support::product_schema_errors;
    use glam::DVec3;

    /// A product with every member the format has: two links (one with a
    /// path), a moved instance, a component of its own with an instance
    /// below it.
    fn example() -> Document {
        let mut doc = Document::new_product("Gearbox".into());
        let mut p = Product::new();
        let link = |id: &str, kind, name: &str, path: Option<&str>| Link {
            id: id.into(),
            kind,
            name: name.into(),
            // A part number apart from the file name.
            part_number: (name == "Housing").then(|| "HSG-100".into()),
            path: path.map(str::to_owned),
            revision: None,
            extra: Default::default(),
        };
        p.insert_document(
            None,
            link(
                "11111111-1111-4111-8111-111111111111",
                LinkKind::Part,
                "Housing",
                Some("Housing.kpart"),
            ),
            Placement::IDENTITY,
        );
        let sub = p.insert_component(None, "Product2".into()).unwrap();
        p.insert_document(
            Some(sub),
            link(
                "22222222-2222-4222-8222-222222222222",
                LinkKind::Product,
                "Shaft",
                None,
            ),
            Placement::translation(DVec3::new(0.0, 0.0, 25.0)),
        );
        doc.state.product = Some(p.into());
        doc.state.properties.part_number = Some("GBX-1".into());
        doc.meta.revision = Some(serde_json::json!({"label": "A"}));
        doc.meta.origin = Some("33333333-3333-4333-8333-333333333333".into());
        doc
    }

    #[test]
    fn what_the_program_writes_fits_the_schema_and_reads_back() {
        let doc = example();
        let text = doc.to_json_at(Some("2026-12-09T10:00:00Z"));
        let file: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        assert_eq!(file["format"], "kproduct");
        let back = Document::read(&text).unwrap();
        assert_eq!(back.state.product, doc.state.product);
        assert_eq!(file["document"]["part_number"], "GBX-1");
        assert_eq!(file["document"]["documents"][0]["part_number"], "HSG-100");
        assert_eq!(back.state.properties.part_number.as_deref(), Some("GBX-1"));
        // The instance is named after the part number.
        let p = back.product().unwrap();
        assert_eq!(p.components[0].instance, "HSG-100.1");
        assert_eq!(back.meta.id, doc.meta.id);
        assert_eq!(back.meta.revision, doc.meta.revision);
        assert!(back.is_product());
    }

    #[test]
    fn unknown_members_survive_and_bad_files_are_refused() {
        let doc = example();
        let mut file: Value = serde_json::from_str(&doc.to_json_at(None)).unwrap();
        file["vault"] = "x".into();
        file["document"]["layer"] = 3.into();
        file["document"]["components"][0]["colour"] = "red".into();
        file["document"]["documents"][0]["pdm"] = true.into();
        let back = Document::read(&file.to_string()).unwrap();
        let again: Value = serde_json::from_str(&back.to_json_at(None)).unwrap();
        assert_eq!(again["vault"], "x");
        assert_eq!(again["document"]["layer"], 3);
        assert_eq!(again["document"]["components"][0]["colour"], "red");
        assert_eq!(again["document"]["documents"][0]["pdm"], true);

        let refused = |f: &Value| Document::read(&f.to_string()).err().map(|e| e.key);
        let mut newer = file.clone();
        newer["version"] = 99.into();
        assert_eq!(refused(&newer), Some("err_file_version"));
        let mut mirror = file.clone();
        mirror["document"]["components"][0]["placement"]["rotation"][0][0] = (-1.0).into();
        let e = Document::read(&mirror.to_string()).err().unwrap();
        assert_eq!(e.key, "err_file_format");
        assert_eq!(e.problem.unwrap().key(), "chk_component_placement");
        let mut dangling = file.clone();
        dangling["document"]["documents"] = Value::Array(vec![]);
        assert_eq!(
            Document::read(&dangling.to_string())
                .err()
                .unwrap()
                .problem
                .unwrap()
                .key(),
            "chk_component_document"
        );
        let mut twice = file.clone();
        twice["document"]["components"][1]["id"] = 1.into();
        assert_eq!(
            Document::read(&twice.to_string())
                .err()
                .unwrap()
                .problem
                .unwrap()
                .key(),
            "chk_component_duplicate"
        );
    }

    #[test]
    fn the_constraints_of_a_file_are_read() {
        use crate::asm_constraint::{AngleMode, ConstraintKind, Orientation};
        let text = include_str!("../../kangal-core/tests/samples/constraints.kproduct");
        let file: Value = serde_json::from_str(text).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        let doc = Document::read(text).unwrap();
        let p = doc.product().unwrap();
        let names: Vec<&str> = p.constraints.iter().map(|k| k.name.as_str()).collect();
        assert_eq!(
            names,
            ["Fix.1", "Coincidence.1", "Contact.1", "Offset.1", "Angle.1"]
        );
        assert!(p.is_fixed(1) && !p.is_fixed(2));
        assert_eq!(
            p.constraint(7).unwrap().kind,
            ConstraintKind::Offset {
                distance: 2.5,
                orientation: Orientation::Opposite
            }
        );
        let angle = p.constraint(8).unwrap();
        assert!(!angle.active);
        assert!(matches!(
            angle.kind,
            ConstraintKind::Angle {
                mode: AngleMode::Angle,
                ..
            }
        ));
        assert_eq!(p.constraint(5).unwrap().elements[1].component, 1);
        // Written back the same.
        let again: Value = serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
        assert_eq!(
            again["document"]["constraints"],
            file["document"]["constraints"]
        );
        assert_eq!(product_schema_errors(&again), Vec::<String>::new());
        // A constraint on a component that is not there is refused.
        let mut dangling = file.clone();
        dangling["document"]["constraints"][1]["elements"][0]["component"] = 42.into();
        assert_eq!(
            Document::read(&dangling.to_string())
                .err()
                .unwrap()
                .problem
                .unwrap()
                .key(),
            "chk_constraint_component"
        );
    }

    #[test]
    fn a_file_without_constraints_is_read() {
        let text = include_str!("../../kangal-core/tests/samples/never_saved.kproduct");
        let file: Value = serde_json::from_str(text).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        let doc = Document::read(text).unwrap();
        let p = doc.product().unwrap();
        let names: Vec<&str> = p.all().iter().map(|c| c.instance.as_str()).collect();
        assert_eq!(
            names,
            ["Bracket.1", "Shaft.1", "Product2.1", "Bolt.1", "Bolt.2"]
        );
        assert_eq!(p.documents.len(), 3);
        assert_eq!(
            p.component(4).unwrap().placement.translation,
            [30.0, 0.0, 10.0]
        );
    }

    #[test]
    fn a_flexible_vice_is_read() {
        let text = include_str!("../../kangal-core/tests/samples/flexible_vice.kproduct");
        let file: Value = serde_json::from_str(text).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        let doc = Document::read(text).unwrap();
        let p = doc.product().unwrap();
        // The jaw is where the flexible instance has it.
        assert!(p.is_flexible(2) && !p.is_flexible(1));
        let jaw = crate::asm_flexible::inner_id(2, 2);
        let at = p.world(jaw).unwrap().translation;
        assert!((at - DVec3::new(45.0, 0.0, 50.0)).length() < 1e-12);
        assert!(p.component(3).unwrap().hidden);
        // Its plane, by the path inside the vice and its feature.
        let e = &p.constraints[0].elements;
        assert_eq!(e[0].path, [2]);
        assert_eq!(p.seat(&e[0]), jaw);
        assert!(matches!(
            e[0].name,
            crate::asm_datum::ElementName::Datum { .. }
        ));
        // Written back, nothing is lost.
        let again: Value = serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
        assert_eq!(
            again["document"]["constraints"],
            file["document"]["constraints"]
        );
        assert_eq!(
            again["document"]["components"],
            file["document"]["components"]
        );
    }

    #[test]
    fn limits_and_a_tangent_contact_are_read() {
        let text = include_str!("../../kangal-core/tests/samples/limits.kproduct");
        let file: Value = serde_json::from_str(text).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        let doc = Document::read(text).unwrap();
        let p = doc.product().unwrap();
        let of = |name: &str| p.constraints.iter().find(|k| k.name == name).unwrap();
        assert_eq!(of("Offset.1").limits, Some([1.0, 4.5]));
        assert_eq!(
            of("Contact.1").tangent,
            Some(crate::asm_limits::Tangent::Outside)
        );
        let again: Value = serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
        for (a, b) in [("Offset.1", "limits"), ("Contact.1", "tangent")] {
            let find = |f: &Value| {
                let all = f["document"]["constraints"].as_array().unwrap();
                all.iter().find(|k| k["name"] == a).unwrap()[b].clone()
            };
            assert_eq!(find(&again), find(&file), "{a}");
        }
        // Limits the wrong way round are refused by the name of theirs.
        let mut bad = file.clone();
        let all = bad["document"]["constraints"].as_array_mut().unwrap();
        let k = all.iter_mut().find(|k| k["name"] == "Offset.1").unwrap();
        k["limits"] = serde_json::json!([4.5, 1.0]);
        let refused = Document::read(&bad.to_string()).unwrap_err();
        assert_eq!(refused.problem.unwrap().key(), "chk_constraint_limits");
    }

    #[test]
    fn a_link_revision_is_written_read_and_kept() {
        let text = include_str!("../../kangal-core/tests/samples/links.kproduct");
        let mut doc = Document::read(text).unwrap();
        let hash = crate::content_hash::content_hash(&serde_json::json!({"name": "Bracket"}));
        doc.product_mut().unwrap().documents[0].revision = Some(crate::product::LinkRevision {
            label: "B.2".into(),
            content_hash: Some(hash.clone()),
        });
        let written = crate::product::to_json_at(&doc, None);
        let file: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        assert_eq!(
            file["document"]["documents"][0]["revision"],
            serde_json::json!({"label": "B.2", "content_hash": hash})
        );
        let back = Document::read(&written).unwrap();
        let link = &back.product().unwrap().documents[0];
        assert_eq!(link.revision.as_ref().unwrap().label, "B.2");
        assert_eq!(link.id, "a1000000-0000-4000-8000-000000000001");
        // The revision never replaces the identity: the document is the same one.
        assert!(back.product().unwrap().documents[1].revision.is_none());
    }

    #[test]
    fn part_numbers_are_read() {
        let text = include_str!("../../kangal-core/tests/samples/part_numbers.kproduct");
        let file: Value = serde_json::from_str(text).unwrap();
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        let doc = Document::read(text).unwrap();
        assert_eq!(doc.state.name, "Gearbox");
        assert_eq!(doc.state.properties.part_number.as_deref(), Some("GBX-1"));
        assert_eq!(crate::part_number::of(&doc), "GBX-1");
        let p = doc.product().unwrap();
        assert_eq!(p.documents[0].part_number(), "BRK-001");
        // A link without one: its name.
        assert_eq!(p.documents[1].part_number(), "Shaft");
        assert_eq!(p.component(1).unwrap().instance, "BRK-001.1");
        // Written back the same.
        let again: Value = serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
        assert_eq!(again["document"]["part_number"], "GBX-1");
        assert_eq!(again["document"]["documents"][0]["part_number"], "BRK-001");
        assert!(again["document"]["documents"][1]
            .get("part_number")
            .is_none());
        // A file without them: the names.
        let plain = Document::read(include_str!(
            "../../kangal-core/tests/samples/never_saved.kproduct"
        ))
        .unwrap();
        assert_eq!(crate::part_number::of(&plain), "Gearbox");
        assert_eq!(
            plain.product().unwrap().documents[0].part_number(),
            "Bracket"
        );
    }

    #[test]
    fn a_fix_together_reads_checks_and_writes_back_with_its_members() {
        // The gearbox with the shaft and the first bolt fixed together.
        let mut file: Value = serde_json::from_str(include_str!(
            "../../kangal-core/tests/samples/part_numbers.kproduct"
        ))
        .unwrap();
        let at = |x: f64| {
            serde_json::json!({
                "rotation": [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                "translation": [x, 0.0, 0.0]
            })
        };
        let members = serde_json::json!([
            {"component": 2, "at": at(0.0)},
            {"component": 4, "at": at(30.0)}
        ]);
        let next = file["document"]["next_id"].as_u64().unwrap();
        file["document"]["next_id"] = (next + 1).into();
        let constraint = serde_json::json!({
            "id": next,
            "name": "Fix Together.1",
            "kind": "FixTogether",
            "members": members
        });
        match file["document"]["constraints"].as_array_mut() {
            Some(list) => list.push(constraint),
            None => file["document"]["constraints"] = serde_json::json!([constraint]),
        }
        assert_eq!(product_schema_errors(&file), Vec::<String>::new());
        let text = file.to_string();
        let doc = Document::read(&text).unwrap();
        let p = doc.product().unwrap();
        let k = p.constraints.last().unwrap();
        assert_eq!(k.kind, crate::asm_constraint::ConstraintKind::FixTogether);
        assert_eq!(k.components(), [2, 4]);
        assert_eq!(k.members[1].at.translation, [30.0, 0.0, 0.0]);
        let again: Value = serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
        assert_eq!(product_schema_errors(&again), Vec::<String>::new());
        let written = again["document"]["constraints"]
            .as_array()
            .unwrap()
            .last()
            .unwrap()
            .clone();
        assert_eq!(written["members"], members);
        assert!(written.get("elements").is_none());
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn doc_path(name: &str) -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../docs/format")
            .join(name)
    }

    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn the_product_specification_and_schema_are_up_to_date() {
        let path = doc_path("kproduct.md");
        let stored = std::fs::read_to_string(&path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        let wanted = crate::format::splice_reference_with(&stored, &reference_markdown())
            .expect("docs/format/kproduct.md has the generated-reference markers");
        let schema_path = doc_path("kproduct.schema.json");
        let schema_stored = std::fs::read_to_string(&schema_path)
            .unwrap_or_default()
            .replace("\r\n", "\n");
        if std::env::var_os("UPDATE_FORMAT_DOC").is_some() {
            std::fs::write(&path, &wanted).expect("the specification can be written");
            std::fs::write(&schema_path, schema_text()).expect("the schema can be written");
            return;
        }
        assert!(
            stored == wanted,
            "docs/format/kproduct.md is not what product_format.rs generates; run \
             UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file"
        );
        assert!(
            schema_stored == schema_text(),
            "docs/format/kproduct.schema.json is not what product_format.rs generates; run \
             UPDATE_FORMAT_DOC=1 cargo test -p kangal-model format:: and commit the file"
        );
        assert_eq!(SPEC_MD.replace("\r\n", "\n"), stored);
        assert_eq!(SCHEMA_JSON.replace("\r\n", "\n"), schema_stored);
    }
}
