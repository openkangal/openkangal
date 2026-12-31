// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wanted gap shared back over the rows (docs/design/tolerance-chain.md, "Shared
//! back"), over `kangal_handcalc::shared`.

use super::sizes::Row;
use crate::units::{NumberFormat, Quantity as Q};
use kangal_handcalc::chain::{Gap, Made, Wanted};
use kangal_handcalc::shared::{even_weight, share, Sharer, Sum};

/// The arm at which an angle counts as a length, mm.
const ARM: f64 = 100.0;

/// How far the gap may go from its middle to either side.
fn room(gap: &Gap, wanted: &Wanted) -> Option<f64> {
    let below = wanted.least.map(|l| gap.middle - l);
    let above = wanted.greatest.map(|g| g - gap.middle);
    [below, above].into_iter().flatten().reduce(f64::min)
}

/// Half the tolerance each row should have so that the gap is as wanted, rounded down
/// to two digits; `None` for a row that does nothing to it. `play`: how far play in
/// the joints takes it already.
pub(super) fn propose(
    rows: &[Row],
    gap: &Gap,
    wanted: &Wanted,
    sum: Sum,
    play: f64,
    f: &NumberFormat,
) -> Result<Vec<Option<f64>>, &'static str> {
    let half = room(gap, wanted).ok_or("err_chain_share_wanted")? - play;
    let one = |r: &Row| {
        // Sizes that lie anywhere spread wider than those about their middle.
        let wide = match (sum, r.size.made) {
            (Sum::Likely, Made::Even) => 3f64.sqrt(),
            _ => 1.0,
        };
        Sharer {
            effect: r.size.effect * wide,
            weight: match r.quantity {
                Q::Length => even_weight(r.size.nominal),
                _ => even_weight(ARM) / ARM,
            },
            power: 1.0,
            least: 0.0,
        }
    };
    let sizes: Vec<Sharer> = rows.iter().map(one).collect();
    let shares = share(&sizes, half, sum).ok_or("err_chain_share_room")?;
    let each = shares.into_iter().zip(rows);
    let shown = |t: f64, r: &Row| {
        let unit = f.factor(r.quantity);
        rounded(t / unit) * unit
    };
    Ok(each
        .map(|(t, r)| t.is_finite().then(|| shown(t, r)))
        .collect())
}

/// Down to two digits, so that the sum still keeps to the wanted.
fn rounded(t: f64) -> f64 {
    let digit = 10f64.powf(t.log10().floor() - 1.0);
    // Not one digit less for a number that is one already.
    (t / digit + 1e-9).floor() * digit
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_handcalc::chain::gap;

    #[test]
    fn the_shares_keep_the_wanted() {
        let rows = [
            ("Case", 50.0, true),
            ("Ring", 20.0, false),
            ("Hub", 29.0, false),
        ]
        .map(|(name, nominal, adds)| Row::new(name.into(), nominal, adds));
        let sizes = rows.each_ref().map(|r| r.size);
        let f = NumberFormat::default();
        let wanted = Wanted {
            least: Some(0.7),
            greatest: None,
        };
        let g = gap(&sizes, &wanted).unwrap();
        let t = propose(&rows, &g, &wanted, Sum::Worst, 0.0, &f).unwrap();
        let sum: f64 = t.iter().flatten().sum();
        assert!(sum <= 0.3 + 1e-9 && sum > 0.27, "{t:?}");
        // The larger size gets the wider tolerance.
        assert!(t[0] > t[2] && t[2] > t[1], "{t:?}");
        let none = propose(&rows, &g, &Wanted::default(), Sum::Worst, 0.0, &f);
        assert_eq!(none, Err("err_chain_share_wanted"));
        let room = propose(&rows, &g, &wanted, Sum::Worst, 0.4, &f);
        assert_eq!(room, Err("err_chain_share_room"));
        assert_eq!(rounded(0.137), 0.13);
    }
}
