// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part of the description of the `.kanalysis` file
//! (analysis_format.rs) for welds, joints of a mechanism, struts, glue and
//! what they carry (docs/design/analysis-bodies.md, "Welds and connectors in
//! the window").

use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);

pub(super) const WELD_FORM: TypeDef = TypeDef {
    name: "WeldForm",
    doc: "The shape of a weld.",
    shape: Shape::Choice(&[
        fields(
            "Fillet",
            &[f(
                "throat",
                Ty::Num,
                true,
                "mm",
                "The height of its triangle.",
            )],
            "In the corner between two faces.",
        ),
        fields(
            "Butt",
            &[f(
                "throat",
                Ty::Num,
                false,
                "mm",
                "Absent: as thick as the plate.",
            )],
            "Between the ends of two plates.",
        ),
        fields(
            "Spots",
            &[
                f(
                    "diameter",
                    Ty::Num,
                    false,
                    "mm",
                    "Of a nugget. Absent: 5 times the root of the thickness of the thinner sheet.",
                ),
                f("pitch", Ty::Num, true, "mm", "From spot to spot."),
                f("inset", Ty::Num, true, "mm", "From the edge to the row."),
            ],
            "Round spots in a row beside an edge.",
        ),
    ]),
};

pub(super) const MOTION: TypeDef = TypeDef {
    name: "Motion",
    doc: "What a joint does with one of its six motions.",
    shape: Shape::Choice(&[
        unit("Free", "Nothing."),
        unit("Held", "It cannot move."),
        value("Driven", Ty::Num, "The second side is moved by this much against the first, mm along an axis, rad about one."),
        value("Elastic", Ty::Num, "It gives way: N/mm along an axis, N·m/rad about one."),
    ]),
};

pub(super) const TIGHTENED: TypeDef = TypeDef {
    name: "Tightened",
    doc: "How a bolt is tightened, which says how far its preload may be from the wanted one.",
    shape: Shape::Choice(&[
        unit("Torque", "With a torque wrench, friction estimated."),
        unit(
            "TorqueMeasured",
            "With a torque wrench, friction measured or well known.",
        ),
        unit("Yield", "Until the bolt starts to yield."),
        unit("Length", "By the length the bolt gains."),
        unit("Impact", "With an impact wrench."),
    ]),
};

pub(super) const DETAIL: TypeDef = TypeDef {
    name: "JointDetail",
    doc: "What a weld, a joint of a mechanism or a layer of glue carries besides its force and moment.",
    shape: Shape::Choice(&[
        fields(
            "Weld",
            &[
                req("pieces", Ty::Arr(&Ty::Obj("WeldPieceValue")), "Along the seam, or one for each spot."),
                f("averaged_over", Ty::Num, false, "mm", "The length over which the bending of a seam is averaged."),
            ],
            "A weld.",
        ),
        fields(
            "Motion",
            &[
                req("axes", Ty::Arr(&VEC3), "Its three directions, of length 1."),
                f("motion", VEC3, true, "mm, rad", "Six values: how the second side moved against the first, along the axes and about them."),
                f("force", VEC3, true, "N, N·m", "Six values: what acts on the first side, along the axes and about them."),
            ],
            "A joint of a mechanism, a bushing or a strut.",
        ),
        fields(
            "Glue",
            &[
                f("holds", Ty::Num, true, "mm²", "The area that holds."),
                f("gone", Ty::Num, true, "mm²", "The area that let go."),
                req("used", Ty::Num, "How much of its strength it uses where it holds, as a share of 1."),
            ],
            "A layer of glue.",
        ),
    ]),
};

pub(super) const WELD_PIECE: TypeDef = TypeDef {
    name: "WeldPieceValue",
    doc: "What passes through a piece of a seam or a spot, on the first side.",
    shape: Shape::Object(&[
        f("at", VEC3, true, "mm", "Its middle."),
        f("length", Ty::Num, true, "mm", "0 for a spot."),
        f("force", VEC3, true, "N/mm", "Of a spot in N."),
        f(
            "bending",
            Ty::Num,
            true,
            "N·mm/mm",
            "The moment about the seam; of a spot in N·mm.",
        ),
        opt(
            "used",
            Ty::Num,
            "How much of what is allowed is used here, as a share of 1.",
        ),
    ]),
};

pub(super) const DEMAND: TypeDef = TypeDef {
    name: "Demand",
    doc: "One demand of a rule on a weld or a bolt.",
    shape: Shape::Object(&[
        req("what", Ty::Str, "What is asked, in words."),
        req("acting", Ty::Num, "What acts."),
        req("allowed", Ty::Num, "What is allowed."),
        req("of", Ty::Obj("DemandOf"), "What both are."),
    ]),
};

pub(super) const DEMAND_OF: TypeDef = TypeDef {
    name: "DemandOf",
    doc: "What a demand compares.",
    shape: Shape::Choice(&[
        unit("Stress", "MPa."),
        unit("Force", "N."),
        unit("Share", "Plain numbers."),
    ]),
};
