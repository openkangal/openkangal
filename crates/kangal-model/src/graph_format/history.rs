// SPDX-License-Identifier: AGPL-3.0-or-later
//! Format types: the rounds of a design graph and what was computed for them
//! (docs/format/kgraph.md).

use crate::format::{fields, opt, req, unit, value, Shape, Ty, TypeDef};

const VALUES: Ty = Ty::Arr(&Ty::Obj("Value"));
/// Pairs of a port and its values.
const OF_PORTS: Ty = Ty::Arr(&Ty::Arr(&Ty::Either(&[Ty::Obj("ArtisanPort"), VALUES])));
/// Pairs of a question and its answer.
const ANSWERS: Ty = Ty::Arr(&Ty::Arr(&Ty::Either(&[Ty::Obj("Ask"), Ty::Obj("Answer")])));

pub(super) const HISTORY: &[TypeDef] = &[
    TypeDef {
        name: "History",
        doc: "The rounds that were run and what was computed for them.",
        shape: Shape::Object(&[
            opt("rounds", Ty::Arr(&Ty::Obj("Round")), "The rounds, the oldest first. Default: none."),
            opt("first", Ty::Uint, "The round where the ones that follow from each other begin, counted from 0: those before were run with other settings. Default: 0."),
            opt("end", Ty::Obj("End"), "Why no further round was run. Absent: none was run."),
            opt("best", Ty::Obj("Best"), "The best a search has found. Absent: nothing was searched."),
            opt("next", Ty::Arr(&VALUES), "What the feedback wires carry into the next round, in their order."),
            opt("stamps", Ty::Map(&Ty::Uint), "What the blocks were when the last round was run, by block id: another number once a block or what it depends on is another. Default: none."),
            opt("designs", Ty::Obj("Designs"), "The designs computed. Default: none."),
            opt("tasks", Ty::Arr(&Ty::Obj("Task")), "What the study blocks gave, the oldest first. Default: none."),
        ]),
    },
    TypeDef {
        name: "Round",
        doc: "One round.",
        shape: Shape::Object(&[
            req("design", Ty::Arr(&Ty::Arr(&Ty::Num)), "The design variables: pairs of the block's id and its value."),
            opt("fed", Ty::Arr(&VALUES), "What the feedback wires carried into it, in their order. Default: nothing."),
            req("values", OF_PORTS, "The numbers, answers and texts the blocks gave: pairs of an output and its values. Long lists are left out."),
            opt("holds", Ty::Bool, "Whether the conditions hold. Absent: there are none, or one is unknown."),
            opt("troubles", Ty::Arr(&Ty::Obj("Trouble")), "The blocks that gave nothing. Default: none."),
        ]),
    },
    TypeDef {
        name: "Trouble",
        doc: "A block that gave nothing, and why.",
        shape: Shape::Object(&[
            opt("node", Ty::Uint, "The block's id. Absent: the design itself could not be made."),
            req("why", Ty::Str, "Why, in words."),
        ]),
    },
    TypeDef {
        name: "End",
        doc: "Why no further round was run.",
        shape: Shape::Choice(&[
            unit("Once", "One round was asked for, or there is nothing to repeat."),
            unit("Holds", "The conditions hold."),
            fields("Settled", &[
                req("holds", Ty::Opt(&Ty::Bool), "Whether the conditions hold in the last round; `null`: there are none, or one is unknown."),
            ], "The values fed back stay as they are."),
            fields("Circles", &[
                req("with", Ty::Uint, "The earlier round, counted from 0."),
            ], "The values are those of an earlier round: those between would come again and again."),
            unit("Searched", "The search has nothing better in sight."),
            unit("Most", "The most rounds allowed were run."),
            value("Failed", Ty::Obj("Trouble"), "A block gave nothing to hand back."),
            unit("Stopped", "The user stopped it."),
        ]),
    },
    TypeDef {
        name: "Best",
        doc: "The best a search has found.",
        shape: Shape::Object(&[
            req("rounds", Ty::Arr(&Ty::Uint), "The round, counted from `first`; of two goals all rounds that no other one beats in both."),
            req("allowed", Ty::Bool, "`false`: no round keeps all limits, and this one comes nearest."),
        ]),
    },
    TypeDef {
        name: "Designs",
        doc: "Designs with what they gave, so that none is computed twice.",
        shape: Shape::Object(&[
            req("stamp", Ty::Uint, "The state of the documents they were computed from."),
            req("all", Ty::Arr(&Ty::Obj("Design")), "The designs."),
        ]),
    },
    TypeDef {
        name: "Design",
        doc: "One design.",
        shape: Shape::Object(&[
            req("settings", Ty::Arr(&Ty::Obj("Setting")), "Its dimensions."),
            req("made", Ty::Obj("Made"), "What it gave."),
        ]),
    },
    TypeDef {
        name: "Setting",
        doc: "A dimension with a value.",
        shape: Shape::Object(&[
            req("of", Ty::Str, "The dimension, `<document id>|<parameter>`."),
            req("value", Ty::Num, "Its value: mm or degrees."),
        ]),
    },
    TypeDef {
        name: "Made",
        doc: "What a design gave.",
        shape: Shape::Choice(&[
            value("Ok", ANSWERS, "The questions asked of it: pairs of a question and its answer."),
            value("Err", Ty::Str, "Why it cannot be made."),
        ]),
    },
    TypeDef {
        name: "Ask",
        doc: "What a block wants to know of a design.",
        shape: Shape::Object(&[
            req("block", Ty::Str, "The type of the block."),
            req("options", Ty::Map(&Ty::Obj("Value")), "Its settings."),
        ]),
    },
    TypeDef {
        name: "Answer",
        doc: "The answer to a question.",
        shape: Shape::Choice(&[
            value("Ok", VALUES, "The values."),
            value("Err", Ty::Str, "Why there are none."),
        ]),
    },
    TypeDef {
        name: "Task",
        doc: "What a study block gave.",
        shape: Shape::Object(&[
            req("key", Ty::Uint, "The same only for the same study with the same inputs (64 bits); results have it as the `stamp` of their `Handle`."),
            req("made", Ty::Obj("Outputs"), "What it gave."),
        ]),
    },
    TypeDef {
        name: "Outputs",
        doc: "The outputs of a study block.",
        shape: Shape::Choice(&[
            value("Ok", Ty::Map(&Ty::Arr(&VALUES)), "By the name of the output: lists of values, one for each branch."),
            value("Err", Ty::Obj("Refusal"), "Why there are none."),
        ]),
    },
    TypeDef {
        name: "Refusal",
        doc: "Why a study block has no outputs.",
        shape: Shape::Choice(&[
            value("Design", Ty::Str, "There is no such design: every block of it fails."),
            value("Task", Ty::Str, "The design is there; this block alone fails, and what it leads to."),
        ]),
    },
    TypeDef {
        name: "Same",
        doc: "Which states of the documents the rounds are of. The designs of one series differ in the values of the variables alone.",
        shape: Shape::Object(&[
            req("stamp", Ty::Uint, "The state the series began with (64 bits)."),
            req("sources", Ty::Arr(&Ty::Uint), "The states that belong to it."),
        ]),
    },
];
