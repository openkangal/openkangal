// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reaction scheme of a flame in the file.

use crate::format::{opt, req, Shape, Ty, TypeDef};

pub(super) const HELD_SCHEME: TypeDef = TypeDef {
    name: "HeldScheme",
    doc: "The steps a gas burns by, as the text of the file they were read from: the sections ELEMENTS, SPECIES, THERMO and REACTIONS in the usual columns. A reader MUST NOT compute with a scheme it does not understand wholly.",
    shape: Shape::Object(&[
        req("name", Ty::Str, "What it is called, such as the name of its file."),
        req("text", Ty::Str, "The text; both together are 8 MiB at most."),
        opt("heats", Ty::Str, "The text of a second file with the heats of its gases (THERMO). Default: none, the first one has them."),
    ]),
};
