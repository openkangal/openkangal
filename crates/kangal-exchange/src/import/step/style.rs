// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP colours (AP214 presentation): which faces and solids a file paints.
//!
//! A `STYLED_ITEM` (or `OVER_RIDING_STYLED_ITEM`) names its styles and the
//! item it paints. The styles lead, through presentation style assignments,
//! surface style usages, side styles and fill areas, to a `COLOUR_RGB`
//! (0..1 per channel) or a `DRAUGHTING_PRE_DEFINED_COLOUR` ('red', ...).
//! Only the fill (surface) colour is read: a curve style paints edges,
//! which a part does not colour. The walk is by reference, so the exact
//! chain of styling entities each exporter writes does not matter.

use super::parse::{Graph, Param};
use std::collections::{HashMap, HashSet};

/// Entities that style curves, points or text, not surfaces: not walked.
const NOT_FILL: &[&str] = &["CURVE_STYLE", "POINT_STYLE", "TEXT_STYLE", "SYMBOL_STYLE"];

/// Each painted item (a face, a solid) to its fill colour, red, green, blue
/// 0-255. An over-riding style wins over a plain one on the same item.
pub fn colours(g: &Graph) -> HashMap<u64, [u8; 3]> {
    let mut out = HashMap::new();
    for name in ["STYLED_ITEM", "OVER_RIDING_STYLED_ITEM"] {
        for id in g.all(name) {
            let Some(r) = g.get(id).and_then(|e| e.record(name)) else {
                continue;
            };
            let Some(item) = r.params.get(2).and_then(Param::as_ref_id) else {
                continue;
            };
            let Some(styles) = r.params.get(1) else {
                continue;
            };
            if let Some(c) = colour_below(g, styles, 0, &mut HashSet::new()) {
                if name == "OVER_RIDING_STYLED_ITEM" || !out.contains_key(&item) {
                    out.insert(item, c);
                }
            }
        }
    }
    out
}

/// The first fill colour reached from `p`; what was `seen` on the way holds
/// none and is not walked again.
fn colour_below(g: &Graph, p: &Param, depth: usize, seen: &mut HashSet<u64>) -> Option<[u8; 3]> {
    if depth > 12 {
        return None;
    }
    match p {
        Param::List(items) => items
            .iter()
            .find_map(|q| colour_below(g, q, depth + 1, seen)),
        Param::Ref(id) => {
            if !seen.insert(*id) {
                return None;
            }
            let e = g.get(*id)?;
            if NOT_FILL.iter().any(|n| e.is(n)) {
                return None;
            }
            if let Some(r) = e.record("COLOUR_RGB") {
                let ch = |k: usize| {
                    let v = r.params.get(k)?.as_f64()?;
                    Some((v.clamp(0.0, 1.0) * 255.0).round() as u8)
                };
                return Some([ch(1)?, ch(2)?, ch(3)?]);
            }
            if let Some(r) = e.record("DRAUGHTING_PRE_DEFINED_COLOUR") {
                return named(r.params.first()?.as_str()?);
            }
            e.records
                .iter()
                .flat_map(|r| r.params.iter())
                .find_map(|q| colour_below(g, q, depth + 1, seen))
        }
        Param::Typed(_, ps) => ps.iter().find_map(|q| colour_below(g, q, depth + 1, seen)),
        _ => None,
    }
}

/// The pre-defined colours of ISO 10303-46.
fn named(name: &str) -> Option<[u8; 3]> {
    Some(match name.trim().to_ascii_lowercase().as_str() {
        "black" => [0, 0, 0],
        "red" => [255, 0, 0],
        "green" => [0, 255, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "magenta" => [255, 0, 255],
        "cyan" => [0, 255, 255],
        "white" => [255, 255, 255],
        _ => return None,
    })
}
