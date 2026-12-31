// SPDX-License-Identifier: AGPL-3.0-or-later
//! A wide ply cut from rolls of several widths (docs/design/composites.md,
//! "Plies wider than the roll").
//!
//! What a division costs depends only on how many pieces come from each roll.
//! So for each such choice the places are kept that the last seam can have
//! with its pieces in any order; the cheapest choice that reaches the other edge
//! is taken. That is exact, as with one roll.

use crate::seams::{beyond, common, nearest, Places, Roll};
use std::collections::HashMap;

/// So many choices are looked at.
const MOST: usize = 20_000;

fn cloth(widths: &[f64], counts: &[usize], per_seam: f64) -> f64 {
    let wide: f64 = widths.iter().zip(counts).map(|(w, n)| w * *n as f64).sum();
    let pieces: usize = counts.iter().sum();
    wide + per_seam * pieces.saturating_sub(1) as f64
}

/// The seams with the least cloth, a seam counted as `roll.per_seam` of its
/// width; of equals those with the fewest seams.
pub(crate) fn divided(whole: f64, roll: &Roll, free: &Places) -> Option<Vec<f64>> {
    let mut widths: Vec<f64> = roll.more.iter().copied().chain([roll.width]).collect();
    widths.sort_by(f64::total_cmp);
    widths.dedup();
    let (half, least) = (0.5 * roll.overlap, roll.least);
    let last = |w: f64| vec![[whole - (w - half), whole - (least - half)]];
    let step = |w: f64| [least - roll.overlap, w - roll.overlap];
    // Where the last seam can lie after so many pieces of each width.
    let mut reached: HashMap<Vec<usize>, Places> = HashMap::new();
    let mut best: Option<(f64, usize, Vec<usize>, usize)> = None;
    let better = |best: &Option<(f64, usize, Vec<usize>, usize)>, cost: f64, pieces: usize| {
        best.as_ref().is_none_or(|b| {
            let same = (cost - b.0).abs() <= 1e-9 * whole;
            (same && pieces < b.1) || (!same && cost < b.0)
        })
    };
    let none = vec![0; widths.len()];
    let mut level = vec![none.clone()];
    for (k, w) in widths.iter().enumerate() {
        if whole <= *w + 1e-9 && better(&best, *w, 1) {
            best = Some((*w, 1, none.clone(), k));
        }
    }
    while !level.is_empty() && reached.len() <= MOST {
        let mut next: Vec<Vec<usize>> = Vec::new();
        for counts in &level {
            for k in 0..widths.len() {
                let mut own = counts.clone();
                own[k] += 1;
                if !next.contains(&own) {
                    next.push(own);
                }
            }
        }
        level.clear();
        for counts in next {
            let pieces = counts.iter().sum::<usize>() + 1;
            // One more piece has to come after the last seam.
            let cheapest = cloth(&widths, &counts, roll.per_seam) + widths[0] + roll.per_seam;
            if !better(&best, cheapest, pieces) {
                continue;
            }
            let mut places: Places = Vec::new();
            for (k, w) in widths.iter().enumerate().filter(|(k, _)| counts[*k] > 0) {
                let mut before = counts.clone();
                before[k] -= 1;
                let own = match pieces {
                    2 => common(free, &vec![[least - half, w - half]]),
                    _ => match reached.get(&before) {
                        Some(from) => common(free, &beyond(from, step(*w))),
                        None => continue,
                    },
                };
                places.extend(own);
            }
            if places.is_empty() {
                continue;
            }
            let places = united(places);
            for (k, w) in widths.iter().enumerate() {
                let cost = cloth(&widths, &counts, roll.per_seam) + w + roll.per_seam;
                if better(&best, cost, pieces) && !common(&places, &last(*w)).is_empty() {
                    best = Some((cost, pieces, counts.clone(), k));
                }
            }
            reached.insert(counts.clone(), places);
            level.push(counts);
        }
    }
    // Back from the end, each seam as near to an even division as it can be.
    let (_, pieces, mut counts, end) = best?;
    let even = |n: usize| whole * n as f64 / pieces as f64;
    let mut out: Vec<f64> = Vec::new();
    let mut allowed = last(widths[end]);
    for n in (1..pieces).rev() {
        let at = nearest(&common(reached.get(&counts)?, &allowed), even(n))?;
        out.push(at);
        if n == 1 {
            break;
        }
        // The piece before it, from the roll that lets the next seam lie best.
        let mut found: Option<(f64, usize, Places)> = None;
        for (k, w) in widths.iter().enumerate().filter(|(k, _)| counts[*k] > 0) {
            let mut before = counts.clone();
            before[k] -= 1;
            let [low, high] = step(*w);
            let own = vec![[at - high, at - low]];
            let place = (reached.get(&before)).and_then(|p| nearest(&common(p, &own), even(n - 1)));
            let off = place.map(|p| (p - even(n - 1)).abs());
            if off.is_some_and(|o| found.as_ref().is_none_or(|f| o < f.0)) {
                found = Some((off?, k, own));
            }
        }
        let (_, k, own) = found?;
        counts[k] -= 1;
        allowed = own;
    }
    out.reverse();
    Some(out)
}

/// Intervals put in order, those that meet as one.
fn united(mut places: Places) -> Places {
    places.sort_by(|a, b| a[0].total_cmp(&b[0]));
    let mut out: Places = Vec::new();
    for [low, high] in places {
        match out.last_mut() {
            Some(last) if low <= last[1] => last[1] = last[1].max(high),
            _ => out.push([low, high]),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::seams::{seams, Roll};

    const ROLL: Roll = Roll {
        width: 450.0,
        more: &[300.0],
        overlap: 20.0,
        least: 100.0,
        per_seam: 0.0,
    };

    /// The width of cloth that is used, each piece from the narrowest roll.
    fn used(whole: f64, seams: &[f64], roll: &Roll) -> f64 {
        let half = 0.5 * roll.overlap;
        let mut ends = vec![0.0];
        ends.extend(seams);
        ends.push(whole);
        let mut all: Vec<f64> = roll.more.to_vec();
        all.push(roll.width);
        all.sort_by(f64::total_cmp);
        let of = |w: &[f64]| {
            // The edges of the ply have no overlap.
            let laps = [w[0] > 0.0, w[1] < whole].map(|l| if l { half } else { 0.0 });
            let own = w[1] - w[0] + laps[0] + laps[1] - 1e-6;
            assert!(own >= roll.least - 1e-3, "{seams:?}");
            *all.iter().find(|a| **a >= own).expect("a roll wide enough")
        };
        ends.windows(2).map(of).sum()
    }

    #[test]
    fn the_least_cloth_from_two_rolls() {
        // 300 + 300 + 450 = 1050; two of 450 are too narrow, four of 300 more.
        let made = seams(1000.0, &ROLL, &[], &[], 0.0).unwrap();
        assert_eq!(made.len(), 2);
        assert!(
            (used(1000.0, &made, &ROLL) - 1050.0).abs() < 1e-9,
            "{made:?}"
        );
        // 900 either way: one seam and not two.
        let made = seams(850.0, &ROLL, &[], &[], 0.0).unwrap();
        assert_eq!(made, [425.0]);
        // One piece from the narrow roll where it is wide enough.
        assert_eq!(seams(290.0, &ROLL, &[], &[], 0.0), Ok(Vec::new()));
    }

    #[test]
    fn a_seam_has_its_price() {
        let wide = Roll {
            width: 1300.0,
            ..ROLL
        };
        // 3 x 300 = 900 with two seams, or 1300 without one.
        assert_eq!(seams(800.0, &wide, &[], &[], 0.0).unwrap().len(), 2);
        let dear = Roll {
            per_seam: 250.0,
            ..wide
        };
        assert_eq!(seams(800.0, &dear, &[], &[], 0.0), Ok(Vec::new()));
    }

    #[test]
    fn fields_stay_free_with_several_rolls_too() {
        let field = [[300.0, 420.0]];
        let made = seams(1000.0, &ROLL, &field, &[], 0.0).unwrap();
        assert!(made.iter().all(|x| *x <= 290.0 || *x >= 430.0), "{made:?}");
        used(1000.0, &made, &ROLL);
    }
}
