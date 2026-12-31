// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a Cable Bundle: its tables with what comes of them.

use super::*;
use kangal_core::cable_bundle::{worked, CableBundle};

pub(super) fn cable_bundle(s: &Session, id: FeatureId, row: &mut Value, x: &CableBundle) {
    let (doc, build) = (&s.cx.doc, &s.cx.build);
    let input = build.input(doc, Some(id));
    let found = worked(doc, build, x, Some(id), input.as_deref()).ok();
    let points = x.points.iter().enumerate().map(|(i, p)| {
        let at = found.as_ref().map_or(p.at, |w| w.points[i].0.to_array());
        let mut out = json!({ "name": p.name, "at": at.map(num) });
        for (key, r) in [("place", &p.place), ("direction", &p.direction)] {
            if let Some(r) = r {
                out[key] = json!(reference_text(s, r));
            }
        }
        out
    });
    row["points"] = points.collect();
    let runs = x.runs.iter().enumerate().map(|(i, r)| {
        let mut out = json!({ "from": r.from, "to": r.to });
        if let Some(w) = found.as_ref().map(|w| &w.runs[i]) {
            out["length"] = num(w.length);
            out["diameter"] = num(w.diameter);
            // A straight run has none.
            if w.least.0 < 1e6 {
                out["least_radius"] = num(w.least.0);
            }
        }
        out
    });
    row["runs"] = runs.collect();
    let wires = x.wires.iter().enumerate().map(|(i, w)| {
        let mut out = json!({ "name": w.name, "from": w.from, "to": w.to });
        if let Some(f) = found.as_ref().map(|f| &f.wires[i]) {
            out["cut_to"] = match f.way {
                Some(_) => num(f.cut),
                None => Value::Null,
            };
        }
        out
    });
    row["wires"] = wires.collect();
    if let Some(tape) = found.as_ref().and_then(|w| w.tape()) {
        row["tape_length"] = num(tape);
    }
    if let Some((mass, at)) = found.and_then(|w| w.mass) {
        row["wire_mass_kg"] = num(mass);
        row["wire_centre"] = json!(at.to_array().map(num));
    }
}
