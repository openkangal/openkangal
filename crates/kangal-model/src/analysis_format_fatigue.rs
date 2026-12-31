// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of the fatigue case in the file (docs/design/study-kinds.md,
//! "Fatigue").

use crate::format::{f, opt, req, unit, value, Shape, Ty, TypeDef};

pub(super) const REPEATS: TypeDef = TypeDef {
    name: "Repeats",
    doc: "How the loads of a fatigue case come and go.",
    shape: Shape::Choice(&[
        unit("ZeroToMax", "From nothing to the case and back."),
        unit("Reversed", "From the case to its opposite and back."),
        value(
            "Ratio",
            Ty::Num,
            "Between the case and so many times of it; below 1.",
        ),
        value(
            "Levels",
            Ty::Num,
            "Cycles of many sizes after `curve` of the study, each down to so many times its size; below 1.",
        ),
        unit(
            "History",
            "As `curve` of the study says, counted by rainflow.",
        ),
        unit(
            "Between",
            "From the case to the one that goes in as `second`, and back.",
        ),
        unit("Events", "As the loads of the form `load_event` of the study say: each a row of states, how many times each of `solution`, `second`, `third` and `fourth`, that comes `times` in one repeat."),
    ]),
};

pub(super) const AS_MADE: TypeDef = TypeDef {
    name: "AsMade",
    doc: "How the part differs from the small polished bars a curve is measured with.",
    shape: Shape::Object(&[
        opt(
            "finish",
            Ty::Obj("Finish"),
            "The surface. Default: `Polished`.",
        ),
        f(
            "size",
            Ty::Num,
            false,
            "mm",
            "The diameter or thickness that is bent, up to 254. Absent: as small as a test bar, or pulled evenly.",
        ),
        opt(
            "reached",
            Ty::Obj("Reached"),
            "The share of parts that reach the life. Default: `Half`.",
        ),
        opt(
            "factor",
            Ty::Num,
            "A factor of one's own on the endurance limit, for a treatment or corrosion; above 0, up to 3. Default: 1.",
        ),
    ]),
};

pub(super) const FINISH: TypeDef = TypeDef {
    name: "Finish",
    doc: "The surface of a part.",
    shape: Shape::Choice(&[
        unit("Polished", "Like the test bars."),
        unit("Ground", "Ground."),
        unit("Machined", "Machined or cold drawn."),
        unit("HotRolled", "As rolled."),
        unit("Forged", "As forged."),
        value(
            "Rough",
            Ty::Num,
            "The mean roughness depth Rz in µm, above 0.",
        ),
    ]),
};

pub(super) const REACHED: TypeDef = TypeDef {
    name: "Reached",
    doc: "The share of parts that reach a life.",
    shape: Shape::Choice(&[
        unit("Half", "The middle of the tests."),
        unit("Percent90", "90 %."),
        unit("Percent95", "95 %."),
        unit("Percent99", "99 %."),
        unit("Percent999", "99.9 %."),
        unit("Percent9999", "99.99 %."),
    ]),
};

pub(super) const NOTCH_RULE: TypeDef = TypeDef {
    name: "NotchRule",
    doc: "The stress a fatigue case counts at a sharp notch.",
    shape: Shape::Choice(&[
        unit("Peak", "The peak at the skin."),
        value("Line", Ty::Num, "The mean from the skin to twice this length below it, mm, 0 to 100; 0: the length of the material."),
        value("Point", Ty::Num, "The stress at half of this length below the skin, mm, 0 to 100; 0: the length of the material."),
    ]),
};

pub(super) const EVENTS_MEET: TypeDef = TypeDef {
    name: "EventsMeet",
    doc: "What the load events of a fatigue case do to each other.",
    shape: Shape::Choice(&[
        unit(
            "Worst",
            "The highest top of one follows the lowest bottom of another, as often as both come.",
        ),
        unit("Never", "Each is counted by itself."),
        unit(
            "InOrder",
            "They come in the order they stand, each as often as it does before the next.",
        ),
    ]),
};

pub(super) const JUDGING: TypeDef = TypeDef {
    name: "Judging",
    doc: "By which rules a fatigue case counts stresses and cycles.",
    shape: Shape::Object(&[
        opt(
            "stress",
            Ty::Obj("CountedStress"),
            "The number made of a state of stress. Default: `Proposed`.",
        ),
        opt(
            "mean",
            Ty::Obj("MeanRule"),
            "What the mean stress of a cycle does against an S-N curve. Default: `Proposed`. Not with `by_strain` or `PlaneByShear`.",
        ),
        opt(
            "strain_mean",
            Ty::Obj("StrainMeanRule"),
            "The same by local strains; only with `by_strain`. Default: `LargestStress`.",
        ),
        opt(
            "below",
            Ty::Obj("BelowCurve"),
            "What cycles below the last point of the S-N curve do. Default: `AsCurve`. Not with `by_strain`.",
        ),
        opt(
            "reserve",
            Ty::Obj("Reserve"),
            "What the safety is a factor on. Default: `Loads`. Not with `by_strain` or `PlaneByShear`.",
        ),
    ]),
};

pub(super) const COUNTED_STRESS: TypeDef = TypeDef {
    name: "CountedStress",
    doc: "The one number a fatigue case makes of a state of stress.",
    shape: Shape::Choice(&[
        unit("Proposed", "By the material and the loads: brittle ones by the pull, ductile ones by von Mises, or by the shear of planes between two cases."),
        unit("VonMises", "Von Mises with a sign."),
        unit("LargestPull", "Along the principal stress farthest from zero."),
        value(
            "Direction",
            Ty::Arr(&Ty::Num),
            "Along this direction, three numbers in the axes of the part, not all 0.",
        ),
        unit("PlaneByPull", "The plane on which the pull does the most damage."),
        value(
            "PlaneByShear",
            Ty::Num,
            "The plane on which the shear and so many times the pull across it do the most damage; 0 to 2.",
        ),
    ]),
};

pub(super) const MEAN_RULE: TypeDef = TypeDef {
    name: "MeanRule",
    doc: "What the mean stress of a cycle does against an S-N curve.",
    shape: Shape::Choice(&[
        unit("Proposed", "By the best data the material has for it."),
        unit("Ignored", "Nothing."),
        unit("Goodman", "A line to the tensile strength."),
        unit("Soderberg", "A line to the yield strength."),
        unit("Gerber", "A parabola to the tensile strength."),
        unit(
            "LargestStress",
            "By the largest stress (Smith, Watson and Topper).",
        ),
        value(
            "Walker",
            Ty::Num,
            "By the largest stress with this exponent, above 0 up to 1.",
        ),
        value(
            "Sensitivity",
            Ty::Num,
            "By this mean stress sensitivity, 0 to below 1.",
        ),
    ]),
};

pub(super) const STRAIN_MEAN_RULE: TypeDef = TypeDef {
    name: "StrainMeanRule",
    doc: "What the mean stress does by local strains.",
    shape: Shape::Choice(&[
        unit(
            "LargestStress",
            "By the largest stress (Smith, Watson and Topper).",
        ),
        unit("Morrow", "It lowers the fatigue strength."),
        unit("Ignored", "Nothing."),
    ]),
};

pub(super) const BELOW_CURVE: TypeDef = TypeDef {
    name: "BelowCurve",
    doc: "What cycles below the last point of an S-N curve do.",
    shape: Shape::Choice(&[
        unit(
            "AsCurve",
            "What the curve says: nothing below an endurance limit, else its last slope goes on.",
        ),
        unit("NoDamage", "No damage."),
        unit("SameSlope", "The last slope goes on."),
        unit("Flatter", "With the last slope k, one of 2 k - 1 goes on."),
    ]),
};

pub(super) const RESERVE: TypeDef = TypeDef {
    name: "Reserve",
    doc: "What the safety of a fatigue case is a factor on.",
    shape: Shape::Choice(&[
        unit("Loads", "The loads as a whole."),
        unit(
            "Amplitude",
            "The amplitude of every cycle; its mean stress stays.",
        ),
    ]),
};

pub(super) const CYCLE_COUNT: TypeDef = TypeDef {
    name: "CycleCount",
    doc: "Cycles of one size in one repeat of the loading.",
    shape: Shape::Object(&[
        f(
            "range",
            Ty::Num,
            true,
            "MPa",
            "Largest less smallest value of the stress that counts.",
        ),
        f("mean", Ty::Num, true, "MPa", "The middle between them."),
        req("count", Ty::Num, "How many come in one repeat."),
        opt(
            "share",
            Ty::Num,
            "The share of the damage they do, 0 to 1. Absent by local strains.",
        ),
    ]),
};
