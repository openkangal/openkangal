// SPDX-License-Identifier: AGPL-3.0-or-later
//! How well grains of two marks are mixed: P. M. C. Lacey, Developments in the
//! theory of particle mixing, J. Appl. Chem. 4 (1954).

use super::Frame;
use std::collections::BTreeMap;

/// A sample has about so many grains.
const SAMPLE: f64 = 30.0;

/// 0 for grains that lie apart by their marks, 1 for those thrown together at
/// random; `None` when there are too few or all have one mark. The grains with
/// `mark` are held against all others.
pub fn mixed(frame: &Frame, mark: u32) -> Option<f64> {
    let all = &frame.grains;
    let own = all.iter().filter(|g| g.mark == mark).count();
    let part = own as f64 / all.len().max(1) as f64;
    if all.len() < 4 * SAMPLE as usize || own == 0 || own == all.len() {
        return None;
    }
    // Cubes with about as many grains each, where they lie as close as most do.
    let room = crate::Room::around(all.iter().map(|g| g.at));
    let mut side = (room.size().element_product() * SAMPLE / all.len() as f64).cbrt();
    let mut counts: BTreeMap<[i64; 3], [f64; 2]> = BTreeMap::new();
    for _ in 0..8 {
        counts.clear();
        for g in all {
            let cube = ((g.at - room.lo) / side).floor().to_array();
            let own = counts.entry(cube.map(|v| v as i64)).or_default();
            own[0] += 1.0;
            own[1] += f64::from(u8::from(g.mark == mark));
        }
        // Weighted by the grains, so that a few that fly about do not count.
        let usual = counts.values().map(|c| c[0] * c[0]).sum::<f64>() / all.len() as f64;
        if (0.7..1.4).contains(&(usual / SAMPLE)) {
            break;
        }
        side *= (SAMPLE / usual).cbrt();
    }
    counts.retain(|_, c| c[0] >= SAMPLE / 3.0);
    let whole: f64 = counts.values().map(|c| c[0]).sum();
    if counts.len() < 4 {
        return None;
    }
    // The spread between samples, that of grains apart, and that of chance.
    let spread = |c: &[f64; 2]| c[0] * (c[1] / c[0] - part).powi(2);
    let found = counts.values().map(spread).sum::<f64>() / whole;
    let apart = part * (1.0 - part);
    let chance = apart * counts.len() as f64 / whole;
    Some(((apart - found) / (apart - chance)).clamp(0.0, 1.0))
}

#[cfg(test)]
mod tests {
    use super::super::Seen;
    use super::*;
    use crate::random::Chance;
    use glam::{DQuat, DVec3};

    fn frame(mark: impl Fn(DVec3, &mut Chance) -> bool) -> Frame {
        let mut chance = Chance::new(5);
        let grains = (0..8000).map(|i| {
            let at = DVec3::new((i % 20) as f64, (i / 20 % 20) as f64, (i / 400) as f64);
            Seen {
                id: i,
                kind: 0,
                mark: u32::from(mark(at, &mut chance)),
                size: 1.0,
                at,
                turn: DQuat::IDENTITY,
                velocity: DVec3::ZERO,
                press: 0.0,
                temperature: 20.0,
                is_broken: false,
            }
        });
        Frame {
            time: 0.0,
            grains: grains.collect(),
            turned: Vec::new(),
        }
    }

    #[test]
    fn halves_are_not_mixed_and_chance_is() {
        let halves = mixed(&frame(|p, _| p.x < 10.0), 1).unwrap();
        assert!(halves < 0.25, "{halves}");
        let chance = mixed(&frame(|_, c| c.part() < 0.3), 1).unwrap();
        assert!(chance > 0.93, "{chance}");
        assert!(mixed(&frame(|_, _| true), 1).is_none());
    }
}
