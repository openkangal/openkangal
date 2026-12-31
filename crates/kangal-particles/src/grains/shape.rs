// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a grain looks like: a ball, or several balls that hold together and
//! may overlap, with edges as round as the balls; or a body with flat faces.
//! J. F. Favier et al., Shape representation of axi-symmetrical,
//! non-spherical particles in discrete element simulation using
//! multi-element model particles, Eng. Comput. 16 (1999).

use super::flat::Solid;
use crate::error::ParticleError;
use glam::{DMat3, DVec3};
use std::sync::Arc;

/// So many balls a grain has at most.
pub const MOST_BALLS: usize = 32;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ball {
    pub at: DVec3,
    pub radius: f64,
}

/// A grain about its middle of mass, along its main axes of inertia.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    balls: Vec<Ball>,
    /// m³.
    volume: f64,
    /// About the main axes, for a density of 1: m⁵.
    inertia: DVec3,
    /// How far it reaches from its middle, m.
    reach: f64,
    /// With flat faces; its one ball is only the room it needs then.
    solid: Option<Arc<Solid>>,
}

impl Shape {
    pub fn ball(radius: f64) -> Shape {
        let volume = 4.0 / 3.0 * std::f64::consts::PI * radius.powi(3);
        Shape {
            balls: vec![Ball {
                at: DVec3::ZERO,
                radius,
            }],
            volume,
            inertia: DVec3::splat(0.4 * volume * radius * radius),
            reach: radius,
            solid: None,
        }
    }

    /// A row of balls with round ends: seeds, tablets, cut wire.
    pub fn rod(radius: f64, length: f64) -> Result<Shape, ParticleError> {
        let way = length - 2.0 * radius;
        if way <= 0.0 {
            return ParticleError::input("a rod has to be longer than it is thick");
        }
        // At most one radius apart: the dents are 13 % of it.
        let gaps = (way / radius).ceil().max(1.0) as usize;
        let at = |i: usize| DVec3::X * (way * (i as f64 / gaps as f64 - 0.5));
        Shape::of((0..=gaps).map(|i| Ball { at: at(i), radius }).collect())
    }

    /// A block with rounded edges, `across` from side to side: balls at its
    /// eight corners and one in its middle.
    pub fn block(across: f64) -> Result<Shape, ParticleError> {
        let radius = 0.25 * across;
        let corner = |i: usize| {
            let side = |k: usize| if i >> k & 1 == 1 { radius } else { -radius };
            Ball {
                at: DVec3::new(side(0), side(1), side(2)),
                radius,
            }
        };
        let middle = Ball {
            at: DVec3::ZERO,
            radius: 0.5 * across,
        };
        Shape::of((0..8).map(corner).chain([middle]).collect())
    }

    /// Four balls that touch the middle: broken stone.
    pub fn stone(across: f64) -> Result<Shape, ParticleError> {
        // Corners at one radius from the middle.
        let radius = across / (2.0 + 8f64.sqrt() / 3f64.sqrt());
        let corners = [
            DVec3::ONE,
            DVec3::new(1.0, -1.0, -1.0),
            DVec3::new(-1.0, 1.0, -1.0),
            DVec3::new(-1.0, -1.0, 1.0),
        ];
        let ball = |c: DVec3| Ball {
            at: c * (radius / 3f64.sqrt()),
            radius,
        };
        Shape::of(corners.map(ball).to_vec())
    }

    /// Any balls; what they have in common counts once.
    pub fn of(balls: Vec<Ball>) -> Result<Shape, ParticleError> {
        let good = |b: &Ball| b.at.is_finite() && b.radius.is_finite() && b.radius > 0.0;
        if balls.is_empty() || balls.len() > MOST_BALLS || !balls.iter().all(good) {
            return ParticleError::input(format!(
                "a grain has 1 to {MOST_BALLS} balls, each with a size"
            ));
        }
        if let [one] = balls[..] {
            return Ok(Shape::ball(one.radius));
        }
        let (volume, middle, about) = measured(&balls);
        let (inertia, axes) = main_axes(about);
        let back = axes.transpose();
        let turned = |b: &Ball| Ball {
            at: back * (b.at - middle),
            radius: b.radius,
        };
        let balls: Vec<Ball> = balls.iter().map(turned).collect();
        let reach = |b: &Ball| b.at.length() + b.radius;
        Ok(Shape {
            reach: balls.iter().map(reach).fold(0.0, kangal_field::larger),
            balls,
            volume,
            inertia,
            solid: None,
        })
    }

    /// `count` balls in a row that touch: what `untied` makes a fibre of.
    pub fn row(radius: f64, count: usize) -> Result<Shape, ParticleError> {
        let at = |i: usize| DVec3::X * (radius * (2 * i) as f64);
        Shape::of((0..count).map(|i| Ball { at: at(i), radius }).collect())
    }

    /// A box with flat faces and sharp edges.
    pub fn sharp(size: DVec3) -> Result<Shape, ParticleError> {
        if !(size.is_finite() && size.min_element() > 0.0) {
            return ParticleError::input("a block has three sizes above 0");
        }
        let (points, faces) = Solid::block(size);
        Shape::solid(points, faces)
    }

    /// Any body without dents, of flat faces that look outwards.
    pub fn solid(points: Vec<DVec3>, faces: Vec<Vec<u32>>) -> Result<Shape, ParticleError> {
        let (solid, volume, middle, about) = Solid::of(points, faces)?;
        let (inertia, axes) = main_axes(about);
        let solid = solid.along(middle, axes);
        let [reach, _] = solid.spans();
        Ok(Shape {
            balls: vec![Ball {
                at: DVec3::ZERO,
                radius: reach,
            }],
            volume,
            inertia,
            reach,
            solid: Some(Arc::new(solid)),
        })
    }

    pub fn flat(&self) -> Option<&Solid> {
        self.solid.as_deref()
    }

    pub fn balls(&self) -> &[Ball] {
        &self.balls
    }

    pub fn volume(&self) -> f64 {
        self.volume
    }

    pub(crate) fn inertia(&self) -> DVec3 {
        self.inertia
    }

    pub fn reach(&self) -> f64 {
        self.reach
    }

    /// The radius of its smallest ball; of a body with flat faces how near the
    /// nearest one is.
    pub fn finest(&self) -> f64 {
        if let Some(solid) = &self.solid {
            return solid.spans()[1];
        }
        let radii = self.balls.iter().map(|b| b.radius);
        radii.fold(f64::INFINITY, f64::min)
    }

    /// The diameter of a ball as large as it.
    pub fn as_ball(&self) -> f64 {
        (6.0 * self.volume / std::f64::consts::PI).cbrt()
    }
}

/// So many layers the balls are measured in, along each axis.
const LAYERS: usize = 80;

/// Volume, middle and moments of inertia about it, for a density of 1. Along
/// one axis the balls are cut exactly, across it by columns.
fn measured(balls: &[Ball]) -> (f64, DVec3, DMat3) {
    let lo = balls
        .iter()
        .map(|b| b.at - b.radius)
        .fold(DVec3::INFINITY, DVec3::min);
    let hi = (balls.iter().map(|b| b.at + b.radius)).fold(DVec3::NEG_INFINITY, DVec3::max);
    let step = (hi - lo) / LAYERS as f64;
    let (mut volume, mut first) = (0.0, DVec3::ZERO);
    // xx, yy, zz, yz, xz, xy.
    let mut second = [0.0; 6];
    for i in 0..LAYERS * LAYERS {
        let x = lo.x + step.x * ((i % LAYERS) as f64 + 0.5);
        let y = lo.y + step.y * ((i / LAYERS) as f64 + 0.5);
        let mut spans: Vec<[f64; 2]> = Vec::new();
        for b in balls {
            let left = b.radius.powi(2) - (x - b.at.x).powi(2) - (y - b.at.y).powi(2);
            if left > 0.0 {
                spans.push([b.at.z - left.sqrt(), b.at.z + left.sqrt()]);
            }
        }
        spans.sort_by(|a, b| a[0].total_cmp(&b[0]));
        let mut end = f64::NEG_INFINITY;
        for [a, b] in spans {
            let a = a.max(end);
            if b <= a {
                continue;
            }
            end = b;
            let area = step.x * step.y;
            let l0 = area * (b - a);
            let l1 = area * (b * b - a * a) / 2.0;
            let l2 = area * (b.powi(3) - a.powi(3)) / 3.0;
            volume += l0;
            first += DVec3::new(x * l0, y * l0, l1);
            let own = [x * x * l0, y * y * l0, l2, y * l1, x * l1, x * y * l0];
            second.iter_mut().zip(own).for_each(|(s, v)| *s += v);
        }
    }
    let m = first / volume;
    let about = [
        m.x * m.x,
        m.y * m.y,
        m.z * m.z,
        m.y * m.z,
        m.x * m.z,
        m.x * m.y,
    ];
    let s: Vec<f64> = second
        .iter()
        .zip(about)
        .map(|(s, a)| s - volume * a)
        .collect();
    let inertia = DMat3::from_cols(
        DVec3::new(s[1] + s[2], -s[5], -s[4]),
        DVec3::new(-s[5], s[0] + s[2], -s[3]),
        DVec3::new(-s[4], -s[3], s[0] + s[1]),
    );
    (volume, m, inertia)
}

/// The values and axes (the columns, right-handed) of a symmetric matrix, by
/// turns that take one entry beside the diagonal away at a time (Jacobi).
fn main_axes(m: DMat3) -> (DVec3, DMat3) {
    let (mut m, mut axes) = (m, DMat3::IDENTITY);
    let whole = m.col(0).length() + m.col(1).length() + m.col(2).length();
    for round in 0..60 {
        let (p, q) = [(0, 1), (0, 2), (1, 2)][round % 3];
        let beside = m.col(q)[p];
        if beside.abs() <= 1e-15 * whole {
            continue;
        }
        let angle = 0.5 * (2.0 * beside).atan2(m.col(q)[q] - m.col(p)[p]);
        let (sin, cos) = angle.sin_cos();
        let mut turn = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        turn[p][p] = cos;
        turn[q][q] = cos;
        turn[p][q] = -sin;
        turn[q][p] = sin;
        let turn = DMat3::from_cols_array_2d(&turn);
        m = turn.transpose() * m * turn;
        axes *= turn;
    }
    (DVec3::new(m.col(0).x, m.col(1).y, m.col(2).z), axes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::PI;

    #[test]
    fn a_rod_of_many_balls_is_nearly_a_cylinder_with_round_ends() {
        let (r, l) = (1.0, 6.0);
        let gaps = 60;
        let at = |i: usize| DVec3::new(1.0, 2.0, 2.0) / 3.0 * (4.0 * i as f64 / 60.0) + DVec3::ONE;
        let rod = Shape::of(
            (0..=gaps)
                .map(|i| Ball {
                    at: at(i),
                    radius: r,
                })
                .collect(),
        );
        // More balls than allowed, so that the limit is seen too.
        assert!(rod.is_err());
        let rod = Shape::of(
            (0..=30)
                .map(|i| Ball {
                    at: at(2 * i),
                    radius: r,
                })
                .collect(),
        )
        .unwrap();
        let body = l - 2.0 * r;
        let volume = PI * r * r * body + 4.0 / 3.0 * PI * r.powi(3);
        assert!((rod.volume() / volume - 1.0).abs() < 5e-3);
        // About its own axis, the smallest: a cylinder and a ball.
        let least = rod.inertia().min_element();
        let own = 0.5 * PI * r.powi(4) * body + 0.4 * 4.0 / 3.0 * PI * r.powi(5);
        assert!((least / own - 1.0).abs() < 0.01, "{least} for {own}");
        // Across it, by the parts of the two half balls.
        let ball = 4.0 / 3.0 * PI * r.powi(3);
        let across = PI * r * r * body * (3.0 * r * r + body * body) / 12.0
            + ball * (0.4 * r * r + 0.375 * r * body + 0.25 * body * body);
        assert!((rod.inertia().max_element() / across - 1.0).abs() < 0.01);
        assert!((rod.reach() - 3.0).abs() < 0.01);
        // Its balls stand along one of the axes now.
        let far = rod.balls()[0].at;
        assert!((far.abs().max_element() - far.length()).abs() < 1e-3);
    }

    #[test]
    fn two_balls_apart_are_two_balls() {
        let pair = [-2.0, 2.0].map(|x| Ball {
            at: DVec3::new(x, 0.0, 0.0),
            radius: 1.0,
        });
        let pair = Shape::of(pair.to_vec()).unwrap();
        let ball = 4.0 / 3.0 * PI;
        assert!((pair.volume() / (2.0 * ball) - 1.0).abs() < 3e-3);
        let i = pair.inertia();
        assert!((i.min_element() / (2.0 * 0.4 * ball) - 1.0).abs() < 0.01);
        assert!((i.max_element() / (2.0 * ball * 4.4) - 1.0).abs() < 0.01);
    }

    #[test]
    fn a_sharp_block_is_one_body() {
        let block = Shape::sharp(DVec3::new(1.0, 3.0, 2.0)).unwrap();
        assert!((block.volume() - 6.0).abs() < 1e-12 && block.flat().is_some());
        let i = block.inertia();
        assert!((i.min_element() - 2.5).abs() < 1e-12 && (i.max_element() - 6.5).abs() < 1e-12);
        assert!((block.finest() - 0.5).abs() < 1e-12);
        assert!((block.reach() - 0.5 * 14f64.sqrt()).abs() < 1e-12);
        let row = Shape::row(0.5, 10).unwrap();
        assert!((row.reach() - 5.0).abs() < 1e-3 && row.balls().len() == 10);
    }

    #[test]
    fn the_named_shapes_are_as_large_as_they_say() {
        assert!((Shape::rod(1.0, 5.0).unwrap().reach() - 2.5).abs() < 1e-3);
        assert!(Shape::rod(1.0, 1.5).is_err());
        let block = Shape::block(2.0).unwrap();
        let low = (block.balls().iter()).map(|b| b.at.length() + b.radius);
        assert!((low.fold(0.0, kangal_field::larger) - (0.5 * 3f64.sqrt() + 0.5)).abs() < 1e-2);
        assert!(Shape::stone(2.0).unwrap().balls().len() == 4);
    }
}
