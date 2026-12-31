// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of where the cells of a flow are and how small they get by themselves
//! (docs/design/flow-following.md, docs/design/flow-sections.md).

use crate::format::{f, fields, req, unit, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);

pub(super) const SECTION: TypeDef = TypeDef {
    name: "FlowSection",
    doc: "What a flow is computed on.",
    shape: Shape::Choice(&[
        unit("Whole", "The whole room."),
        fields(
            "Flat",
            &[
                req("axis", Ty::Uint, "0, 1 or 2 for x, y and z."),
                f("at", Ty::Num, true, "mm", "The place on the axis."),
            ],
            "A section square to an axis, for what goes on alike along it. What passes and pushes is that of 1 m.",
        ),
        fields(
            "Round",
            &[
                req("axis", Ty::Uint, "0, 1 or 2 for x, y and z."),
                f("through", VEC3, true, "mm", "A point of the axis."),
            ],
            "A slice around an axis, for what is round.",
        ),
    ]),
};

pub(super) const REFINE: TypeDef = TypeDef {
    name: "FlowRefine",
    doc: "Cells get smaller where a steady flow wants it, until its numbers stand.",
    shape: Shape::Object(&[
        req("rounds", Ty::Uint, "How often at most, 1 to 8."),
        req(
            "within",
            Ty::Num,
            "It ends when no number moves by more than this part, twice running; above 0 and below 1.",
        ),
        req(
            "numbers",
            Ty::Bool,
            "For forces and losses, not for the picture as a whole.",
        ),
    ]),
};

pub(super) const BENDING: TypeDef = TypeDef {
    name: "FlowBending",
    doc: "How small cells are at faces that bend.",
    shape: Shape::Object(&[
        f(
            "angle",
            Ty::Num,
            true,
            "\u{b0}",
            "The face turns by no more in one cell; above 0, 90 at most.",
        ),
        f(
            "least",
            Ty::Num,
            true,
            "mm",
            "None is made smaller for it; above 0.",
        ),
    ]),
};

pub(super) const CLOSING: TypeDef = TypeDef {
    name: "FlowClosing",
    doc: "Gaps in the bodies that are closed, so that a flow does not run out.",
    shape: Shape::Object(&[
        f("gap", Ty::Num, true, "mm", "Up to this width; above 0."),
        f(
            "inner",
            VEC3,
            true,
            "mm",
            "A place in the room the fluid has.",
        ),
    ]),
};
