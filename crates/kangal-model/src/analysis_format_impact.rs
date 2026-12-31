// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of a drop and an impact in the file
//! (docs/design/impact-cases.md).

use crate::format::{f, opt, req, unit, Field, Shape, Ty, TypeDef};

pub(super) const TOWARD: TypeDef = TypeDef {
    name: "Toward",
    doc: "The way a body goes, along an axis of the part.",
    shape: Shape::Choice(&[
        unit("X", "Along X."),
        unit("Y", "Along Y."),
        unit("Z", "Along Z."),
        unit("NegX", "Against X."),
        unit("NegY", "Against Y."),
        unit("NegZ", "Against Z."),
    ]),
};

pub(super) const FRICTION_OF_SLIDING: TypeDef = TypeDef {
    name: "FrictionOfSliding",
    doc: "Friction falls from that at rest to this one with the speed v, as exp(-falls v).",
    shape: Shape::Object(&[
        req(
            "friction",
            Ty::Num,
            "Of fast sliding, no more than at rest.",
        ),
        f("falls", Ty::Num, true, "s/mm", "How soon it falls."),
    ]),
};

pub(super) const BLOW: TypeDef = TypeDef {
    name: "Blow",
    doc: "What a drop and an impact have in common.",
    shape: Shape::Object(&[
        req("toward", Ty::Obj("Toward"), "The way it goes."),
        opt(
            "along",
            Ty::Arr(&Ty::Num),
            "Another way than along an axis: three numbers, not all 0, of any length.",
        ),
        f(
            "turns",
            Ty::Num,
            false,
            "1/min",
            "What flies turns about its centre of mass, right-handed about `about`. Absent: 0.",
        ),
        opt(
            "about",
            Ty::Obj("Toward"),
            "The axis it turns about. Absent: `NegZ`.",
        ),
        req("friction", Ty::Num, "The friction of all that touches."),
        opt(
            "sliding",
            Ty::Obj("FrictionOfSliding"),
            "It is less while faces slide. Default: always the same.",
        ),
        opt(
            "itself",
            Ty::Bool,
            "A body touches itself where it folds. Default: it goes through itself.",
        ),
        opt(
            "rigid",
            Ty::Arr(&Ty::Uint),
            "The ids of the analysed bodies that do not bend, 8 at most. Default: none.",
        ),
        opt(
            "added",
            Ty::Num,
            "Small elements get up to this part of the mass of their body more, for longer steps: 0 to 0.05. Default: 0.",
        ),
        f(
            "filter",
            Ty::Uint,
            false,
            "Hz",
            "The force is also told through the filter of this channel class: 60, 180, 600 or 1000. Default: 0, only as it is.",
        ),
        req(
            "yields",
            Ty::Bool,
            "Metals yield along the curve of their material.",
        ),
        req(
            "breaks_at",
            Ty::Num,
            "An element breaks at this plastic strain; 0: nothing breaks.",
        ),
        f(
            "breaks_pull",
            Ty::Num,
            false,
            "MPa",
            "An element also breaks at this largest pull; for brittle materials. Default: 0, not by it.",
        ),
        opt(
            "breaks_step",
            Ty::Num,
            "An element that allows less than this part of the first step in time is taken out, 0 to 0.5. Default: 0, none is.",
        ),
        f(
            "follow",
            Ty::Num,
            true,
            "ms",
            "How long it is followed; 0: until it is clear of the floor.",
        ),
        req("kept", Ty::Uint, "So many moments are kept, 2 to 100."),
    ]),
};

pub(super) const FALL: TypeDef = TypeDef {
    name: "Fall",
    doc: "A fall onto a hard floor.",
    shape: Shape::Object(&[
        req("blow", Ty::Obj("Blow"), "How it hits."),
        f(
            "height",
            Ty::Num,
            true,
            "mm",
            "From where it is let go; above 0.",
        ),
        opt(
            "floor",
            Ty::Arr(&Ty::Num),
            "The way out of the floor: three numbers, not all 0, of any length. Default: straight against the fall.",
        ),
    ]),
};

pub(super) const HIT: TypeDef = TypeDef {
    name: "Hit",
    doc: "Bodies that fly against a wall, or one of them against the others.",
    shape: Shape::Object(&[
        req("blow", Ty::Obj("Blow"), "How it hits."),
        f("speed", Ty::Num, true, "m/s", "At the start; above 0."),
        opt("flies", Ty::Uint, "The id of the analysed body that flies against the others. Absent: all fly against the shields, or without any against a hard wall."),
        opt("shields", Ty::Arr(&Ty::Uint), "The ids of the analysed bodies that should hold what flies, 8 at most. Absent: none."),
        opt("thrown", Ty::Obj("Thrown"), "What flies was let go by a body that turned; `speed` and the way and turning of `blow` do not count then."),
    ]),
};

pub(super) const THROWN: TypeDef = TypeDef {
    name: "Thrown",
    doc: "The turning of what flies until it was let go: each place starts with the speed it had there.",
    shape: Shape::Object(&[
        req("about", Ty::Obj("Toward"), "The way of the axis."),
        opt("along", Ty::Arr(&Ty::Num), "Another way than along an axis of the part: three numbers, not all 0, of any length."),
        f("through", Ty::Vec3, true, "mm", "A point of it."),
        f(
            "turns",
            Ty::Num,
            true,
            "1/min",
            "Right-handed about its way; not 0.",
        ),
        opt("piece", Ty::Obj("Piece"), "Only this piece of the body flies, and the rest of it turns on. Absent: all of it flies."),
    ]),
};

pub(super) const PIECE: TypeDef = TypeDef {
    name: "Piece",
    doc: "The piece that breaks off a turning body: what lies beyond a plane.",
    shape: Shape::Object(&[
        f("at", Ty::Vec3, true, "mm", "A point of the plane."),
        req("toward", Ty::Arr(&Ty::Num), "Square to the plane, toward the piece: three numbers, not all 0, of any length."),
        opt("of", Ty::Vec3, "Of all beyond the plane only what hangs together with this place, mm. Absent: all of it."),
    ]),
};

pub(super) const SHIELD_HOLE: TypeDef = TypeDef {
    name: "ShieldHole",
    doc: "The largest opening through a shield.",
    shape: Shape::Object(&[
        f("area", Ty::Num, true, "mm²", "Along the wall."),
        f(
            "width",
            Ty::Num,
            true,
            "mm",
            "Its longest way across, along the wall.",
        ),
    ]),
};

pub(super) const SHIELDING: TypeDef = TypeDef {
    name: "Shielding",
    doc: "How the bodies that should hold what flies came out of an impact.",
    shape: Shape::Object(&[
        req(
            "each",
            Ty::Arr(&Ty::Obj("ShieldValues")),
            "Those that were reached.",
        ),
        f(
            "left",
            Ty::Num,
            true,
            "m/s",
            "The speed of the fastest body that flew at the end.",
        ),
        req(
            "over",
            Ty::Bool,
            "Hardly anything was taken for good any more at the end.",
        ),
    ]),
};

pub(super) const SHIELD: TypeDef = TypeDef {
    name: "ShieldValues",
    doc: "What an impact did to a body that should hold what flies.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "Of the body."),
        req(
            "verdict",
            Ty::Obj("ShieldVerdict"),
            "How it came out of it.",
        ),
        f(
            "bulge",
            Ty::Num,
            true,
            "mm",
            "How far its places moved until the end, the largest.",
        ),
        req("strain", Ty::Num, "Its largest plastic strain."),
        req("broken", Ty::Num, "The part of its elements that broke."),
        req(
            "passed",
            Ty::Num,
            "The largest part of a body that flew which is on its other side.",
        ),
        opt(
            "hole",
            Ty::Obj("ShieldHole"),
            "The largest one through it. Absent while it is closed.",
        ),
        f(
            "taken",
            Ty::Num,
            false,
            "J",
            "The energy its lasting strain took. Default: 0.",
        ),
    ]),
};

pub(super) const SHIELD_VERDICT: TypeDef = TypeDef {
    name: "ShieldVerdict",
    doc: "How a shield came out of an impact.",
    shape: Shape::Choice(&[
        unit("Held", "It has its old shape again."),
        unit("Bulged", "It keeps a dent, but is whole."),
        unit("Torn", "Some of it broke; what flew stayed on its side."),
        unit("Through", "What flew is on the other side."),
    ]),
};

pub(super) const LEFT: TypeDef = TypeDef {
    name: "LeftUnbalance",
    doc: "What a body that was in balance is without the pieces it let go.",
    shape: Shape::Object(&[
        f("mass", Ty::Num, true, "kg", "Of all pieces."),
        f("at", Ty::Vec3, true, "mm", "The middle of their mass."),
        f("offset", Ty::Num, true, "mm", "From the axis to there."),
        f("turns", Ty::Num, true, "1/min", "When they were let go."),
    ]),
};

pub(super) const BEARING_PUSH: TypeDef = TypeDef {
    name: "BearingPush",
    doc: "The hardest a shaft bearing was pushed in an impact.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "Of the bearing."),
        f("force", Ty::Num, true, "N", "Square to the shaft."),
        f("time", Ty::Num, true, "ms", "When."),
    ]),
};

pub(super) const MOMENT: TypeDef = TypeDef {
    name: "BlowMoment",
    doc: "A moment of a drop or an impact that is kept.",
    shape: Shape::Object(&[
        f("time", Ty::Num, true, "ms", "Since the start."),
        f(
            "displacement",
            Ty::Obj("Peak"),
            true,
            "mm",
            "The largest displacement.",
        ),
        f(
            "von_mises",
            Ty::Obj("Peak"),
            true,
            "MPa",
            "The largest von Mises stress at a node, of the true stress.",
        ),
        req(
            "plastic_strain",
            Ty::Obj("Peak"),
            "The largest plastic strain.",
        ),
    ]),
};

pub(super) const POINT: TypeDef = TypeDef {
    name: "BlowPoint",
    doc: "Where the energy is at one time, and how hard the blow is.",
    shape: Shape::Object(&[
        f("time", Ty::Num, true, "ms", "Since the start."),
        f("motion", Ty::Num, true, "J", "Of the motion."),
        f("elastic", Ty::Num, true, "J", "Kept by elastic strain."),
        f(
            "taken",
            Ty::Num,
            true,
            "J",
            "Taken for good by plastic strain, friction and breaking.",
        ),
        f(
            "force",
            Ty::Num,
            true,
            "N",
            "Of the floor or wall, or of what holds the body that is hit.",
        ),
        f(
            "filtered",
            Ty::Num,
            false,
            "N",
            "The largest since the point before of the force through the filter asked for.",
        ),
    ]),
};

pub(super) const TRUST: TypeDef = TypeDef {
    name: "BlowTrust",
    doc: "How far a computation of a blow can be trusted.",
    shape: Shape::Choice(&[
        unit("Good", "Nothing speaks against it."),
        unit("Fair", "Usable with care."),
        unit("Poor", "Not to be used."),
    ]),
};

pub(super) const QUALITY: TypeDef = TypeDef {
    name: "BlowQuality",
    doc: "The verdict on a blow, from the balance of its energy.",
    shape: Shape::Object(&[
        req("trust", Ty::Obj("BlowTrust"), "The verdict."),
        opt("off", Ty::Num, "The energy too much (above zero) or missing where it is furthest off, J. Absent: it grew without bound."),
        opt("share", Ty::Num, "The size of it as a part of all that was given. Absent: it grew without bound, or nothing was given."),
        f("at", Ty::Num, true, "ms", "When it was that far off."),
        req("doubts", Ty::Arr(&Ty::Str), "What speaks against the result, in words."),
    ]),
};

/// The numbers that come out.
pub(super) const VALUES: &[Field] = &[
    f("speed", Ty::Num, true, "m/s", "At the start."),
    f(
        "von_mises",
        Ty::Obj("Peak"),
        true,
        "MPa",
        "The largest von Mises stress over all steps in time.",
    ),
    f("stressed_at", Ty::Num, true, "ms", "When it was reached."),
    opt(
        "contact",
        Ty::Vec2,
        "The first and the last time the floor or wall pushed, ms.",
    ),
    req(
        "rebound",
        Ty::Num,
        "The speed afterwards over that before; 0 when it stays.",
    ),
    req("broken", Ty::Num, "The part of the elements that broke."),
    opt(
        "quality",
        Ty::Obj("BlowQuality"),
        "The verdict on the computation.",
    ),
    opt(
        "shield",
        Ty::Obj("Shielding"),
        "Of the bodies that should hold what flies.",
    ),
    opt(
        "left",
        Ty::Obj("LeftUnbalance"),
        "Of the body that let go what flies.",
    ),
    opt(
        "bearings",
        Ty::Arr(&Ty::Obj("BearingPush")),
        "Of the shaft bearings in it. Absent: there are none.",
    ),
    opt(
        "rooms",
        Ty::Arr(&Ty::Obj("RoomCourse")),
        "The pressure in the closed rooms over the time (ms). Default: there are none.",
    ),
    opt(
        "ended",
        Ty::Str,
        "Why it was not followed to its end, in words.",
    ),
    req(
        "moments",
        Ty::Arr(&Ty::Obj("BlowMoment")),
        "The moments kept.",
    ),
    req(
        "history",
        Ty::Arr(&Ty::Obj("BlowPoint")),
        "Energies and force over the time.",
    ),
];
