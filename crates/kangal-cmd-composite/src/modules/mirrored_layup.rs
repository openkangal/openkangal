// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mirrored Layup in the LAYUP group (docs/design/composites.md, "A mirrored
//! layup"); a part of module `composites`.

use crate::commands::mirrored_layup::MirroredLayup;
use crate::registry::{Cmd, Registrar};
use crate::workbench::WorkbenchId::PartDesign as PD;

const ID: &str = "cmp_layup_mirror";

pub(super) fn register(r: &mut Registrar, group: &'static str) {
    r.command(
        Cmd::new(ID)
            .on(PD)
            .create(|_| Box::new(MirroredLayup::default()))
            .order(1406),
    );
    r.item(group, 20, ID);
    r.help(crate::help::mirrored_layup::ENTRIES);
    r.strings(TEXT);
}

/// `(key, English, Turkish)`; English only for now.
#[rustfmt::skip]
const TEXT: &[(&str, &str, &str)] = &[
    ("cmp_layup_mirror", "Mirrored Layup", ""),
    ("cmp_layup_mirror_title", "Mirrored Layup Definition", ""),
    ("prompt_lmir_layup", "Select the layup in the tree that is mirrored", ""),
    ("prompt_lmir_plane", "Select the plane it is mirrored in", ""),
    ("f_lmir_layup", "Layup", ""),
    ("f_lmir_plane", "Mirror plane", ""),
    ("f_lmir_note", "Note", ""),
    ("err_layup_mirror_none", "Select the layup that is mirrored", ""),
    ("err_layup_mirror_plane", "Select the plane the layup is mirrored in", ""),
    ("err_layup_mirror_first", "This layup is a mirrored one itself, or makes a core: select one with plies of its own", ""),
];
