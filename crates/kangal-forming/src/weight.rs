// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blank sinks onto the die or the holder under its own weight before the
//! press comes, elastically (docs/design/sheet-forming.md, "Own weight").

use crate::press::{Standing, SPRING};
use crate::relax::swing_out;
use crate::result::Log;
use crate::sheet::Sheet;
use crate::FormingError;
use glam::DVec3;

/// mm/s².
const EARTH: f64 = 9806.65;

/// `along`: the way of the punch over z; `with`: the weight points that way.
pub(crate) fn sink(
    sheet: &mut Sheet,
    along: f64,
    with: bool,
    on: &Standing,
    log: &mut Log,
) -> Result<(), FormingError> {
    let density = sheet.metal.density;
    let down = if with { along } else { -along };
    let own: Vec<f64> = (sheet.masses(|_| density).iter())
        .map(|m| down * EARTH * m)
        .collect();
    let half = 0.5 * sheet.thickness;
    let lift = DVec3::new(0.0, 0.0, along * on.offset);
    let push = |at: &[DVec3], masses: &[f64], out: &mut [DVec3]| {
        for (n, p) in at.iter().enumerate() {
            out[n].z += own[n];
            let met = on.surface.near(*p - lift);
            if let Some(m) = met.filter(|m| m.distance < half) {
                // The computation takes steps of 1.
                out[n] += SPRING * masses[n] * (half - m.distance) * m.away;
            }
        }
    };
    let first = sheet.at.clone();
    sheet.held = true;
    let rested = swing_out(sheet, Some(&push), true, &mut |_| true);
    sheet.held = false;
    if !rested? {
        return Err(FormingError::input(
            "the sheet does not come to rest under its own weight: what lies below does not \
             carry it",
        ));
    }
    log.done.sunk = Some(crate::result::Sunk {
        most: (sheet.at.iter().zip(&first))
            .map(|(a, b)| (*a - *b).length())
            .fold(0.0, kangal_field::larger),
        yields: sheet.is_over(),
    });
    Ok(())
}
