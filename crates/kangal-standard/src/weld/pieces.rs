// SPDX-License-Identifier: AGPL-3.0-or-later
//! A seam in pieces.

/// How the pieces of a broken seam lie.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Row {
    pub count: usize,
    /// Between two pieces, mm.
    pub gap: f64,
    /// Left free at each end.
    pub rest: f64,
}

/// Pieces of `length` with `gap` clear between them along `whole`; a closed
/// seam has no ends, so its gaps grow a little. `None`: not one fits.
pub fn row(whole: f64, length: f64, gap: f64, closed: bool) -> Option<Row> {
    if !(length > 0.0 && gap >= 0.0 && whole.is_finite()) {
        return None;
    }
    // Rounding must not take the last piece of an even row.
    let fits = |v: f64| (v / (length + gap) + 1e-9).floor();
    let n = fits(if closed { whole } else { whole + gap });
    if n < 1.0 {
        return None;
    }
    Some(match closed {
        true => Row {
            count: n as usize,
            gap: whole / n - length,
            rest: 0.0,
        },
        false => Row {
            count: n as usize,
            gap,
            rest: 0.5 * (whole - n * length - (n - 1.0) * gap),
        },
    })
}
