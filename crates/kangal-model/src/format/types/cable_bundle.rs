// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Cable Bundle feature in the file (docs/design/cable-bundles.md).

use super::super::{f, opt, req, unit, value, Shape, Ty, TypeDef};
use super::STR;

#[rustfmt::skip]
pub(super) const CABLE_BUNDLE: &[TypeDef] = &[
    TypeDef {
        name: "CableBundle",
        doc: "A bundle of wires: points, runs between them and the wires that go through. Lines, thicknesses and lengths are worked out at every update. Its faces are `Side`, `StartCap` and `EndCap` with the id of the run, and `OtherSide` with the id of the point where runs meet in a knot.",
        shape: Shape::Object(&[
            opt("points", Ty::Arr(&Ty::Obj("BundlePoint")), "The places it passes. Absent: none."),
            opt("runs", Ty::Arr(&Ty::Obj("BundleRun")), "The runs between the points. Absent: none."),
            opt("wires", Ty::Arr(&Ty::Obj("BundleWire")), "The wires. Absent: none."),
            req("packing", Ty::Num, "The diameter of a run of three or more wires over the root of the sum of the squares of theirs, at least 1 (parameter `Packing`)."),
            req("least_bend", Ty::Num, "The least radius of a bend over the diameter; below it the feature has a warning (`LeastBend`)."),
            f("allowance", Ty::Num, true, "mm", "Added to every wire at each end (`Allowance`)."),
            f("step", Ty::Num, true, "mm", "Lengths to cut go up to the next multiple of it; 0: they stay (`Step`)."),
            f("stiffness", Ty::Num, true, "N mm²", "Of a run with slack against bending; 0: that of its wires (`Stiffness`)."),
            req("down", Ty::Obj("BundleDown"), "Where its weight pulls."),
            opt("tape", Ty::Obj("BundleTape"), "Tape wound round all runs. Absent: none."),
            f("board_radius", Ty::Num, false, "mm", "The radius of the corners in the drawing of the bundle laid flat. Absent: they are sharp."),
        ]),
    },
    TypeDef {
        name: "BundleTape",
        doc: "Tape wound round a cable bundle.",
        shape: Shape::Object(&[
            f("width", Ty::Num, true, "mm", "Its width (parameter `TapeWidth`)."),
            f("thickness", Ty::Num, true, "mm", "Its thickness (`TapeThickness`)."),
            req("overlap", Ty::Num, "The part of a turn that lies on the one before, 0 to 0.9 (`TapeOverlap`)."),
        ]),
    },
    TypeDef {
        name: "BundlePoint",
        doc: "A place a cable bundle passes or ends at.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Names its faces; its own among the points."),
            req("name", Ty::Str, "Runs and wires name it by this; its own among the points."),
            f("at", Ty::Vec3, true, "mm", "Where it is when `place` is absent."),
            opt("place", Ty::Obj("Reference"), "A point it lies on."),
            opt("along", Ty::Vec3, "The direction of the bundle there, of any length: at an end out of the plug, elsewhere along the runs. Absent: between two runs that of its neighbours, else free."),
            opt("direction", Ty::Obj("Reference"), "A plane, line or axis that gives the direction in the place of `along`."),
            opt("reversed", Ty::Bool, "The direction is turned round. Absent: `false`."),
            f("straight", Ty::Num, false, "mm", "At an end: how far the run goes straight on. Absent: 0."),
        ]),
    },
    TypeDef {
        name: "BundleRun",
        doc: "A run of a cable bundle between two points.",
        shape: Shape::Object(&[
            req("id", Ty::Uint, "Names its faces; its own among the runs."),
            req("from", Ty::Str, "The name of the point it begins at."),
            req("to", Ty::Str, "The name of the point it ends at."),
            opt("form", Ty::Obj("RunForm"), "How long it is. Absent: `tight`."),
            f("diameter", Ty::Num, false, "mm", "Without its sleeve. Absent: from the wires in it."),
            f("sleeve", Ty::Num, false, "mm", "The wall of a sleeve round it. Absent: 0."),
            opt("not", Ty::Arr(STR), "Groups of wires that do not go this way. Absent: none."),
        ]),
    },
    TypeDef {
        name: "RunForm",
        doc: "How long a run of a cable bundle is.",
        shape: Shape::Choice(&[
            unit("tight", "As short as the directions at its ends let it be."),
            value("slack", Ty::Num, "Longer than tight by this part (0.01: 1 %)."),
            value("length", Ty::Num, "This long from point to point, mm."),
        ]),
    },
    TypeDef {
        name: "BundleWire",
        doc: "A wire of a cable bundle; it takes the shortest way through the runs.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "As the list of wires calls it."),
            req("from", Ty::Str, "The name of the point it begins at."),
            req("to", Ty::Str, "The name of the point it ends at."),
            f("diameter", Ty::Num, true, "mm", "Over its insulation."),
            f("mass", Ty::Num, false, "g/m", "Of a metre of it. Absent: not known."),
            opt("group", Ty::Str, "Runs can be closed to a group. Absent: none."),
        ]),
    },
    TypeDef {
        name: "BundleDown",
        doc: "The way down in the part of a cable bundle.",
        shape: Shape::Choice(&[
            unit("minus_z", "Against the part's Z axis."),
            unit("plus_z", "Along Z."),
            unit("minus_y", "Against Y."),
            unit("plus_y", "Along Y."),
            unit("minus_x", "Against X."),
            unit("plus_x", "Along X."),
            unit("none", "It has no weight."),
        ]),
    },
];
