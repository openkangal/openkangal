// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a Pipe Run and a Hose: what they come to.

use super::*;
use kangal_core::hose::{self, Hose};
use kangal_core::pipe_run::{self, PipeRun};

pub(super) fn pipe_run(s: &Session, id: FeatureId, row: &mut Value, x: &PipeRun) {
    let (doc, build) = (&s.cx.doc, &s.cx.build);
    let input = build.input(doc, Some(id));
    row["size"] = json!(x.row().map(|r| &r.name));
    let points = x.points.iter().map(|p| match &p.place {
        Some(r) => json!({ "at": p.at.map(num), "place": reference_text(s, r) }),
        None => json!({ "at": p.at.map(num) }),
    });
    row["points"] = points.collect();
    let Ok(w) = pipe_run::worked(doc, build, x, Some(id), input.as_deref()) else {
        return;
    };
    let pieces = w.walked.pieces.iter().map(|p| {
        json!({ "length": num(p.length), "bends": p.bends, "cut": p.cut.iter().map(|l| num(*l)).collect::<Vec<_>>() })
    });
    row["pieces"] = pieces.collect();
    let c = &w.walked.counts;
    row["counts"] = json!({
        "elbows": c.elbows,
        "flanges": c.flanges,
        "gaskets": c.gaskets,
        "bolt_sets": c.bolt_sets,
        "welds": c.welds,
    });
    row["middle_length"] = num(w.walked.middle);
    row["section"] = json!(w.size.word().to_lowercase());
    if x.holders > 0.0 {
        let places = w.held.holders.iter();
        row["holders"] = places
            .map(|h| json!(w.at(h.spot).to_array().map(num)))
            .collect();
    }
    if !w.findings.is_empty() {
        let found = w
            .findings
            .iter()
            .map(|f| json!({ "key": f.key, "what": f.what }));
        row["findings"] = found.collect();
    }
}

pub(super) fn hose(s: &Session, id: FeatureId, row: &mut Value, x: &Hose) {
    let (doc, build) = (&s.cx.doc, &s.cx.build);
    let input = build.input(doc, Some(id));
    row["length"] = num(x.length);
    row["shown"] = json!(x.shown);
    let Ok(w) = hose::worked(doc, build, x, Some(id), input.as_deref()) else {
        return;
    };
    let places = w.laid.iter().map(|l| {
        let mut out = json!({
            "coupling": l.ends[1].to_array().map(num),
            "distance_over_length": num(l.tight),
        });
        // A straight hose has none.
        if l.least.0 < 1e6 {
            out["least_radius"] = num(l.least.0);
        }
        if let Some(t) = l.twisted {
            out["twisted_deg"] = num(t.to_degrees());
        }
        out
    });
    row["places"] = places.collect();
}
