// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a ply that is wider than its roll is divided (docs/design/
//! composites.md, "Plies wider than the roll").
//!
//! The seams run along the fibres, so each is one number: its distance from
//! the edge of the flat pattern across them. All places that a seam may have
//! are kept as intervals, one set for the first seam, one for the second and
//! so on; so the least number of seams is found, and it is certain when there
//! is none. After E. Garner and A. Mirzendehdel, Automatic Ply Partitioning
//! for Laminar Composite Process Planning, 2025.

/// The roll and what is asked of a piece, mm.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Roll<'a> {
    pub width: f64,
    /// Rolls of other widths of the same cloth. With any the least cloth is
    /// looked for, else the fewest seams.
    pub more: &'a [f64],
    /// Of two pieces on each other at a seam; below 0: the gap between them.
    pub overlap: f64,
    /// A piece is not narrower than this.
    pub least: f64,
    /// With several rolls: a seam counts as so much width of cloth.
    pub per_seam: f64,
}

/// What stands against any division.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Against {
    /// Without the fields kept free there would be one.
    Fields,
    /// Without the seams of the other plies there would be one.
    Others,
    /// The least width of a piece, or the roll itself.
    Width,
}

const SLACK: f64 = 1e-9;
/// More seams than this are no ply any more.
const MOST: usize = 1000;

/// Intervals that do not touch, rising.
pub(crate) type Places = Vec<[f64; 2]>;

pub(crate) fn common(a: &Places, b: &Places) -> Places {
    let mut out = Vec::new();
    for [a0, a1] in a {
        for [b0, b1] in b {
            let (low, high) = (a0.max(*b0), a1.min(*b1));
            if high >= low - SLACK {
                out.push([low, high.max(low)]);
            }
        }
    }
    out
}

/// Every place that lies by something within `by` beyond one of `from`.
pub(crate) fn beyond(from: &Places, by: [f64; 2]) -> Places {
    let mut out: Places = Vec::new();
    for [low, high] in from {
        let next = [low + by[0], high + by[1]];
        match out.last_mut() {
            Some(last) if next[0] <= last[1] => last[1] = last[1].max(next[1]),
            _ => out.push(next),
        }
    }
    out
}

/// From 0 to `whole` without what lies inside of the closed-off stretches.
fn open(whole: f64, closed: impl Iterator<Item = [f64; 2]>) -> Places {
    let mut out = vec![[0.0, whole]];
    for [low, high] in closed.filter(|c| c[1] > c[0]) {
        let sides = [[f64::NEG_INFINITY, low], [high, f64::INFINITY]];
        out = common(&out, &sides.to_vec());
    }
    out
}

pub(crate) fn nearest(places: &Places, to: f64) -> Option<f64> {
    let each = places.iter().map(|[a, b]| to.clamp(*a, *b));
    each.min_by(|a, b| (a - to).abs().total_cmp(&(b - to).abs()))
}

fn divided(whole: f64, roll: &Roll, free: &Places) -> Option<Vec<f64>> {
    if !roll.more.is_empty() {
        return crate::rolls::divided(whole, roll, free);
    }
    let Roll {
        width,
        overlap,
        least,
        ..
    } = *roll;
    let half = 0.5 * overlap;
    // The way from one seam to the next.
    let step = [least - overlap, width - overlap];
    let end = vec![[whole - (width - half), whole - (least - half)]];
    let mut reached = vec![common(free, &vec![[least - half, width - half]])];
    let last = loop {
        let own = reached.last()?;
        if own.is_empty() || reached.len() > MOST {
            return None;
        }
        let last = common(own, &end);
        if !last.is_empty() {
            break last;
        }
        reached.push(common(free, &beyond(own, step)));
    };
    let n = reached.len();
    let even = |i: usize| whole * (i + 1) as f64 / (n + 1) as f64;
    let mut out = vec![nearest(&last, even(n - 1))?];
    for i in (0..n - 1).rev() {
        let next = out[out.len() - 1];
        let before = vec![[next - step[1], next - step[0]]];
        out.push(nearest(&common(&reached[i], &before), even(i))?);
    }
    out.reverse();
    Some(out)
}

/// The seams of a ply that reaches from 0 to `whole` across its fibres, as few
/// as there have to be and as even as they can lie; none when it fits onto the
/// roll. None lies in a field of `keep`, also not with half of its overlap,
/// and none nearer than `apart` to one of `others`: the seams of the other
/// plies in the same direction.
pub fn seams(
    whole: f64,
    roll: &Roll,
    keep: &[[f64; 2]],
    others: &[f64],
    apart: f64,
) -> Result<Vec<f64>, Against> {
    let widths = || roll.more.iter().copied().chain([roll.width]);
    let narrow = widths().fold(f64::INFINITY, f64::min);
    // With several rolls also what fits onto a wide one may be divided.
    if whole <= narrow + SLACK {
        return Ok(Vec::new());
    }
    let sound =
        roll.overlap < narrow && roll.least > 0.0 && roll.least <= narrow && roll.per_seam >= 0.0;
    if !(sound && whole.is_finite()) {
        return Err(Against::Width);
    }
    let half = 0.5 * roll.overlap.abs();
    let fields = || keep.iter().map(|[a, b]| [a - half, b + half]);
    let near = || others.iter().map(|x| [x - apart, x + apart]);
    let made = |free: Places| divided(whole, roll, &free);
    if let Some(found) = made(open(whole, fields().chain(near()))) {
        return Ok(found);
    }
    Err(if made(open(whole, near())).is_some() {
        Against::Fields
    } else if made(open(whole, fields())).is_some() {
        Against::Others
    } else if made(open(whole, std::iter::empty())).is_some() {
        Against::Fields
    } else {
        Against::Width
    })
}

/// Steps in which the distance to the seams of other plies is given up.
const GIVEN_UP_IN: usize = 10;

/// [`seams`] with the seams of other plies as far away as they can be: `apart`
/// if possible, else less, but never so near that overlaps lie on each other.
/// Also the distance that was kept.
pub fn seams_apart(
    whole: f64,
    roll: &Roll,
    keep: &[[f64; 2]],
    others: &[f64],
    apart: f64,
) -> Result<(Vec<f64>, f64), Against> {
    let least = roll.overlap.max(0.0).min(apart);
    let mut why = Against::Width;
    for n in 0..=GIVEN_UP_IN {
        let own = apart + (least - apart) * n as f64 / GIVEN_UP_IN as f64;
        match seams(whole, roll, keep, others, own) {
            Ok(found) => return Ok((found, own)),
            Err(e) => why = e,
        }
    }
    Err(why)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROLL: Roll = Roll {
        width: 300.0,
        more: &[],
        per_seam: 0.0,
        overlap: 20.0,
        least: 100.0,
    };
    const FIELD: [[f64; 2]; 1] = [[260.0, 330.0]];

    fn same(found: Vec<f64>, wanted: &[f64]) {
        assert_eq!(found.len(), wanted.len(), "{found:?}");
        for (a, b) in found.iter().zip(wanted) {
            assert!((a - b).abs() < 1e-6, "{found:?}");
        }
    }

    #[test]
    fn three_plies_of_a_metre_on_a_roll_of_300() {
        let first = seams(1000.0, &ROLL, &FIELD, &[], 100.0).unwrap();
        same(first.clone(), &[250.0, 500.0, 750.0]);
        let second = seams(1000.0, &ROLL, &FIELD, &first, 100.0).unwrap();
        same(second.clone(), &[150.0, 400.0, 600.0, 850.0]);
        let both: Vec<f64> = first.into_iter().chain(second).collect();
        let third = seams(1000.0, &ROLL, &FIELD, &both, 100.0);
        assert_eq!(third, Err(Against::Others));
        let third = seams(1000.0, &ROLL, &FIELD, &both, 20.0).unwrap();
        same(third, &[230.0, 480.0, 730.0]);
        // Given up step by step, no farther than has to be.
        let (_, kept) = seams_apart(1000.0, &ROLL, &FIELD, &both, 100.0).unwrap();
        assert!((20.0..100.0).contains(&kept), "{kept}");
    }

    #[test]
    fn a_field_wider_than_the_roll_cannot_be_kept_free() {
        let none = seams(1000.0, &ROLL, &[[310.0, 690.0]], &[], 100.0);
        assert_eq!(none, Err(Against::Fields));
    }

    #[test]
    fn a_ply_that_fits_has_no_seam() {
        assert_eq!(seams(300.0, &ROLL, &[], &[], 100.0), Ok(Vec::new()));
        let thin = Roll {
            overlap: 300.0,
            ..ROLL
        };
        assert_eq!(seams(400.0, &thin, &[], &[], 0.0), Err(Against::Width));
    }
}
