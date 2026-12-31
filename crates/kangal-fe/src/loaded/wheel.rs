// SPDX-License-Identifier: AGPL-3.0-or-later
//! Studies of a whole wheel on one of its sectors: the static state under
//! loads that every sector has alike, and the modes by nodal diameters.

use super::assembled::Assembled;
use super::parts::Added;
use super::{loaded_modes, lower_buckling, BucklingRequest, Following, LoadedError, LoadedRequest};
use super::{Prestress, Sector, Subject, Whirl};
use crate::system::SolveOptions;
use crate::{load_vector, Solution};
use kangal_linsolve::Operator;

/// The static state of a sector.
#[derive(Clone, Debug)]
pub struct SectorState {
    /// Displacements and the forces of supports and neighbours, for
    /// [`crate::recover`].
    pub solution: Solution,
    /// What is left of the equations over the loads.
    pub remainder: f64,
}

/// Solves the wheel under the loads of the sector's problem, the same on every
/// sector (spin, pressure on the blades, warming as forces). Something must
/// hold it along and around the axis.
pub fn wheel_state(sector: Sector, options: &SolveOptions) -> Result<SectorState, LoadedError> {
    sector.check(0)?;
    let load = load_vector(sector.mesh, sector.problem)?;
    let subject = Subject::Wave { sector, h: 0 };
    let assembled = Assembled::new(&subject, &Added::default(), options)
        .map_err(|e| super::buckling::not_positive(e, false))?;
    let b = assembled.gather(&load);
    let q = assembled
        .solve_all(std::slice::from_ref(&b), options.stopped)?
        .swap_remove(0);
    let mut left = vec![0.0; b.len()];
    assembled.apply(&q, &mut left);
    let size = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    let off: Vec<f64> = left.iter().zip(&b).map(|(a, b)| a - b).collect();
    let displacement = assembled.expand(&q);
    // K u - f at every node: nothing inside, on held and cut faces and on beds
    // what they carry.
    let k = crate::assembly::stiffness(
        sector.mesh,
        &sector.problem.laws(sector.mesh)?,
        &std::collections::BTreeMap::new(),
        &crate::assembly::Graph::of(sector.mesh)?,
        options.stopped,
    )?;
    let mut reaction = vec![0.0; load.len()];
    k.apply(&displacement, &mut reaction);
    reaction.iter_mut().zip(&load).for_each(|(r, f)| *r -= f);
    let whole = size(&b);
    Ok(SectorState {
        solution: Solution {
            displacement,
            reaction,
        },
        remainder: if whole > 0.0 { size(&off) / whole } else { 0.0 },
    })
}

/// What is asked for.
#[derive(Clone, Copy, Debug)]
pub struct WheelRequest<'a> {
    /// Mass per volume in the units of the model: t/mm³ with mm, N and MPa.
    pub density: f64,
    /// How many modes of every nodal diameter.
    pub count: usize,
    /// The nodal diameters looked at, each at most half the number of sectors.
    pub diameters: &'a [usize],
    /// The state of the sector, of [`wheel_state`].
    pub stress: Option<&'a Prestress>,
    /// rad/s about the axis of the sector.
    pub speed: f64,
}

/// A mode of the wheel.
#[derive(Clone, Debug)]
pub struct WheelMode {
    pub diameters: usize,
    /// Seen from the wheel, rad/s.
    pub omega: f64,
    /// The two copies of the sector; `im` is empty for 0 and for half the
    /// number of sectors. Other pieces by [`super::of_piece`]. For a modal
    /// mass of 1 of both together.
    pub re: Vec<f64>,
    pub im: Vec<f64>,
    /// Which way the wave runs around the wheel, seen from it: 1 with the
    /// turning, -1 against it, 0 for the pair at rest that stands for both.
    pub runs: i8,
    pub remainder: f64,
}

impl WheelMode {
    /// The frequency a sensor at rest beside the wheel hears, rad/s, of the
    /// wave that runs this way.
    pub fn from_outside(&self, speed: f64) -> f64 {
        (self.omega + f64::from(self.runs) * self.diameters as f64 * speed).abs()
    }
}

/// A way the wheel gives way, with a number of waves around it.
#[derive(Clone, Debug)]
pub struct WheelBuckle {
    pub diameters: usize,
    pub factor: f64,
    /// The two copies of the sector as in [`WheelMode`], the longest 1.
    pub re: Vec<f64>,
    pub im: Vec<f64>,
    pub remainder: f64,
}

/// What [`wheel_buckling`] gives.
#[derive(Clone, Debug)]
pub struct WheelBuckling {
    /// By the number of waves, then by rising factor.
    pub found: Vec<WheelBuckle>,
    pub beyond: f64,
    pub complete: bool,
    /// See [`super::Buckling::one_sided`]; the largest of all waves.
    pub one_sided: f64,
    /// For one of the waves at least the pressures were taken to keep their
    /// direction ([`super::lower_buckling`]).
    pub keeps: bool,
}

/// The smallest `count` factors above zero for each of `diameters`, for loads
/// that are the same on every sector and all grow together. `state` is that of
/// [`wheel_state`] under them, `following` those pressures that stay square
/// to their faces, `density` that of a wheel that turns. Where the rim of a pressed
/// face can move the answer is that of [`super::lower_buckling`].
pub fn wheel_buckling(
    sector: Sector,
    state: &Prestress,
    diameters: &[usize],
    count: usize,
    following: &[Following],
    density: f64,
    options: &SolveOptions,
) -> Result<WheelBuckling, LoadedError> {
    let mut out = WheelBuckling {
        found: Vec::new(),
        beyond: f64::INFINITY,
        complete: true,
        one_sided: 0.0,
        keeps: false,
    };
    for &h in diameters {
        sector.check(h)?;
        let copies = sector.copies(h);
        let growing = vec![state.clone(); copies];
        let request = BucklingRequest {
            growing: &growing,
            growing_pressures: following,
            densities: &vec![density; copies],
            // Every way of a wave comes twice, turned by a quarter of it.
            positive: copies * count,
            ..BucklingRequest::default()
        };
        let own = lower_buckling(Subject::Wave { sector, h }, &request, options)?;
        out.beyond = out.beyond.min(own.beyond);
        out.complete &= own.complete;
        out.one_sided = out.one_sided.max(own.one_sided);
        out.keeps |= own.keeps;
        for m in own.modes.iter().step_by(copies) {
            let (re, im) = m.shape.split_at(3 * sector.mesh.nodes.len());
            out.found.push(WheelBuckle {
                diameters: h,
                factor: m.factor,
                re: re.to_vec(),
                im: im.to_vec(),
                remainder: m.remainder,
            });
        }
    }
    Ok(out)
}

/// The modes of the wheel by nodal diameters and rising frequency. While it
/// turns, a pair splits into a wave with and one against the turning.
pub fn wheel_modes(
    sector: Sector,
    request: &WheelRequest,
    options: &SolveOptions,
) -> Result<Vec<WheelMode>, LoadedError> {
    let mut out = Vec::new();
    for &h in request.diameters {
        sector.check(h)?;
        let copies = sector.copies(h);
        let stress = request.stress.map(|s| vec![s.clone(); copies]);
        let turning = (request.speed != 0.0).then_some(super::Turning {
            axis: sector.axis,
            speed: request.speed,
        });
        let inner = LoadedRequest {
            densities: &vec![request.density; copies],
            count: copies * request.count,
            stress: stress.as_deref(),
            turning,
        };
        let found = loaded_modes(Subject::Wave { sector, h }, &inner, options)?;
        let split = |shape: &[f64]| {
            let (re, im) = shape.split_at(3 * sector.mesh.nodes.len());
            (re.to_vec(), im.to_vec())
        };
        if let (2, Some(coriolis)) = (copies, &found.coriolis) {
            for w in coriolis.whirls()? {
                let (re, im, runs) = wave(&w, &found.modes, sector.mesh.nodes.len());
                out.push(WheelMode {
                    diameters: h,
                    omega: w.omega,
                    re,
                    im,
                    runs,
                    remainder: kangal_field::largest(found.modes.iter().map(|m| m.remainder)),
                });
            }
            continue;
        }
        // Every mode of a wave comes twice, turned by a quarter of it.
        for m in found.modes.iter().step_by(copies) {
            let (re, im) = split(&m.shape);
            out.push(WheelMode {
                diameters: h,
                omega: m.omega2.sqrt(),
                re,
                im,
                runs: 0,
                remainder: m.remainder,
            });
        }
    }
    Ok(out)
}

/// The two copies of a wave that runs, and which way.
///
/// The motion of the copies is `u = p cos(w t) - q sin(w t)`, each over both
/// copies `(a, b)`. A wave that runs with the turning keeps its form while it
/// moves on: a quarter of a turn later `(a, b)` has become `(b, -a)`, so
/// `-q = (pb, -pa)`; one against it the opposite.
fn wave(w: &Whirl, modes: &[super::LoadedMode], nodes: usize) -> (Vec<f64>, Vec<f64>, i8) {
    let sum = |weights: &[f64]| {
        let mut out = vec![0.0; 6 * nodes];
        for (m, w) in modes.iter().zip(weights) {
            out.iter_mut().zip(&m.shape).for_each(|(o, s)| *o += w * s);
        }
        out
    };
    let (p, q) = (sum(&w.re), sum(&w.im));
    let ((pa, pb), (qa, qb)) = (p.split_at(3 * nodes), q.split_at(3 * nodes));
    let dot = |a: &[f64], b: &[f64]| a.iter().zip(b).map(|(a, b)| a * b).sum::<f64>();
    let with = dot(qb, pa) - dot(qa, pb);
    let runs = if with > 0.0 { 1 } else { -1 };
    (pa.to_vec(), pb.to_vec(), runs)
}

/// The nodal diameter that a load coming `order` times a turn drives in a
/// wheel of `count` sectors, and which way its wave runs as seen from the
/// wheel: a wheel has no finer waves than half its sectors, so higher orders
/// look like lower ones. A load at rest that comes once a turn runs against
/// the turning: -1.
pub fn driven_diameter(order: usize, count: usize) -> (usize, i8) {
    let left = order % count;
    if left == 0 || 2 * left == count {
        (left, 0)
    } else if 2 * left < count {
        (left, -1)
    } else {
        (count - left, 1)
    }
}
