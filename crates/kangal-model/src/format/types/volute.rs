// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Volute feature in the file (docs/design/volute.md).

use super::super::{f, opt, req, unit, Shape, Ty, TypeDef};

pub(super) const VOLUTE: &[TypeDef] = &[
    TypeDef {
        name: "Volute",
        doc: "The room that collects the flow around a radial wheel, or its housing, added to the body. Its faces are `Side`: 1 to 4 the inlet, 11 to 14 and 21 to 24 the back and the front wall, 31 to 34 and 41 to 44 the flanks, 51 to 54 the wall outside, 60 the tongue, 71 to 74 and 80 the outlet; 100 and 200 more for the outside of a housing and of its outlet, 1000 more for every further piece.",
        shape: Shape::Object(&[
            req("spec", Ty::Obj("VoluteSpec"), "The dimensions."),
            opt("result", Ty::Obj("VoluteResult"), "What is made. Absent: `Housing`."),
            f("wall", Ty::Num, true, "mm", "Thickness of the housing (parameter `Wall`)."),
            opt("of", Ty::Uint, "Id of the Bladed Wheel whose flow it collects: `inlet`, `width`, `floor`, `clockwise` and, where its sizing or its vanes give it, `flow_angle` are taken from there."),
            opt("plane", Ty::Obj("Reference"), "The plane its back stands on; the axis is its normal. Absent, and no `center`: where its wheel stands, else the XY plane."),
            opt("center", Ty::Obj("Reference"), "A point on the axis. Absent: the point of the plane closest to the origin."),
            opt("reversed", Ty::Bool, "The front looks against the normal of the plane. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "VoluteSpec",
        doc: "The dimensions of a volute.",
        shape: Shape::Object(&[
            f("inlet", Ty::Num, true, "mm", "Diameter where the flow enters (parameter `Inlet`)."),
            f("width", Ty::Num, true, "mm", "Width of the slit it enters through (parameter `Width`)."),
            f("floor", Ty::Num, true, "mm", "Height of the back wall of the slit (parameter `Floor`)."),
            f("flow_angle", Ty::Num, true, "rad", "Angle of the entering flow from the radial direction (parameter `FlowAngle`)."),
            req("clockwise", Ty::Bool, "The flow turns clockwise seen from the front."),
            req("base", Ty::Num, "Diameter where the slit opens over the inlet's (parameter `Base`)."),
            req("growth", Ty::Obj("VoluteGrowth"), "How the area grows with the angle."),
            req("speed", Ty::Num, "Mean speed in the sections over the swirl at the inlet, for `MeanSpeed` (parameter `Speed`)."),
            req("shape", Ty::Obj("VoluteShape"), "The section."),
            f("flank", Ty::Num, true, "rad", "Angle of the sides of a trapezium from the radial direction (parameter `Flank`)."),
            req("to_back", Ty::Bool, "The room of a one-sided volute lies at the back."),
            f("tongue", Ty::Num, true, "mm", "Thickness of the edge of the tongue (parameter `Tongue`)."),
            f("outlet", Ty::Num, true, "mm", "Inner diameter of the outlet (parameter `Outlet`)."),
            f("outlet_length", Ty::Num, true, "mm", "Length of the outlet from the tongue on (parameter `OutletLength`)."),
        ]),
    },
    TypeDef {
        name: "VoluteResult",
        doc: "What a Volute makes.",
        shape: Shape::Choice(&[
            unit("Housing", "The wall around the flow, open at both ends."),
            unit("Fluid", "The room of the flow."),
        ]),
    },
    TypeDef {
        name: "VoluteGrowth",
        doc: "How the area of a volute grows.",
        shape: Shape::Choice(&[
            unit("Swirl", "The swirl falls with the radius (constant angular momentum)."),
            unit("MeanSpeed", "The same mean speed in every section."),
        ]),
    },
    TypeDef {
        name: "VoluteShape",
        doc: "The section of a volute.",
        shape: Shape::Choice(&[
            unit("Round", "A circle through the ends of the slit."),
            unit("Trapezium", "Two sides that open outwards and an outer wall along the axis."),
            unit("OneSided", "A circle beside the slit, on the plane of one of its walls."),
        ]),
    },
];
