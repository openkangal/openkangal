// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tree row fields of a Lens Row; its radii and distances are among the
//! feature's parameters.

use super::*;
use kangal_core::lens::Lens;

pub(super) fn lens(s: &Session, row: &mut Value, x: &Lens) {
    row["piece"] = json!(x.piece + 1);
    if let Some(of) = x.of {
        row["lens"] = json!(feature_name(s, of));
        return;
    }
    let glasses: Vec<&str> = x.row.rows.iter().map(|r| r.glass.as_str()).collect();
    row["glasses"] = json!(glasses);
    row["stop"] = json!(x.row.stop + 1);
    row["reversed"] = json!(x.reversed);
    for (key, r) in [("plane", &x.plane), ("center", &x.center)] {
        if let Some(r) = r {
            row[key] = json!(reference_text(s, r));
        }
    }
}
