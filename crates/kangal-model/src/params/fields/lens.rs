// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of a Lens Row (docs/design/optics.md, "Lens Row"): the
//! numbers of every surface, `Surface.<n>\Radius`, and the margin. A piece
//! that belongs to another lens has none of its own.

use super::{d, FieldDesc, Slot};
use crate::lens::Lens;
use crate::params::ParamKind::{self, Length, Real};

const TABLE: &str = "f_lens_rows";

pub(super) fn rows(x: &mut Lens) -> Vec<(FieldDesc, Slot<'_>)> {
    match x.of {
        Some(_) => Vec::new(),
        None => vec![(
            d("Margin", Length, "f_lens_margin"),
            Slot::Real(&mut x.margin),
        )],
    }
}

pub(super) fn surfaces(x: &mut Lens) -> Vec<(String, ParamKind, &'static str, Slot<'_>)> {
    if x.of.is_some() {
        return Vec::new();
    }
    let rows = x.row.rows.iter_mut().enumerate();
    rows.flat_map(|(k, r)| {
        let own = [
            ("Radius", Length, &mut r.radius),
            ("Distance", Length, &mut r.distance),
            ("Diameter", Length, &mut r.diameter),
            ("Conic", Real, &mut r.conic),
        ];
        own.map(|(name, kind, v)| {
            let path = format!("Surface.{}\\{name}", k + 1);
            (path, kind, TABLE, Slot::Real(v))
        })
    })
    .collect()
}
