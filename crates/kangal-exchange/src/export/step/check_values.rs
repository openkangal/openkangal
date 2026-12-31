// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volume, area and centre of the solids of a part, written beside them: a
//! program that reads the file can tell whether it has the same solid
//! (docs/design/step-export.md, "Check values").

use super::text::{real, triple, Writer};
use super::Body;
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::measure::solid_properties;

/// Adds the check values of the solids of `bodies` to the product of `pds`.
/// Nothing for a part without solids or with one that cannot be measured;
/// skins and curves are not counted.
pub(super) fn write(w: &mut Writer, bodies: &[Body], pds: u64, context: u64, mm: u64) {
    let solid = |b: &&Body| b.mesh.is_none() && b.solid.kind() == Some(BodyKind::Solid);
    let of: Option<Vec<_>> = (bodies.iter().filter(solid))
        .map(|b| solid_properties(&b.solid))
        .collect();
    let Some(of) = of.filter(|of| !of.is_empty()) else {
        return;
    };
    let volume: f64 = of.iter().map(|p| p.volume).sum();
    let area: f64 = of.iter().map(|p| p.area).sum();
    if volume <= 0.0 {
        return;
    }
    let centre = of.iter().map(|p| p.centroid * p.volume).sum::<DVec3>() / volume;
    let unit = |w: &mut Writer, power: &str| {
        let element = w.add(format!("DERIVED_UNIT_ELEMENT(#{mm},{power})"));
        w.add(format!("DERIVED_UNIT((#{element}))"))
    };
    let (cubic, square) = (unit(w, "3."), unit(w, "2."));
    let items = [
        (
            "volume",
            format!(
                "MEASURE_REPRESENTATION_ITEM('volume measure',VOLUME_MEASURE({}),#{cubic})",
                real(volume)
            ),
        ),
        (
            "surface area",
            format!(
                "MEASURE_REPRESENTATION_ITEM('surface area measure',AREA_MEASURE({}),#{square})",
                real(area)
            ),
        ),
        (
            "centroid",
            format!("CARTESIAN_POINT('centre point',{})", triple(centre)),
        ),
    ];
    for (name, item) in items {
        let property = w.add(format!(
            "PROPERTY_DEFINITION('geometric validation property','{name}',#{pds})"
        ));
        let item = w.add(item);
        let rep = w.add(format!("REPRESENTATION('{name}',(#{item}),#{context})"));
        w.add(format!(
            "PROPERTY_DEFINITION_REPRESENTATION(#{property},#{rep})"
        ));
    }
}
