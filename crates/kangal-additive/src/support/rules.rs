// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which places are held (docs/design/additive.md, "Where supports go"): the
//! last mark on a place decides, then the faces kept free, then its angle. A
//! place whose column would end on the part or on a face kept free, where it
//! must not, is not held but told.

use crate::grid::HALF;
use crate::Grid;
use glam::DVec3;
use kangal_kernel::geom::Tri;

/// The skin of a cube is looked for so far above and below it, in cubes.
const NEAR: f64 = 1.6;
/// So many places that are not held are given with their position.
const SHOWN: usize = 2000;

/// What a mark lies on; faces by the numbers in [`Tri::face`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cover {
    Face(u32),
    /// Of one face what is nearer to a place, in the coordinates of the part.
    Round {
        face: u32,
        at: DVec3,
        radius: f64,
    },
}

/// Supports put somewhere, or taken away, by hand.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mark {
    pub add: bool,
    pub on: Cover,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rules {
    /// Supports stand on the plate only, not on the part.
    pub plate_only: bool,
    /// Free between a support and the part above it, mm; 0: it touches with
    /// necks.
    pub above: f64,
    /// Free between the part and a support that stands on it, mm.
    pub below: f64,
    /// Faces no support holds or stands on.
    pub keep_free: Vec<u32>,
    /// In the order they were made.
    pub marks: Vec<Mark>,
}

/// What hangs and is not held, as only the part, or a face kept free, lies
/// below it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Left {
    /// Places that hang together count as one.
    pub places: usize,
    /// Seen from above, mm².
    pub area: f64,
    /// Points on them, in the coordinates of the part.
    pub at: Vec<DVec3>,
}

/// `gap` as a whole number of layers `layer` high, never less: along the way
/// up only whole layers can stay free.
pub fn whole_layers(gap: f64, layer: f64) -> f64 {
    match gap > 0.0 && layer > 0.0 {
        true => (gap / layer - 1e-9).ceil() * layer,
        false => gap.max(0.0),
    }
}

/// Where the line up through the middle of a column of cubes goes through the
/// skin.
#[derive(Clone, Copy)]
struct Skin {
    /// Height over the plate, mm.
    z: f64,
    face: u32,
    looks_down: bool,
}

/// The skin over each column of `grid`.
fn skins(tris: &[Tri], grid: &Grid) -> Vec<Vec<Skin>> {
    let frame = &grid.frame;
    let [nx, ny, _] = frame.dims;
    let mut out = vec![Vec::new(); nx * ny];
    // A little beside the middle, so that no line runs along an edge.
    let shift = DVec3::new(0.5 + 3.17e-4, 0.5 + 7.31e-4, 0.0);
    for t in tris {
        let [a, b, c] =
            t.p.map(|p| (grid.there(p) - frame.origin) / frame.cell - shift);
        let (u, v) = (b - a, c - a);
        let area = u.x * v.y - u.y * v.x;
        if area.abs() < 1e-12 {
            continue;
        }
        let (lo, hi) = (a.min(b).min(c), a.max(b).max(c));
        let from = |x: f64| x.ceil().max(0.0) as usize;
        let to = |x: f64, n: usize| (x.floor() + 1.0).clamp(0.0, n as f64) as usize;
        for j in from(lo.y)..to(hi.y, ny) {
            for i in from(lo.x)..to(hi.x, nx) {
                let (px, py) = (i as f64 - a.x, j as f64 - a.y);
                let s = (px * v.y - py * v.x) / area;
                let w = (u.x * py - u.y * px) / area;
                if s < 0.0 || w < 0.0 || s + w > 1.0 {
                    continue;
                }
                out[j * nx + i].push(Skin {
                    z: (a.z + s * u.z + w * v.z) * frame.cell + frame.origin.z,
                    face: t.face,
                    looks_down: area < 0.0,
                });
            }
        }
    }
    out
}

struct Looked<'a> {
    grid: &'a Grid,
    skins: Vec<Vec<Skin>>,
}

impl Looked<'_> {
    /// The skin of column `at` that looks down, or up, nearest to `z`; at the
    /// rim of a face that of a column beside it.
    fn skin(&self, at: usize, z: f64, looks_down: bool) -> Option<Skin> {
        let [nx, ny, _] = self.grid.frame.dims;
        let near = |column: usize| {
            let own = self.skins[column].iter();
            own.filter(|s| s.looks_down == looks_down)
                .filter(|s| (s.z - z).abs() <= NEAR * self.grid.frame.cell)
                .min_by(|a, b| (a.z - z).abs().total_cmp(&(b.z - z).abs()))
                .copied()
        };
        let (i, j) = ((at % nx) as isize, (at / nx) as isize);
        near(at).or_else(|| {
            let beside = (-1..=1).flat_map(|dj| (-1..=1).map(move |di| (i + di, j + dj)));
            let inside =
                |c: &(isize, isize)| c.0 >= 0 && c.1 >= 0 && c.0 < nx as isize && c.1 < ny as isize;
            beside
                .filter(inside)
                .find_map(|(i, j)| near(j as usize * nx + i as usize))
        })
    }

    /// The place of column `at` at the height `z`, in the part.
    fn place(&self, at: usize, z: f64) -> DVec3 {
        let frame = &self.grid.frame;
        let q = frame.centre(frame.cube(at)).with_z(z);
        self.grid.back(q + DVec3::Z * self.grid.plate)
    }
}

/// Holds up what `rules` ask for below everything flatter than `angle`, and
/// tells what cannot be held.
pub(super) fn hold(grid: &mut Grid, tris: &[Tri], angle: f64, rules: &Rules) -> Left {
    let hangs = grid.hanging(angle);
    let (layer, layers) = (grid.layer(), grid.layers());
    let cell = grid.frame.cell;
    let asks = !(rules.marks.is_empty() && rules.keep_free.is_empty());
    let looked = Looked {
        skins: match asks {
            true => skins(tris, &*grid),
            false => vec![Vec::new(); layer],
        },
        grid: &*grid,
    };
    let full = |column: usize, k: usize| looked.grid.part[k * layer + column] >= HALF;
    // The last mark on the place, else free or by its angle.
    let is_held = |column: usize, k: usize, by_angle: bool| -> bool {
        if !asks {
            return by_angle;
        }
        let z = (k + 1) as f64 * cell;
        let Some(skin) = looked.skin(column, z, true) else {
            return by_angle;
        };
        let covers = |on: &Cover| match *on {
            Cover::Face(face) => face == skin.face,
            Cover::Round { face, at, radius } => {
                face == skin.face && looked.place(column, skin.z).distance(at) <= radius
            }
        };
        match rules.marks.iter().rev().find(|m| covers(&m.on)) {
            Some(mark) => mark.add,
            None => by_angle && !rules.keep_free.contains(&skin.face),
        }
    };
    let mut held = vec![false; looked.grid.part.len()];
    let mut left = Left::default();
    let mut refused = vec![false; layer];
    for column in 0..layer {
        let mut k = layers.saturating_sub(1);
        while k > 0 {
            k -= 1;
            let ceiling = !full(column, k) && full(column, k + 1);
            if !(ceiling && is_held(column, k, hangs[k * layer + column])) {
                continue;
            }
            let mut end = k;
            while end > 0 && !full(column, end - 1) {
                end -= 1;
            }
            let stands_on_part = end > 0;
            let on_kept_free = stands_on_part
                && !rules.keep_free.is_empty()
                && looked
                    .skin(column, end as f64 * cell, false)
                    .is_some_and(|s| rules.keep_free.contains(&s.face));
            if stands_on_part && rules.plate_only || on_kept_free {
                refused[column] = true;
                left.area += cell * cell;
                if left.at.len() < SHOWN {
                    left.at.push(looked.place(column, (k + 1) as f64 * cell));
                }
            } else {
                for e in end..=k {
                    held[e * layer + column] = true;
                }
            }
            k = end;
        }
    }
    left.places = pieces(&refused, grid.frame.dims[0]);
    for (e, held) in held.into_iter().enumerate() {
        grid.support[e] = match held {
            true => (1.0 - grid.part[e]).max(0.0),
            false => 0.0,
        };
    }
    left
}

/// Into how many pieces the marked squares of a grid `wide` fall.
fn pieces(marked: &[bool], wide: usize) -> usize {
    let mut open: Vec<usize> = Vec::new();
    let mut seen = vec![false; marked.len()];
    let mut count = 0;
    for start in 0..marked.len() {
        if !marked[start] || seen[start] {
            continue;
        }
        count += 1;
        seen[start] = true;
        open.push(start);
        while let Some(at) = open.pop() {
            let beside = [
                (at % wide > 0).then(|| at - 1),
                (at % wide + 1 < wide).then_some(at + 1),
                at.checked_sub(wide),
                Some(at + wide).filter(|n| *n < marked.len()),
            ];
            for n in beside.into_iter().flatten() {
                if marked[n] && !seen[n] {
                    seen[n] = true;
                    open.push(n);
                }
            }
        }
    }
    count
}
