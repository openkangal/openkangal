// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lenses: surfaces one after the other along the axis z, light running
//! towards +z until a mirror turns it.
//!
//! [`rows`] is the table a designer writes, [`System`] what rays go through,
//! [`first_order`] the focal length and the pupils, [`third_order`] the
//! aberrations of W. Welford's sums, [`beam`] and [`image`] real rays and
//! where they end, [`mounts`] what stands beside the lenses, [`field`] how
//! the picture changes from its middle to its edge, [`wave`] the wavefront
//! and the contrast of the image, [`point`] the image of a point, [`laser`]
//! a laser beam,
//! [`tolerance`] what errors of making do, [`improve`] the search for a
//! better lens.

mod aperture;
pub mod beam;
mod exchange;
pub mod field;
pub mod first_order;
pub mod image;
pub mod improve;
pub mod laser;
pub mod mounts;
pub mod point;
pub mod rows;
pub mod third_order;
pub mod tolerance;
pub mod wave;
mod zernike;

pub use aperture::width_for;
pub use beam::{even_places, Beam, Sight};
pub use field::Rule;
pub use first_order::FirstOrder;
pub use image::{best_focus, Bundle, End, Fan, Spot};
pub use laser::Laser;
pub use mounts::{Mounts, Ring, Walls};
pub use point::{image_of_point, PointImage};
pub use rows::{medium, Element, LensRow, Row};
pub use third_order::{third_order, Sums, NAMES as THIRD_ORDER_NAMES};
pub use wave::Wave;
pub use zernike::{zernike, NAMES as ZERNIKE_NAMES};

use crate::error::OpticsError;
use crate::glass::Medium;
use crate::polynomial::Bend;
use crate::surface::{mirrored, unevenly, Coating, Profile, Ray};
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// How a surface stands and looks beside its design: errors of making and
/// mounting, or what heat and forces did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Moved {
    /// The way of the vertex, mm.
    pub shift: DVec3,
    /// Turned about x and y through the vertex.
    pub tilt: [f64; 2],
    /// Height over the shape, mm.
    pub bend: Option<Bend>,
    /// What the path of light is longer by behind the surface than an even
    /// glass would make it, mm: an index that is not the same everywhere.
    pub path: Option<Bend>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Surface {
    /// Where its vertex stands on the axis.
    pub place: f64,
    pub shape: Profile,
    /// Light farther from the axis than this does not pass; endless without a
    /// rim.
    pub clear: f64,
    pub mirror: bool,
    /// Of a mirror `Given`, else the light is taken as reflected whole.
    pub coating: Coating,
    pub moved: Moved,
}

impl Surface {
    pub fn new(place: f64, shape: Profile, clear: f64) -> Surface {
        Surface {
            place,
            shape,
            clear,
            mirror: false,
            coating: Coating::Bare,
            moved: Moved::default(),
        }
    }

    /// From its own frame to that of the lens.
    fn frame(&self) -> (DMat3, DVec3) {
        let [a, b] = self.moved.tilt;
        let turn = DMat3::from_rotation_x(a) * DMat3::from_rotation_y(b);
        (turn, DVec3::Z * self.place + self.moved.shift)
    }
}

/// Surfaces and what is between them.
#[derive(Clone, Debug, PartialEq)]
pub struct System {
    pub surfaces: Vec<Surface>,
    /// One more than surfaces: before the first, between, after the last.
    /// After a mirror the same as before it.
    pub media: Vec<Medium>,
    /// The surface whose rim lets the beam through; a stop that stands
    /// alone is a plane with the same medium on both sides.
    pub stop: usize,
    /// What stands beside the surfaces.
    pub mounts: Arc<Mounts>,
}

/// A wavelength with the indices of the media for it.
#[derive(Clone, Debug, PartialEq)]
pub struct Colour {
    pub nm: f64,
    pub indices: Vec<f64>,
}

/// The way of a ray through a system.
#[derive(Clone, Debug, PartialEq)]
pub struct Path {
    /// Where it meets each surface.
    pub points: Vec<DVec3>,
    /// Its direction behind the last one.
    pub along: DVec3,
    /// The optical path n·s from its start to the last point, mm.
    pub length: f64,
    /// The part of its light that is left.
    pub light: f64,
}

/// Where a ray ends that does not come through, with the number of the
/// surface.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lost {
    /// It misses the surface.
    Past(usize),
    /// It runs into the rim.
    Rim(usize),
    /// It is reflected whole.
    Reflected(usize),
    /// A body beside the lenses stands in its way; the number of the body.
    Mount(usize),
}

/// Rays touch a rim in calculations that are only this exact, mm.
const RIM: f64 = 1e-9;

impl System {
    pub fn new(
        surfaces: Vec<Surface>,
        media: Vec<Medium>,
        stop: usize,
    ) -> Result<System, OpticsError> {
        if surfaces.is_empty() {
            return Err(OpticsError::Empty);
        }
        if media.len() != surfaces.len() + 1 {
            return Err(OpticsError::Value("the number of media"));
        }
        if stop >= surfaces.len() {
            return Err(OpticsError::Value("the stop"));
        }
        let sound = |s: &Surface| s.place.is_finite() && s.shape.curvature.is_finite();
        if !surfaces.iter().all(sound) {
            return Err(OpticsError::Value("a surface"));
        }
        Ok(System {
            surfaces,
            media,
            stop,
            mounts: Arc::default(),
        })
    }

    pub fn colour(&self, nm: f64) -> Result<Colour, OpticsError> {
        let indices = self.media.iter().map(|m| m.index(nm));
        Ok(Colour {
            nm,
            indices: indices.collect::<Result<_, _>>()?,
        })
    }

    /// The indices, negative where light runs against z: with them the
    /// formulas of paraxial optics hold behind mirrors too (Welford, 3.2).
    pub(crate) fn signed(&self, colour: &Colour) -> Vec<f64> {
        let mut sign = 1.0;
        let mut out = vec![colour.indices[0]];
        for (s, n) in self.surfaces.iter().zip(&colour.indices[1..]) {
            if s.mirror {
                sign = -sign;
            }
            out.push(sign * n);
        }
        out
    }

    /// Follows `ray` through all surfaces.
    pub fn trace(&self, ray: &Ray, colour: &Colour) -> Result<Path, Lost> {
        self.follow(ray, colour, self.surfaces.len(), true)
    }

    /// Follows `ray` through the first `count` surfaces, past their rims and
    /// what stands beside them unless `rims`.
    pub(crate) fn follow(
        &self,
        ray: &Ray,
        colour: &Colour,
        count: usize,
        rims: bool,
    ) -> Result<Path, Lost> {
        let mut now = *ray;
        let mut path = Path {
            points: Vec::with_capacity(count),
            along: ray.along,
            length: 0.0,
            light: 1.0,
        };
        for (i, s) in self.surfaces[..count].iter().enumerate() {
            let (turn, vertex) = s.frame();
            let back = turn.transpose();
            let own = Ray {
                at: back * (now.at - vertex),
                along: back * now.along,
            };
            let (far, normal) = s
                .shape
                .meet(&own, s.moved.bend.as_ref())
                .ok_or(Lost::Past(i))?;
            let hit = own.to(far);
            if rims && hit.x.hypot(hit.y) > s.clear + RIM {
                return Err(Lost::Rim(i));
            }
            if rims && self.media[i].is_air() {
                let from = if i == 0 { self.mounts.start(&now) } else { 0.0 };
                if let Some(body) = self.mounts.cuts(&now, [from, far]) {
                    return Err(Lost::Mount(body));
                }
            }
            let (n1, n2) = (colour.indices[i], colour.indices[i + 1]);
            path.length += n1 * far;
            path.light *= self.media[i].left_after(far.max(0.0));
            let (longer, rise) = match &s.moved.path {
                Some(b) => {
                    let (v, [dx, dy]) = b.value_and_slope(hit.x, hit.y);
                    (v, DVec3::new(dx, dy, 0.0))
                }
                None => (0.0, DVec3::ZERO),
            };
            path.length += longer;
            let along = if s.mirror {
                if let Coating::Given { reflects, .. } = s.coating {
                    path.light *= reflects;
                }
                mirrored(own.along, normal)
            } else {
                let cos = own.along.dot(normal);
                path.light *= s.coating.shares(n1, n2, cos, colour.nm).passed;
                unevenly(own.along, normal, n1, n2, rise).ok_or(Lost::Reflected(i))?
            };
            now = Ray {
                at: turn * hit + vertex,
                along: turn * along,
            };
            path.points.push(now.at);
        }
        if rims && count == self.surfaces.len() {
            if let Some(body) = self.mounts.cuts(&now, [0.0, self.mounts.end(&now)]) {
                return Err(Lost::Mount(body));
            }
        }
        path.along = now.along;
        Ok(path)
    }
}

#[cfg(test)]
mod field_tests;
#[cfg(test)]
mod tests;
