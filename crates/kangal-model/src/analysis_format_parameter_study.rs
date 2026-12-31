// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameter studies in the description of the `.kanalysis` file
//! (docs/design/parameter-study.md).

use crate::format::{fields, opt, req, unit, value, Shape, Ty, TypeDef};

const NUMBERS_OF_CASES: Ty = Ty::Arr(&Ty::Obj("CaseNumbers"));

pub(super) const STUDY: TypeDef = TypeDef {
    name: "ParameterStudy",
    doc: "The cases computed for several values of parameters of the analysed document, which stays as it is.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id."),
        req("name", Ty::Str, "Its name in the tree (`Parameter Study.1`)."),
        req("varied", Ty::Arr(&Ty::Obj("Varied")), "The parameters and their values."),
        opt("designs", Ty::Obj("Designs"), "Which designs the values of several parameters make. Default: `Every`."),
        opt("plan", Ty::Obj("DesignPlan"), "A plan of designs, which takes the place of `designs`. Default: none."),
        opt("follow", Ty::Num, "The designs get the mesh of the design as it is, moved to their shape, as long as its worst element keeps this part of its quality, 0 to 1. Default: each design is meshed anew."),
        opt("cases", Ty::Arr(&Ty::Uint), "The ids of the studies computed. Default: all."),
        opt("goal", Ty::Obj("Goal"), "A limit whose parameter value is looked for."),
        opt("limits", Ty::Arr(&Ty::Obj("Goal")), "More limits the designs are held against. Default: none."),
        opt("order", Ty::Arr(&Ty::Obj("Wish")), "The results that say which design is better. Default: none, the designs have no order."),
        opt("formulas", Ty::Arr(&Ty::Obj("ResultFormula")), "Results worked out from others. Default: none."),
        opt("scatter", Ty::Arr(&Ty::Obj("InputScatter")), "How inputs scatter from part to part. Default: none does."),
        opt("relations", Ty::Arr(&Ty::Obj("Relation")), "What must hold between inputs; a design that breaks one is not computed. Default: nothing."),
        opt("measured", Ty::Obj("Measurement"), "What was measured on real parts, to find unknown inputs back. Default: nothing."),
        opt("outcome", Ty::Obj("DesignTable"), "What came out. Absent: not computed yet."),
    ]),
};

pub(super) const VARIED: TypeDef = TypeDef {
    name: "Varied",
    doc: "A parameter and the values it gets.",
    shape: Shape::Object(&[
        req(
            "document",
            Ty::Str,
            "The permanent `id` of the part or product that has the parameter. Empty: a number of the analysis itself; `parameter` then has the id of the load, restraint, study, mesh, body, local size or connection in the place of the feature's, and as its path the place of the number in it (`Rotation.speed`, `size`), or `material`.",
        ),
        req("parameter", Ty::Obj("ParamRef"), "The parameter."),
        req("name", Ty::Str, "Its name when it was chosen."),
        req(
            "kind",
            Ty::Any,
            "The `ParamKind` of the part format (docs/format/kpart.md).",
        ),
        req(
            "values",
            Ty::Obj("VariedValues"),
            "Its values: mm, radians or the number; of a number of the analysis in the unit its quantity is held in, a temperature in K.",
        ),
    ]),
};

pub(super) const VALUES: TypeDef = TypeDef {
    name: "VariedValues",
    doc: "The values of a varied parameter.",
    shape: Shape::Choice(&[
        fields(
            "Range",
            &[
                req("from", Ty::Num, "The first value."),
                req("to", Ty::Num, "The last value."),
                req(
                    "count",
                    Ty::Uint,
                    "How many values at equal steps, 2 to 100, both ends among them.",
                ),
            ],
            "Values at equal steps.",
        ),
        value("List", Ty::Arr(&Ty::Num), "These values."),
        value(
            "Materials",
            Ty::Arr(&Ty::Any),
            "These materials, each a `Material` of the part format (docs/format/kpart.md). The value of a design is the place of one of them, from 0.",
        ),
        value(
            "Formula",
            Ty::Obj("Formula"),
            "It follows from other inputs, and makes no designs of its own.",
        ),
    ]),
};

pub(super) const PARAMETER: TypeDef = TypeDef {
    name: "ParamRef",
    doc: "A parameter as in the part format (docs/format/kpart.md).",
    shape: Shape::Choice(&[
        value("User", Ty::Uint, "A user parameter, by id."),
        fields(
            "Feature",
            &[
                req("feature", Ty::Uint, "The feature."),
                req("path", Ty::Str, "The path of the number in the feature."),
            ],
            "A number of a feature.",
        ),
    ]),
};

pub(super) const DESIGNS: TypeDef = TypeDef {
    name: "Designs",
    doc: "Which designs the values of several parameters make.",
    shape: Shape::Choice(&[
        unit("Every", "Each value of one with each of the others."),
        unit(
            "Together",
            "The first values together, then the second ones; the shortest list ends it.",
        ),
    ]),
};

pub(super) const PLAN: TypeDef = TypeDef {
    name: "DesignPlan",
    doc: "Which designs of the ranges are computed. A range counts from its first to its last value, whatever its `count`; a list has only its own values.",
    shape: Shape::Object(&[
        req("kind", Ty::Obj("PlanKind"), "The plan."),
        req("runs", Ty::Uint, "How many designs, of `Even`; how many at least, of `PartCorners`. The others have their own number."),
        opt("seed", Ty::Uint, "Another one gives another even cover. Default: 0."),
        opt("middle", Ty::Bool, "Is the middle of all ranges one more design? `Star` and `CornersStar` always have it. Default: no."),
    ]),
};

pub(super) const PLAN_KIND: TypeDef = TypeDef {
    name: "PlanKind",
    doc: "A plan of designs.",
    shape: Shape::Choice(&[
        unit("Star", "The middle, and from there each input alone to both its ends."),
        unit("Corners", "Every end of one with every end of the others."),
        unit("PartCorners", "A part of the corners, chosen so that the inputs can still be told apart."),
        unit("CornersStar", "The corners, the middles of the sides and the middle; from five inputs on a part of the corners."),
        unit("EdgeMiddles", "The middles of the edges, for three to seven inputs."),
        unit("Even", "Spread evenly through the ranges."),
    ]),
};

pub(super) const GOAL: TypeDef = TypeDef {
    name: "Goal",
    doc: "A limit of a result, whose value of a parameter is looked for within the values of that parameter.",
    shape: Shape::Object(&[
        req("result", Ty::Obj("DesignResult"), "The result."),
        req("limit", Ty::Num, "The limit: the least safety factor, load factor or frequency, the largest stress (MPa), displacement (mm) or mass (kg); of any other number in the unit it is held in."),
        opt("side", Ty::Obj("LimitSide"), "Which side of the limit is good. Default: the usual one of the result, `AtLeast` for safety factors, frequencies, load factors and lives, `AtMost` for all others."),
    ]),
};

pub(super) const RESULT: TypeDef = TypeDef {
    name: "DesignResult",
    doc: "A number of a design.",
    shape: Shape::Choice(&[
        unit("VonMises", "The largest von Mises stress."),
        unit("Displacement", "The largest displacement."),
        unit("Safety", "The smallest safety factor."),
        unit("Frequency", "The first natural frequency."),
        unit(
            "LoadFactor",
            "The smallest load factor at which the part buckles.",
        ),
        unit("Mass", "The mass."),
        value("Number", Ty::Obj("StudyNumber"), "Any number of one study."),
        value(
            "Formula",
            Ty::Uint,
            "One worked out from others: the `id` of a `ResultFormula`.",
        ),
    ]),
};

pub(super) const STUDY_NUMBER: TypeDef = TypeDef {
    name: "StudyNumber",
    doc: "A number of a study.",
    shape: Shape::Object(&[
        req("study", Ty::Uint, "The study."),
        req("id", Ty::Str, "The id of the number, as in `StudyNumbers`."),
        opt(
            "place",
            Ty::Uint,
            "The place in a list, from 0. Default: 0.",
        ),
    ]),
};

pub(super) const SIDE: TypeDef = TypeDef {
    name: "LimitSide",
    doc: "The good side of a limit.",
    shape: Shape::Choice(&[
        unit("AtMost", "The result is the limit or less."),
        unit("AtLeast", "The result is the limit or more."),
    ]),
};

pub(super) const WISH: TypeDef = TypeDef {
    name: "Wish",
    doc: "A result that says which design is better.",
    shape: Shape::Object(&[
        req("result", Ty::Obj("DesignResult"), "The result."),
        opt(
            "largest",
            Ty::Bool,
            "Is more of it better? Default: less is.",
        ),
        req(
            "weight",
            Ty::Num,
            "How much it counts beside the others, 0 or more.",
        ),
    ]),
};

pub(super) const FORMULA: TypeDef = TypeDef {
    name: "Formula",
    doc: "A formula of a parameter study.",
    shape: Shape::Object(&[
        req("text", Ty::Str, "The formula in the language of the part format, where `{u:0}` stands for the first of `reads`."),
        req("reads", Ty::Arr(&Ty::Obj("Reads")), "What the formula reads."),
    ]),
};

pub(super) const READS: TypeDef = TypeDef {
    name: "Reads",
    doc: "Something a formula of a parameter study reads.",
    shape: Shape::Choice(&[
        fields(
            "Input",
            &[
                req("document", Ty::Str, "That of the `Varied`."),
                req("parameter", Ty::Obj("ParamRef"), "That of the `Varied`."),
            ],
            "The value of a varied parameter.",
        ),
        value(
            "Result",
            Ty::Obj("DesignResult"),
            "A result, none of a formula.",
        ),
    ]),
};

pub(super) const RESULT_FORMULA: TypeDef = TypeDef {
    name: "ResultFormula",
    doc: "A result worked out from others.",
    shape: Shape::Object(&[
        req("id", Ty::Uint, "Its id within the parameter study."),
        req("name", Ty::Str, "Its name."),
        req(
            "formula",
            Ty::Obj("Formula"),
            "The formula; it may read inputs and results.",
        ),
    ]),
};

pub(super) const SCATTER: TypeDef = TypeDef {
    name: "InputScatter",
    doc: "How an input scatters around the value a design has. Inputs scatter independently of each other.",
    shape: Shape::Object(&[
        req("document", Ty::Str, "That of the `Varied`."),
        req("parameter", Ty::Obj("ParamRef"), "That of the `Varied`."),
        req("kind", Ty::Obj("ScatterKind"), "The kind."),
        req("wide", Ty::Num, "Above 0, in the unit of the input: how far to each side for `Even`, one spread for `Normal` and `Skewed`; of `WeakestLink` its shape, a plain number."),
    ]),
};

pub(super) const SCATTER_KIND: TypeDef = TypeDef {
    name: "ScatterKind",
    doc: "A kind of scatter.",
    shape: Shape::Choice(&[
        unit("Even", "Any value so far to each side is as likely as any other."),
        unit("Normal", "A normal distribution about the value."),
        unit("Skewed", "Its logarithm is normal; the value is the mean."),
        unit("WeakestLink", "The weakest of many places decides (Weibull); 63.2 % of the parts lie below the value."),
    ]),
};

pub(super) const RELATION: TypeDef = TypeDef {
    name: "Relation",
    doc: "What must hold between inputs: `less` is not more than `more`. Both read inputs only.",
    shape: Shape::Object(&[
        req("less", Ty::Obj("Formula"), "The smaller side."),
        req("more", Ty::Obj("Formula"), "The larger side."),
    ]),
};

pub(super) const MEASUREMENT: TypeDef = TypeDef {
    name: "Measurement",
    doc: "Values measured on real parts.",
    shape: Shape::Object(&[
        req(
            "columns",
            Ty::Arr(&Ty::Obj("Reads")),
            "What each column has: an input that was known, or a result.",
        ),
        req(
            "rows",
            Ty::Arr(&Ty::Obj("MeasuredRow")),
            "The measured rows.",
        ),
    ]),
};

pub(super) const MEASURED_ROW: TypeDef = TypeDef {
    name: "MeasuredRow",
    doc: "What was measured at once.",
    shape: Shape::Object(&[
        req("values", Ty::Arr(&Ty::Any), "A number for each column, in the unit it is held in, or null where nothing was measured."),
        req("weight", Ty::Num, "How much it counts beside the others, 0 or more."),
    ]),
};

pub(super) const TABLE: TypeDef = TypeDef {
    name: "DesignTable",
    doc: "The numbers of the designs.",
    shape: Shape::Object(&[
        req("stamps", Ty::Arr(&Ty::Str), "Short texts over what was computed, of the design as it was and of every row, for the program that wrote them. The rows hold while the analysis gives one of them."),
        req("cases", Ty::Arr(&Ty::Uint), "The ids of the studies computed, in the order of `cases` of each row."),
        opt("sizes", Ty::Arr(&Ty::Obj("DesignSize")), "The element sizes every design was meshed with where the analysis gives none. Default: each design had the size the program proposes for it."),
        opt("follow", Ty::Num, "`follow` of the study when the rows were computed. Default: each design was meshed anew."),
        req("rows", Ty::Arr(&Ty::Obj("DesignRow")), "A row for each design."),
    ]),
};

pub(super) const SIZE: TypeDef = TypeDef {
    name: "DesignSize",
    doc: "An element size all designs have.",
    shape: Shape::Object(&[
        req("of", Ty::Uint, "The mesh, or the body of a structure."),
        req("size", Ty::Num, "The size, mm."),
    ]),
};

pub(super) const ROW: TypeDef = TypeDef {
    name: "DesignRow",
    doc: "One design.",
    shape: Shape::Object(&[
        req(
            "values",
            Ty::Arr(&Ty::Num),
            "The value of each varied parameter, in their order.",
        ),
        req("outcome", Ty::Obj("DesignOutcome"), "What came out."),
        opt(
            "finer",
            Ty::Obj("DesignOutcome"),
            "What came out on meshes one step finer. Absent: not tried.",
        ),
        opt(
            "mesh_kept",
            Ty::Num,
            "Its mesh followed that of the design as it is, and its worst element keeps this part of its quality. Absent: it did not follow.",
        ),
        opt(
            "meshed_anew",
            Ty::Str,
            "Why its mesh, which was to follow, was made anew. Absent: it followed, or was not to.",
        ),
    ]),
};

pub(super) const OUTCOME: TypeDef = TypeDef {
    name: "DesignOutcome",
    doc: "What a design gave.",
    shape: Shape::Choice(&[
        fields(
            "Solved",
            &[
                opt("mass", Ty::Num, "The mass, kg. Absent: not known."),
                req(
                    "cases",
                    NUMBERS_OF_CASES,
                    "The usual numbers of each study.",
                ),
                req(
                    "numbers",
                    Ty::Arr(&Ty::Obj("StudyNumbers")),
                    "Every number of each study.",
                ),
            ],
            "It was computed.",
        ),
        value("Failed", Ty::Str, "Why it could not be computed, in words."),
    ]),
};

pub(super) const NUMBERS: TypeDef = TypeDef {
    name: "CaseNumbers",
    doc: "The numbers of one study of a design; one it does not give is absent.",
    shape: Shape::Object(&[
        opt("von_mises", Ty::Num, "The largest von Mises stress, MPa."),
        opt("displacement", Ty::Num, "The largest displacement, mm."),
        opt("safety", Ty::Num, "The smallest safety factor."),
        opt("frequency", Ty::Num, "The first natural frequency, Hz."),
        opt(
            "load_factor",
            Ty::Num,
            "The smallest load factor at which the part buckles.",
        ),
    ]),
};

pub(super) const ALL_NUMBERS: TypeDef = TypeDef {
    name: "StudyNumbers",
    doc: "The numbers one study gave for a design.",
    shape: Shape::Object(&[
        req("study", Ty::Uint, "The study."),
        req("numbers", Ty::Map(&Ty::Arr(&Ty::Num)), "The values by the ids of what the kind of the study gives, such as `max_von_mises`, in the unit each is held in; `mass` in kg and `safety`, `safety_away` and `max_von_mises_away` beside them. A list has its first 12 values; of a longer one the largest, the smallest and the last stand beside it under its id with `.largest`, `.least` and `.last`."),
    ]),
};
