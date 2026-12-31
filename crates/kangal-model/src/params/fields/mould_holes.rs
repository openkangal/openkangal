// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameters of Mould Holes (docs/design/mould-details.md): the dimensions of
//! what it makes.

use super::{d, FieldDesc, Slot};
use crate::mould_holes::{HolesFor, MouldHoles};
use crate::params::ParamKind::Length;

pub(super) fn rows(x: &mut MouldHoles) -> Vec<(FieldDesc, Slot<'_>)> {
    let r = Slot::Real;
    if x.makes == HolesFor::PinBodies {
        return vec![
            (d("Behind", Length, "f_mh_behind"), r(&mut x.behind)),
            (
                d("FootDiameter", Length, "f_mh_foot_diameter"),
                r(&mut x.foot_diameter),
            ),
            (
                d("FootHeight", Length, "f_mh_foot_height"),
                r(&mut x.foot_height),
            ),
        ];
    }
    let mut rows = vec![
        (d("Diameter", Length, "f_mh_diameter"), r(&mut x.diameter)),
        (d("Apart", Length, "f_mh_apart"), r(&mut x.apart)),
    ];
    if x.makes == HolesFor::Water {
        rows.push((d("Wall", Length, "f_mh_wall"), r(&mut x.wall)));
        return rows;
    }
    rows.extend([
        (d("Play", Length, "f_mh_play"), r(&mut x.play)),
        (d("Guided", Length, "f_mh_guided"), r(&mut x.guided)),
        (d("Relief", Length, "f_mh_relief"), r(&mut x.relief)),
    ]);
    rows
}
