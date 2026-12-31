// SPDX-License-Identifier: AGPL-3.0-or-later
//! The types of a nonlinear case in the file
//! (docs/design/nonlinear-case.md).

use super::VEC3;
use crate::format::{f, opt, req, unit, Field, Shape, Ty, TypeDef};

pub(super) const LOADING: TypeDef = TypeDef {
    name: "Loading",
    doc: "What may happen to the part, and how its loads go.",
    shape: Shape::Object(&[
        req("way", Ty::Obj("Way"), "The way of the loads."),
        req(
            "times",
            Ty::Num,
            "They grow to so many times their size; above 0.",
        ),
        req(
            "yields",
            Ty::Bool,
            "Metals yield along the curve of their material.",
        ),
        req(
            "large",
            Ty::Bool,
            "Balance on the deformed shape, however far it moves.",
        ),
        req(
            "kept",
            Ty::Uint,
            "So many states are kept on each way from one end to the next, 1 to 50.",
        ),
        f("hours", Ty::Num, false, "h", "So long the largest load stands while metals creep. Absent: they do not."),
        opt(
            "beyond",
            Ty::Obj("Falling"),
            "It is followed beyond the largest load it carries. Only with `Up` and without `hours`.",
        ),
        opt(
            "bent",
            Ty::Obj("Bent"),
            "It is a little bent before any load, as it would buckle.",
        ),
        opt(
            "damped",
            Ty::Bool,
            "Weak damping leads it over a snap to its next balance. Not with `beyond` or `hours`. Default: no.",
        ),
        opt(
            "itself",
            Ty::Num,
            "Bodies touch themselves where they fold, with this friction, 0 or more. Only with `large`. Absent: they go through themselves.",
        ),
        opt(
            "eased",
            Ty::Bool,
            "Overlaps of faces that can part come little by little, over the first way or step. Default: at once.",
        ),
        opt(
            "drawn",
            Ty::Obj("DrawnLoaded"),
            "The part is drawn as it is under its loads, and the shape before them is looked for. Only with `Up` or `Steps`, without `beyond` and `bent`. Absent: it is drawn without load.",
        ),
        opt(
            "puts_right",
            Ty::Bool,
            "The nodes inside a body go to better places when its elements get bad on the way. Only with `large`; not with `beyond`, `damped`, `drawn` or the way `Steps`. Default: no.",
        ),
    ]),
};

pub(super) const FALLING: TypeDef = TypeDef {
    name: "Falling",
    doc: "The way beyond the largest load.",
    shape: Shape::Object(&[
        req(
            "down_to",
            Ty::Num,
            "It ends when the load has fallen to this part of its largest value, 0 to 0.95.",
        ),
        f(
            "step",
            Ty::Num,
            true,
            "mm",
            "No place moves further in one step; 0: a hundredth of the size of the part.",
        ),
    ]),
};

pub(super) const DRAWN_LOADED: TypeDef = TypeDef {
    name: "DrawnLoaded",
    doc: "How the shape before the loads is looked for.",
    shape: Shape::Object(&[
        f(
            "within",
            Ty::Num,
            true,
            "mm",
            "No place ends further than this from where it is drawn; 0: a ten thousandth of the size of the part.",
        ),
        req(
            "rounds",
            Ty::Uint,
            "The study is run so many times at most in each way it is tried, 2 to 60.",
        ),
    ]),
};

pub(super) const BENT: TypeDef = TypeDef {
    name: "Bent",
    doc: "A buckling shape the part has before any load.",
    shape: Shape::Object(&[
        req(
            "shape",
            Ty::Uint,
            "Which buckling shape under its loads, 1 to 10.",
        ),
        f(
            "by",
            Ty::Num,
            true,
            "mm",
            "How far the place that is off most is from the part as designed; above 0.",
        ),
    ]),
};

pub(super) const WAY: TypeDef = TypeDef {
    name: "Way",
    doc: "The way of the loads.",
    shape: Shape::Choice(&[
        unit("Up", "From nothing to the largest."),
        unit("UpAndOff", "The same, and off again."),
        unit("ToAndFro", "Up, to the opposite and up again."),
        unit("Steps", "Each load and bolt as `steps` of the study says; `times`, `kept` and `hours` of the loading do not count."),
    ]),
};

pub(super) const LOAD_STEP: TypeDef = TypeDef {
    name: "LoadStep",
    doc: "A step of a nonlinear case. What it does not name stays as the step before left it.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "Its name in the table."),
        f("hours", Ty::Num, false, "h", "So long it takes, while metals creep. Default: 0, at once."),
        opt("kept", Ty::Uint, "So many states of it are kept, 1 to 50, the last at its end. Default: 1."),
        opt("moved", Ty::Num, "How many times the displacements the restraints ask for, at its end. Absent: as before, at first 0."),
        opt("cells", Ty::Arr(&Ty::Obj("StepCell")), "What changes, each item once. Default: nothing."),
        opt("changes", Ty::Arr(&Ty::Obj("StepChange")), "What comes or goes at its start, each item once. Default: nothing."),
    ]),
};

pub(super) const STEP_CHANGE: TypeDef = TypeDef {
    name: "StepChange",
    doc: "A body, a connection between faces or a restraint that is there from a step on, or no longer. What comes in the first change that names it was not there before.",
    shape: Shape::Object(&[
        req("item", Ty::Uint, "The id of a body, of a connection or of a restraint of the study."),
        req("there", Ty::Bool, "It comes; else it goes."),
        f("free_at", Ty::Num, false, "\u{b0}C", "Of a body that comes: the temperature at which it is without stress. Default: that of its places then."),
    ]),
};

pub(super) const STEP_CELL: TypeDef = TypeDef {
    name: "StepCell",
    doc: "What a step does with one load or bolt; it goes there straight.",
    shape: Shape::Object(&[
        req("item", Ty::Uint, "The id of a load of the study or of a bolt among the connections. 0: what other studies and analyses load it with."),
        req("times", Ty::Num, "A load goes to so many times its size, a bolt to so many times its `preload`; at 0 it is loose. A bolt a later step does not name keeps the length it came to; one no step names is tightened before the first."),
    ]),
};

pub(super) const STATE: TypeDef = TypeDef {
    name: "StateValue",
    doc: "A state in balance on the way of the loads.",
    shape: Shape::Object(&[
        req("factor", Ty::Num, "How many times the loads act."),
        f("displacement", Ty::Obj("Peak"), true, "mm", "The largest displacement."),
        f("path", Ty::Num, true, "mm", "How far the place that moves most of all states is out along the way it goes there; negative: on the other side."),
        f("von_mises", Ty::Obj("Peak"), true, "MPa", "The largest von Mises stress, of the true stress."),
        req("plastic_strain", Ty::Obj("Peak"), "The largest plastic strain, all that was gathered."),
        f("hours", Ty::Num, false, "h", "The time since the start, when the largest load stands."),
        opt("creep_strain", Ty::Obj("Peak"), "The largest creep strain, all that was gathered. Absent: nothing creeps."),
    ]),
};

pub(super) const JOINT_STATE: TypeDef = TypeDef {
    name: "JointState",
    doc: "What a connection that can part, or a bolt, carries in one state.",
    shape: Shape::Object(&[
        req("connection", Ty::Uint, "The id of the connection."),
        req("state", Ty::Obj("JointCondition"), "How it stands."),
        f(
            "force",
            Ty::Num,
            true,
            "N",
            "The size of the force it carries.",
        ),
        f(
            "tension",
            Ty::Num,
            false,
            "N",
            "Of a bolt; negative: it is pressed.",
        ),
        f(
            "area",
            Ty::Num,
            false,
            "mm\u{b2}",
            "The area that touches. Default: 0.",
        ),
        f(
            "pressure",
            Ty::Num,
            false,
            "MPa",
            "The largest pressure between the faces. Default: 0.",
        ),
        f(
            "gap",
            Ty::Num,
            false,
            "mm",
            "The largest distance the faces parted. Default: 0.",
        ),
        opt(
            "worn",
            Ty::Obj("WornValue"),
            "What its faces have lost up to here. Absent: they do not wear.",
        ),
        opt(
            "entered",
            Ty::Obj("EnteredValue"),
            "How far a pressure came between them. Absent: none can enter.",
        ),
    ]),
};

pub(super) const WORN: TypeDef = TypeDef {
    name: "WornValue",
    doc: "What the first and the second side of a connection have lost by rubbing.",
    shape: Shape::Object(&[
        f(
            "depth",
            Ty::Arr(&Ty::Num),
            true,
            "mm",
            "The deepest place of each.",
        ),
        f("volume", Ty::Arr(&Ty::Num), true, "mm³", "Of each."),
    ]),
};

pub(super) const ENTERED: TypeDef = TypeDef {
    name: "EnteredValue",
    doc: "How far a pressure came between the sides of a connection.",
    shape: Shape::Object(&[
        f("area", Ty::Num, true, "mm²", "Where it stands."),
        f(
            "force",
            Ty::Num,
            true,
            "N",
            "With which it pushes them apart.",
        ),
        opt(
            "through",
            Ty::Bool,
            "It came out at another edge, or filled the joint. Default: `false`.",
        ),
    ]),
};

pub(super) const FREE_SHAPE: TypeDef = TypeDef {
    name: "FreeShape",
    doc: "The shape a part has before its loads when it is drawn under them.",
    shape: Shape::Object(&[
        f(
            "away",
            Ty::Obj("Peak"),
            true,
            "mm",
            "How far the place that is furthest is from where it is drawn, `at` there.",
        ),
        f(
            "misses",
            Ty::Arr(&Ty::Num),
            true,
            "mm",
            "What each run missed the drawn shape by at most; the last one is that of the solution.",
        ),
    ]),
};

/// Also of a blow.
pub(super) const ROOM_COURSE: TypeDef = TypeDef {
    name: "RoomCourse",
    doc: "The pressure in a closed room over the run.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "What the room is called."),
        req(
            "points",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            "How far the run was, then the pressure above that outside (MPa).",
        ),
    ]),
};

/// The numbers that come out.
pub(super) const VALUES: &[Field] = &[
    req(
        "states",
        Ty::Arr(&Ty::Obj("StateValue")),
        "The states kept, in the order they came.",
    ),
    opt(
        "joints",
        Ty::Arr(&Ty::Arr(&Ty::Obj("JointState"))),
        "What the connections that can part and the bolts carry, for each state. Default: there are none.",
    ),
    opt(
        "curve",
        Ty::Arr(&Ty::Arr(&Ty::Num)),
        "Where the load was found step by step: `path` and `factor` of each step. Default: the states are all.",
    ),
    opt(
        "steps",
        Ty::Arr(&Ty::Str),
        "The names of the steps when the loads went by a table; `factor` of a state and `reached` are then steps done. Default: they did not.",
    ),
    opt(
        "rooms",
        Ty::Arr(&Ty::Obj("RoomCourse")),
        "The pressure in the closed rooms over the `factor` of the states. Default: there are none.",
    ),
    req(
        "reached",
        Ty::Num,
        "The largest factor the loads came to in balance.",
    ),
    opt(
        "ended",
        Ty::Str,
        "Why they came no further, in words. Absent: they went their whole way.",
    ),
    req(
        "yielded",
        Ty::Num,
        "The part of the volume that has yielded at any time.",
    ),
    f(
        "reaction",
        VEC3,
        true,
        "N",
        "At the end: the resultant of the restraints.",
    ),
    f(
        "applied",
        VEC3,
        true,
        "N",
        "At the end: the resultant of the loads.",
    ),
    opt(
        "free",
        Ty::Obj("FreeShape"),
        "The shape before the loads, when `drawn` asks for it. Absent: it does not.",
    ),
];
