// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sheet as it moves: its triangles with their neighbours, what each
//! remembers, and the forces it answers with.

use crate::parallel::each;
use crate::{Blank, FormingError, Metal, Mirror};
use glam::DVec3;
use kangal_field::gauss;
use kangal_sheet::{Memory, Patch, Pushed};
use std::collections::BTreeMap;

/// A triangle of the sheet.
#[derive(Clone)]
pub(crate) struct Cell {
    pub patch: Patch,
    pub memory: Vec<Memory>,
    /// Thickness over the first one.
    pub thinned: f64,
    /// `None`: it was crushed in this step.
    pub forces: Option<[DVec3; 6]>,
}

pub(crate) struct Sheet<'a> {
    pub metal: &'a Metal,
    pub thickness: f64,
    pub mirrors: Vec<Mirror>,
    pub cells: Vec<Cell>,
    pub at: Vec<DVec3>,
    /// Height over the middle and share of each point through the thickness.
    pub points: Vec<[f64; 2]>,
    /// The mirrors each node lies on.
    pub on: Vec<Vec<u8>>,
    pub threads: usize,
    /// Nothing yields any further.
    pub held: bool,
    /// Where each node lay in the blank.
    pub flat: Vec<[f64; 2]>,
    /// Triangles that were cut off, and how many shapes were kept before.
    pub gone: Vec<([u32; 3], usize)>,
}

fn mirrored(p: DVec3, m: &Mirror) -> DVec3 {
    let normal = DVec3::new(m.normal[0], m.normal[1], 0.0);
    p - 2.0 * m.distance([p.x, p.y]) * normal
}

fn turned_back(f: DVec3, m: &Mirror) -> DVec3 {
    let normal = DVec3::new(m.normal[0], m.normal[1], 0.0);
    f - 2.0 * f.dot(normal) * normal
}

/// Each triangle with those around it. `on`: the mirrors every point lies on.
pub(crate) fn patches(
    points: &[[f64; 2]],
    triangles: &[[u32; 3]],
    mirrors: &[Mirror],
    on: &[Vec<u8>],
) -> Result<Vec<Patch>, FormingError> {
    // The triangles beside each side, with the number of the side.
    let mut beside: BTreeMap<[u32; 2], Vec<(usize, usize)>> = BTreeMap::new();
    for (e, t) in triangles.iter().enumerate() {
        for i in 0..3 {
            let (a, b) = (t[(i + 1) % 3], t[(i + 2) % 3]);
            beside.entry([a.min(b), a.max(b)]).or_default().push((e, i));
        }
    }
    let mut out = Vec::with_capacity(triangles.len());
    for (e, t) in triangles.iter().enumerate() {
        let mut nodes = [t[0], t[1], t[2], t[0], t[1], t[2]];
        let (mut has, mut mirror) = ([false; 3], [None; 3]);
        for i in 0..3 {
            let (a, b) = (t[(i + 1) % 3], t[(i + 2) % 3]);
            let own = &beside[&[a.min(b), a.max(b)]];
            match own[..] {
                [one, two] => {
                    let (f, j) = if one.0 == e { two } else { one };
                    nodes[3 + i] = triangles[f][j];
                    has[i] = true;
                }
                [_] => {
                    let both = |k: &&u8| on[b as usize].contains(k);
                    mirror[i] = on[a as usize].iter().find(both).copied();
                    has[i] = mirror[i].is_some();
                }
                _ => {
                    return Err(FormingError::input(
                        "more than two triangles of the blank meet in a side",
                    ))
                }
            }
        }
        let flat = std::array::from_fn(|k| {
            let [x, y] = points[nodes[k] as usize];
            let p = DVec3::new(x, y, 0.0);
            let behind = k.checked_sub(3).and_then(|i| mirror[i]);
            let p = behind.map_or(p, |m| mirrored(p, &mirrors[usize::from(m)]));
            [p.x, p.y]
        });
        let patch = Patch::new(nodes, has, mirror, &flat).ok_or_else(|| {
            FormingError::input("a triangle of the blank has no area or lies upside down")
        })?;
        out.push(patch);
    }
    Ok(out)
}

impl<'a> Sheet<'a> {
    pub fn new(
        blank: &Blank,
        metal: &'a Metal,
        layers: usize,
        threads: Option<usize>,
    ) -> Result<Sheet<'a>, FormingError> {
        let span = blank
            .points
            .iter()
            .fold(0.0f64, |m, p| m.max(p[0].abs()).max(p[1].abs()));
        let near = 1e-6 * span.max(blank.thickness);
        let lies = |p: &[f64; 2]| -> Vec<u8> {
            let all = blank.mirrors.iter().zip(0u8..);
            all.filter(|(m, _)| m.distance(*p).abs() <= near)
                .map(|(_, k)| k)
                .collect()
        };
        let on: Vec<Vec<u8>> = blank.points.iter().map(lies).collect();
        let patches = patches(&blank.points, &blank.triangles, &blank.mirrors, &on)?;
        let cell = |patch| Cell {
            patch,
            memory: vec![Memory::default(); layers],
            thinned: 1.0,
            forces: None,
        };
        let cells: Vec<Cell> = patches.into_iter().map(cell).collect();
        let half = 0.5 * blank.thickness;
        Ok(Sheet {
            metal,
            thickness: blank.thickness,
            mirrors: blank.mirrors.clone(),
            threads: crate::parallel::threads(threads, cells.len()),
            cells,
            at: (blank.points.iter())
                .map(|p| DVec3::new(p[0], p[1], 0.0))
                .collect(),
            points: gauss(layers).iter().map(|p| p.map(|v| half * v)).collect(),
            on,
            held: false,
            flat: blank.points.clone(),
            gone: Vec::new(),
        })
    }

    /// The six places a triangle is laid through.
    pub fn around(patch: &Patch, at: &[DVec3], mirrors: &[Mirror]) -> [DVec3; 6] {
        std::array::from_fn(|k| {
            let p = at[patch.nodes[k] as usize];
            let behind = k.checked_sub(3).and_then(|i| patch.mirror[i]);
            behind.map_or(p, |m| mirrored(p, &mirrors[usize::from(m)]))
        })
    }

    /// What a triangle answers now, its memory left as it is.
    pub fn look(&self, cell: &Cell) -> Option<Pushed> {
        let at = Sheet::around(&cell.patch, &self.at, &self.mirrors);
        let mut memory = cell.memory.clone();
        (cell.patch).push(self.metal, &self.points, &at, cell.thinned, &mut memory)
    }

    /// The forces with which the sheet resists, into `out`. The place of the
    /// first crushed triangle when there is one.
    pub fn resist(&mut self, out: &mut [DVec3]) -> Result<(), DVec3> {
        let (at, mirrors) = (&self.at, &self.mirrors);
        let elastic = self.held.then(|| self.metal.elastic());
        let (metal, points) = (elastic.as_ref().unwrap_or(self.metal), &self.points);
        each(self.threads, &mut self.cells, |_, c| {
            let around = Sheet::around(&c.patch, at, mirrors);
            let pushed = c
                .patch
                .push(metal, points, &around, c.thinned, &mut c.memory);
            c.forces = pushed.map(|p| {
                c.thinned = p.thinned;
                p.forces
            });
        });
        out.fill(DVec3::ZERO);
        for c in &self.cells {
            let Some(forces) = c.forces else {
                return Err(self.at[c.patch.nodes[0] as usize]);
            };
            for (k, f) in forces.into_iter().enumerate() {
                let behind = k.checked_sub(3).and_then(|i| c.patch.mirror[i]);
                let f = behind.map_or(f, |m| turned_back(f, &self.mirrors[usize::from(m)]));
                out[c.patch.nodes[k] as usize] += f;
            }
        }
        Ok(())
    }

    /// Mean over the triangles at each node; 0 where there is none.
    pub fn at_nodes(&self, of: impl Fn(&Cell) -> f64) -> Vec<f64> {
        let mut sum = vec![[0.0; 2]; self.at.len()];
        for c in &self.cells {
            let v = of(c);
            for n in &c.patch.nodes[..3] {
                let own = &mut sum[*n as usize];
                own[0] += c.patch.area * v;
                own[1] += c.patch.area;
            }
        }
        let mean = |[v, area]: [f64; 2]| if area > 0.0 { v / area } else { 0.0 };
        sum.into_iter().map(mean).collect()
    }

    /// A mass per node, of `density` for each triangle.
    pub fn masses(&self, density: impl Fn(&Patch) -> f64) -> Vec<f64> {
        let mut out = vec![0.0; self.at.len()];
        for c in &self.cells {
            let own = density(&c.patch) * self.thickness * c.patch.area / 3.0;
            for n in &c.patch.nodes[..3] {
                out[*n as usize] += own;
            }
        }
        out
    }

    /// Thickness at each node, mm; 0 where there is no triangle.
    pub fn thicknesses(&self) -> Vec<f64> {
        self.at_nodes(|c| self.thickness * c.thinned)
    }

    /// Which nodes still have a triangle.
    pub fn used(&self) -> Vec<bool> {
        let mut out = vec![false; self.at.len()];
        let all = self.cells.iter().flat_map(|c| &c.patch.nodes[..3]);
        all.for_each(|n| out[*n as usize] = true);
        out
    }

    pub fn triangles(&self) -> Vec<[u32; 3]> {
        let own = self.cells.iter().map(|c| c.patch.nodes);
        own.map(|n| [n[0], n[1], n[2]]).collect()
    }

    /// How high it stands along z.
    pub fn span(&self) -> f64 {
        let used = self.used();
        let own = self.at.iter().zip(used).filter(|(_, u)| *u);
        let [lo, hi] = own.fold([f64::INFINITY, f64::NEG_INFINITY], |[lo, hi], (p, _)| {
            [lo.min(p.z), hi.max(p.z)]
        });
        (hi - lo).max(0.0)
    }

    /// Would a place yield as it lies, after steps in which nothing did?
    pub fn is_over(&self) -> bool {
        self.cells.iter().any(|c| {
            let at = Sheet::around(&c.patch, &self.at, &self.mirrors);
            let mut memory = c.memory.clone();
            let own = &mut memory;
            let pushed = (c.patch).push(self.metal, &self.points, &at, c.thinned, own);
            let more = memory.iter().zip(&c.memory);
            pushed.is_none() || more.into_iter().any(|(a, b)| a.plastic > b.plastic)
        })
    }

    /// The longest step over the time a wave needs through a triangle. Bending
    /// is the quicker of the two where a triangle is hardly larger than the
    /// sheet is thick.
    pub fn step_share(&self, patch: &Patch) -> f64 {
        0.7 / (1.0 + (self.thickness / patch.height).powi(2)).sqrt()
    }

    /// Speed of a wave in the sheet, squared, times the density.
    pub fn wave(&self) -> f64 {
        self.metal.stiffness()[0]
    }

    /// Takes from `v` what would leave the mirrors of node `n`.
    pub fn keep_on(&self, n: usize, v: DVec3) -> DVec3 {
        match self.on[n][..] {
            [] => v,
            [one] => {
                let [x, y] = self.mirrors[usize::from(one)].normal;
                let normal = DVec3::new(x, y, 0.0);
                v - v.dot(normal) * normal
            }
            // Where two meet only the height is free.
            _ => DVec3::new(0.0, 0.0, v.z),
        }
    }

    /// Leaves out the triangles that are not wanted; those beside keep their
    /// strain. `kept`: how many shapes were kept before.
    pub fn trim(&mut self, kept: usize, wanted: impl Fn(DVec3) -> bool) {
        let middle = |c: &Cell| {
            let n = c.patch.nodes;
            (0..3).map(|k| self.at[n[k] as usize]).sum::<DVec3>() / 3.0
        };
        let stays: Vec<bool> = self.cells.iter().map(|c| wanted(middle(c))).collect();
        // The sides of what goes.
        let mut gone = std::collections::BTreeSet::new();
        for (c, _) in self.cells.iter().zip(&stays).filter(|(_, s)| !**s) {
            let n = c.patch.nodes;
            self.gone.push(([n[0], n[1], n[2]], kept));
            for i in 0..3 {
                let (a, b) = (n[(i + 1) % 3], n[(i + 2) % 3]);
                gone.insert([a.min(b), a.max(b)]);
            }
        }
        let mut stays = stays.into_iter();
        self.cells.retain(|_| stays.next().unwrap_or(false));
        for c in &mut self.cells {
            let n = c.patch.nodes;
            let at = Sheet::around(&c.patch, &self.at, &self.mirrors);
            for i in 0..3 {
                let (a, b) = (n[(i + 1) % 3], n[(i + 2) % 3]);
                if c.patch.has[i] && gone.contains(&[a.min(b), a.max(b)]) {
                    c.patch.cut(i, &at);
                }
            }
        }
    }
}
