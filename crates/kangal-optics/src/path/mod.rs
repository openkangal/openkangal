// SPDX-License-Identifier: AGPL-3.0-or-later
//! Light on a way that bends (docs/design/bent-light.md): faces with a place
//! and axes of their own, met one after the other along a ray. A lens on one
//! axis is [`crate::lens::System`], which knows more of it.
//!
//! * [`BentPath::trace`]: a ray through the faces in their order;
//! * [`Near`]: what rays close to the base ray do: where light comes together
//!   in both directions, how the picture is turned;
//! * [`swung`]: what becomes of the direction the light swings in;
//! * [`ghosts`]: light thrown back twice.

mod ghosts;
mod near;
mod swing;

pub use ghosts::{ghosts, Ghost};
pub use near::{frame, Near};
pub use swing::{swung, Swung};

use crate::surface::{mirrored, unevenly, Coating, Profile, Ray};
use glam::{DMat3, DVec2, DVec3};

/// mm in a nm.
const NM: f64 = 1e-6;
/// Faces this near before a ray are met too: two in touch, mm.
const TOUCH: f64 = 1e-6;

/// Where a face ends, in its own plane.
#[derive(Clone, Debug, PartialEq)]
pub enum Rim {
    /// Nowhere.
    Free,
    /// So far from its middle, mm.
    Round(f64),
    /// It is covered by these, and a circle about a place limits it besides
    /// when one is given.
    Patches {
        tris: Vec<[DVec2; 3]>,
        within: Option<(DVec2, f64)>,
    },
}

impl Rim {
    /// Is `p` on the face?
    pub fn holds(&self, p: DVec2) -> bool {
        match self {
            Rim::Free => true,
            Rim::Round(r) => p.length() <= r + TOUCH,
            Rim::Patches { tris, within } => {
                let inside = |[a, b, c]: &[DVec2; 3]| {
                    let side = |a: DVec2, b: DVec2| (b - a).perp_dot(p - a);
                    let own = [side(*a, *b), side(*b, *c), side(*c, *a)];
                    // Rounding beside an edge opens no gap.
                    let near = 1e-9 * (*b - *a).length_squared().max((*c - *a).length_squared());
                    own.iter().all(|v| *v >= -near) || own.iter().all(|v| *v <= near)
                };
                let round = within.is_none_or(|(at, r)| p.distance(at) <= r + TOUCH);
                round && tris.iter().any(inside)
            }
        }
    }
}

/// Ruled lines: cuts of the face by planes square to its own x, all equally
/// far apart.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lines {
    pub per_mm: f64,
    /// It leans towards the x of the face when it is above 0.
    pub order: i32,
}

/// What a face does with light on this way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Does {
    /// It goes through; what is thrown back is lost.
    Through(Coating),
    /// It goes back at a mirror that keeps this part of it.
    Mirror(f64),
    /// It goes back inside glass, all of it beyond the critical angle.
    Inside(Coating),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Face {
    /// The middle of its shape.
    pub at: DVec3,
    /// Its own axes in columns; z is square to it in the middle.
    pub axes: DMat3,
    pub shape: Profile,
    pub rim: Rim,
    pub does: Does,
    pub lines: Option<Lines>,
    /// The indices on the side the light comes from and on the other one, by
    /// their place in the list a ray is followed with.
    pub media: [usize; 2],
}

impl Face {
    pub fn new(at: DVec3, axes: DMat3, shape: Profile, does: Does) -> Face {
        Face {
            at,
            axes,
            shape,
            rim: Rim::Free,
            does,
            lines: None,
            media: [0, 0],
        }
    }

    pub fn between(self, before: usize, behind: usize) -> Face {
        Face {
            media: [before, behind],
            ..self
        }
    }

    fn goes_back(&self) -> bool {
        !matches!(self.does, Does::Through(_))
    }

    fn own(&self, ray: &Ray) -> Ray {
        let back = self.axes.transpose();
        Ray {
            at: back * (ray.at - self.at),
            along: back * ray.along,
        }
    }

    /// Where `ray` meets the face, past its rim too: how far, and the place in
    /// its own axes.
    pub fn met(&self, ray: &Ray) -> Option<(f64, DVec3)> {
        let own = self.own(ray);
        let (far, _) = self.shape.meet(&own, None)?;
        Some((far, own.to(far)))
    }

    /// Turned about a line through `at` along `about`.
    pub fn turned(&self, at: DVec3, about: DVec3, angle: f64) -> Face {
        let turn = DMat3::from_axis_angle(about.normalize_or(DVec3::Z), angle);
        Face {
            at: at + turn * (self.at - at),
            axes: turn * self.axes,
            ..self.clone()
        }
    }
}

/// The colour a ray is followed with: its wavelength in nm and the index of
/// each medium.
#[derive(Clone, Copy, Debug)]
pub struct Light<'a> {
    pub nm: f64,
    pub indices: &'a [f64],
    /// The part of the light left after a mm of each medium: the exponent.
    pub losses: &'a [f64],
}

/// A face met on a way.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Step {
    pub face: usize,
    /// Does the light come from its other side?
    pub from_behind: bool,
    pub back: bool,
}

/// What happened to a ray at a face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounce {
    pub at: DVec3,
    /// Square to the face there, against the light.
    pub normal: DVec3,
    /// The directions before and after.
    pub before: DVec3,
    pub after: DVec3,
    /// The indices before it and beyond it.
    pub indices: [f64; 2],
}

/// The way of a ray.
#[derive(Clone, Debug, PartialEq)]
pub struct Walk {
    pub bounces: Vec<Bounce>,
    /// Where it goes on from the last face.
    pub ends: Ray,
    /// Index times length, with what the lines of a grating add, mm.
    pub way: f64,
    /// The part of the light that is left. Of lines nothing is counted.
    pub light: f64,
}

/// Why a ray ends, with the number of the face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ends {
    /// It passes by.
    Past(usize),
    Rim(usize),
    /// Lines have no such order at this angle.
    NoOrder(usize),
    /// It cannot get out of the glass there.
    Kept(usize),
}

impl Ends {
    pub fn face(self) -> usize {
        match self {
            Ends::Past(i) | Ends::Rim(i) | Ends::NoOrder(i) | Ends::Kept(i) => i,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BentPath {
    pub faces: Vec<Face>,
}

impl BentPath {
    /// Follows `ray` over all faces in their order.
    pub fn trace(&self, ray: &Ray, light: &Light, rims: bool) -> Result<Walk, Ends> {
        self.follow(self.steps(), ray, light, rims)
    }

    pub(crate) fn steps(&self) -> impl Iterator<Item = Step> + '_ {
        let of = |(face, f): (usize, &Face)| Step {
            face,
            from_behind: false,
            back: f.goes_back(),
        };
        self.faces.iter().enumerate().map(of)
    }

    /// Can the share of the light be told? Not where lines spread it.
    pub fn is_share_known(&self) -> bool {
        self.faces.iter().all(|f| f.lines.is_none())
    }

    pub(crate) fn follow(
        &self,
        steps: impl Iterator<Item = Step>,
        ray: &Ray,
        light: &Light,
        rims: bool,
    ) -> Result<Walk, Ends> {
        let mut out = Walk {
            bounces: Vec::new(),
            ends: *ray,
            way: 0.0,
            light: 1.0,
        };
        for step in steps {
            let i = step.face;
            let f = &self.faces[i];
            let own = f.own(&out.ends);
            let (far, normal) = f.shape.meet(&own, None).ok_or(Ends::Past(i))?;
            let hit = own.to(far);
            if rims && far < -TOUCH {
                return Err(Ends::Past(i));
            }
            if rims && !f.rim.holds(hit.truncate()) {
                return Err(Ends::Rim(i));
            }
            let [near, beyond] = match step.from_behind {
                true => [f.media[1], f.media[0]],
                false => f.media,
            };
            let (n1, n2) = (light.indices[near], light.indices[beyond]);
            out.way += n1 * far;
            out.light *= (-light.losses[near] * far.max(0.0)).exp();
            let cos = own.along.dot(normal);
            let share = match f.does {
                Does::Mirror(keeps) => keeps,
                Does::Through(c) | Does::Inside(c) => {
                    let parts = c.shares(n1, n2, cos, light.nm);
                    if step.back {
                        parts.reflected
                    } else {
                        parts.passed
                    }
                }
            };
            // The way gets longer from line to line.
            let rise = f
                .lines
                .map_or(0.0, |l| f64::from(l.order) * light.nm * NM * l.per_mm);
            out.way += rise * hit.x;
            let leaves = if step.back { n1 } else { n2 };
            let turned = unevenly(own.along, normal, n1, leaves, DVec3::X * rise);
            let turned = turned.ok_or(match f.lines {
                Some(_) => Ends::NoOrder(i),
                None => Ends::Kept(i),
            })?;
            let after = if step.back {
                mirrored(turned, normal)
            } else {
                turned
            };
            if f.lines.is_none() {
                out.light *= share;
            }
            let ends = Ray::new(f.at + f.axes * hit, f.axes * after);
            let against = if cos > 0.0 { -normal } else { normal };
            out.bounces.push(Bounce {
                at: ends.at,
                normal: f.axes * against,
                before: out.ends.along,
                after: ends.along,
                indices: [n1, n2],
            });
            out.ends = ends;
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests;
