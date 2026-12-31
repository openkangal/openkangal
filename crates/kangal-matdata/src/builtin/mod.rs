// SPDX-License-Identifier: AGPL-3.0-or-later
//! The built-in library (docs/design/material-data.md).
//!
//! Values are typical ones of the grade; the source of each names the data
//! sheet, report or standard it was read from, or says that it is still to be
//! checked. A value is marked as a standard's only where that standard states
//! it and is named. What is not known well enough is left out: a study then
//! says what is missing. No material has a damping: that of a built part comes
//! from its joints far more than from its metal.
//!
//! Each file writes its materials with [`grade::Grade`]; those of [`steel`]
//! and [`hot_alloys`] follow standards and reports with formulas of their own.
//!
//! A name stays once it is out: parts, templates and libraries find their
//! material by it.

mod alloy_800h;
mod aluminium;
mod cast_iron;
mod copper;
mod cracks;
mod curves;
mod cycled;
mod electric;
mod fasteners;
mod fluids;
mod friction;
mod grade;
mod hot_alloys;
mod light_castings;
mod machine_steel;
mod magnetic;
mod magnets;
mod melts;
mod minerals;
mod optical_glass;
mod plastics;
mod printed;
mod soft_and_layered;
mod stainless;
mod steel;
mod tool_steel;
mod wood;

use crate::material::{same_name, Material};
use crate::slot::Slot;
use crate::value::Quality;
use std::sync::OnceLock;

const TYPICAL: &str =
    "Typical value of the grade from public engineering references, rounded, room temperature; to be checked";
/// How the note of a strength begins: guaranteed by a standard or the maker,
const SMALLEST: &str = "Smallest value";
/// or only to be expected.
const EXPECTED: &str = "Typical value, not guaranteed";
const EXAMPLE: &str = "Order of magnitude, room temperature; to be checked";

/// The built-in materials, in the order of their families.
pub fn materials() -> &'static [Material] {
    static ALL: OnceLock<Vec<Material>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut all = steel::materials();
        all.extend(machine_steel::materials());
        all.extend(stainless::materials());
        all.extend(tool_steel::materials());
        all.extend(fasteners::materials());
        all.extend(cast_iron::materials());
        all.extend(aluminium::materials());
        all.extend(light_castings::materials());
        all.extend(copper::materials());
        all.extend(hot_alloys::materials());
        all.push(alloy_800h::material());
        all.extend(plastics::materials());
        all.extend(printed::materials());
        all.extend(wood::materials());
        all.extend(minerals::materials());
        all.extend(optical_glass::materials());
        all.extend(soft_and_layered::materials());
        all.extend(cycled::materials());
        all.extend(magnetic::materials());
        all.extend(magnets::materials());
        all.extend(fluids::materials());
        cycled::give_curves(&mut all);
        friction::give(&mut all);
        cracks::give(&mut all);
        electric::give(&mut all);
        melts::give(&mut all);
        magnetic::give(&mut all);
        all.iter_mut().for_each(say_which_strength);
        all
    })
}

/// A strength that is not said to be guaranteed is said to be a typical one.
/// Estimated values and examples say so by their quality.
fn say_which_strength(m: &mut Material) {
    for slot in [Slot::Yield, Slot::Tensile, Slot::Compressive] {
        let Some(v) = m.slot(slot).filter(|v| v.quality == Quality::Typical) else {
            continue;
        };
        if v.note.starts_with(SMALLEST) || v.note.starts_with(EXPECTED) {
            continue;
        }
        let note = match v.note.as_str() {
            "" => EXPECTED.to_owned(),
            more => format!("{EXPECTED}. {more}"),
        };
        let v = v.clone().note(&note);
        m.set_slot(slot, Some(v)).expect("the value there was");
    }
}

/// The built-in material of this name.
pub fn find(name: &str) -> Option<Material> {
    materials()
        .iter()
        .find(|m| same_name(&m.name, name))
        .cloned()
}
