// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where rays end: spots, the best focus, ray fans.

use super::beam::Sight;
use crate::error::OpticsError;
use glam::DVec3;

/// A ray behind the last surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct End {
    /// Its place in the stop, in parts of the opening.
    pub pupil: [f64; 2],
    /// The number of its colour.
    pub colour: usize,
    pub at: DVec3,
    pub along: DVec3,
    pub length: f64,
    /// The part that is left of it, times the weight of its colour.
    pub light: f64,
}

impl End {
    /// Where it crosses the plane at `z`.
    pub fn on(&self, z: f64) -> [f64; 2] {
        let far = (z - self.at.z) / self.along.z;
        let p = self.at + self.along * far;
        [p.x, p.y]
    }
}

/// The rays of one point of the object.
#[derive(Clone, Debug, PartialEq)]
pub struct Bundle {
    pub angle: f64,
    pub ends: Vec<End>,
    /// So many were sent; the others were stopped.
    pub sent: usize,
    /// The light they had together when they were sent.
    pub sent_light: f64,
}

/// The light of one point of the object in a plane.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    /// Its middle.
    pub middle: [f64; 2],
    /// The mean square distance of the light from the middle, as a radius.
    pub radius: f64,
    /// The farthest ray from the middle.
    pub farthest: f64,
    /// The part of the rays that come through, 0 to 1.
    pub through: f64,
}

/// So many rays make a spot at least.
const FEW: usize = 6;

impl Bundle {
    pub fn spot(&self, z: f64) -> Result<Spot, OpticsError> {
        if self.ends.len() < FEW {
            return Err(OpticsError::NoRays);
        }
        let all = self.ends.iter().map(|e| (e.on(z), e.light));
        let (mut light, mut middle) = (0.0, [0.0; 2]);
        for ([x, y], w) in all.clone() {
            light += w;
            middle[0] += w * x;
            middle[1] += w * y;
        }
        if light <= 0.0 {
            return Err(OpticsError::NoRays);
        }
        let middle = middle.map(|v| v / light);
        let away = |p: [f64; 2]| (p[0] - middle[0]).hypot(p[1] - middle[1]);
        let square: f64 = all.clone().map(|(p, w)| w * away(p).powi(2)).sum();
        Ok(Spot {
            middle,
            radius: (square / light).sqrt(),
            farthest: all.map(|(p, _)| away(p)).fold(0.0, kangal_field::larger),
            through: self.ends.len() as f64 / self.sent.max(1) as f64,
        })
    }

    /// The part of the light within each of `count` even distances from the
    /// middle of the spot, `(distance, part)`.
    pub fn gathered(&self, z: f64, count: usize) -> Result<Vec<[f64; 2]>, OpticsError> {
        let spot = self.spot(z)?;
        let mut away: Vec<(f64, f64)> = self
            .ends
            .iter()
            .map(|e| {
                let [x, y] = e.on(z);
                let far = (x - spot.middle[0]).hypot(y - spot.middle[1]);
                (far, e.light)
            })
            .collect();
        away.sort_by(|a, b| a.0.total_cmp(&b.0));
        let whole: f64 = away.iter().map(|a| a.1).sum();
        let mut out = vec![[0.0, 0.0]];
        let (mut sum, mut next) = (0.0, 0);
        for i in 1..=count {
            let r = spot.farthest * i as f64 / count as f64;
            while next < away.len() && away[next].0 <= r * (1.0 + 1e-12) {
                sum += away[next].1;
                next += 1;
            }
            out.push([r, (sum / whole).min(1.0)]);
        }
        Ok(out)
    }
}

/// The plane where the spots of all `bundles` are smallest together: the
/// square of the radius of a spot is a parabola over z.
pub fn best_focus(bundles: &[Bundle]) -> Result<f64, OpticsError> {
    let (mut with, mut square) = (0.0, 0.0);
    let start = bundles
        .iter()
        .find_map(|b| b.ends.first())
        .ok_or(OpticsError::NoRays)?
        .at
        .z;
    for b in bundles.iter().filter(|b| b.ends.len() >= FEW) {
        let mean = |of: &dyn Fn(&End) -> f64| {
            let light: f64 = b.ends.iter().map(|e| e.light).sum();
            b.ends.iter().map(|e| e.light * of(e)).sum::<f64>() / light
        };
        for axis in 0..2 {
            let slope = |e: &End| e.along[axis] / e.along.z;
            let place = |e: &End| e.on(start)[axis];
            let (s, p) = (mean(&slope), mean(&place));
            with += mean(&|e| (slope(e) - s) * (place(e) - p));
            square += mean(&|e| (slope(e) - s).powi(2));
        }
    }
    if square <= 0.0 {
        return Err(OpticsError::NoRays);
    }
    Ok(start - with / square)
}

/// How far rays land from the middle one, over their place in the stop.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Fan {
    /// In the plane of the axis and the object point: place, error along y.
    pub upright: Vec<[f64; 2]>,
    /// Square to it: place, error along x.
    pub level: Vec<[f64; 2]>,
}

impl Sight<'_> {
    /// The fans of colour `colour` under `angle` in the plane at `z`, `count`
    /// rays to each side.
    pub fn fan(&self, angle: f64, colour: usize, z: f64, count: usize) -> Result<Fan, OpticsError> {
        let own = self.colours.get(colour);
        let own = own.ok_or(OpticsError::Value("the colour"))?;
        // Errors of all colours count from the middle ray of the main one.
        let middle = self.past(angle, [0.0; 2], 0);
        let middle = middle.ok_or(OpticsError::NoRays)?.on(z);
        let mut fan = Fan::default();
        let count = count.max(1) as i32;
        for i in -count..=count {
            let p = f64::from(i) / f64::from(count);
            if let Some(e) = self.end(angle, [0.0, p], colour, own) {
                fan.upright.push([p, e.on(z)[1] - middle[1]]);
            }
            if let Some(e) = self.end(angle, [p, 0.0], colour, own) {
                fan.level.push([p, e.on(z)[0] - middle[0]]);
            }
        }
        Ok(fan)
    }
}
