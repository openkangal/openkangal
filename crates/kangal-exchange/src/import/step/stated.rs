// SPDX-License-Identifier: AGPL-3.0-or-later
//! The volume, area and centre a STEP file states of a part, held against
//! those of the solids read from it (docs/design/step-export.md, "Check
//! values").

use super::parse::{Graph, Param};
use super::{ref_at, Part, Units};
use glam::DVec3;
use kangal_kernel::extents::extents;
use kangal_kernel::measure::solid_properties;

/// The name of the properties that hold check values.
const PROPERTY: &str = "geometric validation property";
/// How much of an area may be off: ripples within the accuracy have no
/// bound of their own.
const AREA: f64 = 1e-3;

/// What the file states, in mm.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Stated {
    volume: Option<f64>,
    area: Option<f64>,
    centre: Option<DVec3>,
}

/// What the file states of product definition `pd`.
fn stated(g: &Graph, pd: u64, length: f64) -> Stated {
    let mut out = Stated::default();
    let of_part =
        |shape: u64| shape == pd || ref_at(g, shape, "PRODUCT_DEFINITION_SHAPE", 2) == Some(pd);
    for link in g.all("PROPERTY_DEFINITION_REPRESENTATION") {
        let at = |place| ref_at(g, link, "PROPERTY_DEFINITION_REPRESENTATION", place);
        let (Some(property), Some(rep)) = (at(0), at(1)) else {
            continue;
        };
        let record = g
            .get(property)
            .and_then(|e| e.record("PROPERTY_DEFINITION"));
        let named = record.and_then(|r| r.params.first()?.as_str());
        let ours = named.is_some_and(|n| n.trim().eq_ignore_ascii_case(PROPERTY));
        let about = ref_at(g, property, "PROPERTY_DEFINITION", 2);
        if !ours || !about.is_some_and(of_part) {
            continue;
        }
        let record = g.get(rep).and_then(|e| e.record("REPRESENTATION"));
        let items = record.and_then(|r| r.params.get(1)?.as_list());
        for item in items
            .unwrap_or_default()
            .iter()
            .filter_map(Param::as_ref_id)
        {
            item_of(g, item, length, &mut out);
        }
    }
    out
}

fn item_of(g: &Graph, id: u64, length: f64, out: &mut Stated) {
    let Some(entity) = g.get(id) else {
        return;
    };
    if let Some(point) = entity.record("CARTESIAN_POINT") {
        let numbers = point.params.get(1).and_then(Param::as_list);
        let numbers: Vec<f64> = numbers
            .unwrap_or_default()
            .iter()
            .filter_map(Param::as_f64)
            .collect();
        if let [x, y, z] = numbers[..] {
            out.centre = Some(DVec3::new(x, y, z) * length);
        }
    }
    let Some(measure) = entity.record("MEASURE_REPRESENTATION_ITEM") else {
        return;
    };
    let name = measure.params.first().and_then(Param::as_str);
    let value = measure.params.get(1).and_then(Param::as_f64);
    match name.map(str::trim) {
        Some("volume measure") => out.volume = value.map(|v| v * length.powi(3)),
        Some("surface area measure") => out.area = value.map(|v| v * length.powi(2)),
        _ => {}
    }
}

/// How the solids of `part` differ from what the file states of them; `None`
/// when they agree or nothing is stated.
pub(super) fn difference(g: &Graph, pd: u64, part: &Part, units: &Units) -> Option<String> {
    let stated = stated(g, pd, units.length);
    if stated == Stated::default() {
        return None;
    }
    let of: Vec<_> = (part.bodies())
        .map(|(_, solid, _)| solid_properties(solid))
        .collect::<Option<_>>()?;
    let volume: f64 = of.iter().map(|p| p.volume).sum();
    let area: f64 = of.iter().map(|p| p.area).sum();
    if volume <= 0.0 {
        return None;
    }
    let centre = of.iter().map(|p| p.centroid * p.volume).sum::<DVec3>() / volume;
    let far = (part.bodies())
        .filter_map(|(_, solid, _)| extents(solid))
        .flat_map(|e| <[DVec3; 2]>::from(e.corners()))
        .map(|p| p.distance(centre))
        .fold(0.0, f64::max);
    // Faces within the accuracy of the true ones change no more than this.
    let shell = area * units.uncertainty;
    let mut off = Vec::new();
    if let Some(v) = stated.volume {
        if (v - volume).abs() > shell + 1e-9 * volume {
            off.push(format!("volume {volume:.6} mm3 in place of {v:.6}"));
        }
    }
    if let Some(a) = stated.area {
        if (a - area).abs() > AREA * area {
            off.push(format!("area {area:.6} mm2 in place of {a:.6}"));
        }
    }
    if let Some(c) = stated.centre {
        let by = c.distance(centre);
        if by > shell * far / volume + 1e-6 {
            off.push(format!("its middle {by:.6} mm off"));
        }
    }
    (!off.is_empty()).then(|| {
        let all = off.join(", ");
        format!("{}: not as the file states it: {all}", part.name)
    })
}
