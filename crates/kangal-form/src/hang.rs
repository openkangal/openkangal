// SPDX-License-Identifier: AGPL-3.0-or-later
//! Nets that hang under their own weight.
//!
//! The method of force densities: with a given force per length in every
//! edge the shape follows from one linear system (Schek, "The force density
//! method for form finding and computation of general networks", 1974). The
//! densities are those of an even sheet in the flat net, so the result does
//! not depend on how the net is laid; the weight goes with the area each
//! point carries in the hanging shape, which takes a few rounds. A strip
//! found this way is a catenary.
//!
//! Points on a free edge move along the weight only: the outline stays as it
//! is drawn, and the edge needs a member for the pull across it.

use crate::equilibrium::{Couplings, Equilibrium, Ways};
use crate::forces::{outer, Forces};
use crate::net::{Found, Net, NetError};
use glam::{DMat3, DVec3};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hanging {
    /// The weight per area with its direction. A shell stands when it is
    /// found with the weight turned over: then all forces in it are the
    /// same with the other sign.
    pub weight: DVec3,
    /// How far the lowest point hangs below the held points nearest to the
    /// weight's direction. `None`: as far as `density` lets it.
    pub rise: Option<f64>,
    /// The force of the sheet per length and strain of the flat net; used
    /// when no rise is asked for.
    pub density: f64,
    pub rounds: usize,
    pub settled: f64,
}

impl Hanging {
    pub fn new(weight: DVec3, rise: f64) -> Hanging {
        Hanging {
            weight,
            rise: Some(rise),
            density: 1.0,
            rounds: 500,
            settled: 1e-8,
        }
    }

    fn check(&self) -> Result<(), NetError> {
        let good = |v: f64| v.is_finite() && v > 0.0;
        if !good(self.weight.length()) {
            return Err(NetError::Value("the weight"));
        }
        if !self.rise.is_none_or(good) {
            return Err(NetError::Value("the rise"));
        }
        if !good(self.density) || self.rounds == 0 || !good(self.settled) {
            return Err(NetError::Value("the force density"));
        }
        Ok(())
    }
}

/// The densities of an even sheet for each side of each triangle, and the
/// couplings they make.
fn densities(net: &Net) -> Result<(Vec<[f64; 3]>, Couplings), NetError> {
    let mut sides = Vec::with_capacity(net.triangles.len());
    let mut couplings = Vec::with_capacity(3 * net.triangles.len());
    for (t, triangle) in net.triangles.iter().enumerate() {
        let corners = net.corners(t);
        let area = net.turned_area(t).length();
        if area <= 0.0 {
            return Err(NetError::Collapses);
        }
        // Half the cotangent of the angle opposite to each side.
        let own = [0, 1, 2].map(|c| {
            let (a, b, o) = (corners[c], corners[(c + 1) % 3], corners[(c + 2) % 3]);
            (a - o).dot(b - o) / (4.0 * area)
        });
        for c in 0..3 {
            couplings.push((triangle[c], triangle[(c + 1) % 3], own[c]));
        }
        sides.push(own);
    }
    Ok((sides, couplings))
}

/// All directions inside the net, on a free edge the weight's alone.
fn ways(net: &Net, down: DVec3) -> Vec<Ways> {
    let (u, v) = down.any_orthonormal_pair();
    let mut out: Vec<Ways> = net
        .fixed
        .iter()
        .map(|f| if *f { Vec::new() } else { vec![down, u, v] })
        .collect();
    for (line, _) in net.lines().into_iter().filter(|l| l.1) {
        for n in line {
            out[n as usize].truncate(1);
        }
    }
    out
}

/// Finds the shape of `net` hanging as `hanging` says.
pub fn hang(net: &Net, hanging: &Hanging, stopped: &dyn Fn() -> bool) -> Result<Found, NetError> {
    hanging.check()?;
    let (sides, couplings) = densities(net)?;
    net.check_fixed()?;
    let down = hanging.weight.normalize();
    let ways = ways(net, down);
    let mut balance = Equilibrium::default();
    let deep = |points: &[DVec3]| {
        let held = points.iter().zip(&net.fixed).filter(|(_, f)| **f);
        let held = held
            .map(|(p, _)| p.dot(down))
            .fold(f64::NEG_INFINITY, f64::max);
        let all = points
            .iter()
            .map(|p| p.dot(down))
            .fold(f64::NEG_INFINITY, f64::max);
        all - held
    };
    let size = net.size();
    let mut own = net.clone();
    let mut density = hanging.density;
    for round in 1..=hanging.rounds {
        if stopped() {
            return Err(NetError::Stopped);
        }
        let mut loads = vec![DVec3::ZERO; net.points.len()];
        for (t, triangle) in own.triangles.iter().enumerate() {
            let part = hanging.weight * (own.turned_area(t).length() / (3.0 * density));
            for n in triangle {
                loads[*n as usize] += part;
            }
        }
        let moves = balance.moves(&own.points, &couplings, &loads, &ways)?;
        let moved = moves
            .iter()
            .map(|m| m.length())
            .fold(0.0, kangal_field::larger);
        if !moved.is_finite() || moved > 1e6 * size {
            return Err(NetError::NotSettled);
        }
        for (p, m) in own.points.iter_mut().zip(&moves) {
            *p += *m;
        }
        if let Some(rise) = hanging.rise {
            let now = deep(&own.points);
            if now <= 0.0 {
                return Err(NetError::NotSettled);
            }
            // The rise goes about as one over the density.
            density *= (now / rise).clamp(0.2, 5.0);
        }
        if moved < hanging.settled * size {
            return Ok(finish(own, &sides, density, round));
        }
    }
    Err(NetError::NotSettled)
}

fn finish(net: Net, sides: &[[f64; 3]], density: f64, rounds: usize) -> Found {
    let forces = sides
        .iter()
        .enumerate()
        .map(|(t, sides)| {
            let corners = net.corners(t);
            let turned = net.turned_area(t);
            let mut tensor = DMat3::ZERO;
            for c in 0..3 {
                let side = corners[(c + 1) % 3] - corners[c];
                tensor += outer(side, side) * (sides[c] * density);
            }
            Forces::of(tensor * (1.0 / turned.length()), turned.normalize_or_zero())
        })
        .collect();
    Found {
        area: net.area(),
        forces,
        rounds,
        net,
    }
}
