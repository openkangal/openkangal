// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of the response cases in the file
//! (docs/design/response-cases.md).

use super::VEC3;
use crate::format::{f, opt, req, unit, value, Field, Shape, Ty, TypeDef};

pub(super) const SHAKING: TypeDef = TypeDef {
    name: "Shaking",
    doc: "What shakes a part, and how it loses the motion.",
    shape: Shape::Object(&[
        req(
            "by",
            Ty::Obj("ShakenBy"),
            "What moves. The sizes are g for a base, times their size for loads.",
        ),
        req(
            "modes",
            Ty::Uint,
            "So many of the lowest natural motions are taken, 1 to 100.",
        ),
        req(
            "damping",
            Ty::Num,
            "The damping of each motion as a part of the critical one, between 0 and 1.",
        ),
        opt(
            "only",
            Ty::Uint,
            "The id of the only restraint that moves; the others stand still. Absent: all move.",
        ),
        opt(
            "link",
            Ty::Num,
            "How much random loads know of each other, 0 (each goes its own way) to 1 (together). Absent: 1.",
        ),
        opt(
            "by_material",
            Ty::Bool,
            "`true`: each motion is damped by the materials it strains; `damping` is that of a material without its own. Default: `false`.",
        ),
        opt(
            "sum",
            Ty::Obj("Together"),
            "How the largest values of the motions in a shock make one. Default: `ByNearness`.",
        ),
        opt(
            "stiff",
            Ty::Obj("Stiff"),
            "How the parts of stiff motions, which go with the ground, add up in a shock. Default: `ByChance`.",
        ),
        opt(
            "beside",
            Ty::Obj("SupportsGo"),
            "How the supports shake beside each other, of a random vibration or a shock of a base. Default: `AsOne`.",
        ),
        f(
            "ground",
            Ty::Num,
            false,
            "mm",
            "Of a shock whose supports do not shake as one: the largest way of the ground. Default: 0, not said: it cannot be computed.",
        ),
        opt(
            "second",
            Ty::Obj("TwoDampings"),
            "The damping changes with the frequency as a sum of parts of the mass and the stiffness: `damping` holds at its first frequency. It does not count with `by_material`. Absent: the same at all frequencies.",
        ),
    ]),
};

pub(super) const STIFF: TypeDef = TypeDef {
    name: "Stiff",
    doc: "How the parts of motions add up that are much stiffer than the shaking is fast.",
    shape: Shape::Choice(&[
        unit("ByChance", "As those of all others."),
        unit(
            "ByFrequency",
            "In step with the ground, more and more of them between two frequencies the spectrum has.",
        ),
        unit(
            "ByGround",
            "In step with the ground by the ground's acceleration over that of the motion.",
        ),
    ]),
};

pub(super) const SUPPORTS_GO: TypeDef = TypeDef {
    name: "SupportsGo",
    doc: "How the supports of a part shake beside each other, all along one axis and with one strength.",
    shape: Shape::Choice(&[
        unit("AsOne", "As one."),
        value(
            "Apart",
            Ty::Num,
            "Each by itself, and between every two of them this part in common, 0 to 1.",
        ),
        value("Wave", Ty::Obj("Running"), "A wave runs from one to the other."),
        unit(
            "Worst",
            "Of a shock only: nothing is known of it, and what each support does by itself adds up.",
        ),
    ]),
};

pub(super) const RUNNING: TypeDef = TypeDef {
    name: "Running",
    doc: "A wave that runs along the ground.",
    shape: Shape::Object(&[
        req("along", Ty::Uint, "The axis it runs along: 0 X, 1 Y, 2 Z."),
        f(
            "speed",
            Ty::Num,
            true,
            "mm/s",
            "So fast it is seen to run; negative: against the axis. Not 0.",
        ),
        req(
            "loss",
            Ty::Num,
            "How much of its likeness it loses on the way, 0 to 10: over the distance `d` and at `w` rad/s `exp(-(loss w d / shear)\u{b2})` of it is left.",
        ),
        f(
            "shear",
            Ty::Num,
            true,
            "mm/s",
            "The speed of shear waves in the ground, above 0.",
        ),
    ]),
};

pub(super) const TWO_DAMPINGS: TypeDef = TypeDef {
    name: "TwoDampings",
    doc: "Two frequencies with their damping; neither the part of the mass nor that of the stiffness may come out negative.",
    shape: Shape::Object(&[
        f("from", Ty::Num, true, "Hz", "Where the damping of the case holds."),
        f("to", Ty::Num, true, "Hz", "Where `ratio` holds; above `from`."),
        req("ratio", Ty::Num, "A part of the critical damping, between 0 and 1."),
    ]),
};

pub(super) const LOOKED: TypeDef = TypeDef {
    name: "Looked",
    doc:
        "The frequencies of a sweep, 1 to 2000 steps; there are always more round the natural ones.",
    shape: Shape::Choice(&[
        value("Even", Ty::Uint, "So many even steps."),
        value(
            "PerOctave",
            Ty::Uint,
            "So many in each octave; the range begins above 0.",
        ),
    ]),
};

pub(super) const LOAD_SWING: TypeDef = TypeDef {
    name: "LoadSwing",
    doc: "A load of a harmonic case that does not swing as the others do.",
    shape: Shape::Object(&[
        req("load", Ty::Uint, "The id of the load; each at most once."),
        req("times", Ty::Num, "So many times its size."),
        f(
            "degrees",
            Ty::Num,
            true,
            "\u{b0}",
            "So far it runs ahead of the loads that are not named, -360 to 360.",
        ),
    ]),
};

pub(super) const TOGETHER: TypeDef = TypeDef {
    name: "Together",
    doc: "How the largest values of motions make one.",
    shape: Shape::Choice(&[
        unit("ByNearness", "The complete quadratic combination."),
        unit("Squares", "The root of the sum of the squares."),
        unit(
            "Within10",
            "The squares and the products of those within 10 % of each other.",
        ),
        unit("AllAtOnce", "The sum of the sizes."),
    ]),
};

pub(super) const SHAKEN_BY: TypeDef = TypeDef {
    name: "ShakenBy",
    doc: "What moves.",
    shape: Shape::Choice(&[
        unit("Loads", "The loads of the study, all together."),
        unit("X", "What holds the part, along X."),
        unit("Y", "The same along Y."),
        unit("Z", "The same along Z."),
    ]),
};

pub(super) const PEAK: TypeDef = TypeDef {
    name: "Peak",
    doc: "The largest value of a field.",
    shape: Shape::Object(&[
        req("value", Ty::Num, "The value."),
        f("at", VEC3, true, "mm", "Where, on the part as designed."),
    ]),
};

pub(super) const ROOM: TypeDef = TypeDef {
    name: "Room",
    doc: "The room a swinging part needs.",
    shape: Shape::Object(&[
        f(
            "still",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            true,
            "mm",
            "The box round it at rest: its lowest and its highest corner.",
        ),
        f(
            "swinging",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            true,
            "mm",
            "The box with every place at its farthest to each side.",
        ),
    ]),
};

pub(super) const DAMPED: TypeDef = TypeDef {
    name: "DampedMotion",
    doc: "A motion with its damping.",
    shape: Shape::Object(&[
        f(
            "frequency",
            Ty::Num,
            true,
            "Hz",
            "How often it swings; 0 for a motion that only creeps back.",
        ),
        f(
            "rate",
            Ty::Num,
            true,
            "1/s",
            "How fast it dies out: `exp(-rate t)` of it is left after the time `t`.",
        ),
    ]),
};

/// The numbers that come out.
pub(super) const VALUES: &[Field] = &[
    f("frequencies", Ty::Arr(&Ty::Num), true, "Hz", "Of the natural motions taken."),
    req("taken", Ty::Num, "The part of the mass, or of the load at rest, that they take."),
    req("reach", Ty::Num, "The highest of them over the highest frequency of the shaking."),
    req("enough", Ty::Bool, "Are they enough for the shaking?"),
    f("mass", Ty::Num, true, "kg", "The mass of the mesh."),
    f("displacement", Ty::Obj("Peak"), true, "mm", "The largest displacement, from what holds the part."),
    f("von_mises", Ty::Obj("Peak"), true, "MPa", "The largest von Mises stress."),
    f("acceleration", Ty::Obj("Peak"), true, "g", "The largest acceleration as a sensor on the part feels it."),
    opt("is_rms", Ty::Bool, "The values are roots of the mean square. Default: no."),
    opt("worst", Ty::Num, "Where the largest displacement comes: Hz, over time s. Absent: at no one place."),
    opt("chart", Ty::Arr(&Ty::Arr(&Ty::Num)), "How far the node that moves most goes: points `[Hz or s, mm]`, for random vibration `[Hz, mm\u{b2}/Hz]`. Default: none."),
    req("remainder", Ty::Num, "What is left of the equations of the natural motions over their parts."),
    opt("brings", Ty::Arr(&Ty::Arr(&Ty::Num)), "Of the place that moves most: natural motions with the part each brings, `[Hz, part]`, the largest first, ten at most. Default: none."),
    opt("full", Ty::Bool, "Worked out by the full equations: the natural motions do not count for the values. Default: `false`."),
    opt("damped", Ty::Arr(&Ty::Obj("DampedMotion")), "The motions of the full equations, with their damping, up to the highest frequency of the shaking. Default: none."),
    opt("room", Ty::Obj("Room"), "Of a harmonic response: the room the part needs, seen from where its displacements are seen from. Absent: not known."),
];
