// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places on a canvas as files and agents give them. A canvas counts in
//! `f32`: far out two neighbouring numbers are more than a box apart, and a
//! number too large for it is infinite. What moves boxes until none covers
//! another would never end there, so a place holds only within [`REACH`].

use crate::graph::NodeId;
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

/// How far from the middle something can stand on a canvas, either way.
/// Steps of a sixteenth still count there.
pub const REACH: f64 = 1.0e6;

/// Why an edit that puts something farther out is refused.
pub const OFF_CANVAS: &str =
    "the place is off the canvas: both numbers must lie between -1000000 and 1000000";

/// Is `at` a place on a canvas? No for what is no number.
pub fn is_on_canvas(at: [f64; 2]) -> bool {
    at.iter().all(|v| v.abs() <= REACH)
}

/// The place nearest to `at` within `reach` either way; 0 for what is no
/// number.
pub fn nearest(at: [f32; 2], reach: f32) -> [f32; 2] {
    at.map(|v| {
        if v.is_nan() {
            0.0
        } else {
            v.clamp(-reach, reach)
        }
    })
}

/// A place as a file gives it. An infinite number was written as nothing.
type Read = [Option<f64>; 2];

/// Reads the places of nodes. One off the canvas is left out: the node is
/// then placed by its wires, as one without a place.
pub fn read_places<'de, D: Deserializer<'de>>(
    from: D,
) -> Result<BTreeMap<NodeId, [f32; 2]>, D::Error> {
    let all = BTreeMap::<NodeId, Read>::deserialize(from)?;
    let on_canvas = |(id, at): (NodeId, Read)| {
        let at = [at[0]?, at[1]?];
        is_on_canvas(at).then_some((id, at.map(|v| v as f32)))
    };
    Ok(all.into_iter().filter_map(on_canvas).collect())
}

/// Reads the place of one thing. One off the canvas counts as none: it is
/// then placed by its wires.
pub fn read_place<'de, D: Deserializer<'de>>(from: D) -> Result<Option<[f64; 2]>, D::Error> {
    let read = Option::<Read>::deserialize(from)?;
    let at = read.and_then(|at| Some([at[0]?, at[1]?]));
    Ok(at.filter(|at| is_on_canvas(*at)))
}

/// Reads a place that has to be there: the nearest one on the canvas.
pub fn read_nearest<'de, D: Deserializer<'de>>(from: D) -> Result<[f32; 2], D::Error> {
    let at = Read::deserialize(from)?;
    Ok(nearest(at.map(|v| v.unwrap_or(0.0) as f32), REACH as f32))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graph::Layout;

    #[test]
    fn a_layout_with_places_off_the_canvas_is_read_without_them() {
        let text = r#"{
            "positions": {"1": [10, -20.5], "2": [1e9, 0], "3": [0, 1e300],
                          "4": [null, 0], "5": [1000000, -1000000]},
            "notes": [{"text": "far", "at": [1e300, null]}, {"text": "near", "at": [3, 4]}]
        }"#;
        let read: Layout = serde_json::from_str(text).unwrap();
        let places: Vec<_> = read.positions.iter().map(|(id, at)| (id.0, *at)).collect();
        assert_eq!(places, [(1, [10.0, -20.5]), (5, [1.0e6, -1.0e6])]);
        assert_eq!(read.notes[0].at, [1.0e6, 0.0]);
        assert_eq!(read.notes[1].at, [3.0, 4.0]);
        assert!(!read.is_off_canvas());
        // Written and read again it is the same.
        let text = serde_json::to_string(&read).unwrap();
        assert_eq!(serde_json::from_str::<Layout>(&text).unwrap(), read);
    }

    #[test]
    fn what_is_no_number_is_on_no_canvas() {
        assert!(is_on_canvas([0.0, -REACH]));
        for v in [f64::NAN, f64::INFINITY, 1.1 * REACH] {
            assert!(!is_on_canvas([0.0, v]) && !is_on_canvas([-v, 0.0]));
        }
        let at = nearest([f32::NAN, f32::NEG_INFINITY], 5.0);
        assert_eq!(at, [0.0, -5.0]);
    }
}
