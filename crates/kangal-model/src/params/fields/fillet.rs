// SPDX-License-Identifier: AGPL-3.0-or-later
//! The parameters of an Edge Fillet and a Face-Face Fillet: its radius, and the values of the
//! options that are chosen (docs/design/fillet-options.md §2).

use super::{d, FieldDesc, Slot};
use crate::doc::{
    CornerKind, EdgeFillet, FaceFillet, FaceFilletSize, FilletSection, FilletSize, OWN_SIZE_ROWS,
    SETBACK_ROWS,
};
use crate::params::ParamKind::{self, Length, Real};

pub(super) fn edge_fillet(f: &mut EdgeFillet) -> Vec<(FieldDesc, Slot<'_>)> {
    let o = &mut f.options;
    let mut rows = vec![(
        d("Radius", Length, "f_fillet_radius"),
        Slot::Real(&mut f.radius),
    )];
    if o.size == FilletSize::Width {
        rows.push((
            d("Width", Length, "f_fillet_width"),
            Slot::Real(&mut o.width),
        ));
    }
    if o.hollow > 0.0 {
        rows.push((
            d("HollowRadius", Length, "f_fillet_hollow"),
            Slot::Real(&mut o.hollow),
        ));
    }
    rows.extend(section(o.section, &mut o.conic, &mut o.tension));
    if o.corners.kind != CornerKind::Automatic || o.corners.setback > 0.0 {
        let setback = &mut o.corners.setback;
        rows.push((
            d("Setback", Length, "f_fillet_setback"),
            Slot::Real(setback),
        ));
    }
    rows
}

/// The sizes and setbacks of single edges: `EdgeSize.<n>` and
/// `EdgeSetback.<n>`, in the order the edges were picked.
pub(super) fn own_values(f: &mut EdgeFillet) -> Vec<(String, ParamKind, &'static str, Slot<'_>)> {
    let o = &mut f.options;
    let sizes = o.own.iter_mut().map(|x| &mut x.size);
    let setbacks = o.corners.own.iter_mut().map(|x| &mut x.length);
    let rows = |name: &'static str, keys: &'static [&'static str]| {
        let keys = keys.iter().enumerate();
        keys.map(move |(i, &key)| (format!("{name}.{}", i + 1), key))
    };
    sizes
        .zip(rows("EdgeSize", OWN_SIZE_ROWS))
        .chain(setbacks.zip(rows("EdgeSetback", SETBACK_ROWS)))
        .map(|(value, (path, key))| (path, Length, key, Slot::Real(value)))
        .collect()
}

pub(super) fn face_fillet(f: &mut FaceFillet) -> Vec<(FieldDesc, Slot<'_>)> {
    let radius = (
        d("Radius", Length, "f_fillet_radius"),
        Slot::Real(&mut f.radius),
    );
    let end = (
        d("EndRadius", Length, "f_face_fillet_end_radius"),
        Slot::Real(&mut f.end_radius),
    );
    let radii = match f.size {
        FaceFilletSize::TwoRadii => vec![radius, end],
        // Kept beside a hold curve, for when the size is a radius again.
        FaceFilletSize::Radius | FaceFilletSize::HoldCurve => vec![radius],
    };
    let shape = section(f.section, &mut f.conic, &mut f.tension);
    radii.into_iter().chain(shape).collect()
}

/// The value the section's shape takes.
fn section<'a>(
    section: FilletSection,
    conic: &'a mut f64,
    tension: &'a mut f64,
) -> Option<(FieldDesc, Slot<'a>)> {
    match section {
        FilletSection::Circular => None,
        FilletSection::Conic => Some((
            d("ConicParameter", Real, "f_fillet_conic"),
            Slot::Real(conic),
        )),
        FilletSection::Curvature => {
            Some((d("Tension", Real, "f_fillet_tension"), Slot::Real(tension)))
        }
    }
}
