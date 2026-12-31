// SPDX-License-Identifier: AGPL-3.0-or-later
//! A link that breaks by its force: from a sum of shares of its limits on it
//! lets go over a way, so that a given energy is spent. Design:
//! `docs/design/impact.md`, "Links that break".

use crate::{ImpactError, LinkBreak};

/// A step counts with this part in the mean force: the noise of one alone
/// breaks nothing.
const PART: f64 = 0.2;

type Six = [f64; 6];

/// Since it lets go.
#[derive(Clone, Copy, Debug)]
struct Fading {
    /// Force and motion where it began.
    force: Six,
    from: Six,
    gone: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct LettingGo {
    limits: LinkBreak,
    /// Mean pull, force across, bending and twisting moment.
    mean: [f64; 4],
    fading: Option<Fading>,
    /// Force and motion of the last step, and the energy the springs held.
    last: [Six; 2],
    kept: f64,
}

/// What became of the link in a step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Torn {
    /// It lets go, or has.
    pub fades: bool,
    /// Held by its springs now, when it fades.
    pub kept: f64,
    /// What tearing took in this step.
    pub energy: f64,
}

impl LettingGo {
    pub fn new(limits: LinkBreak) -> Result<LettingGo, ImpactError> {
        let all = [limits.pull, limits.across, limits.bending, limits.twisting];
        if !all.iter().all(|v| *v > 0.0) || !(limits.energy >= 0.0 && limits.energy.is_finite()) {
            return Err(ImpactError::Input(
                "a limit at which a link breaks must be above zero, and its energy not below",
            ));
        }
        Ok(LettingGo {
            limits,
            mean: [0.0; 4],
            fading: None,
            last: [[0.0; 6]; 2],
            kept: 0.0,
        })
    }

    /// The pull, the force across, and the moments of a link.
    fn parts(&self, own: &Six) -> [f64; 4] {
        let pushes = if self.limits.either_way {
            own[0].abs()
        } else {
            0.0
        };
        [
            own[0].max(pushes),
            own[1].hypot(own[2]),
            own[4].hypot(own[5]),
            own[3].abs(),
        ]
    }

    /// The sum of the squared shares of the limits; it breaks at 1.
    fn used(&self, parts: [f64; 4]) -> f64 {
        let l = &self.limits;
        let all = [l.pull, l.across, l.bending, l.twisting];
        parts.iter().zip(all).map(|(p, l)| (p / l).powi(2)).sum()
    }

    /// Takes off `own`, what the springs `stiff` would give for the motions
    /// `ways`, what the link cannot carry any more.
    pub fn take(&mut self, own: &mut Six, ways: &Six, stiff: &Six) -> Torn {
        let energy = |own: &Six| -> f64 {
            let each = own.iter().zip(stiff).filter(|(_, k)| **k > 0.0);
            each.map(|(f, k)| 0.5 * f * f / k).sum()
        };
        if self.fading.is_none() {
            let now = self.parts(own);
            for (mean, now) in self.mean.iter_mut().zip(now) {
                *mean += PART * (now - *mean);
            }
            if self.used(self.mean) < 1.0 {
                self.last = [*own, *ways];
                self.kept = energy(own);
                return Torn::default();
            }
            self.fading = Some(Fading {
                force: *own,
                from: *ways,
                gone: 0.0,
            });
        }
        let Some(mut fading) = self.fading else {
            return Torn::default();
        };
        if fading.gone < 1.0 {
            let way = ways.iter().zip(&fading.from).zip(&fading.force);
            let done: f64 = way.map(|((w, from), f)| (f * (w - from)).abs()).sum();
            let gone = match self.limits.energy > 0.0 {
                true => (0.5 * done / self.limits.energy).min(1.0),
                false => 1.0,
            };
            fading.gone = fading.gone.max(gone);
            self.fading = Some(fading);
        }
        // Loaded back it is as stiff as it was, until the line that falls.
        let most = (1.0 - fading.gone) * self.size(&fading.force);
        let size = self.size(own);
        let part = if size > most { most / size } else { 1.0 };
        own.iter_mut().for_each(|f| *f *= part);
        let [before, from] = self.last;
        let work: f64 = (0..6)
            .map(|k| 0.5 * (before[k] + own[k]) * (ways[k] - from[k]))
            .sum();
        let kept = energy(own);
        let torn = work - (kept - self.kept);
        self.last = [*own, *ways];
        self.kept = kept;
        Torn {
            fades: true,
            kept,
            energy: torn,
        }
    }

    /// A force as one number, a push as a pull: by its limits.
    fn size(&self, own: &Six) -> f64 {
        let mut parts = self.parts(own);
        parts[0] = own[0].abs();
        self.used(parts).sqrt()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const STIFF: Six = [1e5, 1e5, 1e5, 0.0, 0.0, 0.0];

    fn spot(energy: f64) -> LettingGo {
        LettingGo::new(LinkBreak {
            pull: 6000.0,
            across: 9000.0,
            energy,
            ..LinkBreak::NEVER
        })
        .unwrap()
    }

    /// Moves it along `way`, a step after the other: the largest force, and
    /// what tearing took.
    fn torn(link: &mut LettingGo, way: [f64; 2], far: f64) -> [f64; 2] {
        const STEPS: u32 = 200_000;
        let (mut most, mut energy) = (0.0f64, 0.0);
        for k in 1..=STEPS {
            let far = far * f64::from(k) / f64::from(STEPS);
            let ways = [far * way[0], far * way[1], 0.0, 0.0, 0.0, 0.0];
            let mut own: Six = std::array::from_fn(|k| STIFF[k] * ways[k]);
            energy += link.take(&mut own, &ways, &STIFF).energy;
            most = kangal_field::larger(most, own[0].hypot(own[1]));
        }
        [most, energy]
    }

    /// Pulled at 0, 30, 45, 60 and 90 degrees from its axis.
    #[test]
    fn a_spot_breaks_by_the_shares_of_its_limits() {
        let cases = [
            (0.0, 6000.0),
            (30.0, 6465.791),
            (45.0, 7060.181),
            (60.0, 7855.844),
            (90.0, 9000.0),
        ];
        for (degrees, want) in cases {
            let (sin, cos) = f64::to_radians(degrees).sin_cos();
            let [most, energy] = torn(&mut spot(5000.0), [cos, sin], 2.0);
            assert!((most / want - 1.0).abs() < 1e-3, "{degrees}: {most}");
            // The elastic energy it held goes too.
            let held = 0.5 * want * want / STIFF[0];
            assert!(
                ((energy - held) / 5000.0 - 1.0).abs() < 0.01,
                "{degrees}: {energy}"
            );
        }
    }

    #[test]
    fn without_an_energy_it_goes_at_once_and_a_push_breaks_nothing() {
        let mut link = spot(0.0);
        let [_, energy] = torn(&mut link, [1.0, 0.0], 0.1);
        assert!((energy / 180.0 - 1.0).abs() < 1e-2, "{energy}");
        let mut own = [5000.0; 6];
        assert!(link.take(&mut own, &[0.05; 6], &STIFF).fades);
        assert_eq!(own, [0.0; 6]);
        let mut pushed = spot(0.0);
        torn(&mut pushed, [-1.0, 0.0], 1.0);
        assert!(pushed.fading.is_none());
    }

    #[test]
    fn limits_of_nothing_are_refused() {
        let limits = LinkBreak {
            pull: 0.0,
            ..LinkBreak::NEVER
        };
        assert!(LettingGo::new(limits).is_err());
    }
}
