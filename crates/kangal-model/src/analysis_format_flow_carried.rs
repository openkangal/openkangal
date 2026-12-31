// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of what a flow does over time, carries and meets on its way
//! (docs/design/flow-case.md).

use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);

pub(super) const ZONE: TypeDef = TypeDef {
    name: "FlowZone",
    doc: "What a flow meets in the bodies of a zone.",
    shape: Shape::Choice(&[
        fields(
            "Filter",
            &[
                f("linear", Ty::Num, true, "Pa\u{b7}s/m\u{b2}", "0 or more."),
                f(
                    "square",
                    Ty::Num,
                    true,
                    "Pa\u{b7}s\u{b2}/m\u{b3}",
                    "0 or more.",
                ),
            ],
            "A filter or packing: each metre of it takes `linear` v + `square` v\u{b2} of pressure, v the mean speed.",
        ),
        fields(
            "Fan",
            &[
                f("rise", Ty::Num, true, "Pa", "What it adds to the pressure."),
                req("toward", Ty::Obj("Toward"), "The way it blows."),
            ],
            "A fan without its blades.",
        ),
        fields(
            "Rotor",
            &[
                f(
                    "turns",
                    Ty::Num,
                    true,
                    "1/min",
                    "By the right hand about the axis of its first round face.",
                ),
                opt("positions", Ty::Uint, "Positions of the wheel the flow is computed in, 1 to 12, spread over the way from one blade to the next. Default: 1, as drawn."),
                opt("blades", Ty::Uint, "Blades of the wheel, 1 to 200; counts with more positions than one. Default: 1."),
            ],
            "The walls inside turn.",
        ),
        value("Heater", Ty::Num, "It makes so much heat, W."),
        fields(
            "Bed",
            &[
                f("grain", Ty::Num, true, "mm", "The size of the grains, 0 or more; 0: nothing is there."),
                req("open", Ty::Num, "The part of it that is empty, between 0 and 1."),
            ],
            "A bed of grains: its loss follows from both and from the fluid (Ergun).",
        ),
        fields(
            "Plate",
            &[
                req("open", Ty::Num, "The part of its area that is holes, 0.02 to 0.95; 1: nothing is there."),
                req("toward", Ty::Obj("Toward"), "The way through it."),
            ],
            "A thin plate with sharp holes: `((sqrt((1 - open) / 2) + 1 - open) / open)\u{b2}` times the dynamic pressure before it over the whole thickness of the body.",
        ),
        fields(
            "Honeycomb",
            &[
                f("linear", Ty::Num, true, "Pa\u{b7}s/m\u{b2}", "As of a filter, along the passages."),
                f("square", Ty::Num, true, "Pa\u{b7}s\u{b2}/m\u{b3}", "The same."),
                req("across", Ty::Num, "So many times as much across them, 1 or more."),
                req("toward", Ty::Obj("Toward"), "The way of the passages."),
            ],
            "Narrow passages along one way.",
        ),
        fields(
            "Curve",
            &[
                f("rise", Ty::Num, true, "Pa", "What it adds to the pressure when nothing passes, 0 or more."),
                f("most", Ty::Num, true, "l/min", "What passes when it adds nothing, 0 or more."),
                req("turns", Ty::Num, "It runs at so many times the speed these were measured at, above 0."),
                req("toward", Ty::Obj("Toward"), "The way it blows."),
            ],
            "A fan by its curve: `rise (1 - (Q / most)\u{b2})`, at `turns` with `turns\u{b2}` times the pressure and `turns` times the flow.",
        ),
    ]),
};

pub(super) const TIME: TypeDef = TypeDef {
    name: "FlowOverTime",
    doc: "How a flow is followed over time.",
    shape: Shape::Object(&[
        f("runs", Ty::Num, true, "s", "How long; above 0."),
        req("steps", Ty::Uint, "Steps, 2 to 100000: all alike, or with `pace` where they begin to be looked for."),
        req("kept", Ty::Uint, "Moments kept for pictures, 1 to 60."),
        req(
            "from_rest",
            Ty::Bool,
            "It begins at rest, not from the steady flow.",
        ),
        f("bodies_at", Ty::Num, false, "\u{b0}C", "Where heat runs through the bodies: how warm they are at the start. Absent: as the steady flow makes them, or from rest as warm as what flows."),
        opt("pace", Ty::Obj("FlowPace"), "How long the steps are. Default: `Even`."),
        opt("crossed", Ty::Num, "Cells the flow may cross in a step that is found; above 0. Default: 5."),
        f("means_from", Ty::Num, false, "s", "Means and swings are taken from here on. Absent: over the later half."),
        f("tone", Ty::Num, false, "Hz", "How far the pressure swings at this frequency is shown everywhere; above 0."),
        f("place", VEC3, false, "mm", "Pressure and speed are followed here."),
        opt("listener", Ty::Obj("FlowListener"), "Around bodies: who hears the force that swings on them."),
    ]),
};

pub(super) const PACE: TypeDef = TypeDef {
    name: "FlowPace",
    doc: "How long the steps in time of a flow are.",
    shape: Shape::Choice(&[
        unit("Even", "All alike."),
        unit("Rough", "Each may do 0.001 of the speed of the flow wrong."),
        unit("Usual", "0.0003."),
        unit("Careful", "0.0001."),
    ]),
};

pub(super) const LISTENER: TypeDef = TypeDef {
    name: "FlowListener",
    doc: "Somebody far away who hears the force that swings on a body.",
    shape: Shape::Object(&[
        f("at", VEC3, true, "mm", "The place."),
        f(
            "sound",
            Ty::Num,
            true,
            "m/s",
            "Speed of sound in the fluid; above 0.",
        ),
        opt(
            "slice",
            Ty::Obj("FlowSlice"),
            "Only a slice of a long body is computed.",
        ),
    ]),
};

pub(super) const SLICE: TypeDef = TypeDef {
    name: "FlowSlice",
    doc: "A slice of a long body in a flow.",
    shape: Shape::Object(&[
        f(
            "width",
            Ty::Num,
            true,
            "mm",
            "Of what is computed; above 0.",
        ),
        f("long", Ty::Num, true, "mm", "Of the real body; above 0."),
        f(
            "alike",
            Ty::Num,
            true,
            "mm",
            "Eddies go alike over this width; above 0.",
        ),
    ]),
};

pub(super) const GRAINS: TypeDef = TypeDef {
    name: "FlowGrains",
    doc: "Small grains or drops a flow carries.",
    shape: Shape::Object(&[
        f(
            "diameter",
            Ty::Num,
            true,
            "\u{b5}m",
            "Above 0. With `spread` the size 36.8 % of the mass is coarser than.",
        ),
        opt(
            "spread",
            Ty::Obj("GrainSpread"),
            "They differ in size. Absent: all are alike.",
        ),
        f("density", Ty::Num, true, "kg/m\u{b3}", "Above 0."),
        req("count", Ty::Uint, "How many are followed, 1 to 5000."),
        req("sinks", Ty::Bool, "They sink by their weight."),
        opt(
            "eddies",
            Ty::Bool,
            "The eddies of a turbulent flow throw them about. Default: false, they feel the mean flow alone.",
        ),
        opt(
            "at_walls",
            Ty::Obj("GrainAtWall"),
            "What walls do with them that no load `grain_wall` says more of. Default: `Sticks`.",
        ),
        opt(
            "seed",
            Ty::Uint,
            "Another one gives another run of chance. Default: 0.",
        ),
        opt(
            "acts",
            Ty::Obj("GrainActs"),
            "What they do beside flying. Absent: they go along and nothing feels them.",
        ),
    ]),
};

pub(super) const SPREAD: TypeDef = TypeDef {
    name: "GrainSpread",
    doc: "Grains of many sizes: of the mass exp(-(d / `diameter`)^`evenness`) is coarser than d.",
    shape: Shape::Object(&[
        req(
            "evenness",
            Ty::Num,
            "The larger, the more alike; 0.3 to 20.",
        ),
        f(
            "least",
            Ty::Num,
            true,
            "\u{b5}m",
            "None is smaller; above 0.",
        ),
        f(
            "most",
            Ty::Num,
            true,
            "\u{b5}m",
            "None is larger; above `least`.",
        ),
    ]),
};

pub(super) const AT_WALL: TypeDef = TypeDef {
    name: "GrainAtWall",
    doc: "What a wall does with a grain that hits it.",
    shape: Shape::Choice(&[
        unit("Sticks", "It stays there."),
        fields(
            "Bounces",
            &[
                req("square", Ty::Num, "Square to the wall, 0 to 1."),
                req("along", Ty::Num, "Along it, 0 to 1."),
            ],
            "It keeps these parts of its speed.",
        ),
        unit(
            "HardOnMetal",
            "It keeps the parts quartz keeps on an aluminium alloy, by how steeply it hits.",
        ),
        fields(
            "Wets",
            &[
                req("splashes", Ty::Num, "The Weber number, by the speed square to the wall, from which a drop splashes; 0 or more."),
                req("thrown", Ty::Num, "The part of such a drop that comes back, 0 to 1."),
            ],
            "Drops join a film on it.",
        ),
    ]),
};

pub(super) const SWING: TypeDef = TypeDef {
    name: "FlowSwing",
    doc: "A number once the start of a flow over time is forgotten.",
    shape: Shape::Object(&[
        req("mean", Ty::Num, "Its mean."),
        req("half", Ty::Num, "Half the way between its extremes."),
        f(
            "beats",
            Ty::Num,
            false,
            "Hz",
            "How often it swings. Absent: it does not.",
        ),
    ]),
};

pub(super) const COURSE: TypeDef = TypeDef {
    name: "FlowCourse",
    doc: "How a flow went over time.",
    shape: Shape::Object(&[
        req(
            "force",
            Ty::Arr(&Ty::Obj("FlowSwing")),
            "The force on the walls along X, Y and Z, N.",
        ),
        req(
            "history",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            "Of steps evenly picked: the time (s), the force along X, Y and Z (N), and the loss of total pressure from the first inlet to the first opening (Pa).",
        ),
        req(
            "moments",
            Ty::Arr(&Ty::Num),
            "The time of each picture, s.",
        ),
        opt(
            "averages",
            Ty::Arr(&Ty::Obj("FlowAverage")),
            "The pictures before those of the moments.",
        ),
        f("from", Ty::Num, false, "s", "When the means begin."),
        f("doubt", VEC3, false, "N", "How far the means of the force may be off, because the course is no longer."),
        opt("steps", Ty::Obj("FlowSteps"), "Of steps that were found."),
        opt("place", Ty::Obj("FlowPlace"), "What was followed at one place."),
        opt("spectrum", Ty::Obj("FlowSpectrum"), "How strongly the numbers swing at each frequency."),
        opt("noise", Ty::Obj("FlowHeard"), "What is heard far away."),
    ]),
};

pub(super) const AVERAGE: TypeDef = TypeDef {
    name: "FlowAverage",
    doc: "What a picture of the whole course shows.",
    shape: Shape::Choice(&[
        unit("Mean", "The mean flow."),
        unit(
            "Swing",
            "How far the pressure goes up and down (root of the mean square).",
        ),
        value("Tone", Ty::Num, "How far it does at this frequency, Hz."),
    ]),
};

pub(super) const STEPS: TypeDef = TypeDef {
    name: "FlowSteps",
    doc: "Steps in time that were found from their error.",
    shape: Shape::Object(&[
        req("taken", Ty::Uint, "How many."),
        req(
            "thrown",
            Ty::Uint,
            "Those computed again with a shorter one.",
        ),
        f("shortest", Ty::Num, true, "s", "The shortest."),
        f("longest", Ty::Num, true, "s", "The longest."),
    ]),
};

pub(super) const PLACE: TypeDef = TypeDef {
    name: "FlowPlace",
    doc: "What was followed at one place in a flow over time.",
    shape: Shape::Object(&[
        f("at", VEC3, true, "mm", "The place."),
        req("pressure", Ty::Obj("FlowSwing"), "Pa."),
        req("speed", Ty::Obj("FlowSwing"), "m/s."),
    ]),
};

pub(super) const SPECTRUM: TypeDef = TypeDef {
    name: "FlowSpectrum",
    doc: "How strongly the numbers of a flow over time swing at each frequency.",
    shape: Shape::Object(&[
        f("width", Ty::Num, true, "Hz", "Of a line."),
        req("doubt", Ty::Num, "The part by which each value may be off."),
        req(
            "lines",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            "The frequency (Hz), the force along X, Y and Z (N\u{b2}/Hz), and the pressure at the place that is followed (Pa\u{b2}/Hz; 0 without one).",
        ),
        opt(
            "tone",
            Ty::Arr(&Ty::Num),
            "The strongest tone in the force along X, Y or Z: its frequency (Hz) and the root of the mean square (N).",
        ),
    ]),
};

pub(super) const HEARD: TypeDef = TypeDef {
    name: "FlowHeard",
    doc: "What is heard of a flow far away.",
    shape: Shape::Object(&[
        f("far", Ty::Num, true, "m", "How far away."),
        f("level", Ty::Num, true, "dB", "Over 20 \u{b5}Pa."),
        opt(
            "tone",
            Ty::Arr(&Ty::Num),
            "Of the strongest tone alone: its frequency (Hz) and its level (dB).",
        ),
        f(
            "power",
            Ty::Num,
            true,
            "dB",
            "Of the power given off all around, over 1 pW.",
        ),
        f(
            "holds_to",
            Ty::Num,
            true,
            "Hz",
            "It holds up to this frequency: beyond, the body is not small beside the wave.",
        ),
    ]),
};

pub(super) const GRAIN_VALUES: TypeDef = TypeDef {
    name: "GrainValues",
    doc: "Where the grains in a flow went, as parts of all.",
    shape: Shape::Object(&[
        req("caught", Ty::Num, "They met a wall."),
        req("left", Ty::Num, "They left with the fluid."),
        req("lingers", Ty::Num, "They were still on their way."),
        opt("dried", Ty::Num, "Drops that dried away. Default: 0."),
        opt(
            "hits",
            Ty::Num,
            "Of a stream: those that meet the bodies over those that fly towards them.",
        ),
        f(
            "stay",
            Ty::Num,
            false,
            "s",
            "The mean time of those that left.",
        ),
        opt(
            "bounces",
            Ty::Num,
            "How often one came back from a wall, on the average. Absent: all stay where they hit.",
        ),
        opt(
            "by_size",
            Ty::Arr(&Ty::Obj("GrainGroup")),
            "Of grains that differ in size, the smallest first: groups of the same mass. Default: none.",
        ),
        opt(
            "done",
            Ty::Obj("GrainsDone"),
            "What they did beside flying. Absent: it was not asked for.",
        ),
    ]),
};

pub(super) const GRAIN_GROUP: TypeDef = TypeDef {
    name: "GrainGroup",
    doc: "Where grains of nearly the same size went.",
    shape: Shape::Object(&[
        f(
            "sizes",
            Ty::Arr(&Ty::Num),
            true,
            "\u{b5}m",
            "The smallest and the largest.",
        ),
        req("caught", Ty::Num, "The part of them that met a wall."),
        req("left", Ty::Num, "The part that left with the fluid."),
    ]),
};
