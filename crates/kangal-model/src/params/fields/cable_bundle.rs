// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameters of a Cable Bundle: its values beside the tables of its points,
//! runs and wires.

use super::{d, FieldDesc, Slot};
use crate::cable_bundle::CableBundle;
use crate::params::ParamKind::{Length, Real};

pub(super) fn rows(x: &mut CableBundle) -> Vec<(FieldDesc, Slot<'_>)> {
    let r = Slot::Real;
    let mut rows = vec![
        (d("Packing", Real, "f_cable_packing"), r(&mut x.packing)),
        (d("LeastBend", Real, "f_cable_bend"), r(&mut x.least_bend)),
        (
            d("Allowance", Length, "f_cable_allowance"),
            r(&mut x.allowance),
        ),
        (d("Step", Length, "f_cable_step"), r(&mut x.step)),
        (
            d("Stiffness", Real, "f_cable_stiffness"),
            r(&mut x.stiffness),
        ),
        (
            d("BoardRadius", Length, "f_cable_flat_radius"),
            r(&mut x.board_radius),
        ),
    ];
    if let Some(t) = &mut x.tape {
        rows.push((d("TapeWidth", Length, "f_cable_tape"), r(&mut t.width)));
        let thickness = d("TapeThickness", Length, "f_cable_tape_thickness");
        rows.push((thickness, r(&mut t.thickness)));
        let overlap = d("TapeOverlap", Real, "f_cable_tape_overlap");
        rows.push((overlap, r(&mut t.overlap)));
    }
    rows
}
