// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a side is parted into cells, one rule for every grid of this crate.

use glam::DVec2;

/// Cells of about `cell` or smaller, at most `most` along a side (larger ones
/// then): how many along each side, and their size.
///
/// Decision: a whole number of them fills each side, so they are not quite
/// square. With square ones the last row stood out of the piece by up to a
/// cell, and area and volume came out too large by that.
pub(crate) fn parts(span: DVec2, cell: f64, most: f64) -> ([usize; 2], DVec2) {
    let cell = cell.max(span.max_element() / most);
    let size = [span.x, span.y].map(|s| ((s / cell - 1e-9).ceil() as usize).max(1));
    (size, span / DVec2::from(size.map(|n| n as f64)))
}

/// How far apart the places along a move may be: half a cell. A side narrower
/// than one cell does not make them closer without end.
pub(crate) fn apart(cell: DVec2) -> f64 {
    0.5 * cell.min_element().max(0.5 * cell.max_element())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cells_fill_a_side_whatever_its_length() {
        for (span, most, want) in [
            ([100.0, 60.0], 320.0, [200, 120]),
            ([100.3, 60.2], 320.0, [201, 121]),
            ([0.3, 0.7], 320.0, [1, 2]),
            ([1000.0, 10.0], 320.0, [320, 4]),
        ] {
            let span = DVec2::from(span);
            let (size, cell) = parts(span, 0.5, most);
            assert_eq!(size, want);
            let filled = cell * DVec2::from(size.map(|n| n as f64));
            assert!((filled - span).abs().max_element() < 1e-9, "{filled}");
            assert!(cell.max_element() <= 0.5f64.max(span.x / most) + 1e-12);
        }
    }
}
