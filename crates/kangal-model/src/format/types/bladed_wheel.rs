// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Bladed Wheel feature in the file (docs/design/bladed-wheel.md).

use super::super::{f, fields, opt, req, unit, Shape, Ty, TypeDef};
use super::NUM;

/// Hub and tip, or hub, mid-span and tip.
const LIST: Ty = Ty::Arr(NUM);
/// Points of a curve.
const POINTS: Ty = Ty::Arr(&LIST);

pub(super) const BLADED_WHEEL: &[TypeDef] = &[
    TypeDef {
        name: "BladedWheel",
        doc: "A hub with a crown of blades and their root fillets, the passage of the fluid in one sector, or the housing, added to the body. Its faces are `Side` (hub 1 and up, ring 101 and up, passage 201 and up, blades 1000 and up, 40 numbers a blade) and `Fillet` (the fillets at the feet of the blades).",
        shape: Shape::Object(&[
            req("spec", Ty::Obj("WheelSpec"), "The dimensions of the wheel."),
            opt("duty", Ty::Obj("WheelDuty"), "What the wheel was sized for. The dimensions are what counts; this fills the dialog again."),
            opt("running", Ty::Obj("WheelRunning"), "The running state the tip clearance was found from; the clearance is what counts, this fills the dialog again. Absent: typed."),
            opt("result", Ty::Obj("WheelResult"), "What is made of the dimensions. Absent: `Wheel`."),
            opt("wall", Ty::Num, "Thickness of the housing in mm (parameter `Wall`). Absent: 2."),
            opt("of", Ty::Uint, "Id of another Bladed Wheel whose dimensions are used instead of `spec`."),
            opt("plane", Ty::Obj("Reference"), "The plane the back of the wheel stands on; the axis is its normal. Absent: the XY plane."),
            opt("center", Ty::Obj("Reference"), "A point on the axis. Absent: the point of the plane closest to the origin."),
            opt("reversed", Ty::Bool, "The front looks against the normal of the plane. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "WheelSpec",
        doc: "The dimensions of a bladed wheel. Front and back are the two ends along the axis; a radial wheel has its eye in front and its rim at the back. Angles are measured from the direction of the flow path (hub, mid-span, tip), positive the way the kind of wheel turns the flow.",
        shape: Shape::Object(&[
            req("kind", Ty::Obj("WheelKind"), "The kind of wheel."),
            req("clockwise", Ty::Bool, "It turns clockwise seen from the front."),
            f("front_hub", Ty::Num, true, "mm", "Hub diameter at the front (parameter `FrontHub`)."),
            f("front_tip", Ty::Num, true, "mm", "Casing diameter at the front (parameter `FrontTip`)."),
            f("back_hub", Ty::Num, true, "mm", "Hub diameter at the back of an axial wheel (parameter `BackHub`)."),
            f("back_tip", Ty::Num, true, "mm", "Casing diameter at the back; the diameter of a radial wheel (parameter `BackTip`)."),
            f("width", Ty::Num, true, "mm", "Width of the flow path at the rim of a radial wheel (parameter `Width`)."),
            f("length", Ty::Num, true, "mm", "Length along the axis of the blades of a radial wheel, of the hub of an axial one (parameter `Length`)."),
            req("chords", LIST, "Length of an axial blade along the axis at the hub and at the tip, mm (parameters `Chord\\Hub`, `Chord\\Tip`)."),
            req("blades", Ty::Uint, "Number of full blades (parameter `Blades`)."),
            req("splitters", Ty::Num, "Part of the blade length at which a splitter between two full blades starts; 0: none (parameter `SplitterStart`)."),
            req("front_angles", LIST, "Blade angles at the front edge, rad (parameters `FrontAngle\\Hub`, `\\Mean`, `\\Tip`)."),
            req("back_angles", LIST, "Blade angles at the back edge, rad (parameters `BackAngle\\Hub`, `\\Mean`, `\\Tip`)."),
            req("thickness", LIST, "Largest thickness at the hub and at the tip, mm (parameters `Thickness\\Hub`, `Thickness\\Tip`)."),
            req("edges", LIST, "Thickness at the leading and the trailing edge over the largest (parameters `LeadingThickness`, `TrailingThickness`)."),
            req("thickest_at", Ty::Num, "Where along the blade it is thickest, 0.1 to 0.9 (parameter `ThickestAt`)."),
            req("nose", Ty::Num, "Length of the elliptic leading edge in half thicknesses; 1 is round (parameter `Nose`)."),
            req("fibres", Ty::Obj("WheelFibres"), "How the lines from hub to tip run."),
            req("stacking", Ty::Num, "Where along the blade its sections are lined up, 0 front to 1 back (parameter `Stacking`)."),
            f("lean", Ty::Num, true, "rad", "Lean of that line in the direction of rotation (parameter `Lean`)."),
            req("loading", Ty::Num, "Turning towards the front (1) or the back (-1) (parameter `Loading`)."),
            f("fillet", Ty::Num, true, "mm", "Radius of the root fillets; 0: none (parameter `Fillet`)."),
            f("clearance", Ty::Num, true, "mm", "Gap between free tips and the casing (parameter `Clearance`)."),
            f("ring", Ty::Num, true, "mm", "Thickness of the ring around the blades; 0: free tips (parameter `Ring`)."),
            f("bore", Ty::Num, true, "mm", "Diameter of the bore; 0: none (parameter `Bore`)."),
            f("disc", Ty::Num, true, "mm", "Thickness of a radial wheel's disc at its rim (parameter `Disc`)."),
            f("boss", Ty::Num, true, "mm", "How far a radial wheel's hub stands out before the blades (parameter `Boss`)."),
            opt("section", Ty::Obj("WheelSection"), "The thickness of a known section instead of the typed one. Absent: `Typed`."),
            opt("middle", Ty::Obj("WheelMiddle"), "How the blade angles run from the front to the back edge. Absent: `Angles`."),
            opt("hand", Ty::Obj("WheelShaping"), "Changes of its curves by hand. Absent: as sized."),
        ]),
    },
    TypeDef {
        name: "WheelSection",
        doc: "How the thickness runs along a blade.",
        shape: Shape::Choice(&[
            unit("Typed", "By `edges`, `thickest_at` and `nose`."),
            unit("FourDigit", "The four-digit family of NACA report 460; `edges` gives the back edge alone."),
            unit("Series65", "The thickness of 65-010 of NACA report 824, scaled; `edges` gives the back edge alone."),
        ]),
    },
    TypeDef {
        name: "WheelMiddle",
        doc: "How the blade angles run from the front to the back edge.",
        shape: Shape::Choice(&[
            unit("Angles", "From one to the other, early or late by `loading`."),
            unit("EvenLoad", "As the middle line of a section with an even load."),
            fields("Loaded", &[
                req("hub", Ty::Obj("WheelLoad"), "At the hub."),
                req("tip", Ty::Obj("WheelLoad"), "At the tip."),
            ], "So that the blade takes its load where it is told to."),
        ]),
    },
    TypeDef {
        name: "WheelLoad",
        doc: "The load of a blade along its way, 0 to 1: it grows evenly from the front edge, stays, and falls evenly to the back edge.",
        shape: Shape::Object(&[
            req("full_from", Ty::Num, "Where it has grown to its full size, 0.02 at least (parameters `FullLoadFrom\\Hub`, `FullLoadFrom\\Tip`)."),
            req("full_to", Ty::Num, "Where it begins to fall, 0.98 at most (parameters `FullLoadTo\\Hub`, `FullLoadTo\\Tip`)."),
        ]),
    },
    TypeDef {
        name: "WheelShaping",
        doc: "Points that move the curves of the blades away from the sized ones. Each is `[way, change]`: the way along the blade, 0.05 to 0.95 and rising, at most five. Between them the change runs smoothly, and is 0 at both ends.",
        shape: Shape::Object(&[
            opt("hub", POINTS, "The hub line: the change away from the axis (at a rim: to the front) over the length of the line."),
            opt("casing", POINTS, "The same for the casing line."),
            opt("angles", Ty::Arr(&POINTS), "Three lists: the blade angle at the hub, half way and at the tip, rad, positive as `back_angles`."),
            opt("thickness", Ty::Arr(&POINTS), "Two lists: the thickness at the hub and at the tip, the change over the sized one."),
        ]),
    },
    TypeDef {
        name: "WheelDuty",
        doc: "What a wheel has to do, in the units of the dialog.",
        shape: Shape::Object(&[
            req("flow", Ty::Num, "Mass flow in kg/s; m³/h for a fan and a pump."),
            req("rise", Ty::Num, "Pressure ratio of a compressor, power of a turbine in kW, pressure of a fan in Pa, head of a pump in m."),
            req("speed", Ty::Num, "Revolutions per minute; 0: left to the sizing."),
            req("diameter", Ty::Num, "Outer diameter in mm; 0: left to the sizing."),
            req("temperature", Ty::Num, "Total temperature at the inlet in K."),
            req("pressure", Ty::Num, "Total pressure at the inlet in bar."),
            req("density", Ty::Num, "Density of the fluid of a fan or a pump in kg/m³."),
            req("suction", Ty::Num, "Head above vapour pressure at the inlet of a pump in m; 0: not known."),
        ]),
    },
    TypeDef {
        name: "WheelRunning",
        doc: "The running state of a wheel and the gap over its tips wanted there.",
        shape: Shape::Object(&[
            f("gap", Ty::Num, true, "mm", "The gap wanted."),
            req("speed", Ty::Num, "Revolutions per minute."),
            req("wheel_temperature", Ty::Num, "Mean temperature of the wheel in K."),
            req("housing_temperature", Ty::Num, "Mean temperature of the housing in K."),
            req("wheel", Ty::Obj("WheelMetal"), "The material of the wheel."),
            req("housing_expansion", Ty::Num, "Thermal expansion of the housing in 1e-6/K."),
            opt("whole", Ty::Bool, "All dimensions are those of the running wheel; wheel and housing are made with the cold ones. Absent: `false`."),
        ]),
    },
    TypeDef {
        name: "WheelMetal",
        doc: "What a wheel's material does when it is heated and spun.",
        shape: Shape::Object(&[
            req("expansion", Ty::Num, "Thermal expansion in 1e-6/K."),
            req("modulus", Ty::Num, "Young's modulus when hot in GPa."),
            req("density", Ty::Num, "Density in kg/m³."),
        ]),
    },
    TypeDef {
        name: "WheelKind",
        doc: "The kind of a bladed wheel.",
        shape: Shape::Choice(&[
            unit("RadialCompressor", "Flow from the eye in front to the rim."),
            unit("RadialTurbine", "Flow from the rim to the eye in front."),
            unit("AxialTurbine", "A turbine rotor passed along the axis."),
            unit("GuideVanes", "Standing vanes that give the flow its swirl."),
            unit("AxialFan", "A fan passed along the axis."),
            unit("Pump", "A radial wheel for a liquid."),
            unit("Diffuser", "The standing vanes around a radial compressor on a flat plate: `front_hub` and `back_hub` are the diameters of the plate, `front_tip` and `back_tip` those of the vanes."),
        ]),
    },
    TypeDef {
        name: "WheelFibres",
        doc: "How the lines of a blade from hub to tip run.",
        shape: Shape::Choice(&[
            unit("Free", "The blade angles hold on every line of the flow."),
            unit("Straight", "Straight lines."),
            unit("Radial", "Every section across the axis is radial."),
        ]),
    },
    TypeDef {
        name: "WheelResult",
        doc: "What a Bladed Wheel makes.",
        shape: Shape::Choice(&[
            unit("Wheel", "The wheel."),
            unit("Passage", "The fluid of one sector."),
            unit("Casing", "The housing around the blades."),
        ]),
    },
];
