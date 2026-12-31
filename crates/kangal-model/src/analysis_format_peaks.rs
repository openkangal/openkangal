// SPDX-License-Identifier: AGPL-3.0-or-later
//! The highest stresses of a solution in the description of the
//! `.kanalysis` file (docs/design/solution-quality.md, "False peaks").

use crate::format::{f, fields, opt, req, unit, value, Shape, Ty, TypeDef};

const VEC3: Ty = Ty::Arr(&Ty::Num);
const BODY: &str = "The id of the analysed body. Absent: the only solid.";

pub(super) const PEAKS: TypeDef = TypeDef {
    name: "StressPeaks",
    doc: "The highest von Mises stresses of a solution. A false peak belongs to the model and not to the part: it grows with every finer mesh.",
    shape: Shape::Object(&[
        req("highest", Ty::Arr(&Ty::Obj("HighPlace")), "The highest places over all bodies, the highest first."),
        req("away", Ty::Arr(&Ty::Obj("AwayValue")), "The largest stress away from false peaks, for each body that has such a place."),
    ]),
};

pub(super) const PLACE: TypeDef = TypeDef {
    name: "HighPlace",
    doc: "A place of a high stress.",
    shape: Shape::Object(&[
        f(
            "von_mises",
            Ty::Num,
            true,
            "MPa",
            "The largest of all steps.",
        ),
        f("at", VEC3, true, "mm", "Where, on the part as designed."),
        req("step", Ty::Uint, "The step it is of, from 0."),
        opt("body", Ty::Uint, BODY),
        opt(
            "false_by",
            Ty::Obj("FalseBy"),
            "Why it may be false. Absent: nothing says so.",
        ),
        opt(
            "trial",
            Ty::Obj("PeakTrial"),
            "What finer meshes made of it. Absent: not tried.",
        ),
    ]),
};

pub(super) const FALSE_BY: TypeDef = TypeDef {
    name: "FalseBy",
    doc: "What lies where a stress may have no limit.",
    shape: Shape::Choice(&[
        value(
            "InnerCorner",
            Ty::Num,
            "A sharp inner corner: the angle of its material, degrees.",
        ),
        unit("SupportBorder", "The border of a support."),
    ]),
};

pub(super) const TRIAL: TypeDef = TypeDef {
    name: "PeakTrial",
    doc: "A place computed again on meshes made finer only there.",
    shape: Shape::Object(&[
        req(
            "meshes",
            Ty::Arr(&Ty::Arr(&Ty::Num)),
            "For each mesh the size of the elements there in mm and the stress in MPa, `[mm, MPa]`, coarse to fine.",
        ),
        req("found", Ty::Obj("Tried"), "What they say."),
    ]),
};

pub(super) const TRIED: TypeDef = TypeDef {
    name: "Tried",
    doc: "What a stress does on finer meshes.",
    shape: Shape::Choice(&[
        fields(
            "Settled",
            &[
                f("value", Ty::Num, true, "MPa", "What it goes to."),
                f("band", Ty::Num, true, "MPa", "Give or take so much."),
            ],
            "It is real.",
        ),
        unit("Changing", "It still changes with the mesh."),
        unit("Endless", "It grows with every finer mesh."),
        unit("Unknown", "The meshes were too alike to tell."),
    ]),
};

pub(super) const AWAY: TypeDef = TypeDef {
    name: "AwayValue",
    doc: "The largest von Mises stress of a body away from false peaks.",
    shape: Shape::Object(&[
        opt("body", Ty::Uint, BODY),
        f(
            "von_mises",
            Ty::Num,
            true,
            "MPa",
            "The largest of all steps.",
        ),
        f("at", VEC3, true, "mm", "Where, on the part as designed."),
        f(
            "left_out",
            Ty::Num,
            true,
            "mm",
            "So far around the false peaks nothing was looked at; 0: there is none.",
        ),
        req(
            "settled",
            Ty::Bool,
            "False: the value still falls when more is left out.",
        ),
    ]),
};
