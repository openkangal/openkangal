// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the rules of the zones add to the balance of forces.

use super::medium::Medium;
use crate::blower::Blower;
use crate::mesh::Flat;
use crate::scheme::Cells;
use crate::{Axis, Fluid, Rule, Shape, Zone};
use glam::{DMat3, DVec3};

/// The cells of each zone.
pub(crate) struct ZoneShares {
    /// Cell, share of it inside, rule.
    parts: Vec<(usize, f64, Rule)>,
    /// The frame each cell is looked at from; empty when all stand still.
    frame: Vec<Option<Axis>>,
    /// m³/s with which the frame of the first and of the second cell sweeps
    /// through each face; empty when all stand still.
    swept: Vec<[f64; 2]>,
    swept_out: Vec<f64>,
    fans: Vec<Blower>,
    /// m³ of each cell, where there are such fans.
    volume: Vec<f64>,
}

impl ZoneShares {
    pub fn new(cells: &Cells, zones: &[Zone]) -> ZoneShares {
        let mut out = ZoneShares {
            parts: Vec::new(),
            frame: Vec::new(),
            swept: Vec::new(),
            swept_out: Vec::new(),
            fans: Vec::new(),
            volume: Vec::new(),
        };
        for z in zones {
            if let Rule::Turning(axis) = z.rule {
                out.frame.resize(cells.count(), None);
                for (f, c) in out.frame.iter_mut().zip(cells.centre) {
                    if z.shape.holds(*c) {
                        *f = Some(axis);
                    }
                }
                continue;
            }
            if let Rule::FanCurve(curve) = z.rule {
                let inside = cells.centre.iter().enumerate().map(|(i, c)| {
                    let volume = cells.volume[i];
                    (i, share(&z.shape, *c, &Extent::of(cells, i)) * volume)
                });
                out.fans.push(Blower {
                    curve,
                    cells: inside.filter(|c| c.1 > 0.0).collect(),
                });
                out.volume = cells.volume.to_vec();
                continue;
            }
            for (i, c) in cells.centre.iter().enumerate() {
                let share = share(&z.shape, *c, &Extent::of(cells, i));
                if share > 0.0 {
                    out.parts.push((i, share, z.rule));
                }
            }
        }
        if !out.frame.is_empty() {
            let through = |c: usize, at: DVec3, area: DVec3| {
                out.frame[c].map_or(0.0, |a| a.velocity(at).dot(area))
            };
            out.swept = (cells.inner())
                .map(|(i, a, b, _)| {
                    let f = &cells.faces[i];
                    let at = cells.centre[a] + f.start;
                    [through(a, at, f.area), through(b, at, f.area)]
                })
                .collect();
            out.swept_out = (cells.outer())
                .map(|(i, c, _)| {
                    let b = &cells.bounds[i];
                    through(c, cells.centre[c] + b.offset, b.area)
                })
                .collect();
        }
        out
    }

    /// The frame each cell is looked at from; empty when all stand still.
    pub fn frames(&self) -> &[Option<Axis>] {
        &self.frame
    }

    /// The flow through a face, kg/s, as the first and the second cell see it.
    pub fn seen(&self, face: usize, flux: f64, density: f64) -> [f64; 2] {
        match self.swept.get(face) {
            Some([a, b]) => [flux - density * a, flux - density * b],
            None => [flux, flux],
        }
    }

    pub fn seen_out(&self, bound: usize, flux: f64, density: f64) -> f64 {
        flux - density * self.swept_out.get(bound).copied().unwrap_or(0.0)
    }

    /// Walls that move into the fluid or away from it push it, and nothing passes them:
    /// `by`, m³/s, is what each piece of the boundary sweeps.
    pub fn swept_by_walls(&mut self, by: Vec<f64>) {
        self.swept_out = by;
    }

    /// Adds the forces of the zones, N/m³, and how strongly they hold the
    /// velocity: a force that grows with it, per m/s.
    pub fn act(&self, u: &[DVec3], medium: &Medium, force: &mut [DVec3], holds: &mut [f64]) {
        for &(i, share, rule) in &self.parts {
            match rule {
                Rule::Porous { viscous, inertial } => {
                    let speed = u[i].length();
                    let hold = (viscous * medium.viscosity[i]
                        + inertial * (0.5 * medium.density[i] * speed))
                        * share;
                    force[i] -= hold * u[i];
                    holds[i] += hold.max_element();
                }
                Rule::Fan {
                    direction,
                    rise,
                    thickness,
                } => force[i] += direction.normalize() * (rise / thickness * share),
                Rule::Guided { viscous, inertial } => {
                    let speed = u[i].length();
                    let hold = viscous * (medium.viscosity[i] * share)
                        + inertial * (0.5 * medium.density[i] * speed * share);
                    force[i] -= hold * u[i];
                    holds[i] += strongest(&hold);
                }
                Rule::Turning(_) | Rule::Heated(_) | Rule::FanCurve(_) => {}
            }
        }
        for fan in &self.fans {
            fan.act(u, &self.volume, force, holds);
        }
        // The velocity is that seen from outside, so of the forces of a
        // turning frame only its turning of the velocity is left.
        for (i, frame) in self.frame.iter().enumerate() {
            if let Some(a) = frame {
                force[i] -= a.rate.cross(u[i]) * medium.density[i];
            }
        }
    }

    /// How those forces change with the velocity of each cell; empty where there are none.
    pub fn pulls(&self, u: &[DVec3], fluid: Fluid) -> Vec<DMat3> {
        let porous = |r: &Rule| matches!(r, Rule::Porous { .. } | Rule::Guided { .. });
        if self.frame.is_empty() && !self.parts.iter().any(|p| porous(&p.2)) {
            return Vec::new();
        }
        let mut out = vec![DMat3::ZERO; u.len()];
        for &(i, share, rule) in &self.parts {
            if let Rule::Porous { viscous, inertial } = rule {
                let speed = u[i].length();
                let hold = viscous * fluid.viscosity + inertial * (0.5 * fluid.density * speed);
                out[i] -= DMat3::from_diagonal(hold * share);
                if speed > 0.0 {
                    let more = inertial * u[i] * (0.5 * fluid.density * share / speed);
                    out[i] -= DMat3::from_cols(more * u[i].x, more * u[i].y, more * u[i].z);
                }
            }
        }
        for &(i, share, rule) in &self.parts {
            if let Rule::Guided { viscous, inertial } = rule {
                let speed = u[i].length();
                let half = 0.5 * fluid.density * share;
                out[i] -= viscous * (fluid.viscosity * share) + inertial * (half * speed);
                if speed > 0.0 {
                    let more = inertial * u[i] * (half / speed);
                    out[i] -= DMat3::from_cols(more * u[i].x, more * u[i].y, more * u[i].z);
                }
            }
        }
        for (i, frame) in self.frame.iter().enumerate() {
            if let Some(a) = frame {
                let turned = |v: DVec3| a.rate.cross(v) * fluid.density;
                out[i] -= DMat3::from_cols(turned(DVec3::X), turned(DVec3::Y), turned(DVec3::Z));
            }
        }
        out
    }

    /// Heat made in each cell, W.
    pub fn heat(&self, cells: &Cells, made: &mut [f64]) {
        for &(i, share, rule) in &self.parts {
            if let Rule::Heated(q) = rule {
                made[i] += q * share * cells.volume[i];
            }
        }
    }
}

/// The strongest hold in any direction, or a little more.
fn strongest(hold: &DMat3) -> f64 {
    let row = |i| hold.row(i).abs().element_sum();
    row(0).max(row(1)).max(row(2))
}

/// The part of a cube of this size around `p` that lies in a body, `depth` telling
/// how deep. At the skin of the body it is looked at in smaller cubes, each cut
/// off flat.
fn within(depth: &dyn Fn(DVec3) -> f64, p: DVec3, size: f64) -> f64 {
    const ALONG: i32 = 4;
    let own = depth(p);
    // The corners are the farthest.
    if own.abs() >= 0.5 * 3f64.sqrt() * size {
        return f64::from(u8::from(own > 0.0));
    }
    let small = size / f64::from(ALONG);
    let at = |i: i32| (f64::from(i) + 0.5) * small - 0.5 * size;
    let mut sum = 0.0;
    for i in 0..ALONG {
        for j in 0..ALONG {
            for k in 0..ALONG {
                let q = p + DVec3::new(at(i), at(j), at(k));
                sum += (0.5 + depth(q) / small).clamp(0.0, 1.0);
            }
        }
    }
    sum / f64::from(ALONG.pow(3))
}

/// The same of a flat cell, `across` it and so `long` along its wall: in more places across.
fn within_flat(depth: &dyn Fn(DVec3) -> f64, p: DVec3, across: DVec3, long: f64) -> f64 {
    const ALONG: i32 = 4;
    const ACROSS: i32 = 8;
    let own = depth(p);
    if own.abs() >= 0.5 * (2.0 * long * long + across.length_squared()).sqrt() {
        return f64::from(u8::from(own > 0.0));
    }
    let (a, b) = across.normalize().any_orthonormal_pair();
    let at = |i: i32, of: i32| (f64::from(i) + 0.5) / f64::from(of) - 0.5;
    let mut count = 0;
    for i in 0..ALONG {
        for j in 0..ALONG {
            for k in 0..ACROSS {
                let aside = a * (at(i, ALONG) * long) + b * (at(j, ALONG) * long);
                count += i32::from(depth(p + aside + across * at(k, ACROSS)) > 0.0);
            }
        }
    }
    f64::from(count) / f64::from(ALONG * ALONG * ACROSS)
}

/// How large a cell is, whichever way it is looked at.
struct Extent<'a> {
    flat: &'a Flat,
    cell: usize,
    volume: f64,
}

impl<'a> Extent<'a> {
    fn of(cells: &Cells<'a>, cell: usize) -> Extent<'a> {
        Extent {
            flat: cells.flat,
            cell,
            volume: cells.volume[cell],
        }
    }

    /// m, along `way`.
    fn along(&self, way: DVec3) -> f64 {
        self.flat.along(self.cell, self.volume, way)
    }

    fn within(&self, depth: &dyn Fn(DVec3) -> f64, p: DVec3) -> f64 {
        match self.flat.of(self.cell) {
            Some(across) => within_flat(depth, p, across, self.flat.long(self.cell, self.volume)),
            None => within(depth, p, self.volume.cbrt()),
        }
    }
}

/// The part of a cell that lies in a body, `depth` telling how deep a place is in it.
pub(crate) fn share_of(cells: &Cells, cell: usize, depth: &dyn Fn(DVec3) -> f64) -> f64 {
    Extent::of(cells, cell).within(depth, cells.centre[cell])
}

/// The part of a cell of this size that lies in the shape. Along the axis of
/// a disc and along x, y, z of a box it is exact for a cube and for a flat cell that lies
/// square to them, so a thin filter or fan has its thickness whatever the cells.
fn share(shape: &Shape, p: DVec3, cell: &Extent) -> f64 {
    let overlap = |way: DVec3, at: f64, low: f64, high: f64| {
        let size = cell.along(way);
        ((at + 0.5 * size).min(high) - (at - 0.5 * size).max(low)).clamp(0.0, size) / size
    };
    match shape {
        Shape::Everywhere => 1.0,
        Shape::Body(depth) => cell.within(&*depth.0, p),
        Shape::Box { low, high } => (0..3)
            .map(|k| overlap(DVec3::AXES[k], p[k], low[k], high[k]))
            .product(),
        Shape::Cylinder { from, to, radius } => {
            let length = (*to - *from).length();
            let along = (*to - *from) / length;
            let t = (p - *from).dot(along);
            let inside = (p - *from - along * t).length() <= *radius;
            f64::from(u8::from(inside)) * overlap(along, t, 0.0, length)
        }
    }
}
