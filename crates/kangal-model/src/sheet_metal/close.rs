// SPDX-License-Identifier: AGPL-3.0-or-later
//! Close Corner in the core (docs/design/sheetmetal-walls.md): which corners a
//! feature means. Its walls keep their names.

use super::{edge_segment, find_edge, kernel_failure, sheet_of, Sheet, SmClose, SmCloseForm};
use crate::body::Failure;
use crate::doc::FeatureId;
use kangal_kernel::sheet::{self as ks, Closing};

pub(super) fn close(before: &Sheet, id: FeatureId, x: &SmClose) -> Result<Sheet, Failure> {
    let all = ks::open_corners(&before.part);
    let mut held = Vec::new();
    for meet in &x.ends {
        let end = edge_segment(&before.body, meet)
            .ok()
            .and_then(|(a, b)| find_edge(&before.part, a, b));
        let pair = end.and_then(|e| Some([e, ks::corner_partner(&before.part, e)?]));
        match pair {
            Some(pair) => held.push(pair),
            // An exception that is gone excepts nothing.
            None if x.all => {}
            None => return Err("err_sm_close_lost".into()),
        }
    }
    let same = |a: &[ks::EdgeRef; 2], b: &[ks::EdgeRef; 2]| b.contains(&a[0]) && b.contains(&a[1]);
    let mut pairs = match x.all {
        true => all,
        false => held.clone(),
    };
    if x.all {
        pairs.retain(|p| !held.iter().any(|h| same(p, h)));
    }
    for (i, p) in pairs.iter().enumerate() {
        if pairs[..i].iter().any(|q| same(p, q)) {
            return Err("err_sm_close_twice".into());
        }
    }
    if pairs.is_empty() {
        return Err(match !x.all && x.ends.is_empty() {
            true => "err_sm_close_none".into(),
            false => "err_sm_close_no_corner".into(),
        });
    }
    let how = match x.form {
        SmCloseForm::Edges => Closing::EdgeToEdge,
        SmCloseForm::Over => Closing::Over(x.cover),
    };
    let mut part = before.part.clone();
    for [a, b] in pairs {
        let pair = match x.swap {
            true => [b, a],
            false => [a, b],
        };
        part = ks::close_corner(&part, pair, how, x.gap).map_err(kernel_failure)?;
    }
    let solid = part.solid().map_err(kernel_failure)?;
    Ok(sheet_of(part, before.names.clone(), id, solid))
}
