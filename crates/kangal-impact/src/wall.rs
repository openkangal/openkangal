// SPDX-License-Identifier: AGPL-3.0-or-later
//! A thin body as the middle of its walls. Design:
//! `docs/design/walls-in-a-blow.md`.

use crate::vec3::V3;
use crate::{ImpactError, Spin};
use kangal_fe::nonlinear::Law;
use kangal_sheet::{Metal, YieldLaw};

/// Triangles in the middle of thin walls. Those that share a side go on into
/// each other: smoothly where they are drawn so, with a hinge along a drawn fold
/// or where more than two walls meet.
#[derive(Clone, Debug)]
pub struct Wall {
    pub name: String,
    pub points: Vec<V3>,
    pub triangles: Vec<[u32; 3]>,
    /// Of each triangle.
    pub thickness: Vec<f64>,
    /// Elastic, or metal that yields by a curve.
    pub law: Law,
    pub density: f64,
    /// Points through the thickness, 2 to 9.
    pub layers: usize,
    /// Outer sides that cannot turn, by their ends: there the wall goes on as its
    /// mirror image. Their nodes are held as those of other bodies.
    pub still: Vec<[u32; 2]>,
    pub velocity: V3,
    /// What each point has beside that at the start, as after a push; empty: none.
    pub started: Vec<V3>,
    pub spin: Option<Spin>,
}

impl Wall {
    /// At rest, of one thickness and with five points through it.
    pub fn new(
        name: &str,
        (points, triangles): (Vec<V3>, Vec<[u32; 3]>),
        thickness: f64,
        law: Law,
        density: f64,
    ) -> Wall {
        Wall {
            name: name.into(),
            thickness: vec![thickness; triangles.len()],
            points,
            triangles,
            law,
            density,
            layers: 5,
            still: Vec::new(),
            velocity: [0.0; 3],
            started: Vec::new(),
            spin: None,
        }
    }

    pub fn moving(mut self, velocity: V3) -> Wall {
        self.velocity = velocity;
        self
    }

    pub(crate) fn check(&self) -> Result<(), ImpactError> {
        let refuse = |what| Err(ImpactError::Input(what));
        let positive = |v: &f64| *v > 0.0 && v.is_finite();
        if self.triangles.is_empty() || !self.points.iter().flatten().all(|v| v.is_finite()) {
            return refuse("a wall needs triangles between points");
        }
        let there = |n: &u32| (*n as usize) < self.points.len();
        if !self.triangles.iter().flatten().all(there) {
            return refuse("a triangle of a wall names a point that is not there");
        }
        if self.thickness.len() != self.triangles.len() || !self.thickness.iter().all(positive) {
            return refuse("every triangle of a wall needs a thickness above zero");
        }
        if !positive(&self.density) {
            return refuse("every wall needs a density above zero");
        }
        if !(2..=9).contains(&self.layers) {
            return refuse("a wall is looked at in 2 to 9 points through its thickness");
        }
        if !(self.started.is_empty() || self.started.len() == self.points.len()) {
            return refuse(
                "a wall that starts with a speed at each point needs one for every point",
            );
        }
        let mut used = vec![false; self.points.len()];
        let named = self.triangles.iter().flatten();
        named.for_each(|n| used[*n as usize] = true);
        if used.contains(&false) {
            return refuse("a point of a wall has no triangle");
        }
        Ok(())
    }

    /// The metal of the walls, and the last plastic strain its curve speaks of.
    pub(crate) fn metal(&self) -> Result<(Metal, Option<f64>), ImpactError> {
        metal_of(&self.law, self.density)
    }
}

/// `law` as walls and bars take it, and the last plastic strain its curve speaks of.
pub(crate) fn metal_of(law: &Law, density: f64) -> Result<(Metal, Option<f64>), ImpactError> {
    let refuse = |what| Err(ImpactError::Input(what));
    let (young, poisson, curve, end) =
            match law {
                Law::Elastic { young, poisson } => (*young, *poisson, vec![[0.0, f64::MAX]], None),
                Law::Plastic {
                    young,
                    poisson,
                    hardening,
                } => {
                    if hardening.faster.is_some() {
                        return refuse(
                        "a thin wall or a bar does not get stronger with the speed of strain here: take \
                         the curve without it",
                    );
                    }
                    if hardening.kinematic != 0.0 {
                        return refuse(
                        "the yield limit of a thin wall or a bar grows and does not move: take the curve \
                         without its kinematic part",
                    );
                    }
                    let curve = hardening.points.clone();
                    (*young, *poisson, curve, hardening.last_strain())
                }
                _ => return refuse(
                    "a thin wall or a bar in a blow is elastic or yields by a curve: compute this material \
                     as a solid",
                ),
            };
    let metal = Metal {
        young,
        poisson,
        density,
        curve,
        yields: YieldLaw::even(),
    };
    if metal.check().is_err() {
        return refuse("the values of the material of a wall or a bar are not usable");
    }
    Ok((metal, end))
}
