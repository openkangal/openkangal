// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a Frame: its bars with their ends, their bodies and the list
//! for the saw. Its sizes are among the feature's parameters.

use super::*;
use kangal_core::frame::{saw, Frame, Profile};

pub(super) fn frame(s: &Session, id: FeatureId, row: &mut Value, x: &Frame) {
    let doc = &s.cx.doc;
    row["profile"] = match &x.section.profile {
        Profile::Library(choice) => json!(format!("{} {}", choice.family, choice.size)),
        Profile::Drawn(sketch) => json!(feature_name(s, *sketch)),
    };
    row["at"] = json!(format!("{:?}", x.section.at));
    row["two_bars"] = json!(format!("{:?}", x.two));
    row["more_bars"] = json!(format!("{:?}", x.more));
    row["lines"] = json!((x.lines.iter())
        .map(|l| json!({"line": l.id, "of": reference_text(s, &l.of)}))
        .collect::<Vec<_>>());
    row["pieces"] = json!(doc.pieces_of(id).iter().map(|p| p.0).collect::<Vec<_>>());
    let build = &s.cx.build;
    let body_of = |f: FeatureId| build.body(build.home(f));
    let Ok(made) = kangal_core::frame::every(doc, build, x, Some(id), None, &body_of) else {
        return;
    };
    let point = v3;
    row["bars"] = json!((made.layout.bars.iter())
        .map(|b| json!({
            "bar": b.key,
            "from": point(b.ends[0]),
            "to": point(b.ends[1]),
        }))
        .collect::<Vec<_>>());
    if let Ok((bars, plates)) = saw::list(x, &made) {
        row["saw_list"] = json!((bars.iter())
            .map(|r| json!({
                "bars": r.bars,
                "profile": r.profile,
                "length": num(r.length),
            }))
            .collect::<Vec<_>>());
        row["plates"] = json!((plates.iter())
            .map(|r| json!({"plates": r.plates, "size": r.size.map(num)}))
            .collect::<Vec<_>>());
    }
}
