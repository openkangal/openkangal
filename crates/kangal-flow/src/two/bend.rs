// SPDX-License-Identifier: AGPL-3.0-or-later
//! How much the surface is bent, for its tension. Where the cells around are even, by the
//! heights of the liquid in three by three columns (Cummins, Francois and Kothe 2005); at a
//! wall the next column has the height the angle between wall and surface gives it (Afkhami
//! and Bussmann 2008). Elsewhere by how the normals of the planes turn along the surface.

use super::front::Plane;
use super::rims::Rim;
use super::state::{Room, State};
use crate::parallel;
use crate::Place;
use glam::{DMat2, DVec2, DVec3};

/// Cells looked at up and down a column.
const FAR: usize = 4;
const WORK: usize = 300;
/// Columns along an axis the surface leans to less than this say little.
const LEANS: f64 = 0.3;
/// Neighbours whose normals make an answer, at least.
const LEAST: usize = 2;

/// What stands on a side of a cell.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Beside {
    /// One cell of the same size, squarely there.
    Cell(u32),
    /// A wall over the whole side; the cosine of the angle of the surface to it.
    Wall(f64),
    #[default]
    Other,
}

pub(super) struct Bends {
    /// By cell, low x, high x, low y, ...
    beside: Vec<[Beside; 6]>,
    /// The cosine of the angle at each piece of the boundary; `None`: open.
    wall: Vec<Option<f64>>,
}

impl Bends {
    pub fn new(room: &Room, angle: f64) -> Bends {
        let cells = &room.cells;
        let wall: Vec<Option<f64>> = (room.rims.iter().zip(&cells.bounds))
            .map(|(r, b)| match (r, b.place) {
                (Rim::Open { .. } | Rim::Passes { .. }, _) => None,
                (_, Place::Wall(_)) => Some(angle.cos()),
                // A plane of symmetry: the other half goes on there.
                _ => Some(0.0),
            })
            .collect();
        let whole = |c: usize| {
            let s = room.boxes.size[c];
            (s.element_product() / cells.volume[c] - 1.0).abs() < 1e-6
        };
        let side = |unit: DVec3| {
            let k = (0..3).find(|k| unit[*k].abs() > 1.0 - 1e-9)?;
            Some(2 * k + usize::from(unit[k] > 0.0))
        };
        let beside = parallel::collect(cells.count(), 60, |c| {
            let mut out = [Beside::Other; 6].map(|b| (b, 0));
            if !whole(c) {
                return out.map(|b| b.0);
            }
            for (f, second) in cells.skin.faces(c) {
                let face = &cells.faces[f];
                let sign = if second { -1.0 } else { 1.0 };
                let other = if second { face.from } else { face.to } as usize;
                let Some(k) = side(room.boxes.face[f].unit * sign) else {
                    continue;
                };
                let step = face.step() * sign;
                let size = room.boxes.size[c];
                let square = step.distance(room.boxes.face[f].unit * sign * size[k / 2]);
                let even = whole(other)
                    && square < 1e-6 * size.max_element()
                    && size.distance(room.boxes.size[other]) < 1e-6 * size.max_element();
                out[k].1 += 1;
                out[k].0 = if even {
                    Beside::Cell(other as u32)
                } else {
                    Beside::Other
                };
            }
            for b in cells.skin.bounds(c) {
                if let Some(k) = side(cells.bound[b].unit) {
                    out[k].1 += 1;
                    out[k].0 = wall[b].map_or(Beside::Other, Beside::Wall);
                }
            }
            out.map(|(b, n)| if n == 1 { b } else { Beside::Other })
        });
        Bends { beside, wall }
    }

    /// The height of the liquid over the middle of `c` along a side it does not reach, in
    /// lengths of the room; `None` when the column does not end in liquid below and gas above.
    fn height(&self, room: &Room, share: &[f64], c: usize, up: usize) -> Option<f64> {
        let down = up ^ 1;
        let one = room.boxes.size[c][up / 2];
        let mut sum = share[c] - 0.5;
        let (mut below, mut above) = (c, c);
        for _ in 0..FAR {
            if share[below] >= 1.0 - 1e-6 {
                break;
            }
            match self.beside[below][down] {
                Beside::Cell(o) => below = o as usize,
                _ => return None,
            }
            // What is missing below is taken off.
            sum += share[below] - 1.0;
        }
        for _ in 0..FAR {
            if share[above] <= 1e-6 {
                break;
            }
            match self.beside[above][up] {
                Beside::Cell(o) => above = o as usize,
                _ => return None,
            }
            sum += share[above];
        }
        let ends = share[below] >= 1.0 - 1e-3 && share[above] <= 1e-3;
        ends.then_some(sum * one)
    }

    /// By the heights of the columns about a cell, along the axis the surface looks to most
    /// or, where the columns do not reach through it, along the next one.
    fn by_heights(&self, room: &Room, s: &State, c: usize, plane: &Plane) -> Option<f64> {
        let mut axes = [0, 1, 2];
        axes.sort_by(|a, b| plane.normal[*b].abs().total_cmp(&plane.normal[*a].abs()));
        let steep = |axis: &usize| plane.normal[*axis].abs() > LEANS;
        let mut good = axes.into_iter().filter(steep);
        good.find_map(|axis| self.along(axis, room, s, c, plane))
    }

    fn along(&self, axis: usize, room: &Room, s: &State, c: usize, plane: &Plane) -> Option<f64> {
        let n = plane.normal;
        let up = 2 * axis + usize::from(n[axis] > 0.0);
        let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
        let size = room.boxes.size[c];
        let own = self.height(room, &s.share, c, up)?;
        let lean = (n[a], n[b]);
        // Beyond a wall the surface goes on as its angle says.
        let beyond = |cos: f64, side: usize, from: f64| {
            let along = if side / 2 == a { lean.1 } else { lean.0 };
            // The part of the normal along the wall and across it.
            let across = -cos;
            let rest = (1.0 - across * across - along * along).max(0.01).sqrt();
            from - across / rest * size[side / 2]
        };
        let step = |c: usize, from: f64, side: usize| -> Option<(Option<usize>, f64)> {
            match self.beside[c][side] {
                Beside::Cell(o) => {
                    let o = o as usize;
                    Some((Some(o), self.height(room, &s.share, o, up)?))
                }
                Beside::Wall(cos) => Some((None, beyond(cos, side, from))),
                Beside::Other => None,
            }
        };
        let sides = [2 * a, 2 * a + 1, 2 * b, 2 * b + 1];
        let near = sides.map(|k| step(c, own, k));
        let [w, e, d, u] = near;
        let (w, e, d, u) = (w?, e?, d?, u?);
        // Over a corner, by whichever way there is a cell.
        let corner =
            |x: (Option<usize>, f64), y: (Option<usize>, f64), i: usize, j: usize| match (x.0, y.0)
            {
                (Some(o), _) => step(o, x.1, sides[j]).map(|v| v.1),
                (None, Some(o)) => step(o, y.1, sides[i]).map(|v| v.1),
                (None, None) => Some(x.1 + y.1 - own),
            };
        let (wd, wu) = (corner(w, d, 0, 2)?, corner(w, u, 0, 3)?);
        let (ed, eu) = (corner(e, d, 1, 2)?, corner(e, u, 1, 3)?);
        let (w, e, d, u) = (w.1, e.1, d.1, u.1);
        let (x, y) = (size[a], size[b]);
        // The bend is what the slant of the surface gains from side to side. As a sum of sides
        // it is right in the mean however coarse the columns are, and a wall says the slant
        // at its side.
        let slant = |along: f64, aside: f64| along / (1.0 + along * along + aside * aside).sqrt();
        let (aside_x, aside_y) = ((u - d) / (4.0 * y), (e - w) / (4.0 * x));
        let of_x = |to: f64, low: f64, high: f64| {
            slant((to - own) / x, aside_x + (high - low) / (4.0 * y))
        };
        let of_y = |to: f64, low: f64, high: f64| {
            slant((to - own) / y, aside_y + (high - low) / (4.0 * x))
        };
        let bend =
            (of_x(e, ed, eu) + of_x(w, wd, wu)) / x + (of_y(u, wu, eu) + of_y(d, wd, ed)) / y;
        Some(-bend)
    }

    /// By how the normals turn along the surface.
    fn by_normals(&self, room: &Room, s: &State, c: usize, plane: &Plane) -> Option<f64> {
        let cells = &room.cells;
        let n = plane.normal;
        let (u, v) = n.any_orthonormal_pair();
        let here = n * plane.ahead;
        let mut near: Vec<(usize, DVec3)> = Vec::new();
        for (f, second) in cells.skin.faces(c) {
            let face = &cells.faces[f];
            let (o, step) = match second {
                true => (face.from as usize, -face.step()),
                false => (face.to as usize, face.step()),
            };
            near.push((o, step));
            for (f, second) in cells.skin.faces(o) {
                let face = &cells.faces[f];
                let (p, on) = match second {
                    true => (face.from as usize, -face.step()),
                    false => (face.to as usize, face.step()),
                };
                if p != c && !near.iter().any(|k| k.0 == p) {
                    near.push((p, step + on));
                }
            }
        }
        // normal' = K * way, both along the surface, by least squares.
        let (mut ways, mut turns, mut count) = (DMat2::ZERO, DMat2::ZERO, 0);
        let mut add = |way: DVec3, normal: DVec3| {
            let w = DVec2::new(way.dot(u), way.dot(v));
            let t = normal - n;
            let t = DVec2::new(t.dot(u), t.dot(v));
            let by = 1.0 / w.length_squared().max(1e-300);
            ways += DMat2::from_cols(w * w.x, w * w.y) * by;
            turns += DMat2::from_cols(t * w.x, t * w.y) * by;
            count += 1;
        };
        for (o, step) in &near {
            if let Some(p) = &s.planes[*o] {
                if p.normal.dot(n) > 0.0 {
                    add(*step + p.normal * p.ahead - here, p.normal);
                }
            }
        }
        for b in cells.skin.bounds(c) {
            let Some(cos) = self.wall[b] else { continue };
            let out = cells.bound[b].unit;
            let Some(along) = (n - out * n.dot(out)).try_normalize() else {
                continue;
            };
            // Where the liquid wets the wall the surface lies along it, turned away from it.
            let sine = (1.0 - cos * cos).max(0.0).sqrt();
            let normal = along * sine - out * cos;
            let to = cells.bounds[b].offset;
            let way = out * (to - here).dot(out);
            let way = way - n * way.dot(n);
            if way.length_squared() > 0.0 {
                add(way, normal);
            }
        }
        if count < LEAST {
            return None;
        }
        // A direction nothing is known of adds no bend.
        let small = 1e-6 * (ways.x_axis.x + ways.y_axis.y);
        let eased = ways + DMat2::from_diagonal(DVec2::splat(small));
        let k = turns * eased.inverse();
        Some(k.x_axis.x + k.y_axis.y)
    }

    /// The surface when it lies just between a full cell and an empty one.
    fn on_a_side(&self, room: &Room, s: &State, c: usize) -> Option<Plane> {
        if s.share[c] < 0.5 {
            return None;
        }
        (0..6).find_map(|k| match self.beside[c][k] {
            Beside::Cell(o) if s.share[o as usize] < 0.5 && s.planes[o as usize].is_none() => {
                let out = if k % 2 == 1 { 1.0 } else { -1.0 };
                Some(Plane {
                    normal: DVec3::AXES[k / 2] * out,
                    ahead: 0.5 * room.boxes.size[c][k / 2],
                })
            }
            _ => None,
        })
    }

    /// 1/m by cell, positive where the liquid bulges out; zero away from the surface.
    fn of_cells(&self, room: &Room, s: &State) -> Vec<Option<f64>> {
        let n = room.cells.count();
        // No surface is bent more than a ball in its cell.
        let within = |c: usize, k: f64| {
            let most = 2.0 / room.boxes.size[c].min_element();
            k.clamp(-most, most)
        };
        // By heights, and whether there is a surface at all.
        let sure: Vec<(Option<Plane>, Option<f64>)> = parallel::collect(n, WORK, |c| {
            let plane = s.planes[c].or_else(|| self.on_a_side(room, s, c));
            let bend = plane.and_then(|p| self.by_heights(room, s, c, &p));
            (plane, bend.map(|k| within(c, k)))
        });
        parallel::collect(n, WORK, |c| {
            let (plane, own) = &sure[c];
            let plane = plane.as_ref()?;
            own.or_else(|| near(room, c, |o| sure[o].1))
                .or_else(|| self.by_normals(room, s, c, plane).map(|k| within(c, k)))
        })
    }

    /// Pa by face between cells: the strength of the surface times its bend.
    pub fn pulls(&self, room: &Room, s: &State, strength: f64) -> Vec<f64> {
        let cells = &room.cells;
        let own = self.of_cells(room, s);
        // How much a cell knows: one that is half full most.
        let sure = |c: usize| (s.share[c] * (1.0 - s.share[c])).max(1e-9);
        let around = |c: usize| near(room, c, |o| own[o]);
        parallel::collect(cells.faces.len(), 30, |f| {
            let (a, b) = (cells.faces[f].from as usize, cells.faces[f].to as usize);
            if s.share[a] == s.share[b] {
                return 0.0;
            }
            let bend = match (own[a], own[b]) {
                (Some(x), Some(y)) => (x * sure(a) + y * sure(b)) / (sure(a) + sure(b)),
                (Some(x), None) | (None, Some(x)) => x,
                (None, None) => match (around(a), around(b)) {
                    (Some(x), Some(y)) => 0.5 * (x + y),
                    (Some(x), None) | (None, Some(x)) => x,
                    (None, None) => 0.0,
                },
            };
            strength * bend
        })
    }
}

/// The mean of a value over the neighbours of a cell that have it.
fn near(room: &Room, c: usize, of: impl Fn(usize) -> Option<f64>) -> Option<f64> {
    let cells = &room.cells;
    let own = cells.skin.faces(c).filter_map(|(f, second)| {
        let face = &cells.faces[f];
        of(if second { face.from } else { face.to } as usize)
    });
    let (sum, all) = own.fold((0.0, 0.0), |(s, n), k| (s + k, n + 1.0));
    (all > 0.0).then(|| sum / all)
}
