// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rays close to a base ray. A path that bends has no axis, so no radii to
//! reckon with: eight rays beside the base ray say how places and slopes
//! across it go over into one another.

use super::{BentPath, Ends, Light, Step};
use crate::surface::Ray;
use glam::{DMat2, DVec2, DVec3};

/// How far the rays go beside the base ray, mm and slope. Less and rounding
/// shows, more and the errors of third order do.
const BESIDE: f64 = 1e-3;
/// Less power than this, 1/mm, is none.
const NONE: f64 = 1e-9;

/// The level and the upright direction across `along`: seen along the light,
/// x to the left and y up as far as it goes.
pub fn frame(along: DVec3) -> [DVec3; 2] {
    let up = if along.z.abs() < 0.9 {
        DVec3::Z
    } else {
        DVec3::Y
    };
    let y = up.reject_from(along).normalize();
    [y.cross(along), y]
}

/// The places and slopes behind the last face, by those before the first one:
/// `place' = places·place + by_slope·slope`, `slope' = bends·place +
/// slopes·slope`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Near {
    pub places: DMat2,
    pub by_slope: DMat2,
    pub bends: DMat2,
    pub slopes: DMat2,
}

impl Near {
    pub fn of(path: &BentPath, base: &Ray, light: &Light) -> Result<Near, Ends> {
        Near::over(path, &|| Box::new(path.steps()), base, light)
    }

    pub(super) fn over<'p>(
        path: &'p BentPath,
        steps: &dyn Fn() -> Box<dyn Iterator<Item = Step> + 'p>,
        base: &Ray,
        light: &Light,
    ) -> Result<Near, Ends> {
        let ends = path.follow(steps(), base, light, false)?.ends;
        let (before, after) = (frame(base.along), frame(ends.along));
        let seen = |place: DVec2, slope: DVec2| -> Result<[DVec2; 2], Ends> {
            let over = |v: DVec2| before[0] * v.x + before[1] * v.y;
            let ray = Ray::new(base.at + over(place), base.along + over(slope));
            let out = path.follow(steps(), &ray, light, false)?.ends;
            // In the plane through the last place of the base ray.
            let ahead = out.along.dot(ends.along);
            let at = out.to((ends.at - out.at).dot(ends.along) / ahead) - ends.at;
            let across = |v: DVec3| DVec2::new(v.dot(after[0]), v.dot(after[1]));
            Ok([across(at), across(out.along) / ahead])
        };
        let mut columns = [[DVec2::ZERO; 2]; 4];
        for (k, own) in columns.iter_mut().enumerate() {
            let by = if k % 2 == 0 { DVec2::X } else { DVec2::Y } * BESIDE;
            let of = |by: DVec2| match k {
                0 | 1 => seen(by, DVec2::ZERO),
                _ => seen(DVec2::ZERO, by),
            };
            let (more, less) = (of(by)?, of(-by)?);
            *own = [0, 1].map(|i| (more[i] - less[i]) / (2.0 * BESIDE));
        }
        let part = |k: usize, i: usize| DMat2::from_cols(columns[k][i], columns[k + 1][i]);
        Ok(Near {
            places: part(0, 0),
            by_slope: part(2, 0),
            bends: part(0, 1),
            slopes: part(2, 1),
        })
    }

    /// Places and slopes behind for light from a point so far before the
    /// base ray's start (infinite: from far away), by the place it starts at
    /// or, near by, by its slope.
    fn from(&self, distance: f64) -> [DMat2; 2] {
        if distance.is_finite() {
            [
                self.places * distance + self.by_slope,
                self.bends * distance + self.slopes,
            ]
        } else {
            [self.places, self.bends]
        }
    }

    /// Where light from a point comes together, along the last ray from its
    /// last face on: the places of the two short lines, the nearer one
    /// first. One alone where light stays even in one direction.
    pub fn foci(&self, distance: f64) -> Vec<f64> {
        let [a, c] = self.from(distance);
        // The determinant of a + t·c.
        let square = c.determinant();
        let (ax, ay, cx, cy) = (a.x_axis, a.y_axis, c.x_axis, c.y_axis);
        let line = ax.x * cy.y + ay.y * cx.x - ay.x * cx.y - ax.y * cy.x;
        let whole = a.determinant();
        let size = c.x_axis.length().max(c.y_axis.length());
        let mut out = Vec::new();
        if square.abs() > NONE * size.max(NONE) {
            let half = -0.5 * line / square;
            let left = half * half - whole / square;
            // Rounding of a round picture, whose two are one.
            if left >= -1e-9 * half * half {
                let root = left.max(0.0).sqrt();
                out = vec![half - root, half + root];
            }
        } else if line.abs() > NONE {
            out = vec![-whole / line];
        }
        out
    }

    /// The two focal lengths, mm, the longer one first; infinite where light
    /// is not bent.
    pub fn focal(&self) -> [f64; 2] {
        let c = self.bends;
        let sum = c.x_axis.length_squared() + c.y_axis.length_squared();
        let det = c.determinant().abs();
        let root = (sum * sum - 4.0 * det * det).max(0.0).sqrt();
        let largest = (0.5 * (sum + root)).sqrt();
        let least = if largest > 0.0 { det / largest } else { 0.0 };
        [least, largest].map(|v| if v > NONE { 1.0 / v } else { f64::INFINITY })
    }

    /// The picture `at` so far behind the last face, or as an eye behind it
    /// sees it (`None`), for things so far away: by what angle it is turned
    /// against the thing, seen along the light and in the frames of the two
    /// ends (clockwise above 0), and whether left and right are swapped besides.
    pub fn picture(&self, at: Option<f64>) -> (f64, bool) {
        // By the slope of the light of a far point.
        let map = match at {
            Some(t) => self.by_slope + self.slopes * t,
            None => self.slopes,
        };
        let swapped = map.determinant() < 0.0;
        let x = if swapped { -map.x_axis } else { map.x_axis };
        // The turn nearest to the map.
        let turn = (x.y - map.y_axis.x).atan2(x.x + map.y_axis.y);
        // On a screen light from the left lands right.
        let turn = match at {
            Some(_) => turn + std::f64::consts::PI,
            None => turn,
        };
        let whole = std::f64::consts::TAU;
        let turn = turn.rem_euclid(whole);
        (
            if turn > 0.5 * whole {
                turn - whole
            } else {
                turn
            },
            swapped,
        )
    }

    /// How large the spot of a thin beam is `at` behind the last face,
    /// against its size at the start: a ratio of areas.
    pub(super) fn area(&self, distance: f64, at: f64) -> f64 {
        let [a, c] = self.from(distance);
        let near = if distance.is_finite() { distance } else { 1.0 };
        (a + c * at).determinant().abs() / (near * near)
    }
}
