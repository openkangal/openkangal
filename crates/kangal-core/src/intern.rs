// SPDX-License-Identifier: AGPL-3.0-or-later
//! Texts and lists that live as long as the program, each kept once
//! (`kangal_base::intern`), and the families of the toolbars a user makes.

use crate::workbench::Family;
pub use kangal_base::intern::*;
use std::sync::Mutex;

static FAMILIES: Mutex<Vec<&'static [Family]>> = Mutex::new(Vec::new());

/// The kept copy of a list of families.
pub fn families(items: Vec<Family>) -> &'static [Family] {
    slice(&FAMILIES, items)
}
