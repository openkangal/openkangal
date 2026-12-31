// SPDX-License-Identifier: AGPL-3.0-or-later
//! One straight piece of a bar between two points that turn (J. C. Simo 1985,
//! E. Reissner 1981: strains seen from the section, exact for any turning).
//! Design: `docs/design/walls-in-a-blow.md`, "Bars and ropes".
//!
//! The section stands midway between those of both ends, so one place in the
//! middle is enough and nothing locks. What the bending between the ends adds to
//! the way of the ends is put into the shear stiffness (R. H. MacNeal 1978): a
//! straight elastic bar is then right at its points for any number of pieces.

use crate::bar::BarSection;
use glam::{DMat3, DQuat, DVec3};
use kangal_field::larger;
use kangal_sheet::Metal;

/// A piece shorter than this part of its drawn length counts as crushed.
const LEAST: f64 = 0.05;

/// What the parts of a section know: the plastic strain that stays, and how much
/// flowed in all.
type Memory = [f64; 2];

#[derive(Clone, Debug)]
pub(crate) struct Rod {
    /// Over all bodies.
    pub nodes: [usize; 2],
    pub length: f64,
    /// Drawn: along it, then the axes of the section.
    axes: DMat3,
    /// By unit of strain: forces across, and the torque by twist and length.
    shear: [f64; 2],
    twist: f64,
    memory: Vec<Memory>,
    /// Taken by plastic flow so far.
    pub work: f64,
    /// The stress along the bar and that of the torque where both are most.
    pub stress: [f64; 2],
    /// The largest equivalent stress so far and its time.
    pub most: [f64; 2],
}

/// Where its ends are and how they have turned.
#[derive(Clone, Copy)]
pub(crate) struct Ends {
    pub at: [DVec3; 2],
    pub turned: [DQuat; 2],
}

pub(crate) struct Pulled {
    /// On the first end; on the second the opposite.
    pub force: DVec3,
    pub torques: [DVec3; 2],
    pub elastic: f64,
}

impl Rod {
    pub fn new(
        nodes: [usize; 2],
        at: [DVec3; 2],
        up: DVec3,
        section: &BarSection,
        (metal, rope): (&Metal, bool),
    ) -> Rod {
        let way = at[1] - at[0];
        let length = way.length();
        let along = way / length;
        let one = (up - up.dot(along) * along).normalize();
        let shear_modulus = metal.young / (2.0 * (1.0 + metal.poisson));
        let second = |k: usize| -> f64 { section.parts.iter().map(|p| p[2] * p[k] * p[k]).sum() };
        let across = |k: usize| {
            let bends = length * length / (12.0 * metal.young * second(k));
            1.0 / (1.0 / (shear_modulus * section.shear[k]) + bends)
        };
        let (shear, twist) = match rope {
            true => ([0.0; 2], 0.0),
            false => ([across(0), across(1)], shear_modulus * section.twist),
        };
        Rod {
            nodes,
            length,
            axes: DMat3::from_cols(along, one, along.cross(one)),
            shear,
            twist,
            memory: vec![[0.0; 2]; section.parts.len()],
            work: 0.0,
            stress: [0.0; 2],
            most: [0.0; 2],
        }
    }

    /// The part of its section `n` strained by `strain`: its stress, and what flow
    /// took by volume. A rope only pulls.
    fn part(&mut self, n: usize, strain: f64, metal: &Metal, rope: bool) -> (f64, f64) {
        const ROUNDS: usize = 30;
        let [flowed, gathered] = &mut self.memory[n];
        let before = *flowed;
        let mut stress = metal.young * (strain - *flowed);
        if rope && stress <= 0.0 {
            return (0.0, 0.0);
        }
        for _ in 0..ROUNDS {
            let (yields, slope) = metal.stress(*gathered);
            let over = stress.abs() - yields;
            if over <= 1e-9 * yields {
                break;
            }
            let more = over / (metal.young + slope);
            *flowed += more * stress.signum();
            *gathered += more;
            stress = metal.young * (strain - *flowed);
        }
        (stress, stress * (*flowed - before))
    }

    /// The forces on its ends; `None` when it was pressed to nothing.
    pub fn pull(
        &mut self,
        ends: &Ends,
        section: &BarSection,
        (metal, rope): (&Metal, bool),
        time: f64,
    ) -> Option<Pulled> {
        let way = ends.at[1] - ends.at[0];
        let long = way.length();
        if rope {
            let stretch = long / self.length;
            if !(stretch > 0.0 && stretch.is_finite()) {
                return Some(Pulled {
                    force: DVec3::ZERO,
                    torques: [DVec3::ZERO; 2],
                    elastic: 0.0,
                });
            }
            let area: f64 = section.parts.iter().map(|p| p[2]).sum();
            let (stress, taken) = self.part(0, stretch.ln(), metal, true);
            self.work += taken * area * self.length;
            self.tell([stress, 0.0], time);
            return Some(Pulled {
                force: way * (stress * area / stretch / long),
                torques: [DVec3::ZERO; 2],
                elastic: 0.5 * stress * stress / metal.young * area * self.length,
            });
        }
        let [one, two] = ends.turned;
        // From the first section to the second, as a turning in space.
        let between = two * one.conjugate();
        // The shorter way round.
        let between = if between.w < 0.0 { -between } else { between };
        let between = between.to_scaled_axis();
        let angle = between.length();
        let axis = between.normalize_or_zero();
        let middle = DMat3::from_quat(DQuat::from_scaled_axis(0.5 * between) * one) * self.axes;
        let seen = middle.transpose();
        let strain = seen * way / self.length - DVec3::X;
        let bend = seen * between / self.length;
        let (mut force, mut moment) = (DVec3::ZERO, DVec3::ZERO);
        let (mut elastic, mut most) = (0.0, 0.0);
        for (n, [y, z, area]) in section.parts.iter().copied().enumerate() {
            let stretch = 1.0 + strain.x + z * bend.y - y * bend.z;
            if stretch.is_nan() || stretch < LEAST {
                return None;
            }
            let (stress, taken) = self.part(n, stretch.ln(), metal, false);
            let pull = area * stress / stretch;
            force.x += pull;
            moment.y += pull * z;
            moment.z -= pull * y;
            elastic += 0.5 * area * stress * stress / metal.young;
            self.work += taken * area * self.length;
            if stress.abs() > f64::abs(most) || stress.is_nan() {
                most = stress;
            }
        }
        force.y = self.shear[0] * strain.y;
        force.z = self.shear[1] * strain.z;
        moment.x = self.twist * bend.x;
        elastic += 0.5 * (force.y * strain.y + force.z * strain.z + moment.x * bend.x);
        self.tell([most, moment.x / section.twist_modulus], time);
        let (force, moment) = (middle * force, middle * moment);
        // Half of the couple of both forces for each end, and what the turning of
        // the middle against that adds.
        let couple = way.cross(force);
        let more = 0.5 * (0.25 * angle).tan() * axis.cross(couple);
        let half = 0.5 * angle;
        let grown = if half > 1e-6 { half / half.sin() } else { 1.0 };
        let along = moment.dot(axis) * axis;
        let turned = grown * (moment - along) + along;
        Some(Pulled {
            force,
            torques: [0.5 * couple - more + turned, 0.5 * couple + more - turned],
            elastic: elastic * self.length,
        })
    }

    fn tell(&mut self, stress: [f64; 2], time: f64) {
        self.stress = stress;
        if self.even() > self.most[0] {
            self.most = [self.even(), time];
        }
    }

    /// The equivalent stress.
    pub fn even(&self) -> f64 {
        let [along, turn] = self.stress;
        (along * along + 3.0 * turn * turn).sqrt()
    }

    /// The largest plastic strain in its section.
    pub fn plastic(&self) -> f64 {
        self.memory.iter().map(|m| m[1]).fold(0.0, larger)
    }

    /// Row sums of its matrix: for the way of each end, N/mm, and for its turning,
    /// N mm. `reach`: by that a turning at each end is made a way.
    pub fn rows(
        &self,
        section: &BarSection,
        metal: &Metal,
        now: f64,
        reach: [f64; 2],
    ) -> [[f64; 2]; 2] {
        // Pressed together it is stiffer.
        let more = larger(1.0, (self.length / now).powi(2)) / self.length;
        let sum = |of: &dyn Fn(&[f64; 3]) -> f64| section.parts.iter().map(of).sum::<f64>();
        let along = metal.young * sum(&|p| p[2]) * more;
        let across = larger(self.shear[0], self.shear[1]) * more;
        let bends =
            metal.young * larger(sum(&|p| p[2] * p[0] * p[0]), sum(&|p| p[2] * p[1] * p[1]));
        let bends = larger(bends, self.twist) * more;
        let half = 0.5 * self.length;
        let both = 2.0 + half / reach[0] + half / reach[1];
        [0, 1].map(|k| {
            [
                larger(2.0 * along, across * both),
                across * half * both * reach[k] + bends * (1.0 + reach[k] / reach[1 - k]),
            ]
        })
    }

    /// Along it now, and its second axis.
    pub fn now(&self, turned: DQuat) -> [DVec3; 2] {
        [turned * self.axes.x_axis, turned * self.axes.y_axis]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_sheet::YieldLaw;

    fn metal(yields: f64) -> Metal {
        Metal {
            young: 200_000.0,
            poisson: 0.3,
            density: 7.85e-9,
            curve: vec![[0.0, yields]],
            yields: YieldLaw::even(),
        }
    }

    /// 6 by 4 in 6 by 8 parts.
    fn section() -> BarSection {
        let parts = (0..48).map(|n| {
            let (i, k) = ((n % 6) as f64, (n / 6) as f64);
            [i - 2.5, 0.5 * k - 1.75, 0.5]
        });
        BarSection {
            parts: parts.collect(),
            shear: [20.0; 2],
            twist: 75.0,
            twist_modulus: 22.0,
            radius: 2.5,
        }
    }

    fn rod(metal: &Metal) -> Rod {
        let at = [DVec3::ZERO, DVec3::new(9.0, 2.0, -1.0)];
        Rod::new([0, 1], at, DVec3::Y, &section(), (metal, false))
    }

    /// Far from as drawn.
    fn ends() -> Ends {
        Ends {
            at: [DVec3::new(0.2, 0.1, -0.3), DVec3::new(8.4, 4.0, 0.4)],
            turned: [
                DQuat::from_scaled_axis(DVec3::new(0.1, 0.2, -0.1)),
                DQuat::from_scaled_axis(DVec3::new(0.6, -0.3, 0.4)),
            ],
        }
    }

    #[test]
    fn forces_are_the_slopes_of_the_energy() {
        let metal = metal(1e9);
        let own = rod(&metal);
        let energy = |ends: &Ends| {
            let mut own = own.clone();
            own.pull(ends, &section(), (&metal, false), 0.0)
                .unwrap()
                .elastic
        };
        let told = own
            .clone()
            .pull(&ends(), &section(), (&metal, false), 0.0)
            .unwrap();
        let size = told.torques[1].length();
        for k in 0..2 {
            let force = if k == 0 { told.force } else { -told.force };
            for axis in DVec3::AXES {
                let moved = |by: f64| {
                    let mut e = ends();
                    e.at[k] += by * axis;
                    energy(&e)
                };
                let turned = |by: f64| {
                    let mut e = ends();
                    e.turned[k] = DQuat::from_scaled_axis(by * axis) * e.turned[k];
                    energy(&e)
                };
                let slope = (moved(-1e-5) - moved(1e-5)) / 2e-5;
                assert!((slope - force.dot(axis)).abs() < 1e-5 * size);
                let slope = (turned(-1e-6) - turned(1e-6)) / 2e-6;
                assert!((slope - told.torques[k].dot(axis)).abs() < 1e-5 * size);
            }
        }
        // Nothing turns by itself.
        let way = ends().at[1] - ends().at[0];
        let all = told.torques[0] + told.torques[1] - way.cross(told.force);
        assert!(all.length() < 1e-9 * size);
    }

    /// Bent far beyond yield the moment is that of a plastic rectangle,
    /// `Y b h² / 4`; moved along by a turning nothing happens.
    #[test]
    fn it_yields_through_its_section() {
        let metal = metal(100.0);
        let mut own = rod(&metal);
        let [along, one] = own.now(DQuat::IDENTITY);
        let two = along.cross(one);
        let drawn = Ends {
            at: [DVec3::ZERO, DVec3::new(9.0, 2.0, -1.0)],
            turned: [DQuat::IDENTITY; 2],
        };
        let turn = DQuat::from_scaled_axis(DVec3::new(0.4, 1.0, -0.8));
        let rigid = Ends {
            at: drawn.at.map(|x| turn * x),
            turned: [turn; 2],
        };
        let still = own.pull(&rigid, &section(), (&metal, false), 0.0).unwrap();
        assert!(still.elastic < 1e-18 && still.force.length() < 1e-6);
        // About the second axis the depth is 6, the width 4.
        let ends = Ends {
            turned: [-0.1, 0.1].map(|a| DQuat::from_scaled_axis(a * two)),
            ..drawn
        };
        let bent = own.pull(&ends, &section(), (&metal, false), 0.0).unwrap();
        let want = 100.0 * 4.0 * 36.0 / 4.0;
        // The stretch of the sides is up to 5 %, and six parts lie over the depth.
        assert!((bent.torques[0].dot(two) - want).abs() < 0.03 * want);
        assert!(own.work > 0.0 && own.plastic() > 0.04);
    }

    #[test]
    fn a_rope_pulls_and_does_not_push() {
        let metal = metal(1e9);
        let at = [DVec3::ZERO, 10.0 * DVec3::X];
        let mut own = Rod::new([0, 1], at, DVec3::Y, &section(), (&metal, true));
        let mut pull = |x: f64| {
            let ends = Ends {
                at: [DVec3::ZERO, x * DVec3::Y],
                turned: [DQuat::IDENTITY; 2],
            };
            own.pull(&ends, &section(), (&metal, true), 0.0).unwrap()
        };
        assert_eq!(pull(8.0).force, DVec3::ZERO);
        let force = pull(10.01).force;
        let want = 200_000.0 * 24.0 * 0.001;
        assert!((force.y - want).abs() < 2e-3 * want && force.x == 0.0);
    }
}
