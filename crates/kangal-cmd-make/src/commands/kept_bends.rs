// SPDX-License-Identifier: AGPL-3.0-or-later
//! The order of bends kept with the part, held against the bends there are now
//! (docs/design/sheet-order.md, "Kept with the part").

use crate::command::Cx;
use crate::doc::FeatureId;
use crate::shop_notes::{BendStep, Kept};
use kangal_kernel::sheet::SheetPart;
use kangal_make::sheet::bend_rows::{Row, Strokes};

/// What is kept of a bend.
fn step(row: &Row) -> BendStep {
    BendStep {
        bend: row.stroke,
        up: row.up,
        turn: row.turn,
        radius: row.radius,
        length: row.length,
        reach: row.reach,
    }
}

/// Every bend as it is.
pub fn now(strokes: &Strokes) -> Vec<BendStep> {
    strokes.alone().iter().map(step).collect()
}

/// The order somebody chose for `body`, while its bends are the same.
pub fn chosen(cx: &Cx, body: FeatureId, sheet: &SheetPart) -> Option<Vec<usize>> {
    let kept = cx.doc.state.shop.bends_of(body)?;
    let flat = sheet.flat_pattern().ok()?;
    match kept.against(&now(&Strokes::of(&flat))) {
        Kept::Same(order) => Some(order),
        _ => None,
    }
}
