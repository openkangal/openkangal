// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layers as solids (docs/design/composites.md, "Layers in a solid"): the nine
//! constants of a layer, and one stuff in place of several.
//!
//! Strains and stresses here are `11 22 33 23 13 12`, shear strains engineering
//! ones; elsewhere in this crate they are `11 22 12`.

use crate::material::{Kind, Lamina, PlyMaterial};
use crate::matrix::{inverse, times as on, Matrix3 as M3, Matrix6};

type V3 = [f64; 3];
type V6 = [f64; 6];

/// In the layer, where layers on each other have the same strain, and through it,
/// where they have the same stress.
const IN: [usize; 3] = [0, 1, 5];
const THROUGH: [usize; 3] = [2, 3, 4];

fn times(a: &M3, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| (0..3).map(|k| a[i][k] * b[k][j]).sum()))
}

fn turned(a: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| a[j][i]))
}

fn sum(a: &M3, by: f64, b: &M3) -> M3 {
    std::array::from_fn(|i| std::array::from_fn(|j| a[i][j] + by * b[i][j]))
}

fn block(c: &Matrix6, rows: [usize; 3], columns: [usize; 3]) -> M3 {
    rows.map(|i| columns.map(|j| c[i][j]))
}

fn part(v: &V6, of: [usize; 3]) -> V3 {
    of.map(|i| v[i])
}

impl Lamina {
    /// Stress over strain of the layer as a solid. What is not known through it is
    /// as across the fibres: `e3` unless given, and the contraction there from `g23`
    /// of a body that is even round them. `None`: the constants are impossible.
    pub fn solid(&self, e3: Option<f64>) -> Option<Matrix6> {
        let (e3, nu13) = (e3.unwrap_or(self.e2), self.nu12);
        // Along 2 under a pull through it, or as woven threads leave it.
        let nu23 = (0.5 * self.e2 / self.g23 - 1.0).clamp(0.0, 0.5);
        let soft = [
            [1.0 / self.e1, -self.nu12 / self.e1, -nu13 / self.e1],
            [-self.nu12 / self.e1, 1.0 / self.e2, -nu23 / self.e2],
            [-nu13 / self.e1, -nu23 / self.e2, 1.0 / e3],
        ];
        let stiff = inverse(&soft)?;
        // Positive definite: the energy of every strain is above zero.
        let two = stiff[0][0] * stiff[1][1] - stiff[0][1] * stiff[1][0];
        if !(stiff[0][0] > 0.0 && two > 0.0 && stiff[2][2] > 0.0) {
            return None;
        }
        let mut out = [[0.0; 6]; 6];
        for i in 0..3 {
            out[i][..3].copy_from_slice(&stiff[i]);
        }
        [self.g23, self.g13, self.g12]
            .iter()
            .enumerate()
            .for_each(|(k, g)| out[3 + k][3 + k] = *g);
        Some(out)
    }
}

impl PlyMaterial {
    /// [`Lamina::solid`]; a core has its own modulus through it and does not get
    /// thinner when it is pulled along.
    pub fn solid(&self) -> Option<Matrix6> {
        match (self.kind, self.core) {
            (Kind::Core, Some(core)) => {
                let own = Lamina {
                    // An even foam keeps its contraction, a honeycomb has none.
                    nu12: if core.cell.is_some() {
                        0.0
                    } else {
                        self.lamina.nu12
                    },
                    ..self.lamina
                };
                own.solid(Some(core.e3))
            }
            _ => self.lamina.solid(None),
        }
    }
}

/// A layer in a pile, all in the same axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InPile {
    /// Its part of the height.
    pub share: f64,
    pub stiffness: Matrix6,
    /// The strain it takes without stress.
    pub free: V6,
}

/// Several layers as one stuff: the strains in the layers are the same in all, the
/// stresses through them too. For stiffness; the layers do not bend it.
#[derive(Clone, Debug, PartialEq)]
pub struct Pile {
    layers: Vec<Split>,
    pub stiffness: Matrix6,
    pub free: V6,
    /// Sum of the softness through the layers, turned round.
    through: M3,
    share: f64,
}

#[derive(Clone, Debug, PartialEq)]
struct Split {
    share: f64,
    /// Stress in the layer for a strain in it, nothing through it.
    flat: M3,
    /// Of the stress through it: what it gives in the layer.
    given: M3,
    /// The softness through it.
    soft: M3,
    free: V6,
}

impl Pile {
    /// `None`: a layer that gives way without a force, or none at all.
    pub fn new(layers: &[InPile]) -> Option<Pile> {
        let share: f64 = layers.iter().map(|l| l.share).sum();
        if share.is_nan() || share <= 0.0 {
            return None;
        }
        let split = |l: &InPile| {
            let soft = inverse(&block(&l.stiffness, THROUGH, THROUGH))?;
            let given = times(&block(&l.stiffness, IN, THROUGH), &soft);
            let across = block(&l.stiffness, THROUGH, IN);
            Some(Split {
                share: l.share / share,
                flat: sum(&block(&l.stiffness, IN, IN), -1.0, &times(&given, &across)),
                given,
                soft,
                free: l.free,
            })
        };
        let layers: Vec<Split> = layers.iter().map(split).collect::<Option<_>>()?;
        let zero = [[0.0; 3]; 3];
        let (mut soft, mut given, mut flat) = (zero, zero, zero);
        for l in &layers {
            soft = sum(&soft, l.share, &l.soft);
            given = sum(&given, l.share, &l.given);
            flat = sum(&flat, l.share, &l.flat);
        }
        let through = inverse(&soft)?;
        // `Coi`, which is `Cio` turned.
        let mixed = times(&through, &turned(&given));
        let inner = sum(&flat, 1.0, &times(&given, &mixed));
        let mut stiffness = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                stiffness[IN[i]][IN[j]] = inner[i][j];
                stiffness[THROUGH[i]][THROUGH[j]] = through[i][j];
                stiffness[THROUGH[i]][IN[j]] = mixed[i][j];
                stiffness[IN[j]][THROUGH[i]] = mixed[i][j];
            }
        }
        // Without stress as a whole its layers hold each other.
        let pull = |l: &Split| on(&l.flat, &part(&l.free, IN)).map(|v| l.share * v);
        let pulled = layers
            .iter()
            .map(pull)
            .fold([0.0; 3], |a, b| std::array::from_fn(|k| a[k] + b[k]));
        let within = on(&inverse(&flat)?, &pulled);
        let mut free = [0.0; 6];
        IN.iter().zip(within).for_each(|(i, v)| free[*i] = v);
        for l in &layers {
            let own = l.through(within, [0.0; 3]);
            THROUGH
                .iter()
                .zip(own)
                .for_each(|(i, v)| free[*i] += l.share * v);
        }
        Some(Pile {
            layers,
            stiffness,
            free,
            through,
            share,
        })
    }

    pub fn thickness(&self) -> f64 {
        self.share
    }

    /// The stress through the layers, `33 23 13`, for a strain of the whole.
    pub fn through(&self, strain: &V6) -> V3 {
        let within = part(strain, IN);
        let mut left = part(strain, THROUGH);
        for l in &self.layers {
            let own = l.through(within, [0.0; 3]);
            (0..3).for_each(|k| left[k] -= l.share * own[k]);
        }
        on(&self.through, &left)
    }

    /// The stress in layer `n` where the strain in the layers `11 22 12` is
    /// `within` and the stress through them `33 23 13`.
    pub fn in_layer(&self, n: usize, within: V3, through: V3) -> V6 {
        let l = &self.layers[n];
        let free = part(&l.free, IN);
        let own = on(&l.flat, &std::array::from_fn(|k| within[k] - free[k]));
        let more = on(&l.given, &through);
        let mut out = [0.0; 6];
        for k in 0..3 {
            out[IN[k]] = own[k] + more[k];
            out[THROUGH[k]] = through[k];
        }
        out
    }
}

impl Split {
    /// The strain through the layer, `33 23 13`.
    fn through(&self, within: V3, stress: V3) -> V3 {
        let free = part(&self.free, IN);
        let by = on(
            &turned(&self.given),
            &std::array::from_fn(|k| within[k] - free[k]),
        );
        let soft = on(&self.soft, &stress);
        let own = part(&self.free, THROUGH);
        std::array::from_fn(|k| soft[k] - by[k] + own[k])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// E1 : E2 = 25, and the rest of N. J. Pagano's laminate (1969).
    fn ply() -> Lamina {
        let e2 = 6894.76;
        Lamina {
            g13: 0.5 * e2,
            g23: 0.2 * e2,
            ..Lamina::new(25.0 * e2, e2, 0.25, 0.5 * e2)
        }
    }

    /// With all contractions 0.25, as that paper has them.
    fn solid(turned: bool) -> Matrix6 {
        let l = ply();
        let (a, b) = if turned { (l.e2, l.e1) } else { (l.e1, l.e2) };
        let mixed = |e: f64| -0.25 / e;
        // 12, 13, 23 of the turned one: 21 is 0.25 e2/e1.
        let twelve = mixed(l.e1);
        let (thirteen, other) = if turned {
            (mixed(l.e2), mixed(l.e1))
        } else {
            (mixed(l.e1), mixed(l.e2))
        };
        let soft = [
            [1.0 / a, twelve, thirteen],
            [twelve, 1.0 / b, other],
            [thirteen, other, 1.0 / l.e2],
        ];
        let stiff = inverse(&soft).unwrap();
        let mut out = [[0.0; 6]; 6];
        (0..3).for_each(|i| out[i][..3].copy_from_slice(&stiff[i]));
        let (g23, g13) = if turned {
            (l.g13, l.g23)
        } else {
            (l.g23, l.g13)
        };
        (out[3][3], out[4][4], out[5][5]) = (g23, g13, l.g12);
        out
    }

    fn even(stiffness: Matrix6, free: V6) -> InPile {
        InPile {
            share: 0.5,
            stiffness,
            free,
        }
    }

    fn near(a: f64, b: f64, part: f64) {
        assert!((a - b).abs() <= part * b.abs(), "{a}, not {b}");
    }

    /// Half 0, half 90 degrees as one stuff, by hand.
    #[test]
    fn two_crossed_layers_are_one_stuff() {
        let layers = [even(solid(false), [0.0; 6]), even(solid(true), [0.0; 6])];
        let c = Pile::new(&layers).unwrap().stiffness;
        let normal: M3 = std::array::from_fn(|i| std::array::from_fn(|j| c[i][j]));
        let s = inverse(&normal).unwrap();
        near(1.0 / s[0][0], 89823.2903, 1e-8);
        near(1.0 / s[1][1], 89823.2903, 1e-8);
        near(1.0 / s[2][2], 7290.9473, 1e-8);
        near(c[4][4], 1969.931_428_6, 1e-9);
        near(c[5][5], 3447.38, 1e-9);
        near(-s[0][1] / s[0][0], 0.0192308, 1e-5);
        near(-s[0][2] / s[0][0], 0.2777617, 1e-6);
    }

    /// The stresses of the layers add up to that of the whole, with and without a
    /// strain of their own; without a load they hold each other.
    #[test]
    fn the_stresses_of_the_layers_add_up() {
        let own = [1e-4, 2e-3, 2e-3, 0.0, 0.0, 0.0];
        let other = [2e-3, 1e-4, 2e-3, 0.0, 0.0, 0.0];
        let pile = Pile::new(&[even(solid(false), own), even(solid(true), other)]).unwrap();
        for strain in [pile.free, [1e-3, -2e-3, 5e-4, 1e-3, 2e-3, -7e-4]] {
            let within = [strain[0], strain[1], strain[5]];
            let through = pile.through(&strain);
            let both = [0, 1].map(|n| pile.in_layer(n, within, through));
            for i in 0..6 {
                let mean = 0.5 * (both[0][i] + both[1][i]);
                let left = |j: usize| strain[j] - pile.free[j];
                let want: f64 = (0..6).map(|j| pile.stiffness[i][j] * left(j)).sum();
                assert!((mean - want).abs() < 1e-9, "{i}: {mean} {want}");
            }
        }
    }

    /// A layer that is alike in every direction is that body.
    #[test]
    fn an_even_layer_is_an_even_body() {
        let c = Lamina::even(1000.0, 0.3).solid(None).unwrap();
        near(c[0][0], 1000.0 * 0.7 / (1.3 * 0.4), 1e-12);
        near(c[0][2], 1000.0 * 0.3 / (1.3 * 0.4), 1e-12);
        near(c[1][2], c[0][2], 1e-12);
    }
}
