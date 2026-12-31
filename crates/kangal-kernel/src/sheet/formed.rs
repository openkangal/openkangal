// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheets that are no walls and bends: a cone and a transition piece
//! (docs/design/sheetmetal-rolled.md). Their record is the sheet laid flat,
//! the solid it becomes, and the lines it is folded along.

use super::*;
use std::sync::Arc;

/// A line the flat sheet is folded along, in the coordinates of the flat sheet.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormedLine {
    pub ends: [DVec2; 2],
    /// The angle the sheet turns there, radians; above 0 towards the normal of
    /// the flat sheet.
    pub turn: f64,
}

#[derive(Clone, Debug)]
pub struct Formed {
    pub solid: Solid,
    /// For every face of the solid the number it is named by.
    pub faces: Vec<usize>,
    /// In the order they are met from the seam on.
    pub lines: Vec<FormedLine>,
    /// The inner radius it is folded with; 0 where it is rolled.
    pub radius: f64,
}

/// The sheet `flat`, on `plane`, that becomes `formed`.
pub(super) fn formed_part(
    plane: &Plane,
    flat: Loop,
    formed: Formed,
    params: &SheetParams,
) -> Result<Plate, SheetError> {
    let region = Region {
        outer: flat,
        holes: Vec::new(),
    };
    let mut part = plate_records(plane, region, params, MaterialSide::Positive)?;
    part.formed = Some(Arc::new(formed));
    let solid = part.solid()?;
    Ok(Plate { part, solid })
}
