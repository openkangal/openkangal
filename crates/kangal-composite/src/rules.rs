// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rules of good laminates (docs/design/composites.md has their sources).
//!
//! Layers are named by their number from the tool, counted from 0. A core
//! counts for symmetry and for nothing else.

use crate::error::CompositeError;
use crate::laminate::{Laminate, Placed};
use crate::material::Kind;
use crate::stack::{between, direction, same_direction, SAME_ANGLE};
use serde::{Deserialize, Serialize};

/// Which rules are looked at, with their limits.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rules {
    pub symmetric: bool,
    pub balanced: bool,
    /// Smallest share of the thickness in 0, ±45 (together) and 90.
    pub least_share: Option<f64>,
    /// Largest share in one direction.
    pub largest_share: Option<f64>,
    /// Equal layers on each other.
    pub together: Option<usize>,
    /// Both outer layers at 45 to the main direction.
    pub outer_45: bool,
    /// Largest angle between neighbours, degrees.
    pub neighbours: Option<f64>,
}

impl Default for Rules {
    fn default() -> Rules {
        Rules {
            symmetric: true,
            balanced: true,
            least_share: Some(0.1),
            largest_share: Some(0.6),
            together: Some(4),
            outer_45: true,
            neighbours: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Finding {
    /// Pairs that should be equal and are not, from the outside in.
    NotSymmetric {
        pairs: Vec<[usize; 2]>,
    },
    /// More thickness at `angle` than at `-angle` by `surplus`, in mm.
    NotBalanced {
        angle: f64,
        surplus: f64,
    },
    /// `angle`: 0, 45 (for both signs) or 90.
    ShareTooSmall {
        angle: f64,
        share: f64,
        least: f64,
    },
    ShareTooLarge {
        angle: f64,
        share: f64,
        largest: f64,
    },
    TooManyTogether {
        first: usize,
        count: usize,
        most: usize,
    },
    OuterNot45 {
        layer: usize,
    },
    Neighbours {
        lower: usize,
        angle: f64,
        largest: f64,
    },
}

/// The thickness in each direction; a fabric gives half to each thread.
pub fn shares(laminate: &Laminate) -> Vec<(f64, f64)> {
    let mut out: Vec<(f64, f64)> = Vec::new();
    let mut add = |angle: f64, t: f64| {
        let known = out.iter_mut().find(|(a, _)| same_direction(*a, angle));
        match known {
            Some((_, sum)) => *sum += t,
            None => out.push((direction(angle), t)),
        }
    };
    for l in laminate.layers() {
        match l.material.kind {
            Kind::OneDirection => add(l.angle, l.thickness()),
            Kind::Fabric => {
                add(l.angle, 0.5 * l.thickness());
                add(l.angle + 90.0, 0.5 * l.thickness());
            }
            Kind::Core | Kind::Even => {}
        }
    }
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

fn thickness_at(shares: &[(f64, f64)], angle: f64) -> f64 {
    let own = shares.iter().filter(|(a, _)| same_direction(*a, angle));
    own.map(|(_, t)| t).sum()
}

/// The same place in the laminate from both sides?
fn alike(a: &Placed, b: &Placed) -> bool {
    let turned = match a.material.kind {
        Kind::Even => 0.0,
        // The threads of a plain fabric are the same after a quarter turn.
        Kind::Fabric if a.material.lamina.e1 == a.material.lamina.e2 => {
            between(a.angle, b.angle).min(between(a.angle + 90.0, b.angle))
        }
        _ => between(a.angle, b.angle),
    };
    let t = a.thickness();
    a.material == b.material && (t - b.thickness()).abs() <= 1e-9 * t && turned < SAME_ANGLE
}

impl Rules {
    pub fn check(&self, laminate: &Laminate) -> Result<Vec<Finding>, CompositeError> {
        let mut out = Vec::new();
        if self.symmetric {
            symmetry(laminate, &mut out);
        }
        let shares = shares(laminate);
        let whole: f64 = shares.iter().map(|(_, t)| t).sum();
        if self.balanced {
            balance(&shares, whole, &mut out);
        }
        if whole > 0.0 {
            self.shares(&shares, whole, &mut out);
        }
        self.order(laminate, &mut out);
        Ok(out)
    }

    fn shares(&self, shares: &[(f64, f64)], whole: f64, out: &mut Vec<Finding>) {
        if let Some(least) = self.least_share {
            let both = thickness_at(shares, 45.0) + thickness_at(shares, -45.0);
            let own = [
                (0.0, thickness_at(shares, 0.0)),
                (45.0, both),
                (90.0, thickness_at(shares, 90.0)),
            ];
            for (angle, t) in own {
                let share = t / whole;
                if share < least - 1e-9 {
                    out.push(Finding::ShareTooSmall {
                        angle,
                        share,
                        least,
                    });
                }
            }
        }
        if let Some(largest) = self.largest_share {
            for (angle, t) in shares {
                let share = t / whole;
                if share > largest + 1e-9 {
                    out.push(Finding::ShareTooLarge {
                        angle: *angle,
                        share,
                        largest,
                    });
                }
            }
        }
    }

    fn order(&self, laminate: &Laminate, out: &mut Vec<Finding>) {
        let layers = laminate.layers();
        let fibres = |l: &Placed| matches!(l.material.kind, Kind::OneDirection | Kind::Fabric);
        if let Some(most) = self.together {
            let mut first = 0;
            for n in 1..=layers.len() {
                let goes_on = n < layers.len()
                    && layers[n].material == layers[first].material
                    && same_direction(layers[n].angle, layers[first].angle);
                if !goes_on {
                    if n - first > most && fibres(&layers[first]) {
                        out.push(Finding::TooManyTogether {
                            first,
                            count: n - first,
                            most,
                        });
                    }
                    first = n;
                }
            }
        }
        if self.outer_45 {
            let mut outer = vec![0, layers.len() - 1];
            outer.dedup();
            for n in outer {
                let l = &layers[n];
                if fibres(l) && !same_direction(l.angle.abs(), 45.0) {
                    out.push(Finding::OuterNot45 { layer: n });
                }
            }
        }
        if let Some(largest) = self.neighbours {
            for (n, pair) in layers.windows(2).enumerate() {
                let angle = between(pair[0].angle, pair[1].angle);
                let both = pair.iter().all(|l| l.material.kind == Kind::OneDirection);
                if both && angle > largest + SAME_ANGLE {
                    out.push(Finding::Neighbours {
                        lower: n,
                        angle,
                        largest,
                    });
                }
            }
        }
    }
}

fn symmetry(laminate: &Laminate, out: &mut Vec<Finding>) {
    let layers = laminate.layers();
    let n = layers.len();
    let pairs: Vec<[usize; 2]> = (0..n / 2)
        .map(|i| [i, n - 1 - i])
        .filter(|[a, b]| !alike(&layers[*a], &layers[*b]))
        .collect();
    if !pairs.is_empty() {
        out.push(Finding::NotSymmetric { pairs });
    }
}

fn balance(shares: &[(f64, f64)], whole: f64, out: &mut Vec<Finding>) {
    for (angle, _) in shares {
        let slanted = !same_direction(*angle, 0.0) && !same_direction(*angle, 90.0);
        let surplus = thickness_at(shares, *angle) - thickness_at(shares, -angle);
        if slanted && surplus > 1e-9 * whole {
            out.push(Finding::NotBalanced {
                angle: *angle,
                surplus,
            });
        }
    }
}
