// SPDX-License-Identifier: AGPL-3.0-or-later
//! The order of layers at a place, and how it is changed.

use serde::{Deserialize, Serialize};

/// Angles closer than this (degrees) are the same direction.
pub const SAME_ANGLE: f64 = 0.01;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layer {
    /// In the list of ply materials.
    pub material: usize,
    /// Degrees from the first axis of the rosette, anticlockwise from the top.
    pub angle: f64,
    /// When it is not that of the material.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<f64>,
    /// Of a cloth as it was laid: the angle from warp to weft less 90 degrees.
    #[serde(default, skip_serializing_if = "is_none")]
    pub shear: f64,
}

fn is_none(v: &f64) -> bool {
    *v == 0.0
}

impl Layer {
    pub fn new(material: usize, angle: f64) -> Layer {
        Layer {
            material,
            angle,
            thickness: None,
            shear: 0.0,
        }
    }

    pub fn thick(self, thickness: f64) -> Layer {
        Layer {
            thickness: Some(thickness),
            ..self
        }
    }

    /// The same material, thickness and direction.
    pub fn same(&self, other: &Layer) -> bool {
        self.material == other.material
            && self.thickness == other.thickness
            && self.shear == other.shear
            && same_direction(self.angle, other.angle)
    }
}

/// The angle in (-90, 90].
pub fn direction(angle: f64) -> f64 {
    let a = angle.rem_euclid(180.0);
    if a > 90.0 {
        a - 180.0
    } else {
        a
    }
}

/// The smaller angle between two directions, 0 to 90.
pub fn between(a: f64, b: f64) -> f64 {
    let d = (a - b).rem_euclid(180.0);
    d.min(180.0 - d)
}

pub fn same_direction(a: f64, b: f64) -> bool {
    between(a, b) < SAME_ANGLE
}

/// Layers from the tool surface up.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
pub struct Stack {
    pub layers: Vec<Layer>,
}

impl Stack {
    pub fn new(layers: Vec<Layer>) -> Stack {
        Stack { layers }
    }

    /// One material in these directions.
    pub fn of(material: usize, angles: &[f64]) -> Stack {
        Stack::new(angles.iter().map(|a| Layer::new(material, *a)).collect())
    }

    /// Followed by itself in reverse. With `pivot` the last layer is the middle
    /// and stays single.
    pub fn mirrored(&self, pivot: bool) -> Stack {
        let mut layers = self.layers.clone();
        layers.extend(self.layers.iter().rev().skip(usize::from(pivot)));
        Stack { layers }
    }

    pub fn repeated(&self, times: usize) -> Stack {
        Stack {
            layers: self.layers.repeat(times),
        }
    }

    /// All directions turned by degrees.
    pub fn turned(&self, by: f64) -> Stack {
        let turn = |l: &Layer| Layer {
            angle: direction(l.angle + by),
            ..*l
        };
        Stack {
            layers: self.layers.iter().map(turn).collect(),
        }
    }

    /// Seen from the other side: the order reversed, and every angle with it.
    pub fn flipped(&self) -> Stack {
        let flip = |l: &Layer| Layer {
            angle: direction(-l.angle),
            // `+ 0.0`: no "-0".
            shear: -l.shear + 0.0,
            ..*l
        };
        Stack {
            layers: self.layers.iter().rev().map(flip).collect(),
        }
    }

    pub fn is_symmetric(&self) -> bool {
        let n = self.layers.len();
        (0..n / 2).all(|i| self.layers[i].same(&self.layers[n - 1 - i]))
    }
}
