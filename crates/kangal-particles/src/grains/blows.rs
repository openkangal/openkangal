// SPDX-License-Identifier: AGPL-3.0-or-later
//! How hard and how often grains strike each other and the walls, and where
//! the work goes (docs/design/bulk-grains-in-depth.md). A blow goes from the
//! first touch to the last.

/// So many steps for ten times the energy, and where they begin, J.
const BY_TEN: f64 = 10.0;
const LEAST: f64 = 1e-12;
const BINS: usize = 160;

/// Who met whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Met {
    /// Kinds of grain, the lower number first.
    Grains(u32, u32),
    Wall(u32),
}

/// A blow that ended.
#[derive(Clone, Copy, Debug)]
pub(super) struct Blow {
    pub met: Met,
    /// The bodies; the second one is missing at a wall.
    pub bodies: [Option<u32>; 2],
    /// Half the common mass by the square of the speed they met with, J.
    pub energy: f64,
    pub lost: [f64; 2],
}

/// All blows of one pair.
#[derive(Clone, Debug, PartialEq)]
pub struct Blows {
    pub met: Met,
    pub count: u64,
    /// J they came with, all together.
    pub energy: f64,
    /// J lost square to the contact and along it.
    pub lost: [f64; 2],
    bins: Vec<u32>,
}

impl Blows {
    fn new(met: Met) -> Blows {
        Blows {
            met,
            count: 0,
            energy: 0.0,
            lost: [0.0; 2],
            bins: vec![0; BINS],
        }
    }

    /// The middle of a step, J, and how many blows lie in it; steps without
    /// any are left out.
    pub fn spectrum(&self) -> impl Iterator<Item = (f64, u32)> + '_ {
        let of = |(i, n): (usize, &u32)| (LEAST * 10f64.powf((i as f64 + 0.5) / BY_TEN), *n);
        self.bins.iter().enumerate().map(of).filter(|b| b.1 > 0)
    }
}

pub(super) fn add(all: &mut Vec<Blows>, blow: &Blow) {
    let at = match all.binary_search_by(|b| b.met.cmp(&blow.met)) {
        Ok(at) => at,
        Err(at) => {
            all.insert(at, Blows::new(blow.met));
            at
        }
    };
    let own = &mut all[at];
    own.count += 1;
    own.energy += blow.energy;
    own.lost[0] += blow.lost[0];
    own.lost[1] += blow.lost[1];
    let bin = ((blow.energy / LEAST).log10() * BY_TEN).max(0.0) as usize;
    own.bins[bin.min(BINS - 1)] += 1;
}

/// Where the work went, J, from the start to one moment.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Work {
    /// Done by the walls and by the weight.
    pub walls: f64,
    pub weight: f64,
    /// Motion that came in with new grains and went with those that left.
    pub came: f64,
    pub left: f64,
    /// Lost by blows square to the contact, by rubbing and by rolling.
    pub lost: [f64; 3],
    /// In the motion and in the springs of the contacts now.
    pub motion: f64,
    pub springs: f64,
}

impl Work {
    /// What does not add up, as a part of all work: the sum of small errors of
    /// the steps.
    pub fn off(&self) -> f64 {
        let gets = self.walls + self.weight + self.came;
        let gone = self.left + self.lost.iter().sum::<f64>() + self.motion + self.springs;
        let whole = self.walls.abs() + self.weight.abs() + self.came;
        match whole > 0.0 {
            true => (gets - gone) / whole,
            false => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blows_are_sorted_by_who_met_and_how_hard() {
        let mut all = Vec::new();
        for (met, energy) in [
            (Met::Wall(1), 1e-6),
            (Met::Grains(0, 1), 1e-3),
            (Met::Wall(1), 1.02e-6),
            (Met::Wall(1), 0.0),
        ] {
            let blow = Blow {
                met,
                bodies: [Some(0), None],
                energy,
                lost: [0.5 * energy, 0.0],
            };
            add(&mut all, &blow);
        }
        assert_eq!(all.len(), 2);
        assert_eq!(all[0].met, Met::Grains(0, 1));
        assert_eq!(all[1].count, 3);
        let own: Vec<_> = all[1].spectrum().collect();
        assert_eq!(own.iter().map(|b| b.1).sum::<u32>(), 3);
        assert!(own.iter().any(|b| (b.0 / 1e-6).log10().abs() < 0.11));
    }
}
