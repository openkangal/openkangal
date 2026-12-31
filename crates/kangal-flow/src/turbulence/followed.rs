// SPDX-License-Identifier: AGPL-3.0-or-later
//! How the turbulence of a cell, and the law at a piece of a wall, answer to a small change
//! of what they hang on: the slopes behind the adjoint of a flow
//! (docs/design/adjoint-flow.md, "Turbulence"). The formulas are those of the rounds.

use super::law::velocity_of;
use super::layer::OfWall;
use super::real::{Dual, Real};
use super::two::{Held, Here, Kind};
use super::BETA_STAR;

/// What a cell hangs on, in this order: `k`, `omega`, the rates of shear and of turning, the
/// slope of k along that of omega, the distance to the wall, and the energy made beside one.
pub(crate) const INPUTS: usize = 7;

/// The turbulence of a settled flow.
pub(crate) struct Followed {
    pub(super) kind: Kind,
    /// `k` and `omega` in the cells.
    pub values: [Vec<f64>; 2],
    /// Of each cell to the nearest wall, m, and the piece of it.
    pub away: Vec<(f64, u32)>,
    pub(super) friction: Vec<f64>,
    pub(super) rough: Vec<f64>,
}

/// A cell: its values and their slopes with each of [`INPUTS`].
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Local {
    /// What dies away of `k` and of `omega` less what is made, for each m³; the added
    /// viscosity; its parts that spread `k` and `omega`.
    pub value: [f64; 5],
    pub by: [[f64; INPUTS]; 5],
}

/// A piece of a wall: each with its slopes with the speed past it and the distance.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct OfPiece {
    /// The viscosity there that gives the friction of the layer, Pa s.
    pub viscosity: [f64; 3],
    pub omega: [f64; 3],
    pub makes: [f64; 3],
}

impl Followed {
    /// `at`: the numbers of [`INPUTS`]; `wall`: the last one counts.
    pub fn cell(&self, at: [f64; INPUTS], wall: bool, (density, nu): (f64, f64)) -> Local {
        let n: [Dual<INPUTS>; INPUTS] = std::array::from_fn(|i| Dual::input(at[i], i));
        let mut h = Here {
            k: n[0],
            omega: n[1],
            density,
            nu,
            added: Dual::of(0.0),
            sheared: n[2],
            spins: n[3],
            away: n[5],
            slopes: n[4],
        };
        h.added = self.kind.added(&h);
        let (makes, t) = self
            .kind
            .terms(&h, wall.then_some(n[6]), 1.0, Held::default());
        let all = [
            h.omega * (BETA_STAR * density) * h.k - makes,
            t.beta * density * h.omega * h.omega - t.makes_omega - t.cross,
            h.added,
            t.sigmas[0] * h.added,
            t.sigmas[1] * h.added,
        ];
        Local {
            value: all.map(|v| v.v),
            by: all.map(|v| v.d),
        }
    }

    /// `speed`: how fast the fluid passes the piece, `apart` from it.
    pub fn piece(&self, piece: usize, (speed, apart): (f64, f64), of: (f64, f64)) -> OfPiece {
        let ((density, nu), rough) = (of, self.rough[piece]);
        let law = OfWall {
            nu,
            density,
            rough,
            film: self.kind.film(),
        };
        let star = star(speed, apart, nu, rough, self.friction[piece].max(1e-12));
        let apart = Dual::input(apart, 1);
        let y = star * apart / nu;
        let ratio = match y.v > 1e-6 {
            true => y / velocity_of(y, star * rough / nu),
            false => Dual::of(1.0),
        };
        let [omega, makes] = law.says(star, apart);
        let told = |v: Dual<2>| [v.v, v.d[0], v.d[1]];
        OfPiece {
            viscosity: told(ratio.at_least(1.0) * (density * nu)),
            omega: told(omega),
            makes: told(makes),
        }
    }
}

/// The friction velocity with its slopes with speed and distance. It is known by
/// `star law(star apart / nu) = speed`; the rounds that found it need not be gone through.
fn star(speed: f64, apart: f64, nu: f64, rough: f64, mut found: f64) -> Dual<2> {
    let gives = |found: f64| {
        let (s, a) = (Dual::<2>::input(found, 0), Dual::<2>::input(apart, 1));
        s * velocity_of(s * a / nu, s * rough / nu)
    };
    // Those rounds end at a millionth: a few steps more, for slopes that agree with it.
    for _ in 0..3 {
        let now = gives(found);
        let next = found - (now.v - speed) / now.d[0];
        if next.is_finite() && next > 0.5 * found && next < 2.0 * found {
            found = next;
        }
    }
    let gives = gives(found);
    // Fluid that stands: its friction begins with a root, whose slope has no end.
    if !(speed > 0.0 && gives.d[0] > 0.0 && found > 1e-9) {
        return Dual::of(found);
    }
    Dual {
        v: found,
        d: [1.0 / gives.d[0], -gives.d[1] / gives.d[0]],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::turbulence::law::{friction_velocity, velocity_law};
    use crate::Tuning;

    const FLUID: (f64, f64) = (1.3, 2e-5);

    fn of(kind: Kind) -> Followed {
        Followed {
            kind,
            values: [Vec::new(), Vec::new()],
            away: Vec::new(),
            friction: vec![0.0],
            rough: vec![0.0],
        }
    }

    /// In the film, in the layer, limited by the shear, and far from a wall.
    #[test]
    fn the_slopes_of_a_cell_are_those_of_small_steps() {
        let cells = [
            [0.02, 9000.0, 4000.0, 3900.0, -30.0, 3e-4, 5000.0],
            [0.3, 800.0, 260.0, 255.0, -2000.0, 5e-3, 60.0],
            [0.3, 150.0, 900.0, 880.0, 400.0, 0.02, 60.0],
            [0.05, 20.0, 3.0, 9.0, 4.0, 0.4, 1.0],
        ];
        for kind in [Kind::Usual, Kind::Tunable(Tuning::USUAL)] {
            for (at, wall) in cells.iter().flat_map(|c| [(*c, false), (*c, true)]) {
                let own = of(kind).cell(at, wall, FLUID);
                for i in 0..INPUTS {
                    let near = [1.0, -1.0].map(|sign| {
                        let mut to = at;
                        to[i] *= 1.0 + sign * 1e-6;
                        of(kind).cell(to, wall, FLUID).value
                    });
                    for (what, by) in own.by.iter().enumerate() {
                        let steps = (near[0][what] - near[1][what]) / (2e-6 * at[i]);
                        let size = (own.value[what] / at[i]).abs().max(steps.abs());
                        let off = (by[i] - steps).abs();
                        assert!(off <= 1e-5 * size, "{at:?} {what} {i}: {} {steps}", by[i]);
                    }
                }
            }
        }
    }

    /// The friction changes by more than the speed does: at 100 wall units from a smooth wall
    /// by 1.74730 times as much (worked by hand from the law).
    #[test]
    fn the_friction_of_a_wall_follows_its_law() {
        let (density, nu) = FLUID;
        let (star, apart) = (0.4, 100.0 * nu / 0.4);
        let speed = star * velocity_law(100.0, 0.0);
        for rough in [0.0, 1e-3] {
            let at = |speed: f64, apart: f64| {
                let mut own = of(Kind::Usual);
                own.rough = vec![rough];
                own.friction = vec![friction_velocity(speed, apart, nu, rough, 0.0)];
                own.piece(0, (speed, apart), (density, nu))
            };
            let own = at(speed, apart);
            // The pull is the viscosity times the speed over the distance.
            let grows = 1.0 + own.viscosity[1] * speed / own.viscosity[0];
            if rough == 0.0 {
                assert!((grows - 1.74730).abs() < 2e-4, "{grows}");
            }
            let all = |o: &OfPiece| [o.viscosity, o.omega, o.makes];
            for (i, step) in [(1, speed), (2, apart)] {
                let e = 1e-3 * step;
                let near = [e, -e].map(|e| match i {
                    1 => all(&at(speed + e, apart)),
                    _ => all(&at(speed, apart + e)),
                });
                for (what, own) in all(&own).iter().enumerate() {
                    let steps = (near[0][what][0] - near[1][what][0]) / (2.0 * e);
                    let size = steps.abs().max(1e-3 * (own[0] / step).abs());
                    let off = (own[i] - steps).abs();
                    assert!(off < 5e-3 * size, "{rough} {what} {i}: {} {steps}", own[i]);
                }
            }
        }
    }
}
