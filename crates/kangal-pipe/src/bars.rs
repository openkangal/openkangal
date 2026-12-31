// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pieces cut from bars of one length: the longest first, each from the first
//! bar that has room.

#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// The lengths of its pieces.
    pub pieces: Vec<f64>,
    /// What is left of it.
    pub rest: f64,
}

/// `pieces` from bars of the length `stock`, `saw` lost at every cut. `None`:
/// a piece is longer than a bar, or no length at all.
pub fn laid(pieces: &[f64], stock: f64, saw: f64) -> Option<Vec<Bar>> {
    let fits = |p: &f64| *p > 0.0 && *p <= stock;
    if !(saw >= 0.0 && stock.is_finite() && pieces.iter().all(fits)) {
        return None;
    }
    let mut sorted = pieces.to_vec();
    sorted.sort_by(|a, b| b.total_cmp(a));
    let mut out: Vec<Bar> = Vec::new();
    for piece in sorted {
        // The first piece of a bar needs no room for a cut beside it.
        match out.iter_mut().find(|b| b.rest >= piece + saw) {
            Some(bar) => {
                bar.pieces.push(piece);
                bar.rest -= piece + saw;
            }
            None => out.push(Bar {
                pieces: vec![piece],
                rest: stock - piece,
            }),
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seven_pieces_from_three_bars() {
        let needed = [1900.0, 4200.0, 900.0, 3100.0, 1500.0, 2600.0, 1200.0];
        let bars = laid(&needed, 6000.0, 3.0).unwrap();
        let pieces: Vec<Vec<f64>> = bars.iter().map(|b| b.pieces.clone()).collect();
        let wanted = [
            vec![4200.0, 1500.0],
            vec![3100.0, 2600.0],
            vec![1900.0, 1200.0, 900.0],
        ];
        assert_eq!(pieces, wanted);
        assert_eq!(bars[2].rest, 6000.0 - 4000.0 - 6.0);
        assert_eq!(laid(&[6001.0], 6000.0, 3.0), None);
    }
}
