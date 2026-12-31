// SPDX-License-Identifier: AGPL-3.0-or-later
//! Element sizes that reach a wanted error with as few elements as possible.
//!
//! With `r` the new size over the old one, the squared error of an element
//! becomes `e^2 r^(2p)` and it is replaced by `r^-3` elements. The fewest
//! elements for a given total error have `r = c e^(-2 / (2p + 3))` with one
//! constant `c` for the model, found here with the limits in force.
//!
//! This is the rule of solids, the only meshes estimated here. In a flat mesh or
//! a wall an element is replaced by `r^-2` others and the power is
//! `-2 / (2p + 2)`: an estimate for these needs that rule.
//!
//! Design: `docs/design/error-estimate.md`.

use super::{distance, tet_block, ErrorEstimate, EstimateError};
use kangal_field::Mesh;
use std::cmp::Reverse;
use std::collections::BinaryHeap;

/// Bounds of new element sizes.
#[derive(Clone, Copy, Debug)]
pub struct SizeLimits {
    pub min_size: f64,
    /// The size the mesher uses where no source reaches.
    pub max_size: f64,
    /// Growth away from a small element: the size rises by `growth - 1` per
    /// unit of distance, as in the mesher.
    pub growth: f64,
    /// Smallest and largest new size over the old one in a single step; an
    /// estimate on a coarse mesh is not trusted further.
    pub step: [f64; 2],
}

impl SizeLimits {
    pub fn new(min_size: f64, max_size: f64) -> SizeLimits {
        SizeLimits {
            min_size,
            max_size,
            growth: 1.5,
            step: [0.25, 2.0],
        }
    }

    fn check(&self) -> Result<(), EstimateError> {
        let ok = self.min_size > 0.0 && self.max_size >= self.min_size && self.max_size.is_finite();
        if !ok {
            return Err(EstimateError::BadSetting("the smallest or largest size"));
        }
        if !(self.growth > 1.0 && self.growth.is_finite()) {
            return Err(EstimateError::BadSetting("the growth"));
        }
        let [lo, hi] = self.step;
        if !(lo > 0.0 && lo <= 1.0 && hi >= 1.0 && hi.is_finite()) {
            return Err(EstimateError::BadSetting("the size change per step"));
        }
        Ok(())
    }
}

/// "Elements of this size within this distance of the point"; beyond it the
/// size may grow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SizeSource {
    pub point: [f64; 3],
    pub size: f64,
    pub radius: f64,
}

/// New sizes and what they are expected to give.
#[derive(Clone, Debug)]
pub struct SizePlan {
    /// One source per element, without those a smaller neighbour implies by
    /// growth and those at the largest size.
    pub sources: Vec<SizeSource>,
    /// New size at each element of the old mesh.
    pub element_size: Vec<f64>,
    /// Error expected with these sizes, for a smooth solution. Above the
    /// target when the limits do not allow it in one step.
    pub expected_percent: f64,
    pub expected_elements: f64,
}

/// A part of a model that has a mesh of its own.
#[derive(Clone, Copy, Debug)]
pub struct PartToSize<'a> {
    pub mesh: &'a Mesh,
    pub estimate: &'a ErrorEstimate,
    pub limits: &'a SizeLimits,
}

/// The sizes for a target error in percent (energy norm, as
/// [`ErrorEstimate::percent`]).
pub fn plan_sizes(
    mesh: &Mesh,
    estimate: &ErrorEstimate,
    target_percent: f64,
    limits: &SizeLimits,
) -> Result<SizePlan, EstimateError> {
    let part = PartToSize {
        mesh,
        estimate,
        limits,
    };
    let mut plans = plan_parts(&[part], target_percent)?;
    plans.pop().ok_or(EstimateError::WrongSize("the parts"))
}

/// The same for several meshes whose errors together are to reach the
/// target. The error expected of each is given in percent of the whole.
pub fn plan_parts(
    parts: &[PartToSize],
    target_percent: f64,
) -> Result<Vec<SizePlan>, EstimateError> {
    if !(target_percent > 0.0 && target_percent < 100.0) {
        return Err(EstimateError::BadSetting("the target error"));
    }
    for p in parts {
        p.limits.check()?;
        let count = tet_block(p.mesh)?.len();
        let e = p.estimate;
        if e.element_error.len() != count || e.element_size.len() != count {
            return Err(EstimateError::WrongSize("the estimated errors"));
        }
    }
    let norm = |of: fn(&ErrorEstimate) -> f64| {
        let squares = parts.iter().map(|p| of(p.estimate).powi(2));
        squares.sum::<f64>().sqrt()
    };
    let (error, total) = (norm(|e| e.error), norm(ErrorEstimate::total));
    let ratios = ratios(parts, error, target_percent / 100.0 * total);
    let mut rest = ratios.as_slice();
    let mut out = Vec::with_capacity(parts.len());
    for p in parts {
        let (own, others) = rest.split_at(p.estimate.element_size.len());
        rest = others;
        out.push(plan(p, own, total)?);
    }
    Ok(out)
}

/// The plan of one part from the new sizes over the old ones; `total` is the
/// energy norm of the whole model.
fn plan(part: &PartToSize, ratios: &[f64], total: f64) -> Result<SizePlan, EstimateError> {
    let PartToSize {
        mesh,
        estimate,
        limits,
    } = *part;
    let block = tet_block(mesh)?;
    let count = block.len();
    let old = &estimate.element_size;
    let wanted: Vec<f64> = old.iter().zip(ratios).map(|(h, r)| h * r).collect();

    let at_node = grow(mesh, &wanted, limits.growth - 1.0)?;
    let mut sources = Vec::new();
    let mut element_size = Vec::with_capacity(count);
    for (e, &want) in wanted.iter().enumerate() {
        let corners = &block.element(e)[..4];
        let mut point = [0.0; 3];
        for &n in corners {
            for (p, x) in point.iter_mut().zip(mesh.nodes[n as usize]) {
                *p += 0.25 * x;
            }
        }
        let (mut size, mut radius) = (want, 0.0f64);
        for &n in corners {
            let d = distance(mesh.nodes[n as usize], point);
            size = size.min(at_node[n as usize] + (limits.growth - 1.0) * d);
            radius = radius.max(d);
        }
        element_size.push(size);
        if size >= want * (1.0 - 1e-9) && size < limits.max_size * (1.0 - 1e-9) {
            sources.push(SizeSource {
                point,
                size,
                radius,
            });
        }
    }

    let power = 2 * estimate.order as i32;
    let (mut error, mut elements) = (0.0, 0.0);
    for ((new, h), e) in element_size.iter().zip(old).zip(&estimate.element_error) {
        error += e * e * (new / h).powi(power);
        elements += (h / new).powi(3);
    }
    Ok(SizePlan {
        sources,
        element_size,
        expected_percent: if total > 0.0 {
            100.0 * error.sqrt() / total
        } else {
            0.0
        },
        expected_elements: elements,
    })
}

/// New size over old size for each element of all parts, before growth, so
/// that their `error` falls to `wanted`.
fn ratios(parts: &[PartToSize], error: f64, wanted: f64) -> Vec<f64> {
    // Of parts with elements of both orders the slower one counts.
    let order = parts.iter().map(|p| p.estimate.order).min().unwrap_or(1);
    let power = 2 * order as i32;
    let bounds_of = |limits: &SizeLimits, h: f64| {
        let smallest = limits.min_size / h;
        let largest = limits.max_size / h;
        let lo = limits.step[0].max(smallest).min(largest);
        let hi = limits.step[1].min(largest).max(smallest);
        [lo, hi.max(lo)]
    };
    let bounds: Vec<[f64; 2]> = parts
        .iter()
        .flat_map(|p| {
            p.estimate
                .element_size
                .iter()
                .map(|h| bounds_of(p.limits, *h))
        })
        .collect();
    if error <= 0.0 {
        return bounds.iter().map(|b| b[1]).collect();
    }
    // Relative errors, floored so an exact element has a finite share.
    let relative: Vec<f64> = parts
        .iter()
        .flat_map(|p| &p.estimate.element_error)
        .map(|e| (e / error).max(1e-9))
        .collect();
    let share: Vec<f64> = relative
        .iter()
        .map(|e| e.powf(-2.0 / f64::from(power + 3)))
        .collect();
    let allowed = wanted / error;
    let at = |c: f64, i: usize| (c * share[i]).clamp(bounds[i][0], bounds[i][1]);
    // An element at its smallest size cannot do more. When those alone break
    // the target, the others are held to it without them; making the whole
    // model fine would not help.
    let fits = |c: f64, count_smallest: bool| {
        let sum: f64 = (0..share.len())
            .filter(|&i| count_smallest || c * share[i] > bounds[i][0])
            .map(|i| relative[i].powi(2) * at(c, i).powi(power))
            .sum();
        sum <= allowed * allowed
    };
    // Every element at its smallest, and every element at its largest size.
    let (mut lo, mut hi) = (f64::MAX, 0.0f64);
    for (s, b) in share.iter().zip(&bounds) {
        lo = lo.min(b[0] / s);
        hi = hi.max(b[1] / s);
    }
    let count_smallest = fits(lo, true);
    if fits(hi, count_smallest) {
        lo = hi;
    } else {
        for _ in 0..60 {
            let mid = (lo * hi).sqrt();
            if fits(mid, count_smallest) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
    }
    (0..share.len()).map(|i| at(lo, i)).collect()
}

/// The largest nodal sizes that respect the elements' wishes and rise by at
/// most `rate` per unit of distance along the edges.
fn grow(mesh: &Mesh, wanted: &[f64], rate: f64) -> Result<Vec<f64>, EstimateError> {
    let block = tet_block(mesh)?;
    let mut size = vec![f64::INFINITY; mesh.nodes.len()];
    let mut start = vec![0usize; mesh.nodes.len() + 1];
    for (e, &w) in wanted.iter().enumerate() {
        for &n in &block.element(e)[..4] {
            size[n as usize] = size[n as usize].min(w);
            start[n as usize + 1] += 1;
        }
    }
    for i in 0..mesh.nodes.len() {
        start[i + 1] += start[i];
    }
    let mut fill = start.clone();
    let mut around = vec![0u32; 4 * wanted.len()];
    for e in 0..wanted.len() {
        for &n in &block.element(e)[..4] {
            around[fill[n as usize]] = e as u32;
            fill[n as usize] += 1;
        }
    }
    // Smallest first; the bits of positive numbers sort like the numbers.
    let mut queue: BinaryHeap<Reverse<(u64, u32)>> = size
        .iter()
        .enumerate()
        .filter(|(_, h)| h.is_finite())
        .map(|(n, h)| Reverse((h.to_bits(), n as u32)))
        .collect();
    while let Some(Reverse((bits, n))) = queue.pop() {
        let h = f64::from_bits(bits);
        if h > size[n as usize] {
            continue;
        }
        for &e in &around[start[n as usize]..start[n as usize + 1]] {
            for &m in &block.element(e as usize)[..4] {
                let step = distance(mesh.nodes[n as usize], mesh.nodes[m as usize]);
                let new = h + rate * step;
                if new < size[m as usize] {
                    size[m as usize] = new;
                    queue.push(Reverse((new.to_bits(), m)));
                }
            }
        }
    }
    Ok(size)
}
