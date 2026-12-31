// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fields on the bricks, and one step of them.

use crate::layer::{Laid, Layer};
use crate::slabs::slabs;
use crate::slow::{Late, Slow};
use crate::stuff::{Stuff, Wave};
use crate::{PulseError, LIGHT, Z0};
use std::f64::consts::TAU;

/// Bricks that fit: about 100 bytes each.
const MOST: usize = 8_000_000;
/// The step over the longest that holds still.
const STEP: f64 = 0.99;

/// The bricks, and what each is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct Grid {
    /// The planes between them along X, Y and Z, rising.
    pub lines: [Vec<f64>; 3],
    /// A place in the list of materials; Z runs fastest, X slowest.
    pub of: Vec<u16>,
}

/// What stands at an end of the room.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    /// The field along it is 0.
    Metal,
    /// The room goes on as its mirror picture, with currents along the side alike.
    Mirror,
    /// Waves leave.
    Open,
}

pub struct Room {
    bricks: [usize; 3],
    stride: [usize; 3],
    lines: [Vec<f64>; 3],
    bricks_by: [Vec<f64>; 3],
    between_by: [Vec<f64>; 3],
    e: [Vec<f64>; 3],
    h: [Vec<f64>; 3],
    /// What an electric field keeps in a step, and what a slope of `h` adds.
    keeps: [Vec<f64>; 3],
    by: [Vec<f64>; 3],
    /// The same of a slope of `e` in empty space; over the permeability where one is.
    turns: f64,
    heavy: Option<[Vec<f64>; 3]>,
    slow: Slow,
    layers: Vec<Layer>,
    dt: f64,
}

impl Grid {
    pub fn bricks(&self) -> [usize; 3] {
        [0, 1, 2].map(|a| self.lines[a].len().saturating_sub(1))
    }

    /// The longest step in time that holds still, s, with a little less.
    pub fn step(&self) -> f64 {
        let least = |a: usize| {
            let own = self.lines[a].windows(2).map(|w| w[1] - w[0]);
            own.fold(f64::INFINITY, f64::min)
        };
        let sum: f64 = [0, 1, 2].map(least).iter().map(|d| 1.0 / (d * d)).sum();
        STEP / (LIGHT * sum.sqrt())
    }

    fn check(&self, stuffs: &[Stuff]) -> Result<(), PulseError> {
        let refuse = |what: &str| Err(PulseError::BadValue(what.into()));
        let rises = |l: &Vec<f64>| l.len() > 1 && l.windows(2).all(|w| w[1] > w[0]);
        if !self.lines.iter().all(rises) {
            return refuse("the planes between the bricks");
        }
        let count: usize = self.bricks().iter().product();
        if count > MOST {
            return Err(PulseError::TooMany(count));
        }
        if self.of.len() != count || self.of.iter().any(|m| *m as usize >= stuffs.len()) {
            return refuse("what the bricks are made of");
        }
        let bad = |s: &Stuff| matches!(s, Stuff::Wave(w) if !w.is_usable());
        match stuffs.iter().any(bad) {
            true => refuse("a permittivity, a permeability or a conductivity"),
            false => Ok(()),
        }
    }
}

/// The materials around one edge or in front and behind one face, with their weights.
type Around<'a> = [Option<(&'a Stuff, f64)>; 4];

/// The mean over the weights.
fn mean(around: &[(&Wave, f64)], of: impl Fn(&Wave) -> f64) -> f64 {
    let whole: f64 = around.iter().map(|a| a.1).sum();
    around.iter().map(|(w, a)| a * of(w)).sum::<f64>() / whole
}

struct AtEdge {
    keeps: f64,
    by: f64,
    late: Vec<Late>,
}

/// An edge along `axis` among these materials.
fn at_edge(around: &Around, axis: usize, dt: f64) -> AtEdge {
    let mut own = Vec::with_capacity(4);
    for (stuff, area) in around.iter().flatten() {
        match stuff {
            Stuff::Metal => {
                return AtEdge {
                    keeps: 0.0,
                    by: 0.0,
                    late: Vec::new(),
                }
            }
            Stuff::Wave(w) => own.push((w, *area)),
        }
    }
    let empty = 1.0 / (Z0 * LIGHT);
    let whole: f64 = own.iter().map(|a| a.1).sum();
    let holds = empty * mean(&own, |w| w.permittivity * w.along[axis]);
    let leaks = 0.5 * dt * mean(&own, |w| w.conductivity);
    let mut late: Vec<Late> = Vec::new();
    for (w, area) in &own {
        let part = empty * w.along[axis] * area / whole;
        for r in &w.rests {
            let rest = 1.0 / (TAU * r.at);
            let keep = (2.0 * rest - dt) / (2.0 * rest + dt);
            let takes = dt * part * r.share / (2.0 * rest + dt);
            // Bricks of one material share a part.
            match late.iter_mut().find(|l| l.keep == keep) {
                Some(same) => same.takes += takes,
                None => late.push(Late {
                    keep,
                    takes,
                    held: 0.0,
                }),
            }
        }
    }
    let takes: f64 = late.iter().map(|l| l.takes).sum();
    let all = holds + takes + leaks;
    AtEdge {
        keeps: (holds - takes - leaks) / all,
        by: dt / all,
        late,
    }
}

impl Room {
    /// Everything at rest. `sides`: of X, Y and Z, at the low and the high end.
    pub fn new(grid: &Grid, stuffs: &[Stuff], sides: [[Side; 2]; 3]) -> Result<Room, PulseError> {
        Room::with_step(grid, stuffs, sides, grid.step())
    }

    /// `dt`: the step in time, s; no longer than that of the grid.
    pub fn with_step(
        grid: &Grid,
        stuffs: &[Stuff],
        sides: [[Side; 2]; 3],
        dt: f64,
    ) -> Result<Room, PulseError> {
        grid.check(stuffs)?;
        if !(dt > 0.0 && dt <= grid.step() * (1.0 + 1e-12)) {
            return Err(PulseError::BadValue("the step in time".into()));
        }
        let bricks = grid.bricks();
        let stride = [(bricks[1] + 1) * (bricks[2] + 1), bricks[2] + 1, 1];
        let count = stride[0] * (bricks[0] + 1);
        let size = |a: usize, i: usize| grid.lines[a][i + 1] - grid.lines[a][i];
        let bricks_by = [0, 1, 2].map(|a| (0..bricks[a]).map(|i| 1.0 / size(a, i)).collect());
        // Half a brick at the ends: beyond them the other half does not count.
        let between = |a: usize, i: usize| {
            let low = i.checked_sub(1).map_or(0.0, |i| size(a, i));
            let high = if i < bricks[a] { size(a, i) } else { 0.0 };
            0.5 * (low + high)
        };
        let between_by = [0, 1, 2].map(|a| (0..=bricks[a]).map(|i| 1.0 / between(a, i)).collect());
        let mut layers = Vec::new();
        for a in 0..3 {
            for high in [false, true] {
                if sides[a][usize::from(high)] != Side::Open {
                    continue;
                }
                if bricks[a] < 2 * crate::bricks::LAYER + 2 {
                    return Err(PulseError::BadValue(
                        "a room without place for its end".into(),
                    ));
                }
                let own = size(a, if high { bricks[a] - 1 } else { 0 });
                layers.push(Layer::new(a, high, bricks, LIGHT * dt, own));
            }
        }
        let zero = || [0, 1, 2].map(|_| vec![0.0; count]);
        let mut out = Room {
            bricks,
            stride,
            lines: grid.lines.clone(),
            bricks_by,
            between_by,
            e: zero(),
            h: zero(),
            keeps: zero(),
            by: zero(),
            turns: dt * LIGHT / Z0,
            heavy: None,
            slow: Slow::default(),
            layers,
            dt,
        };
        let stuff = |i: [usize; 3]| {
            let at = (i[0] * bricks[1] + i[1]) * bricks[2] + i[2];
            &stuffs[grid.of[at] as usize]
        };
        for axis in 0..3 {
            out.edges(axis, &stuff, &size, sides);
        }
        let is_heavy = |s: &Stuff| matches!(s, Stuff::Wave(w) if w.permeability != 1.0);
        if stuffs.iter().any(is_heavy) {
            out.heavy = Some([0, 1, 2].map(|a| out.faces(a, &stuff, &size)));
        }
        Ok(out)
    }

    fn at(&self, i: [usize; 3]) -> usize {
        i[0] * self.stride[0] + i[1] * self.stride[1] + i[2]
    }

    /// What the edges along `axis` do.
    fn edges<'s>(
        &mut self,
        axis: usize,
        stuff: &impl Fn([usize; 3]) -> &'s Stuff,
        size: &impl Fn(usize, usize) -> f64,
        sides: [[Side; 2]; 3],
    ) {
        let n = self.bricks;
        let [a, b] = [1, 2].map(|k| (axis + k) % 3);
        let closed = |of: usize, i: usize| {
            let end = if i == 0 { 0 } else { 1 };
            (i == 0 || i == n[of]) && sides[of][end] != Side::Mirror
        };
        // Most edges have one material around them.
        let mut last: Option<(&Stuff, f64, f64)> = None;
        for x in 0..=n[0] {
            for y in 0..=n[1] {
                for z in 0..=n[2] {
                    let i = [x, y, z];
                    if i[axis] == n[axis] || closed(a, i[a]) || closed(b, i[b]) {
                        continue;
                    }
                    let around: Around = [(0, 0), (0, 1), (1, 0), (1, 1)].map(|(p, q)| {
                        let mut brick = i;
                        brick[a] = (i[a] + p).checked_sub(1).filter(|v| *v < n[a])?;
                        brick[b] = (i[b] + q).checked_sub(1).filter(|v| *v < n[b])?;
                        Some((stuff(brick), size(a, brick[a]) * size(b, brick[b])))
                    });
                    let at = self.at(i);
                    let only_of = |of: &Stuff| {
                        let mut all = around.iter().flatten();
                        all.all(|(s, _)| std::ptr::eq(*s, of))
                    };
                    if let Some((_, keeps, by)) = last.filter(|l| only_of(l.0)) {
                        (self.keeps[axis][at], self.by[axis][at]) = (keeps, by);
                        continue;
                    }
                    let own = at_edge(&around, axis, self.dt);
                    (self.keeps[axis][at], self.by[axis][at]) = (own.keeps, own.by);
                    if !own.late.is_empty() {
                        self.slow.add(axis, at, own.late);
                        continue;
                    }
                    let first = around.iter().flatten().next().map(|s| s.0);
                    if let Some(first) = first.filter(|f| only_of(f)) {
                        last = Some((first, own.keeps, own.by));
                    }
                }
            }
        }
    }

    /// One over the permeability at the faces across `axis`: the flux goes through both
    /// bricks.
    fn faces<'s>(
        &self,
        axis: usize,
        stuff: &impl Fn([usize; 3]) -> &'s Stuff,
        size: &impl Fn(usize, usize) -> f64,
    ) -> Vec<f64> {
        let n = self.bricks;
        let [a, b] = [1, 2].map(|k| (axis + k) % 3);
        let mut out = vec![1.0; self.h[axis].len()];
        for x in 0..=n[0] {
            for y in 0..=n[1] {
                for z in 0..=n[2] {
                    let i = [x, y, z];
                    if i[a] == n[a] || i[b] == n[b] {
                        continue;
                    }
                    let (mut sum, mut whole) = (0.0, 0.0);
                    for p in [0, 1] {
                        let own = (i[axis] + p).checked_sub(1).filter(|v| *v < n[axis]);
                        let Some(own) = own else { continue };
                        let mut brick = i;
                        brick[axis] = own;
                        let long = size(axis, own);
                        whole += long;
                        // Around metal the field is 0 anyway.
                        sum += match stuff(brick) {
                            Stuff::Metal => long,
                            Stuff::Wave(w) => long / w.permeability,
                        };
                    }
                    out[self.at(i)] = sum / whole;
                }
            }
        }
        out
    }

    /// s.
    pub fn dt(&self) -> f64 {
        self.dt
    }

    /// The electric field along `axis` at an edge: it begins at the plane `i[axis]`. V/mm.
    pub fn electric(&self, axis: usize, i: [usize; 3]) -> f64 {
        self.e[axis][self.at(i)]
    }

    pub fn set_electric(&mut self, axis: usize, i: [usize; 3], to: f64) {
        let at = self.at(i);
        self.e[axis][at] = to;
    }

    /// Lets a current through an edge for a step, A/mm² against the axis.
    pub fn drive(&mut self, axis: usize, i: [usize; 3], current: f64) {
        let at = self.at(i);
        self.e[axis][at] += self.by[axis][at] * current;
    }

    /// The edge along `axis` that is nearest to a point.
    pub fn edge_near(&self, axis: usize, p: [f64; 3]) -> [usize; 3] {
        let near = |a: usize| {
            let lines = &self.lines[a];
            let next = lines
                .partition_point(|l| *l <= p[a])
                .clamp(1, self.bricks[a]);
            let low = next - 1;
            match a == axis || p[a] - lines[low] <= lines[next] - p[a] {
                true => low,
                false => next,
            }
        };
        [near(0), near(1), near(2)]
    }

    /// The mean of the field along `axis` over the plane `i` across `across`.
    pub fn mean_over(&self, axis: usize, across: usize, i: usize) -> f64 {
        let other = 3 - axis - across;
        let (mut sum, mut whole) = (0.0, 0.0);
        for j in 0..self.bricks[axis] {
            let long = 1.0 / self.bricks_by[axis][j];
            for k in 0..=self.bricks[other] {
                let area = long / self.between_by[other][k];
                let mut at = [0; 3];
                (at[across], at[axis], at[other]) = (i, j, k);
                sum += area * self.electric(axis, at);
                whole += area;
            }
        }
        sum / whole
    }

    /// The sum of the squares of all fields, those of `h` as the `e` of a free wave.
    pub fn strength(&self) -> f64 {
        let of = |v: &[Vec<f64>; 3]| v.iter().flatten().map(|v| v * v).sum::<f64>();
        of(&self.e) + Z0 * Z0 * of(&self.h)
    }

    /// The magnetic field over a part of a step, 1 for a whole one, then the layers.
    pub fn step_magnetic(&mut self, part: f64) {
        let [nx, ny, nz] = self.bricks;
        let row = nz + 1;
        let slab = self.stride[0];
        let by = part * self.turns;
        let heavy = self.heavy.as_ref();
        let by_of = |axis: usize, g: usize| by * heavy.map_or(1.0, |own| own[axis][g]);
        let [ex, ey, ez] = &self.e;
        let [rx, ry, rz] = &self.bricks_by;
        slabs(&mut self.h, slab, |i, [hx, hy, hz]| {
            let base = i * slab;
            for j in 0..=ny {
                let at = j * row;
                if j < ny {
                    for k in 0..nz {
                        let g = base + at + k;
                        hx[at + k] -= by_of(0, g)
                            * ((ez[g + row] - ez[g]) * ry[j] - (ey[g + 1] - ey[g]) * rz[k]);
                    }
                }
                if i == nx {
                    continue;
                }
                for k in 0..nz {
                    let g = base + at + k;
                    hy[at + k] -= by_of(1, g)
                        * ((ex[g + 1] - ex[g]) * rz[k] - (ez[g + slab] - ez[g]) * rx[i]);
                }
                if j < ny {
                    for k in 0..=nz {
                        let g = base + at + k;
                        hz[at + k] -= by_of(2, g)
                            * ((ey[g + slab] - ey[g]) * rx[i] - (ex[g + row] - ex[g]) * ry[j]);
                    }
                }
            }
        });
        let laid = Laid {
            bricks: self.bricks,
            stride: self.stride,
            bricks_by: &self.bricks_by,
            between_by: &self.between_by,
        };
        for layer in &mut self.layers {
            layer.after_h(&laid, &self.e, &mut self.h, by);
        }
    }

    /// The electric field over a whole step.
    pub fn step_electric(&mut self) {
        let [nx, ny, nz] = self.bricks;
        let row = nz + 1;
        let slab = self.stride[0];
        self.slow.before(&self.e);
        let [hx, hy, hz] = &self.h;
        let (keeps, by) = (&self.keeps, &self.by);
        let [dx, dy, dz] = &self.between_by;
        // Beyond an end nothing flows; half a brick there is what a mirror asks for.
        let below = |v: &[f64], g: usize, by: usize, is_first: bool| match is_first {
            true => 0.0,
            false => v[g - by],
        };
        slabs(&mut self.e, slab, |i, [ex, ey, ez]| {
            let base = i * slab;
            for j in 0..=ny {
                let at = j * row;
                for k in 0..=nz {
                    let g = base + at + k;
                    let n = at + k;
                    if i < nx {
                        let slopes = (hz[g] - below(hz, g, row, j == 0)) * dy[j]
                            - (hy[g] - below(hy, g, 1, k == 0)) * dz[k];
                        ex[n] = keeps[0][g] * ex[n] + by[0][g] * slopes;
                    }
                    if j < ny {
                        let slopes = (hx[g] - below(hx, g, 1, k == 0)) * dz[k]
                            - (hz[g] - below(hz, g, slab, i == 0)) * dx[i];
                        ey[n] = keeps[1][g] * ey[n] + by[1][g] * slopes;
                    }
                    if k < nz {
                        let slopes = (hy[g] - below(hy, g, slab, i == 0)) * dx[i]
                            - (hx[g] - below(hx, g, row, j == 0)) * dy[j];
                        ez[n] = keeps[2][g] * ez[n] + by[2][g] * slopes;
                    }
                }
            }
        });
        let laid = Laid {
            bricks: self.bricks,
            stride: self.stride,
            bricks_by: &self.bricks_by,
            between_by: &self.between_by,
        };
        for layer in &mut self.layers {
            layer.after_e(&laid, &self.h, &mut self.e, &self.by);
        }
        self.slow.after(&mut self.e, &self.by, self.dt);
    }
}
