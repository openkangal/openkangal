// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of a flow in the file (docs/design/flow-case.md).

use crate::format::{f, fields, opt, req, unit, value, Field, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);

pub(super) const FLOWING: TypeDef = TypeDef {
    name: "Flowing",
    doc: "What both kinds of flow have in common.",
    shape: Shape::Object(&[
        req("medium", Ty::Obj("Medium"), "What flows."),
        opt("shear", Ty::Obj("FlowShear"), "Its viscosity follows how fast it is sheared, and that of `medium` does not count. Only of `Own`, laminar and steady, without `fast` and `grains`."),
        f(
            "temperature",
            Ty::Num,
            true,
            "\u{b0}C",
            "The temperature its values are taken at, which a stream has.",
        ),
        f(
            "pressure",
            Ty::Num,
            true,
            "Pa",
            "The absolute pressure its density is taken at; above 0.",
        ),
        opt("fast", Ty::Bool, "Its density follows its pressure, as it must near the speed of sound and beyond. Only of air and of own values of a gas. Default: false."),
        opt("gas", Ty::Obj("FlowGas"), "With `fast`: by which law, and what its open ends do. Default: a thin gas whose ends hold their pressure."),
        req("swirls", Ty::Obj("Swirls"), "Does it swirl?"),
        opt("eddies", Ty::Obj("FlowEddies"), "Where it swirls: by which equations. Default: the usual ones and nothing more."),
        req("heat", Ty::Obj("FlowHeat"), "What is computed of the heat."),
        opt("follows", Ty::Bool, "With heat: the values of a fluid of the library are those at the temperature it has in each place, its density too. Without `fast` and `burns`. Default: false."),
        opt("rubs_warm", Ty::Bool, "With heat: what its friction costs warms it. Without `fast` and `burns`. Default: false."),
        opt("shine", Ty::Obj("FlowShine"), "With heat: warm walls shine at each other too. Without `fast` and `burns`, and only with the `section` `Whole`. Absent: they do not."),
        req(
            "in_solid",
            Ty::Bool,
            "With heat: it runs through the bodies too.",
        ),
        req("down", Ty::Obj("Toward"), "The way things fall."),
        req(
            "cells",
            Ty::Obj("FlowCells"),
            "How fine the cells are, when `cell_size` is 0.",
        ),
        f(
            "cell_size",
            Ty::Num,
            true,
            "mm",
            "0: told by the size of the openings or the bodies.",
        ),
        req(
            "at_walls",
            Ty::Uint,
            "How often the cells at walls are halved, 0 to 4.",
        ),
        opt("across", Ty::Uint, "Cells across a narrow gap, 2 to 40. Absent: six, with cells halved once more for it."),
        opt("bending", Ty::Obj("FlowBending"), "Smaller cells where faces bend."),
        opt("refine", Ty::Obj("FlowRefine"), "Cells get smaller where the flow wants it. Does nothing with `time` and `burns`."),
        opt("section", Ty::Obj("FlowSection"), "What it is computed on. Default: `Whole`."),
        opt("closing", Ty::Obj("FlowClosing"), "In the hollow of bodies: their gaps are closed."),
        opt("layers", Ty::Obj("FlowLayers"), "Which thin layers of flat cells stand on the walls. Not with `fast`, `in_solid` and `burns`. Default: `Mesh`."),
        req("rounds", Ty::Uint, "Rounds at most, 10 to 20000."),
        opt("begins", Ty::Obj("FlowBegins"), "What the steady flow begins from, when no input `begun` says it. Default: `Rest`."),
        opt("ends", Ty::Obj("FlowEnds"), "When its rounds may end before all balances. Default: `Stands`."),
        opt("short_steps", Ty::Bool, "Shorter steps from round to round, and a simple scheme until little is out of balance: for a flow that blows up. Default: false."),
        opt(
            "time",
            Ty::Obj("FlowOverTime"),
            "How it is followed over time. Absent: the steady flow.",
        ),
        f(
            "carries",
            Ty::Num,
            false,
            "m\u{b2}/s",
            "It carries a substance that spreads by itself so fast.",
        ),
        opt("grains", Ty::Obj("FlowGrains"), "Small grains it carries."),
        opt("ice", Ty::Obj("FlowIce"), "Around bodies: it carries a cloud of cold drops that leaves ice on them."),
        opt("burns", Ty::Obj("FlowFire"), "A fuel burns in it. Only of `Air` through bodies, with heat, and without `fast`, `in_solid`, `time`, `carries`, `gases`, `age` and `people`."),
        opt("gases", Ty::Obj("FlowGases"), "Gases that mix into it. Only of `Air` without `fast` and `burns`."),
        opt("age", Ty::Bool, "How long ago the fluid in each place came in is computed. Only through bodies, without `fast` and `burns`. Default: false."),
        opt("people", Ty::Obj("FlowPeople"), "People who have to feel well in it. Only of `Air` through bodies, with heat, without `fast` and `burns`."),
    ]),
};

pub(super) const MEDIUM: TypeDef = TypeDef {
    name: "Medium",
    doc: "A gas or liquid.",
    shape: Shape::Choice(&[
        unit("Air", "Air as a perfect gas."),
        unit("Water", "Water."),
        unit("TurbineOil", "Oil for gas turbines, MIL-PRF-23699."),
        unit("Kerosene", "Kerosene, Jet A."),
        fields(
            "Own",
            &[
                f("density", Ty::Num, true, "kg/m\u{b3}", "Above 0."),
                f("viscosity", Ty::Num, true, "Pa\u{b7}s", "Above 0."),
                f("conductivity", Ty::Num, true, "W/(m\u{b7}K)", "Above 0."),
                f("heat_capacity", Ty::Num, true, "J/(kg\u{b7}K)", "Above 0."),
                f(
                    "expansion",
                    Ty::Num,
                    true,
                    "1/K",
                    "How much its volume grows with the temperature.",
                ),
            ],
            "Its values as typed, the same everywhere.",
        ),
    ]),
};

pub(super) const SWIRLS: TypeDef = TypeDef {
    name: "Swirls",
    doc: "Does a flow swirl?",
    shape: Shape::Choice(&[
        unit("Told", "Told by its Reynolds number."),
        unit("Laminar", "No."),
        unit("Turbulent", "Yes."),
        unit(
            "Frictionless",
            "It has no friction: walls let it slide by. Without heat, `fast` and `burns`.",
        ),
    ]),
};

pub(super) const SHEAR: TypeDef = TypeDef {
    name: "FlowShear",
    doc: "A viscosity over the rate of shear, with the numbers its law asks for.",
    shape: Shape::Object(&[
        opt("law", Ty::Obj("ShearLaw"), "Default: `Powers`."),
        opt("exponent", Ty::Num, "The power of the rate the stress follows: 0.1 to 2 of `Powers`, 0 to 1 of the others. Default: 0.5."),
        f("factor", Ty::Num, false, "Pa\u{b7}s\u{207f}", "Of `Powers`; above 0. Default: 1."),
        f("yields", Ty::Num, false, "Pa", "Of `Powers`: below this stress it does not flow. Default: 0."),
        f("slowest", Ty::Num, false, "1/s", "Of `Powers`: sheared slower than this it gets no thicker; above 0. Default: 0.01."),
        f("rest", Ty::Num, false, "Pa\u{b7}s", "Of `Melt` and `Between`: the viscosity at rest, above 0. Default: 1000."),
        f("limit", Ty::Num, false, "Pa", "Of `Melt`: the stress of the viscosity at rest at which it is half as thick; above 0. Default: 25000."),
        f("fast", Ty::Num, false, "Pa\u{b7}s", "Of `Between`: the viscosity it falls to. Default: 0.001."),
        f("time", Ty::Num, false, "s", "Of `Between`: it begins to thin at one over this; above 0. Default: 1."),
        f("halves", Ty::Num, false, "K", "With heat: this much warmer it is half as thick at rest; a melt also begins to thin at twice the rate then. 0: warmth changes nothing. Default: 0."),
    ]),
};

pub(super) const SHEAR_LAW: TypeDef = TypeDef {
    name: "ShearLaw",
    doc: "How a viscosity follows the rate of shear.",
    shape: Shape::Choice(&[
        unit(
            "Powers",
            "The stress is `yields` plus `factor` times the rate to the power `exponent`.",
        ),
        unit("Melt", "`rest / (1 + (rest rate / limit)^(1 - exponent))`."),
        unit(
            "Between",
            "`fast + (rest - fast) (1 + (time rate)\u{b2})^((exponent - 1) / 2)`.",
        ),
    ]),
};

pub(super) const GAS: TypeDef = TypeDef {
    name: "FlowGas",
    doc: "A gas that is pressed together.",
    shape: Shape::Object(&[
        req("law", Ty::Obj("GasLaw"), "How its density follows its pressure."),
        opt("quiet", Ty::Num, "With `time`: open ends let waves out, and hold their pressure by this part of what a wave across the room would do, 0 or more. Absent: they hold it at once, and throw waves back."),
    ]),
};

pub(super) const GAS_LAW: TypeDef = TypeDef {
    name: "GasLaw",
    doc: "How the density of a gas follows its pressure and its temperature.",
    shape: Shape::Choice(&[
        unit("Thin", "Pressure over density grows evenly with the temperature. Below 20 kg/m\u{b3}."),
        value("Dense", Ty::Obj("Critical"), "A cubic law, for gas under pressure and near boiling, below 400 kg/m\u{b3}. The heat capacity of the fluid is that of the thin gas."),
    ]),
};

pub(super) const CRITICAL: TypeDef = TypeDef {
    name: "Critical",
    doc: "The point above which no pressure makes a gas a liquid.",
    shape: Shape::Object(&[
        f("temperature", Ty::Num, true, "K", "Above 0."),
        f("pressure", Ty::Num, true, "Pa", "Above 0."),
        req(
            "acentric",
            Ty::Num,
            "The acentric factor: how far its molecules are from balls; -0.5 to 1.",
        ),
    ]),
};

pub(super) const ONSET: TypeDef = TypeDef {
    name: "FlowOnset",
    doc: "Where the layers on bodies in a stream turn turbulent.",
    shape: Shape::Choice(&[
        unit("AtOnce", "At the front edge."),
        value(
            "Behind",
            Ty::Num,
            "So far behind the foremost place of the bodies, mm.",
        ),
        value(
            "Found",
            Ty::Obj("FlowStir"),
            "Found, by two equations more.",
        ),
        value(
            "FoundInPlace",
            Ty::Obj("FlowStir"),
            "Found, by one equation more.",
        ),
    ]),
};

pub(super) const STIR: TypeDef = TypeDef {
    name: "FlowStir",
    doc: "How stirred a stream arrives at the bodies.",
    shape: Shape::Object(&[
        f(
            "percent",
            Ty::Num,
            true,
            "%",
            "How much its speed goes up and down, of the speed; above 0, 50 at most.",
        ),
        req(
            "ratio",
            Ty::Num,
            "The viscosity its eddies add over that of the fluid; above 0.",
        ),
    ]),
};

pub(super) const EDDIES: TypeDef = TypeDef {
    name: "FlowEddies",
    doc: "How the turbulence of a flow is told, where it has any.",
    shape: Shape::Object(&[
        req("model", Ty::Obj("FlowModel"), "The equations of the turbulence."),
        req("bends", Ty::Bool, "Swirl and bent walls damp it or feed it. Does nothing with `Stresses`."),
        req("corners", Ty::Bool, "It drives the flow into the corners of ducts. Does nothing with `Stresses` and `fast`."),
        req("warm_layers", Ty::Bool, "Warm layers over cold ones damp it. Does nothing but with `Rising` heat, and nothing with `Quick`, `Stresses` and `fast`."),
        req("compared", Ty::Bool, "A steady flow is computed again by other equations, to see how much hangs on them. Does nothing with `time` and `burns`."),
        opt("onset", Ty::Obj("FlowOnset"), "Of bodies in a stream: where their layers turn turbulent. Does nothing but with the `Usual` model, and nothing with `fast`, `in_solid` and `burns`. Default: `AtOnce`."),
    ]),
};

pub(super) const MODEL: TypeDef = TypeDef {
    name: "FlowModel",
    doc: "The equations of the turbulence of a flow.",
    shape: Shape::Choice(&[
        unit("Usual", "Two, k and omega, with a limit to the shear stress."),
        unit("Quick", "One, for bodies in a stream. Not with `burns`."),
        fields(
            "Tunable",
            &[
                f("leaves", Ty::Num, true, "", "0.7 to 2.5: the larger, the sooner a flow leaves its wall."),
                f("wall_heat", Ty::Num, true, "", "-2 to 2: heat at walls where a flow comes back to them."),
                f("mixes", Ty::Num, true, "", "-0.2 to 1: how strongly free layers mix."),
                f("jets", Ty::Num, true, "", "0 to 1.2: how far that is taken back in round jets."),
            ],
            "Two with free factors, none of which changes the layer on an even wall.",
        ),
        unit("Stresses", "One for each of the six stresses, for strong swirl. Not with `fast` and zones that turn."),
        fields(
            "Followed",
            &[
                f("small", Ty::Num, true, "", "How far eddies smaller than a cell mix, over its size, 0.1 to 0.6."),
                f("long", Ty::Num, true, "mm", "Of the eddies that enter: the length over which their speed goes together. 0: that of the averaged flow computed before."),
                f("seed", Ty::Uint, true, "", "Another one makes other eddies, 0 to 9999."),
            ],
            "None: the large eddies are followed in time, those smaller than a cell told by a formula. Does nothing but with `time` in even steps, without `heat`, `fast`, `carries`, `grains`, `gases`, `age` and `burns`, and in the `section` `Whole`: there it is `Usual`.",
        ),
    ]),
};

pub(super) const LAYERS: TypeDef = TypeDef {
    name: "FlowLayers",
    doc: "Which thin layers of flat cells stand on the walls of a flow.",
    shape: Shape::Choice(&[
        unit("Mesh", "Those of its mesh (`layers` of a LocalSize), on their faces."),
        unit("Film", "On all walls, the middle of the first about 1 from the wall in wall units, by a friction estimated before."),
        unit("Law", "The same with about 40, where the law of the wall holds."),
    ]),
};

pub(super) const BEGINS: TypeDef = TypeDef {
    name: "FlowBegins",
    doc: "What a steady flow begins from.",
    shape: Shape::Choice(&[
        unit("Rest", "Rest, or the stream around the bodies."),
        unit("Coarse", "The same flow in cells four times and then twice as large, as far as these are not too few."),
        unit("Last", "The result the study had before it was changed; from rest where there is none."),
    ]),
};

pub(super) const ENDS: TypeDef = TypeDef {
    name: "FlowEnds",
    doc: "When the rounds of a steady flow may end before all balances.",
    shape: Shape::Choice(&[
        unit("Stands", "Forces and pressure losses changed by less than 0.01 % for long."),
        unit("Rough", "They are known to 1 %: what they still have to creep and the doubt of their mean together are less."),
        unit("Usual", "They are known to 0.3 %."),
        unit("Careful", "They are known to 0.1 %."),
        unit("Settled", "Never."),
    ]),
};

pub(super) const HEAT: TypeDef = TypeDef {
    name: "FlowHeat",
    doc: "What is computed of the heat in a flow.",
    shape: Shape::Choice(&[
        unit("None", "Nothing."),
        unit("Carried", "The flow carries heat and is not changed by it."),
        unit("Rising", "Warm fluid also rises."),
    ]),
};

pub(super) const CELLS: TypeDef = TypeDef {
    name: "FlowCells",
    doc: "How fine the cells of a flow are.",
    shape: Shape::Choice(&[
        unit("Coarse", "0.7 times as fine as usual."),
        unit("Usual", "About ten cells across the narrowest opening, or sixteen along the bodies, before those at the walls are halved."),
        unit("Fine", "1.4 times as fine."),
    ]),
};

pub(super) const THROUGH: TypeDef = TypeDef {
    name: "ThroughFlow",
    doc: "A flow through the hollow of the bodies.",
    shape: Shape::Object(&[
        req(
            "flow",
            Ty::Obj("Flowing"),
            "The fluid and how it is computed.",
        ),
        req(
            "is_fluid",
            Ty::Bool,
            "The body is not the wall but the fluid itself.",
        ),
    ]),
};

pub(super) const AROUND: TypeDef = TypeDef {
    name: "StreamAround",
    doc: "A stream around the bodies.",
    shape: Shape::Object(&[
        req(
            "flow",
            Ty::Obj("Flowing"),
            "The fluid and how it is computed.",
        ),
        f(
            "speed",
            Ty::Num,
            true,
            "m/s",
            "Far away; 0 only when warm fluid rises.",
        ),
        req("toward", Ty::Obj("Toward"), "The way it goes."),
        req(
            "stands_on",
            Ty::Obj("StandsOn"),
            "What the bodies stand on.",
        ),
        opt(
            "angles",
            Ty::Arr(&Ty::Num),
            "How far its way is turned from `toward`, degrees, below 90: up, away from `down`, and then to its left with `down` below. Of a stream along `down` up is the next axis. The first is 0 when the bodies stand on something. Default: [0, 0].",
        ),
        opt(
            "mirror",
            Ty::Obj("Toward"),
            "The bodies are one half; the other is their mirror image beyond this side of them. The stream goes along that side, and nothing falls or stands across it. Absent: the bodies are whole.",
        ),
    ]),
};

pub(super) const STANDS_ON: TypeDef = TypeDef {
    name: "StandsOn",
    doc: "What the bodies in a stream stand on, on the side `down` points to. It is square to the stream's way only for `Nothing`.",
    shape: Shape::Choice(&[
        unit("Nothing", "The stream is all around."),
        unit("Floor", "A floor that is still."),
        unit("Road", "A floor that goes with the stream."),
    ]),
};

pub(super) const AMOUNT: TypeDef = TypeDef {
    name: "Amount",
    doc: "How much fluid enters; a negative amount leaves.",
    shape: Shape::Choice(&[
        value("Speed", Ty::Num, "The mean speed, m/s."),
        value("Volume", Ty::Num, "All faces together, l/min."),
        value("Mass", Ty::Num, "All faces together, kg/s."),
    ]),
};

pub(super) const END: TypeDef = TypeDef {
    name: "FlowEnd",
    doc: "What passes an inlet or an opening.",
    shape: Shape::Object(&[
        req("item", Ty::Uint, "The id of the load."),
        f("area", Ty::Num, true, "m\u{b2}", "Its open area."),
        f(
            "volume",
            Ty::Num,
            true,
            "m\u{b3}/s",
            "Into the region; negative: out of it.",
        ),
        f("mass", Ty::Num, true, "kg/s", "The same as mass."),
        f("pressure", Ty::Num, true, "Pa", "Mean over the area."),
        f(
            "total_pressure",
            Ty::Num,
            true,
            "Pa",
            "With that of the motion, mean over what passes.",
        ),
        f(
            "temperature",
            Ty::Num,
            false,
            "\u{b0}C",
            "Mean over what passes. Absent without heat.",
        ),
        opt("share", Ty::Vec2, "Of the carried substance or the stream of fuel the mean over what passes, and how far it is off that on the average."),
        opt("gases", VEC3, "The part of the mass that is each of the gases mixed in, mean over what passes."),
    ]),
};

pub(super) const STREAM: TypeDef = TypeDef {
    name: "StreamForce",
    doc: "The force of a stream beside its speed.",
    shape: Shape::Object(&[
        f(
            "seen",
            Ty::Num,
            true,
            "m\u{b2}",
            "The area that stands in its way.",
        ),
        req(
            "drag",
            Ty::Num,
            "The force along the stream over the pressure of the motion and that area.",
        ),
        req(
            "lift",
            Ty::Num,
            "The force square to the stream, the same way.",
        ),
    ]),
};

pub(super) const QUALITY: TypeDef = TypeDef {
    name: "FlowQuality",
    doc: "How far the numbers of a flow can be trusted.",
    shape: Shape::Object(&[
        req("grade", Ty::Obj("FlowGrade"), "In one word."),
        req("settled", Ty::Bool, "The rounds ended by themselves."),
        req("rounds", Ty::Uint, "How many there were."),
        req(
            "mass",
            Ty::Num,
            "What does not balance of the mass, over what passes.",
        ),
        req("momentum", Ty::Num, "Of the forces, over those at work."),
        req("heat", Ty::Num, "Of the heat, over what passes."),
        req(
            "y_plus",
            Ty::Num,
            "The mean distance of the first cells from the walls in wall units.",
        ),
    ]),
};

pub(super) const GRADE: TypeDef = TypeDef {
    name: "FlowGrade",
    doc: "How far the numbers can be trusted, in one word.",
    shape: Shape::Choice(&[
        unit("Good", "Everything balances and the cells are fine."),
        unit("Usable", "For comparing designs."),
        unit("Doubtful", "The notes of the solution say why."),
    ]),
};

/// The numbers that come out.
pub(super) const VALUES: &[Field] = &[
    opt(
        "ends",
        Ty::Arr(&Ty::Obj("FlowEnd")),
        "What passes each inlet and opening.",
    ),
    opt(
        "stream",
        Ty::Obj("StreamForce"),
        "Of a stream around the bodies.",
    ),
    f("force", VEC3, true, "N", "Of the fluid on all walls."),
    f("friction", VEC3, true, "N", "What of it is friction."),
    f(
        "moment",
        VEC3,
        true,
        "N\u{b7}m",
        "About the zero of the part.",
    ),
    opt("mach", Ty::Num, "The largest speed over that of sound. Only of a gas that is pressed together."),
    f("fastest", Ty::Num, true, "m/s", "The largest speed."),
    f("fastest_at", VEC3, true, "mm", "Where."),
    f(
        "pressures",
        Ty::Vec2,
        true,
        "Pa",
        "The lowest and the highest pressure on the walls.",
    ),
    f(
        "heat",
        Ty::Num,
        false,
        "W",
        "From the walls into the fluid. Absent without heat.",
    ),
    f(
        "temperatures",
        Ty::Vec2,
        false,
        "\u{b0}C",
        "The coldest and the warmest place of the walls.",
    ),
    opt(
        "temperatures_on",
        Ty::Arr(&Ty::Str),
        "The names of the bodies those two are on. Absent for a single body.",
    ),
    f(
        "density",
        Ty::Num,
        true,
        "kg/m\u{b3}",
        "Of the fluid, as computed with.",
    ),
    f("viscosity", Ty::Num, true, "Pa\u{b7}s", "The same."),
    req("reynolds", Ty::Num, "The Reynolds number."),
    req("turbulent", Ty::Bool, "Was it computed as swirling?"),
    req(
        "quality",
        Ty::Obj("FlowQuality"),
        "How far it can be trusted.",
    ),
    req(
        "rounds",
        Ty::Arr(&Ty::Arr(&Ty::Num)),
        "What did not balance after some of the rounds, evenly picked: mass, forces, heat.",
    ),
    opt("course", Ty::Obj("FlowCourse"), "How it went over time. The other numbers are those of its end, but drag and lift are of the mean force."),
    opt("grains", Ty::Obj("GrainValues"), "Where the grains went."),
    opt("fire", Ty::Obj("FireValues"), "Of a fuel that burns in it."),
    opt("ice", Ty::Obj("IceValues"), "Of a cloud that leaves ice."),
    opt("air", Ty::Obj("AirValues"), "Of the air of a room, where it was asked for."),
];
