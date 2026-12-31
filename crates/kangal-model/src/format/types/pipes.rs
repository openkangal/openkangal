// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Pipe Run and Hose features in the file (docs/design/pipes.md).

use super::super::{f, opt, req, unit, value, Shape, Ty, TypeDef};

#[rustfmt::skip]
pub(super) const PIPES: &[TypeDef] = &[
    TypeDef {
        name: "PipeRun",
        doc: "A run of pipe through corner points. Elbows, flanges, cut lengths and the list of parts are worked out at every update. Its faces are those of a tube: `Side`, `StartCap` and `EndCap`; to the element is added 2000 k for the stretch k and 2000 j + 1000 for the flange j, both from 0.",
        shape: Shape::Object(&[
            opt("points", Ty::Arr(&Ty::Obj("PipePoint")), "Its ends and corners, in their order. Absent: none."),
            opt("items", Ty::Arr(&Ty::Obj("PipeItem")), "What parts a leg. Absent: none."),
            opt("class", Ty::Arr(&Ty::Obj("PipeSize")), "The sizes of the class. Absent: none."),
            opt("size", Ty::Str, "The name of the size it takes. Absent: the only one of the class."),
            opt("corners", Ty::Obj("PipeCorners"), "How corners are made. Absent: `long`."),
            opt("flanged", Ty::Arr(&Ty::Bool), "Two values: a flange at the first point, at the last. Absent: none."),
            opt("fall", Ty::Num, "The drop of level legs over their level length, 0.01 for 1 % (parameter `Fall`). Absent: 0."),
            opt("down", Ty::Obj("BundleDown"), "Where it falls to. Absent: `minus_z`."),
            f("give", Ty::Num, true, "rad", "So far an elbow is turned at its welds; more has a warning (`Give`)."),
            f("cover", Ty::Num, false, "mm", "The thickness of a layer round the pipe (`Cover`). Absent: 0."),
            f("saw", Ty::Num, true, "mm", "Lost at every cut from a bar (`SawCut`)."),
            f("holders", Ty::Num, false, "mm", "Holders stand no farther apart along its middle (`HolderSpacing`). Absent: none."),
        ]),
    },
    TypeDef {
        name: "PipePoint",
        doc: "An end or a corner of a pipe run.",
        shape: Shape::Object(&[
            f("at", Ty::Vec3, true, "mm", "Where it is when `place` is absent."),
            opt("place", Ty::Obj("Reference"), "A point it lies on."),
        ]),
    },
    TypeDef {
        name: "PipeItem",
        doc: "Something that stands in a leg of a pipe run: a valve, two flanges, a weld.",
        shape: Shape::Object(&[
            opt("name", Ty::Str, "As the list of parts calls it. Absent: flanges or a weld alone."),
            req("leg", Ty::Uint, "The leg it stands in, from 1 on."),
            f("at", Ty::Num, true, "mm", "Where it begins, from the first point of the leg."),
            f("length", Ty::Num, false, "mm", "Absent: 0."),
            req("flanged", Ty::Bool, "It stands between flanges; else it is welded in."),
        ]),
    },
    TypeDef {
        name: "PipeSize",
        doc: "A size of a pipe class. What is absent the class does not have.",
        shape: Shape::Object(&[
            req("name", Ty::Str, "Its own in the class."),
            f("outer", Ty::Num, true, "mm", "The outer diameter; the width of a duct or tray."),
            f("wall", Ty::Num, true, "mm", "The thickness of the wall."),
            f("height", Ty::Num, false, "mm", "The height of a duct or tray. Absent: it is round."),
            opt("open", Ty::Bool, "Open above, a cable tray; only with a height. Absent: `false`."),
            f("long", Ty::Num, false, "mm", "The radius of the middle line of a long elbow."),
            f("short", Ty::Num, false, "mm", "The same of a short one."),
            f("flange", Ty::Num, false, "mm", "From the face of a flange to the pipe, with the gap of its weld."),
            f("flange_diameter", Ty::Num, false, "mm", "Of the ring that is drawn; of a duct or tray the width of its frame, which goes as far beyond the height."),
            f("flange_thickness", Ty::Num, false, "mm", "Of the ring that is drawn."),
            f("gasket", Ty::Num, false, "mm", "The thickness of the gasket between two flanges."),
            f("gap", Ty::Num, true, "mm", "Left open for a weld."),
            f("stock", Ty::Num, true, "mm", "The longest piece there is; 0: any."),
            opt("bolts", Ty::Str, "The bolts of one flange joint, in words."),
            opt("material", Ty::Str, "In words, for the list of parts."),
            f("pressure", Ty::Num, false, "MPa", "The pressure the class is made for. Absent: not told."),
        ]),
    },
    TypeDef {
        name: "PipeCorners",
        doc: "How the corners of a pipe run are made.",
        shape: Shape::Choice(&[
            unit("long", "The long elbow of the class."),
            unit("short", "The short elbow of the class."),
            value("bent", Ty::Num, "The pipe itself is bent, to this radius of its middle line, mm."),
        ]),
    },
    TypeDef {
        name: "Hose",
        doc: "A tube of a fixed length between two couplings, of which the second may go to other places. Its line, bends and twist are worked out at every update. Its faces are `Side` of element 1 outside and 2 inside, `StartCap` and `EndCap`.",
        shape: Shape::Object(&[
            req("ends", Ty::Arr(&Ty::Obj("HoseCoupling")), "Its two couplings."),
            opt("places", Ty::Arr(&Ty::Obj("HosePlace")), "Other places of the second coupling. Absent: none."),
            opt("shown", Ty::Uint, "The place it is made in, from 1 on. Absent: as the couplings are."),
            f("length", Ty::Num, true, "mm", "From coupling to coupling along its middle (`Length`)."),
            opt("change", Ty::Num, "The part it gets longer by under pressure, below 0 shorter (`LengthChange`). Absent: 0."),
            f("outer", Ty::Num, true, "mm", "The outer diameter (`Outer`)."),
            f("inner", Ty::Num, true, "mm", "The inner diameter; 0: it is drawn full (`Inner`)."),
            f("straight", Ty::Num, false, "mm", "How far it goes straight on at a coupling with a direction. Absent: its outer diameter."),
            f("least", Ty::Num, false, "mm", "The least radius of its middle line; below it the feature has a warning (`LeastRadius`). Absent: not told."),
            f("twist", Ty::Num, false, "rad", "The most it may be twisted from place to place (`MostTwist`). Absent: not told."),
            f("mass", Ty::Num, false, "g/m", "Of a metre with what is in it (`Mass`). Absent: it has no weight."),
            f("stiffness", Ty::Num, false, "N mm²", "Against bending; needed with a mass (`Stiffness`)."),
            opt("down", Ty::Obj("BundleDown"), "Where its weight pulls. Absent: `minus_z`."),
        ]),
    },
    TypeDef {
        name: "HoseCoupling",
        doc: "An end of a hose.",
        shape: Shape::Object(&[
            f("at", Ty::Vec3, true, "mm", "Where it is when `place` is absent."),
            opt("place", Ty::Obj("Reference"), "A point it lies on."),
            opt("along", Ty::Vec3, "The direction out of the coupling into the hose, of any length. Absent: it turns freely."),
            opt("direction", Ty::Obj("Reference"), "A plane, line or axis that gives the direction in the place of `along`."),
            opt("reversed", Ty::Bool, "The direction is turned round. Absent: `false`."),
            opt("up", Ty::Vec3, "A direction across it that is fixed to the coupling; with one at both ends the twist is told."),
        ]),
    },
    TypeDef {
        name: "HosePlace",
        doc: "A place the second coupling of a hose goes to.",
        shape: Shape::Object(&[
            f("at", Ty::Vec3, true, "mm", "Where it is."),
            opt("along", Ty::Vec3, "The direction out of the coupling. Absent: as it is drawn."),
            opt("up", Ty::Vec3, "The direction fixed to it. Absent: as it is drawn."),
        ]),
    },
];
