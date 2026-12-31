// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: Kept measures, parameters and relations (docs/design/parameters.md).

use super::super::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};
use super::UINT;

pub(super) const PARAMETERS: &[TypeDef] = &[
    TypeDef {
        name: "MeasureDef",
        doc: "A kept measure.",
        shape: Shape::Object(&[
            req("mode", Ty::Obj("MeasureMode"), "Which measure."),
            req("references", Ty::Arr(&Ty::Obj("Reference")), "What is measured: one reference for `Item`, two for `Between`. A `Plane` reference names any feature: an origin plane, a reference element, or a body (its whole solid). Faces, edges and vertices are read on the final solid that shows them."),
            opt("selection", Ty::Arr(&Ty::Obj("MeasureSelection")), "`Between`: how each of the two elements is taken. Written only when one is not `Any`."),
            opt("reach", Ty::Obj("MeasureReach"), "`Between`: which distance is given. Default `Least`, then not written."),
            opt("axes", Ty::Obj("Reference"), "The axis system the coordinates, directions and components are given in: a `Plane` reference naming its feature, or a `Frame` reference to a part of it. Absent: the part's axes."),
            opt("after", Ty::Uint, "The last feature above it, by id: a formula, a rule or a check reads the measure as the bodies are just after this feature. Absent: the last shape feature with a smaller id than its own."),
            opt("values", Ty::Map(&Ty::Num), "What it read at the last update, by path (`Distance`, `Volume`, `Mass`, ...): mm, radians, mm², mm³, kg. Written only while a formula, a rule or a check reads it."),
        ]),
    },
    TypeDef {
        name: "MeasureSelection",
        doc: "How Measure Between takes an element.",
        shape: Shape::Choice(&[
            unit("Any", "As it is bounded."),
            unit("Infinite", "The unbounded geometry it lies on: an axis, a plane, a line; the centre of a circle or sphere."),
            unit("Center", "Its centre: of a circle, ellipse, sphere or torus, on the axis of a cylinder or cone, the middle of another curve, else of area or gravity."),
            unit("Middle", "The middle of an edge or curve along its length; other elements as they are bounded."),
        ]),
    },
    TypeDef {
        name: "MeasureReach",
        doc: "Which distance Measure Between gives.",
        shape: Shape::Choice(&[
            unit("Least", "Between the closest points."),
            unit("Greatest", "Between the points farthest from each other."),
        ]),
    },
    TypeDef {
        name: "MeasureMode",
        doc: "The mode of a kept measure.",
        shape: Shape::Choice(&[
            unit("Item", "Measure Item: the readings of one element (length, radius, area, volume, ...)."),
            unit("Between", "Measure Between: the minimum distance, its components, the closest points and the angle where defined."),
        ]),
    },
    TypeDef {
        name: "Parameters",
        doc: "The parameter table (docs/design/parameters.md): user parameters and relations (formulas). A feature keeps its own numbers where they always were; a relation drives one parameter, a user parameter or a feature's number by path, and the stored value of a driven parameter is the formula's value at the last update.",
        shape: Shape::Object(&[
            opt("user", Ty::Arr(&Ty::Obj("UserParam")), "The user parameters, in the order they were made. Written only when not empty."),
            opt("relations", Ty::Arr(&Ty::Obj("Relation")), "The relations. At most one drives a parameter. They are evaluated in the order of what they read, not in list order. Written only when not empty."),
            opt("tables", Ty::Arr(&Ty::Obj("DesignTable")), "The design tables (docs/design/design-table.md). Written only when not empty."),
            opt("rules", Ty::Arr(&Ty::Obj("Rule")), "The rules. Written only when not empty."),
            opt("checks", Ty::Arr(&Ty::Obj("Check")), "The checks. Written only when not empty."),
            opt("costs", Ty::Arr(&Ty::Obj("Costing")), "What bodies of the part cost (docs/design/cost.md). Written only when not empty."),
            opt("next_id", Ty::Uint, "The id the next user parameter, relation, table, rule, check or costing gets; greater than every id in the table; ids are never reused. Default 1."),
            opt("counters", Ty::Map(UINT), "Per base name (`Length`, `Angle`, `Real`, `Integer`, `Formula`, `DesignTable`, `Rule`, `Check`, `Costing`, `Cost`), how many were made; the next default name is `Base.N+1`. Written only when not empty."),
        ]),
    },
    TypeDef {
        name: "UserParam",
        doc: "A user parameter: a named value of the document.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table (the id space of user parameters and relations)."),
            req("name", Ty::Str, "Its name: unique among the parameters and relations, not empty, without `\\`, backquote or braces, not a function name or `pi`."),
            req("kind", Ty::Obj("ParamKind"), "What it holds."),
            f("value", Ty::Num, true, "mm / rad", "Its value: mm for a length, radians for an angle, a whole number for an integer, 1 or 0 for yes or no, else the unit of its kind; 0 for a text or a choice."),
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
        name: "Costing",
        doc: "How a body is made, the prices that rests on, and what it comes to for one piece: a rough estimate, worked out by the writer and kept in user parameters.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table."),
            req("name", Ty::Str, "Its name (`Costing.1`, ...), unique as a parameter's."),
            req("body", Ty::Uint, "The body, by feature id."),
            req("way", Ty::Str, "The way of making it: `mill`, `tilt`, `lathe`, `filament`, `resin`, `powder`, `sheet`, `plastic`, `casting`, or `bought` for a part that is not made here. A reader keeps one it does not know, and its results as they are."),
            opt("coated", Ty::Bool, "All of its skin gets a coat. Written only when set."),
            opt("alternative", Ty::Bool, "Another costing is the one a part list counts for this body. Written only when set."),
            req("shop", Ty::Any, "The values and prices it rests on: the object of a file `.kshop` (docs/design/manufacturability.md, \"The values of a shop\")."),
            opt("links", Ty::Map(&Ty::Obj("ParamRef")), "Values of the shop a parameter gives, by the key they have there. Written only when not empty."),
            req("results", Ty::Map(UINT), "The user parameters (kind `Real`) the results are kept in: `total`, and of its parts `material`, `work`, `setup`, `tool` and `finishing` those asked for. No relation, table or rule drives them, and nothing the shape of the part follows from reads them."),
            opt("currency", Ty::Str, "The money of the results. Written only when not empty."),
            opt("unknown", Ty::Arr(&Ty::Str), "The results that are not known; their parameters hold what is known of them, which is no cost. Written only when not empty."),
            opt("missing", Ty::Arr(&Ty::Str), "What is missing for these, as text keys of the program. Written only when not empty."),
            opt("stamp", Ty::Str, "What the results were worked out from; absent: not worked out yet."),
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
            req("name", Ty::Str, "Its name (`Formula.1`, ...), unique as a parameter's."),
            req("target", Ty::Obj("ParamRef"), "The parameter it drives."),
            req("formula", Ty::Str, "The formula in its stored form (docs/design/parameters.md §3): numbers with optional units (`mm`, `cm`, `m`, `in`, `deg`, `rad`), `+ - * / ^`, parentheses, the functions `sin cos tan asin acos atan sqrt abs min max round floor ceil`, `pi`, and references by id: `{u:3}` for user parameter 3, `{f:12:FirstLimit\\Length}` for the number of feature 12 at a path. A number without unit is mm in a length and degrees in an angle. A reader that cannot evaluate formulas uses the stored values."),
            opt("deactivated", Ty::Bool, "A deactivated relation does not drive its target. Written only when set."),
        ]),
    },
    TypeDef {
        name: "ParamRef",
        doc: "A parameter: a user parameter or a number of a feature.",
        shape: Shape::Choice(&[
            value("User", Ty::Uint, "A user parameter, by id."),
            fields("Feature", &[
                req("feature", Ty::Uint, "The feature (a deleted one, below `next_id`, is a broken reference the evaluation reports)."),
                req("path", Ty::Str, "The number's path in the feature (docs/design/parameters.md §2): `FirstLimit\\Length` of a pad, `Radius` of an edge fillet, `Dimension.N` for the dimension constraint `N` of a sketch."),
            ], "A number of a feature, by path."),
        ]),
    },
    TypeDef {
        name: "DesignTable",
        doc: "A design table: configurations as rows, columns of them driving parameters. The active row is the value of the Integer user parameter `row` (1 is the first).",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table."),
            req("name", Ty::Str, "Its name (`DesignTable.1`, ...)."),
            opt("comment", Ty::Str, "Free text. Written only when not empty."),
            req("columns", Ty::Arr(&Ty::Str), "The column headers as written, a unit in parentheses included (`Bore (mm)`)."),
            req("rows", Ty::Arr(&Ty::Arr(&Ty::Str)), "The cells as written, one array per configuration, each as long as `columns`. A number without unit is in the header's unit, else mm or degrees."),
            opt("links", Ty::Arr(&Ty::Obj("TableLink")), "Which column drives which parameter. Written only when not empty."),
            req("row", Ty::Uint, "The user parameter holding the active configuration."),
            opt("row_ids", Ty::Arr(&Ty::Uint), "The lasting number of each row, as many as `rows`, each once: what points to a row from outside points to this. Absent: the rows are 1, 2, 3, ... in order."),
            opt("rows_made", Ty::Uint, "The highest number a row of the table ever had; the next new row gets one more. Written with `row_ids`."),
            opt("file", Ty::Str, "The file the table was read from, to read it again and write it back. The cells here are what the part uses."),
        ]),
    },
    TypeDef {
        name: "TableLink",
        doc: "One column driving one parameter.",
        shape: Shape::Object(&[
            req("column", Ty::Uint, "Index of the column, from 0."),
            req("target", Ty::Obj("ParamRef"), "The parameter it drives. No relation or rule drives it too."),
        ]),
    },
    TypeDef {
        name: "Rule",
        doc: "A rule: statements `name = formula` and `if condition { } else if condition { } else { }` blocks, with references by id as in a relation.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table."),
            req("name", Ty::Str, "Its name (`Rule.1`, ...)."),
            req("body", Ty::Str, "The statements in their stored form. Conditions compare two formulas with `< <= > >= == <>` and join with `and`, `or`, `not`."),
            opt("deactivated", Ty::Bool, "A deactivated rule sets nothing. Written only when set."),
        ]),
    },
    TypeDef {
        name: "Check",
        doc: "A check: a condition that should hold. It changes nothing.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Its id in the table."),
            req("name", Ty::Str, "Its name (`Check.1`, ...)."),
            opt("kind", Ty::Obj("CheckKind"), "How a violation is said. Default `Warning`."),
            req("condition", Ty::Str, "The condition in its stored form."),
            opt("message", Ty::Str, "What is said when it is violated."),
            opt("deactivated", Ty::Bool, "A deactivated check is not evaluated. Written only when set."),
        ]),
    },
    TypeDef {
        name: "CheckKind",
        doc: "How a violated check speaks up.",
        shape: Shape::Choice(&[
            unit("Silent", "Only the tree shows it."),
            unit("Information", "A note."),
            unit("Warning", "A warning."),
        ]),
    },
];
