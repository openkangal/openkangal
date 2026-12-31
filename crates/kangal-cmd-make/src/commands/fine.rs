// SPDX-License-Identifier: AGPL-3.0-or-later
//! Threads and close holes of a body: the shape does not show them, but they
//! take their time (docs/design/cost.md, "Threads and fits").

use crate::command::Cx;
use crate::doc::{FeatureId, FeatureKind};
use crate::naming::FaceName;
use kangal_make::cost::Fine;
use kangal_make::{Limit, Shop};
use std::collections::BTreeSet;

/// The holes of `body` that have a thread and those with a closer tolerance
/// than `shop` drills, copies by patterns and mirrors included.
pub fn fine(cx: &Cx, body: FeatureId, shop: &Shop) -> Fine {
    let mut out = Fine::default();
    let members = cx.doc.members(body);
    let Some(shape) = cx.build.body(body) else {
        return out;
    };
    // How often a feature is there: itself, and each of its copies.
    let made = |id: FeatureId| {
        let copy = |n: &FaceName| match n.instance {
            Some(i) if i.of == id => Some((n.feature, i.number)),
            None if n.feature == id => Some((id, 0)),
            _ => None,
        };
        shape
            .faces
            .iter()
            .filter_map(copy)
            .collect::<BTreeSet<_>>()
            .len()
    };
    let width = shop.get(Limit::FitWidth);
    for id in members {
        let Some(feature) = cx.doc.feature(id).filter(|f| !f.deactivated) else {
            continue;
        };
        match &feature.kind {
            FeatureKind::Hole(h) => {
                if h.thread.threaded {
                    out.threads += made(id);
                } else if let Some(t) = &h.tolerance {
                    let band = t.deviations(h.diameter).map(|(up, low)| up - low);
                    if band.is_ok_and(|b| b < width) {
                        out.fits += made(id);
                    }
                }
            }
            FeatureKind::ThreadTap(_) if cx.build.thread(id).is_some() => {
                let own = cx.build.threads.iter().filter(|t| t.0 == id).count();
                out.threads += own + cx.build.copies_of_thread(id).count();
            }
            _ => {}
        }
    }
    out
}
