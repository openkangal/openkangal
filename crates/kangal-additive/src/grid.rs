// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part and what holds it up as cubes (docs/design/additive.md, "The
//! grid"). The grid stands along the way up and begins on the plate.

use crate::PrintError;
use glam::DVec3;
use kangal_kernel::geom::Tri;
use kangal_make::printing::grid::axes;
use kangal_voxel::{Dense, Frame};

/// More cubes are not computed.
const MOST: usize = 3_000_000;
/// About so many cubes in the box of a part when no size is given.
const USUAL: f64 = 1.2e5;
/// Columns through a cube along each side: how much of it is full.
const LINES: usize = 2;
/// A cube with less in it is empty: a sliver that only makes the equations
/// worse.
const SLIVER: f32 = 0.04;
/// A cube counts as part from here on.
pub(crate) const HALF: f32 = 0.5;
/// Pieces smaller than this part of the largest are dirt of the grid.
const DIRT: f64 = 0.01;

/// The part and its supports as cubes.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// In the coordinates of the printer: `z` is up, 0 the plate.
    pub frame: Frame,
    /// The axes of the printer in the part.
    pub axes: [DVec3; 3],
    /// How far the plate is from the origin of the part along the way up.
    pub plate: f64,
    /// How much of each cube is part, 0 to 1.
    pub part: Vec<f32>,
    /// How much of it is support, as dense as the supports are.
    pub support: Vec<f32>,
    /// What of that was drawn as a body.
    pub drawn: Vec<f32>,
}

/// The side of the cubes when none is given.
pub fn usual_cell(size: DVec3) -> f64 {
    (size.max(DVec3::splat(1e-6)).element_product() / USUAL).cbrt()
}

impl Grid {
    /// `tris`: the closed skin of the part, outwards.
    pub fn new(tris: &[Tri], up: DVec3, cell: f64) -> Result<Grid, PrintError> {
        Grid::with_supports(tris, &[], up, cell)
    }

    /// [`Grid::new`] with supports that were drawn: their closed skins
    /// `props`. The lowest of both stands on the plate.
    pub fn with_supports(
        tris: &[Tri],
        props: &[Tri],
        up: DVec3,
        cell: f64,
    ) -> Result<Grid, PrintError> {
        let axes = axes(up.normalize_or(DVec3::Z));
        let turned = |p: DVec3| DVec3::from(axes.map(|a| p.dot(a)));
        let points = tris.iter().chain(props).flat_map(|t| t.p.map(turned));
        let (lo, hi) = points.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        if !(lo.is_finite() && lo.cmplt(hi).all()) {
            return Err(PrintError::Empty);
        }
        let cell = if cell > 0.0 {
            cell
        } else {
            usual_cell(hi - lo)
        };
        // The plate is the lower side of the first cubes: z is not centred.
        let mut frame = Frame::around(lo, hi, cell, 0)?;
        frame.origin.z = 0.0;
        if frame.len() > MOST {
            return Err(PrintError::TooFine {
                cubes: frame.len(),
                most: MOST,
            });
        }
        let on_plate = |p: DVec3| turned(p) - DVec3::Z * lo.z;
        let part = filled(tris, &on_plate, &frame);
        let mut out = Grid {
            frame,
            axes,
            plate: lo.z,
            support: vec![0.0; part.len()],
            drawn: vec![0.0; part.len()],
            part,
        };
        out.clean();
        if !props.is_empty() {
            let room = out.part.iter().map(|p| 1.0 - p);
            let own = filled(props, &on_plate, &out.frame).into_iter().zip(room);
            out.drawn = own.map(|(s, room)| s.min(room)).collect();
            out.support.clone_from(&out.drawn);
        }
        match out.part.iter().any(|v| *v >= HALF) {
            true => Ok(out),
            false => Err(PrintError::Empty),
        }
    }

    /// A body given cube by cube, up along z.
    pub fn of(frame: Frame, part: impl Fn(DVec3) -> f32) -> Grid {
        let all = (0..frame.len()).map(|e| part(frame.centre(frame.cube(e))));
        Grid {
            frame,
            axes: DVec3::AXES,
            plate: 0.0,
            part: all.collect(),
            support: vec![0.0; frame.len()],
            drawn: vec![0.0; frame.len()],
        }
    }

    /// Takes away the pieces that are only crumbs of the grid.
    fn clean(&mut self) {
        let pieces = self.pieces();
        let most = pieces.sizes.iter().copied().max().unwrap_or(0) as f64;
        for (v, n) in self.part.iter_mut().zip(&pieces.of) {
            let small = |n: u32| (pieces.sizes[n as usize - 1] as f64) < DIRT * most;
            if *n > 0 && small(*n) {
                *v = 0.0;
            }
        }
    }

    fn pieces(&self) -> kangal_voxel::parts::Parts {
        let own = Dense::new(self.frame, self.part.clone());
        kangal_voxel::parts::parts(&own, |v| v > 0.0)
    }

    /// Into how many pieces the part falls without its supports.
    pub fn loose(&self) -> usize {
        self.pieces().sizes.len()
    }

    /// How full the first `count` cubes are of part and supports.
    pub(crate) fn laid(&self, count: usize) -> Vec<f32> {
        let both = self.part[..count].iter().zip(&self.support);
        both.map(|(p, s)| (p + s).min(1.0)).collect()
    }

    /// Cubes in a layer.
    pub fn layer(&self) -> usize {
        self.frame.dims[0] * self.frame.dims[1]
    }

    pub fn layers(&self) -> usize {
        self.frame.dims[2]
    }

    /// The empty cubes below everything of the part flatter than `angle` from
    /// the horizontal. What was drawn as supports carries what stands on it.
    pub(crate) fn hanging(&self, angle: f64) -> Vec<bool> {
        let mut out = vec![false; self.part.len()];
        if !(angle > 0.0) {
            return out;
        }
        let [nx, ny, nz] = self.frame.dims;
        let layer = self.layer();
        // What lies on a layer may stand out by so many cubes.
        let wide = 1.0 / angle.min(1.5).tan() + 1e-6;
        let reach = (wide.floor() as isize).min(nx.max(ny) as isize);
        let at = |i: isize, j: isize, k: usize| {
            let inside = i >= 0 && j >= 0 && i < nx as isize && j < ny as isize;
            inside.then(|| k * layer + j as usize * nx + i as usize)
        };
        let is_part = |i, j, k| at(i, j, k).is_some_and(|e| self.part[e] >= HALF);
        let full = |i, j, k| at(i, j, k).is_some_and(|e| self.is_full(e));
        let carried = |i: isize, j: isize, k: usize| {
            (-reach..=reach).any(|dj| {
                (-reach..=reach).any(|di| {
                    let far = ((di * di + dj * dj) as f64).sqrt();
                    far <= wide && full(i + di, j + dj, k)
                })
            })
        };
        for k in 0..nz.saturating_sub(1) {
            for e in 0..layer {
                let (i, j) = ((e % nx) as isize, (e / nx) as isize);
                out[k * layer + e] = !full(i, j, k) && is_part(i, j, k + 1) && !carried(i, j, k);
            }
        }
        out
    }

    /// Is a cube filled by the part or by supports that were drawn?
    fn is_full(&self, e: usize) -> bool {
        self.part[e] + self.drawn[e] >= HALF
    }

    /// Puts supports of the density `share` (0 to 1) under everything flatter
    /// than `angle` from the horizontal, down to the plate or the part below.
    /// What was drawn stays, and carries what stands on it.
    pub fn hold_up(&mut self, angle: f64, share: f32) {
        self.support.clone_from(&self.drawn);
        if !(angle > 0.0 && share > 0.0) {
            return;
        }
        let mut held = self.hanging(angle);
        let layer = self.layer();
        for e in (0..held.len().saturating_sub(layer)).rev() {
            held[e] |= held[e + layer] && !self.is_full(e);
        }
        for (e, held) in held.into_iter().enumerate() {
            if held {
                let room = (1.0 - self.part[e] - self.drawn[e]).max(0.0);
                self.support[e] += share * room;
            }
        }
    }

    /// The volumes of the part and of the material in its supports, mm³.
    pub fn volumes(&self) -> [f64; 2] {
        [&self.part, &self.support].map(|all| self.volume_of(all))
    }

    /// The volume of both in layer `k`, mm³.
    pub fn volume_in(&self, k: usize) -> f64 {
        let own = k * self.layer()..(k + 1) * self.layer();
        self.volume_of(&self.part[own.clone()]) + self.volume_of(&self.support[own])
    }

    fn volume_of(&self, all: &[f32]) -> f64 {
        all.iter().map(|v| f64::from(*v)).sum::<f64>() * self.frame.cell_volume()
    }

    /// A point of the part in the coordinates of the printer.
    pub fn there(&self, p: DVec3) -> DVec3 {
        DVec3::from(self.axes.map(|a| p.dot(a))) - DVec3::Z * self.plate
    }

    /// A direction of the printer in the part.
    pub fn back(&self, d: DVec3) -> DVec3 {
        self.axes[0] * d.x + self.axes[1] * d.y + self.axes[2] * d.z
    }
}

/// How much of each cube is inside the skin `tris`: columns up through it,
/// each with the exact lengths between the places it crosses the skin.
fn filled(tris: &[Tri], turned: &impl Fn(DVec3) -> DVec3, frame: &Frame) -> Vec<f32> {
    let [nx, ny, nz] = frame.dims;
    let (mx, my) = (nx * LINES, ny * LINES);
    let mut columns: Vec<Vec<(f64, i32)>> = vec![Vec::new(); mx * my];
    // Counted in cubes; a column stands a little beside the middle of its
    // quarter, so that none runs along an edge.
    let fine = LINES as f64;
    let shift = DVec3::new(0.5 + 3.17e-4, 0.5 + 7.31e-4, 0.0);
    let scale = DVec3::new(fine, fine, 1.0);
    for t in tris {
        let [a, b, c] =
            t.p.map(|p| (turned(p) - frame.origin) / frame.cell * scale - shift);
        let (u, v) = (b - a, c - a);
        let area = u.x * v.y - u.y * v.x;
        if area.abs() < 1e-12 {
            continue;
        }
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let from = |x: f64| x.ceil().max(0.0) as usize;
        let to = |x: f64, n: usize| (x.floor() + 1.0).clamp(0.0, n as f64) as usize;
        for j in from(lo.y)..to(hi.y, my) {
            for i in from(lo.x)..to(hi.x, mx) {
                let (px, py) = (i as f64 - a.x, j as f64 - a.y);
                let s = (px * v.y - py * v.x) / area;
                let w = (u.x * py - u.y * px) / area;
                if s < 0.0 || w < 0.0 || s + w > 1.0 {
                    continue;
                }
                // The skin looks up where a column leaves the material.
                let turn = if area > 0.0 { -1 } else { 1 };
                columns[j * mx + i].push((a.z + s * u.z + w * v.z, turn));
            }
        }
    }
    let mut out = vec![0f32; frame.len()];
    let own = 1.0 / (LINES * LINES) as f64;
    for (at, mut crossed) in columns.into_iter().enumerate() {
        crossed.sort_by(|a, b| a.0.total_cmp(&b.0));
        let column = at % mx / LINES + nx * (at / mx / LINES);
        let mut inside = 0;
        for pair in crossed.windows(2) {
            inside += pair[0].1;
            if inside <= 0 {
                continue;
            }
            let (z0, z1) = (pair[0].0.max(0.0), pair[1].0.min(nz as f64));
            for k in z0 as usize..(z1.ceil().max(0.0) as usize).min(nz) {
                let length = z1.min(k as f64 + 1.0) - z0.max(k as f64);
                out[k * nx * ny + column] += (own * length.max(0.0)) as f32;
            }
        }
    }
    for v in &mut out {
        *v = match *v {
            v if v < SLIVER => 0.0,
            v if v > 1.0 - SLIVER => 1.0,
            v => v,
        };
    }
    out
}
