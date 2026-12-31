// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces on a core: they wrinkle, dimple over the cells, or the core crimps.
//!
//! Wrinkling: `k (Ef Ec Gc)^(1/3)`, `k` 0.825 for a face on a thick even core
//! by the course of an exponential, 0.909 by a line, about 0.5 as the usual
//! allowance for faces that are not flat (sources in the design note). Dimples
//! (`2 E / (1 - nu²) (t / s)²`, `s` the largest circle in a cell) and crimping
//! (`h² G / c`) after NASA CR-1457, equations 2.1-4 and 2.3-11.

use super::{larger, Exposure, Mode};
use crate::error::CompositeError;
use crate::laminate::{Laminate, Placed};
use crate::material::Kind;
use crate::response::Response;
use crate::turn::stress_to_layer;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WrinklingRule {
    /// `k` above.
    pub factor: f64,
}

impl WrinklingRule {
    pub const THEORY: WrinklingRule = WrinklingRule { factor: 0.825 };
    pub const ALLOWANCE: WrinklingRule = WrinklingRule { factor: 0.5 };
}

/// The pressure in a face at which it wrinkles.
pub fn wrinkling_stress(factor: f64, face: f64, core_through: f64, core_shear: f64) -> f64 {
    factor * (face * core_through * core_shear).cbrt()
}

/// Steps between the directions in which the faces are pushed.
const STEP: f64 = 5.0;

impl Laminate {
    /// The most exposed way in which a face gives way, over all directions of
    /// its pressure. `None` when there is no core or nothing pushes.
    pub fn sandwich(
        &self,
        response: &Response,
        rule: WrinklingRule,
    ) -> Result<Option<Exposure>, CompositeError> {
        let mut worst: Option<Exposure> = None;
        for (n, core) in self.layers().iter().enumerate() {
            if core.material.kind != Kind::Core {
                continue;
            }
            let faces = [self.face_below(n), self.face_above(n)];
            for face in faces.into_iter().filter(|f| !f.is_empty()) {
                for own in face_exposures(face, core, response, rule)? {
                    worst = Some(worst.map_or(own, |w| larger(w, own)));
                }
            }
            if let Some(own) = self.crimping(core, response) {
                worst = Some(worst.map_or(own, |w| larger(w, own)));
            }
        }
        Ok(worst.filter(|w| w.value > 0.0))
    }

    fn face_below(&self, core: usize) -> &[Placed] {
        let below = &self.layers()[..core];
        let from = below.iter().rposition(|l| l.material.kind == Kind::Core);
        &below[from.map_or(0, |n| n + 1)..]
    }

    fn face_above(&self, core: usize) -> &[Placed] {
        let above = &self.layers()[core + 1..];
        let to = above.iter().position(|l| l.material.kind == Kind::Core);
        &above[..to.unwrap_or(above.len())]
    }

    /// `N / (d² Gc / c)`: the whole slips sideways in short waves.
    fn crimping(&self, core: &Placed, response: &Response) -> Option<Exposure> {
        let forces = self.stiffness().forces(&[
            response.strain[0],
            response.strain[1],
            response.strain[2],
            response.curvature[0],
            response.curvature[1],
            response.curvature[2],
        ]);
        let c = core.thickness();
        let d = 0.5 * (self.thickness() + c);
        let mut worst = None;
        for angle in directions() {
            let push = -stress_to_layer([forces[0], forces[1], forces[2]], angle)[0];
            let own = Exposure {
                value: push.max(0.0) * c / (d * d * shear_along(core, angle)),
                mode: Mode::CoreCrimps,
            };
            worst = Some(worst.map_or(own, |w| larger(w, own)));
        }
        worst
    }
}

fn directions() -> impl Iterator<Item = f64> {
    (0..(180.0 / STEP) as usize).map(|n| (STEP * n as f64).to_radians())
}

/// The shear modulus of the core through its thickness along a direction of the
/// laminate.
fn shear_along(core: &Placed, angle: f64) -> f64 {
    let (s, c) = (angle - core.radians()).sin_cos();
    let own = &core.material.lamina;
    1.0 / (c * c / own.g13 + s * s / own.g23)
}

fn face_exposures(
    face: &[Placed],
    core: &Placed,
    response: &Response,
    rule: WrinklingRule,
) -> Result<Vec<Exposure>, CompositeError> {
    let values = core.material.core;
    let values = values.ok_or_else(|| core.material.missing("stiffness through the thickness"))?;
    let t: f64 = face.iter().map(Placed::thickness).sum();
    let mut stiff = [[0.0; 3]; 3];
    let mut mean = [0.0; 3];
    for l in face {
        let q = l.turned_stiffness();
        let mid = 0.5 * (l.z[0] + l.z[1]);
        let stress = crate::matrix::times(&q, &response.strain_at(mid));
        for i in 0..3 {
            mean[i] += stress[i] * l.thickness() / t;
            for j in 0..3 {
                stiff[i][j] += q[i][j] * l.thickness() / t;
            }
        }
    }
    let mut out = Vec::new();
    for angle in directions() {
        let push = -stress_to_layer(mean, angle)[0];
        if push <= 0.0 {
            continue;
        }
        // Straight crests: the waves strain the face along the push and do not
        // shear it. Free sideways, this is Young's modulus of an even face.
        let along = crate::turn::stiffness_to_laminate(&stiff, -angle);
        let young = along[0][0] - along[0][1] * along[1][0] / along[1][1];
        let limit = wrinkling_stress(rule.factor, young, values.e3, shear_along(core, angle));
        out.push(Exposure {
            value: push / limit,
            mode: Mode::FaceWrinkles,
        });
        if let Some(cell) = values.cell {
            // `E / (1 - nu²)` of an even face.
            let limit = 2.0 * along[0][0] * (t / cell).powi(2);
            out.push(Exposure {
                value: push / limit,
                mode: Mode::FaceDimples,
            });
        }
    }
    Ok(out)
}
