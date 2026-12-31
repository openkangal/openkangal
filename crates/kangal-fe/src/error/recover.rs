// SPDX-License-Identifier: AGPL-3.0-or-later
//! The recovered flux: around every corner node a polynomial is fitted to
//! the samples of the elements that share it, and its value there is taken
//! instead of the average of the elements (patch recovery after Zienkiewicz
//! and Zhu).
//!
//! A patch never crosses a border between regions (materials): there the
//! true flux jumps, so a node on a border has one value on each side.
//!
//! Design: `docs/design/error-estimate.md`.

use super::fit::Fit;
use super::shape::{node_place, position, sample_points, sample_weights, shape};
use super::{
    check_regions, element_size, region_of, tet_block, EstimateError, Flux, Watched, MAX_COMPONENTS,
};
use kangal_field::{ElementType, Mesh, TET_EDGES};

/// A patch grows by whole layers of elements until this much of a sample's
/// random error is left in its fit. Smaller values smooth more: better at
/// smooth places, blunter at sharp corners.
const SOUND_GAIN: f64 = 0.5;
/// Layers of a patch, at most.
const MAX_LAYERS: usize = 3;

/// The recovered flux: one value per node and region.
#[derive(Clone, Debug)]
pub struct Recovered {
    components: usize,
    nodes_per_element: usize,
    /// Value number of every node of every element.
    slots: Vec<u32>,
    /// Node and region of every value, sorted.
    owners: Vec<(u32, u32)>,
    values: Vec<f64>,
}

impl Recovered {
    /// Divide the sums over the `parts` that went into them.
    fn new(
        components: usize,
        nodes_per_element: usize,
        around: Around,
        mut values: Vec<f64>,
        parts: &[u32],
    ) -> Recovered {
        for (v, n) in values.chunks_exact_mut(components).zip(parts) {
            for v in v {
                *v /= f64::from((*n).max(1));
            }
        }
        Recovered {
            components,
            nodes_per_element,
            slots: around.slots,
            owners: around.owners,
            values,
        }
    }

    pub fn components(&self) -> usize {
        self.components
    }

    /// The flux at local node `a` of element `e`, on that element's side of
    /// a border.
    pub fn at(&self, e: usize, a: usize) -> &[f64] {
        self.value(self.slots[e * self.nodes_per_element + a] as usize)
    }

    /// Every value with its node and region, sorted by node.
    pub fn values(&self) -> impl Iterator<Item = (u32, u32, &[f64])> {
        self.owners
            .iter()
            .enumerate()
            .map(|(i, &(node, region))| (node, region, self.value(i)))
    }

    /// One value per node, the mean over the regions that meet there: for a
    /// picture. Nodes without an element get zero.
    pub fn nodal(&self, node_count: usize) -> Vec<f64> {
        let c = self.components;
        let mut out = vec![0.0; node_count * c];
        let mut i = 0;
        while i < self.owners.len() {
            let node = self.owners[i].0;
            let n = self.owners[i..].iter().take_while(|o| o.0 == node).count();
            let at = node as usize * c;
            if let Some(out) = out.get_mut(at..at + c) {
                for k in i..i + n {
                    for (o, v) in out.iter_mut().zip(self.value(k)) {
                        *o += v / n as f64;
                    }
                }
            }
            i += n;
        }
        out
    }

    /// The largest value of `scalar` with its place and the element size
    /// there: what a convergence study watches. Only nodes for which `keep`
    /// is true count, so faces can be left out.
    ///
    /// Take it from [`average_flux`]. The recovered flux smooths a sharp
    /// corner, so its peak shows an endless growth later.
    pub fn peak(
        &self,
        mesh: &Mesh,
        scalar: impl Fn(&[f64]) -> f64,
        keep: impl Fn(u32) -> bool,
    ) -> Option<Watched> {
        let mut best: Option<(usize, f64)> = None;
        for (slot, (node, _, v)) in self.values().enumerate() {
            if keep(node) {
                let x = scalar(v);
                if x.is_finite() && best.is_none_or(|b| x > b.1) {
                    best = Some((slot, x));
                }
            }
        }
        let (slot, value) = best?;
        let block = tet_block(mesh).ok()?;
        let near: Vec<f64> = self
            .slots
            .chunks_exact(self.nodes_per_element)
            .enumerate()
            .filter(|(_, slots)| slots.contains(&(slot as u32)))
            .map(|(e, _)| element_size(&mesh.nodes, block.element(e)))
            .collect();
        Some(Watched {
            value,
            place: Some(*mesh.nodes.get(self.owners[slot].0 as usize)?),
            size: Some(near.iter().sum::<f64>() / near.len() as f64),
        })
    }

    fn value(&self, slot: usize) -> &[f64] {
        &self.values[slot * self.components..(slot + 1) * self.components]
    }

    /// Interpolate inside element `e` with the shape weights `n`.
    pub(super) fn inside(&self, e: usize, n: &[f64; 10]) -> [f64; MAX_COMPONENTS] {
        let mut out = [0.0; MAX_COMPONENTS];
        for (a, w) in n.iter().enumerate().take(self.nodes_per_element) {
            for (o, v) in out.iter_mut().zip(self.at(e, a)) {
                *o += w * v;
            }
        }
        out
    }
}

/// The elements around every (node, region) pair.
struct Around {
    slots: Vec<u32>,
    owners: Vec<(u32, u32)>,
    start: Vec<usize>,
    elements: Vec<u32>,
}

impl Around {
    fn new(conn: &[u32], nn: usize, regions: &[u32]) -> Around {
        let mut uses: Vec<(u32, u32, usize)> = conn
            .iter()
            .enumerate()
            .map(|(i, &n)| (n, region_of(regions, i / nn), i))
            .collect();
        uses.sort_unstable();
        let mut out = Around {
            slots: vec![0; conn.len()],
            owners: Vec::new(),
            start: Vec::new(),
            elements: Vec::with_capacity(conn.len()),
        };
        for (node, region, i) in uses {
            if out.owners.last() != Some(&(node, region)) {
                out.owners.push((node, region));
                out.start.push(out.elements.len());
            }
            out.slots[i] = out.owners.len() as u32 - 1;
            out.elements.push((i / nn) as u32);
        }
        out.start.push(out.elements.len());
        out
    }

    fn of(&self, slot: usize) -> &[u32] {
        &self.elements[self.start[slot]..self.start[slot + 1]]
    }
}

/// The elements of a patch, grown layer by layer.
struct Patch {
    elements: Vec<u32>,
    /// The patch an element was last taken into.
    seen: Vec<u32>,
    /// First element of the outermost layer.
    front: usize,
}

impl Patch {
    fn begin(&mut self, slot: usize, around: &Around) {
        self.elements.clear();
        self.front = 0;
        self.add(slot, slot, around);
    }

    fn add(&mut self, patch: usize, slot: usize, around: &Around) {
        for &e in around.of(slot) {
            if self.seen[e as usize] != patch as u32 {
                self.seen[e as usize] = patch as u32;
                self.elements.push(e);
            }
        }
    }

    /// Take in the neighbours of the outermost layer; false when there are
    /// none.
    fn grow(&mut self, patch: usize, nn: usize, around: &Around) -> bool {
        let before = self.elements.len();
        for i in self.front..before {
            let e = self.elements[i] as usize;
            for a in 0..4 {
                self.add(patch, around.slots[e * nn + a] as usize, around);
            }
        }
        self.front = before;
        self.elements.len() > before
    }
}

/// The plain average: every element carries its samples to its nodes, and the
/// elements of a region that share a node count the same.
pub fn average_flux(mesh: &Mesh, flux: &Flux, regions: &[u32]) -> Result<Recovered, EstimateError> {
    let block = tet_block(mesh)?;
    check_regions(regions, block.len())?;
    flux.check(block)?;
    let nn = block.ty.node_count();
    let around = Around::new(&block.conn, nn, regions);
    let c = flux.components();
    let mut values = vec![0.0; around.owners.len() * c];
    let mut parts = vec![0u32; around.owners.len()];
    for (e, slots) in around.slots.chunks_exact(nn).enumerate() {
        for (a, &slot) in slots.iter().enumerate() {
            let slot = slot as usize;
            let weights = sample_weights(flux.points(), node_place(a));
            for (k, w) in weights.iter().enumerate().take(flux.points()) {
                for (o, v) in values[slot * c..(slot + 1) * c]
                    .iter_mut()
                    .zip(flux.at(e, k))
                {
                    *o += w * v;
                }
            }
            parts[slot] += 1;
        }
    }
    Ok(Recovered::new(c, nn, around, values, &parts))
}

/// Recover a flux at the nodes. `regions` names the material region of each
/// element; empty means one region. `stop` is asked now and then.
pub fn recover_flux(
    mesh: &Mesh,
    flux: &Flux,
    regions: &[u32],
    stop: &dyn Fn() -> bool,
) -> Result<Recovered, EstimateError> {
    let block = tet_block(mesh)?;
    check_regions(regions, block.len())?;
    let points = sample_points(block.ty);
    flux.check(block)?;
    let nn = block.ty.node_count();
    let around = Around::new(&block.conn, nn, regions);
    let shapes: Vec<[f64; 10]> = points.iter().map(|&l| shape(block.ty, l)).collect();
    let places: Vec<[f64; 3]> = (0..block.len())
        .flat_map(|e| {
            let conn = block.element(e);
            shapes.iter().map(move |n| position(&mesh.nodes, conn, n))
        })
        .collect();
    let degree = if block.ty == ElementType::Tet4 { 1 } else { 2 };

    let c = flux.components();
    let mut values = vec![0.0; around.owners.len() * c];
    let mut parts = vec![0u32; around.owners.len()];
    let mut add = |slot: usize, v: [f64; MAX_COMPONENTS]| {
        for (o, v) in values[slot * c..(slot + 1) * c].iter_mut().zip(v) {
            *o += v;
        }
        parts[slot] += 1;
    };
    let mut is_corner = vec![false; around.owners.len()];
    for conn in around.slots.chunks_exact(nn) {
        for &s in &conn[..4] {
            is_corner[s as usize] = true;
        }
    }
    let mut patch = Patch {
        elements: Vec::new(),
        seen: vec![u32::MAX; block.len()],
        front: 0,
    };
    for slot in (0..around.owners.len()).filter(|&s| is_corner[s]) {
        if slot % 256 == 0 && stop() {
            return Err(EstimateError::Stopped);
        }
        let node = around.owners[slot].0;
        let origin = mesh.nodes[node as usize];
        patch.begin(slot, &around);
        let fit = fit_patch(origin, degree, &mut patch, slot, nn, &around, flux, &places);
        let Some(fit) = fit else {
            return Err(EstimateError::BadElement(around.of(slot)[0] as usize));
        };
        add(slot, fit.at(origin));
        if degree == 1 {
            continue;
        }
        // A mid-edge node takes the mean of the fits at its two ends. Every
        // element on the edge adds both, so the two count the same.
        for &e in around.of(slot) {
            let of = &around.slots[e as usize * nn..][..nn];
            for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
                if of[a] as usize == slot || of[b] as usize == slot {
                    let mid = of[4 + k] as usize;
                    add(mid, fit.at(mesh.nodes[around.owners[mid].0 as usize]));
                }
            }
        }
    }
    Ok(Recovered::new(c, nn, around, values, &parts))
}

/// The best fit a patch allows: the wanted degree over as few layers as give
/// a sound value, else a lower degree over all of them.
#[allow(clippy::too_many_arguments)]
fn fit_patch(
    origin: [f64; 3],
    degree: usize,
    patch: &mut Patch,
    slot: usize,
    nn: usize,
    around: &Around,
    flux: &Flux,
    places: &[[f64; 3]],
) -> Option<Fit> {
    let points = flux.points();
    let fit = |elements: &[u32], degree: usize| {
        let samples = elements.iter().flat_map(|&e| {
            let e = e as usize;
            (0..points).map(move |k| (places[e * points + k], flux.at(e, k)))
        });
        Fit::new(origin, degree, samples)
    };
    let mut best: Option<Fit> = None;
    for _ in 0..MAX_LAYERS {
        if let Some(f) = fit(&patch.elements, degree) {
            let sound = f.gain <= SOUND_GAIN;
            if best.as_ref().is_none_or(|b| f.gain < b.gain) {
                best = Some(f);
            }
            if sound {
                break;
            }
        }
        if !patch.grow(slot, nn, around) {
            break;
        }
    }
    best.or_else(|| (0..degree).rev().find_map(|d| fit(&patch.elements, d)))
}
