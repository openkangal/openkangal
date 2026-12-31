// SPDX-License-Identifier: AGPL-3.0-or-later
//! A face that bends two ways laid flat with the least stretch
//! (docs/design/ducts-and-edits.md §3). The face is meshed; every triangle
//! keeps a flat copy of itself, and the net in the plane is found whose
//! triangles differ least from their copies: in turn the best turn of every
//! copy, then the places that suit all of them, until nothing is gained.
//! What it says is geometry only: cloth or sheet metal stretches by laws of
//! its own.

mod mesh;
#[cfg(test)]
mod tests;

use crate::brep::Solid;
use crate::bspline::{BsplineCurve, Interpolation};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::gsd_ops::{fit_between, FIT};
use crate::surface::Surface;
use crate::tol;
use crate::wireframe::Piece;
use glam::{DVec2, DVec3};
use mesh::{near_on, Net};
use std::fmt;
use std::sync::Arc;

/// Rounds at most, and the gain of a round it stops below.
const ROUNDS: usize = 100;
const GAIN: f64 = 1e-4;
/// How much more the lengths along a kept line count.
const KEPT: f64 = 1000.0;
/// A curve lies on the face within this (mm).
const ON: f64 = 1e-2;
/// Above this stretch the material will wrinkle or tear.
pub const MUCH: f64 = 0.05;

/// Why a face is not laid flat.
#[derive(Clone, Debug, PartialEq)]
pub enum StretchError {
    /// More than one face, or one without triangles.
    OneFace,
    /// It closes in itself: cut it open first.
    Closed,
    /// Triangles turn over: it bends too far round for one flat piece.
    Folds,
    /// A curve is this far off the face (mm).
    Off { distance: f64 },
    /// A place of the flat pattern lies beside it.
    Beside,
    /// The point or the direction says no place.
    Place,
}

impl fmt::Display for StretchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            StretchError::OneFace => write!(f, "one face is needed"),
            StretchError::Closed => write!(f, "the face closes in itself"),
            StretchError::Folds => write!(f, "the flat pattern would fold over itself"),
            StretchError::Off { distance } => write!(f, "a curve is {distance:.4} mm off"),
            StretchError::Beside => write!(f, "a place lies beside the flat pattern"),
            StretchError::Place => write!(f, "the point or the direction cannot be used"),
        }
    }
}

impl std::error::Error for StretchError {}

/// How the lengths changed, 0.02 for two parts in a hundred longer.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Stretched {
    pub least: f64,
    pub most: f64,
    /// The mean change without its sign, by area.
    pub mean: f64,
    /// mm² on the face and flat.
    pub area: [f64; 2],
}

/// A face laid flat.
#[derive(Clone, Debug)]
pub struct FlatSkin {
    net: Net,
    flat: Vec<DVec2>,
    surface: Surface,
    outline: Vec<Piece>,
    size: f64,
    pub stretched: Stretched,
    /// Of every corner of the net the change of length there.
    share: Vec<f64>,
}

/// One triangle for the solver.
struct Cell {
    of: [usize; 3],
    /// Its flat copy.
    own: [DVec2; 3],
    /// Half the cotangent at the corner opposite the edge that starts at each
    /// corner's next one.
    cot: [f64; 3],
    area: f64,
}

impl Cell {
    fn new(net: &Net, of: [usize; 3]) -> Cell {
        let p = of.map(|k| net.points[k]);
        let (u, v) = (p[1] - p[0], p[2] - p[0]);
        let long = u.length();
        let x = u / long;
        let across = v - x * v.dot(x);
        let own = [
            DVec2::ZERO,
            DVec2::new(long, 0.0),
            DVec2::new(v.dot(x), across.length()),
        ];
        let twice = long * across.length();
        let cot = [0, 1, 2].map(|k| {
            let (a, b) = (own[(k + 1) % 3] - own[k], own[(k + 2) % 3] - own[k]);
            0.5 * a.dot(b) / twice
        });
        Cell {
            of,
            own,
            cot,
            area: 0.5 * twice,
        }
    }

    /// The edges: both ends (0 to 2) and the weight.
    fn edges(&self) -> [(usize, usize, f64); 3] {
        [0, 1, 2].map(|k| ((k + 1) % 3, (k + 2) % 3, self.cot[k]))
    }

    /// The turn (cosine, sine) that brings the copy nearest to the net.
    fn turn(&self, flat: &[DVec2]) -> DVec2 {
        let (mut c, mut s) = (0.0, 0.0);
        for (i, j, w) in self.edges() {
            let u = flat[self.of[i]] - flat[self.of[j]];
            let x = self.own[i] - self.own[j];
            c += w * x.dot(u);
            s += w * x.perp_dot(u);
        }
        DVec2::new(c, s).try_normalize().unwrap_or(DVec2::X)
    }

    /// The two stretches, the larger first; the second is below 0 where the
    /// triangle is turned over.
    fn stretches(&self, flat: &[DVec2]) -> [f64; 2] {
        let u = self.of.map(|k| flat[k]);
        let (a, b) = (u[1] - u[0], u[2] - u[0]);
        let long = self.own[1].x;
        let first = a / long;
        let second = (b - first * self.own[2].x) / self.own[2].y;
        // Of the matrix with these columns.
        let sum = 0.5 * (first - second.perp()).length();
        let half = 0.5 * (first + second.perp()).length();
        [sum + half, sum - half]
    }
}

/// A run along which lengths are kept: two places and how far apart.
struct Link {
    from: ([usize; 3], DVec3),
    to: ([usize; 3], DVec3),
    long: f64,
}

fn weighed(at: &([usize; 3], DVec3), v: &[DVec2]) -> DVec2 {
    v[at.0[0]] * at.1.x + v[at.0[1]] * at.1.y + v[at.0[2]] * at.1.z
}

/// The system of the second step: springs and kept links.
struct System<'a> {
    cells: &'a [Cell],
    links: &'a [Link],
    diagonal: Vec<f64>,
}

impl<'a> System<'a> {
    fn new(cells: &'a [Cell], links: &'a [Link], count: usize) -> System<'a> {
        let mut diagonal = vec![0.0; count];
        for c in cells {
            for (i, j, w) in c.edges() {
                diagonal[c.of[i]] += w;
                diagonal[c.of[j]] += w;
            }
        }
        for l in links {
            for at in [&l.to, &l.from] {
                for k in 0..3 {
                    diagonal[at.0[k]] += KEPT * at.1[k] * at.1[k];
                }
            }
        }
        for d in &mut diagonal {
            // Corners of very blunt triangles.
            *d = d.max(1e-3);
        }
        System {
            cells,
            links,
            diagonal,
        }
    }

    fn times(&self, v: &[DVec2]) -> Vec<DVec2> {
        let mut out = vec![DVec2::ZERO; v.len()];
        for c in self.cells {
            for (i, j, w) in c.edges() {
                let d = (v[c.of[i]] - v[c.of[j]]) * w;
                out[c.of[i]] += d;
                out[c.of[j]] -= d;
            }
        }
        for l in self.links {
            let d = (weighed(&l.to, v) - weighed(&l.from, v)) * KEPT;
            for k in 0..3 {
                out[l.to.0[k]] += d * l.to.1[k];
                out[l.from.0[k]] -= d * l.from.1[k];
            }
        }
        out
    }

    /// Conjugate gradients from `x` on.
    fn solve(&self, right: &[DVec2], x: &mut [DVec2]) {
        let dot =
            |a: &[DVec2], b: &[DVec2]| -> f64 { a.iter().zip(b).map(|(a, b)| a.dot(*b)).sum() };
        let ready = |r: &[DVec2]| -> Vec<DVec2> {
            r.iter().zip(&self.diagonal).map(|(r, d)| *r / *d).collect()
        };
        let have = self.times(x);
        let mut r: Vec<DVec2> = right.iter().zip(&have).map(|(b, a)| *b - *a).collect();
        let mut z = ready(&r);
        let mut p = z.clone();
        let mut rz = dot(&r, &z);
        let stop = 1e-20 * dot(right, &ready(right)).max(1e-300);
        for _ in 0..4000 {
            if !(rz > stop) {
                break;
            }
            let ap = self.times(&p);
            let along = dot(&p, &ap);
            if !(along > 0.0) {
                break;
            }
            let a = rz / along;
            for k in 0..x.len() {
                x[k] += p[k] * a;
                r[k] -= ap[k] * a;
            }
            z = ready(&r);
            let next = dot(&r, &z);
            let b = next / rz;
            rz = next;
            for k in 0..p.len() {
                p[k] = z[k] + p[k] * b;
            }
        }
    }
}

/// A flat net to begin with: triangle after triangle laid beside the last.
fn begun(net: &Net) -> Vec<DVec2> {
    let n = net.points.len();
    let mut sums = vec![(DVec2::ZERO, 0.0); n];
    let middle = net.points.iter().copied().sum::<DVec3>() / n as f64;
    let centre = |t: &[usize; 3]| t.iter().map(|k| net.points[*k]).sum::<DVec3>() / 3.0;
    let far = |t: usize| centre(&net.tris[t]).distance(middle);
    let first = (0..net.tris.len()).min_by(|a, b| far(*a).total_cmp(&far(*b)));
    let Some(first) = first else {
        return Vec::new();
    };
    let edges = net.edges();
    let mut seen = vec![false; net.tris.len()];
    let mut line = std::collections::VecDeque::from([first]);
    seen[first] = true;
    let at = |s: &(DVec2, f64)| (s.1 > 0.0).then(|| s.0 / s.1);
    while let Some(t) = line.pop_front() {
        let cell = Cell::new(net, net.tris[t]);
        let known: Vec<usize> = (0..3).filter(|&k| sums[cell.of[k]].1 > 0.0).collect();
        if known.len() < 2 {
            for k in 0..3 {
                sums[cell.of[k]] = (cell.own[k], 1.0);
            }
        } else {
            // Laid by two known corners, the third is new or another word.
            let (i, j) = (known[0], known[1]);
            if let (Some(a), Some(b)) = (at(&sums[cell.of[i]]), at(&sums[cell.of[j]])) {
                let own = cell.own[j] - cell.own[i];
                let turn = own.conjugated((b - a).normalize_or_zero());
                let k = 3 - i - j;
                let p =
                    0.5 * (a + b) + turn.rotate(cell.own[k] - 0.5 * (cell.own[i] + cell.own[j]));
                let s = &mut sums[cell.of[k]];
                *s = (s.0 + p, s.1 + 1.0);
            }
        }
        for k in 0..3 {
            let e = mesh::key(net.tris[t][k], net.tris[t][(k + 1) % 3]);
            for &u in edges.get(&e).into_iter().flatten() {
                if !seen[u] {
                    seen[u] = true;
                    line.push_back(u);
                }
            }
        }
    }
    sums.iter().map(|s| at(s).unwrap_or(DVec2::ZERO)).collect()
}

/// The turn from this direction to another.
trait Conjugated {
    fn conjugated(self, to: DVec2) -> DVec2;
}

impl Conjugated for DVec2 {
    fn conjugated(self, to: DVec2) -> DVec2 {
        let own = self.normalize_or_zero();
        DVec2::new(own.dot(to), own.perp_dot(to))
    }
}

impl FlatSkin {
    /// The one face of `sheet` laid flat; lengths along `keep`, curves on it,
    /// stay before all others.
    pub fn new(sheet: &Solid, keep: &[Piece]) -> Result<FlatSkin, StretchError> {
        let [face] = sheet.faces.as_slice() else {
            return Err(StretchError::OneFace);
        };
        let net = Net::of(sheet).ok_or(StretchError::OneFace)?;
        if net.borders().is_empty() {
            return Err(StretchError::Closed);
        }
        let size = net.size;
        let cells: Vec<Cell> = net.tris.iter().map(|t| Cell::new(&net, *t)).collect();
        let mut links = Vec::new();
        for piece in keep {
            let (places, _) = spaced(piece, net.step);
            for w in places.windows(2) {
                let (from, to) = (net.place(w[0]), net.place(w[1]));
                for d in [from.2, to.2] {
                    if d > ON {
                        return Err(StretchError::Off { distance: d });
                    }
                }
                links.push(Link {
                    from: (net.tris[from.0], from.1),
                    to: (net.tris[to.0], to.1),
                    long: w[0].distance(w[1]),
                });
            }
        }
        let mut flat = begun(&net);
        let system = System::new(&cells, &links, flat.len());
        let energy = |flat: &[DVec2]| -> f64 {
            let one = |c: &Cell| {
                let [a, b] = c.stretches(flat);
                c.area * ((a - 1.0).powi(2) + (b - 1.0).powi(2))
            };
            let kept = |l: &Link| {
                let d = weighed(&l.to, flat).distance(weighed(&l.from, flat)) - l.long;
                KEPT * d * d
            };
            cells.iter().map(one).sum::<f64>() + links.iter().map(kept).sum::<f64>()
        };
        let mut last = energy(&flat);
        for _ in 0..ROUNDS {
            let mut right = vec![DVec2::ZERO; flat.len()];
            for c in &cells {
                let turn = c.turn(&flat);
                for (i, j, w) in c.edges() {
                    let d = turn.rotate(c.own[i] - c.own[j]) * w;
                    right[c.of[i]] += d;
                    right[c.of[j]] -= d;
                }
            }
            for l in &links {
                let way = weighed(&l.to, &flat) - weighed(&l.from, &flat);
                let d = way.normalize_or_zero() * (l.long * KEPT);
                for k in 0..3 {
                    right[l.to.0[k]] += d * l.to.1[k];
                    right[l.from.0[k]] -= d * l.from.1[k];
                }
            }
            system.solve(&right, &mut flat);
            let now = energy(&flat);
            let done = last - now <= GAIN * last || now <= 1e-16 * size * size;
            last = now;
            if done {
                break;
            }
        }
        let mut stretched = Stretched {
            least: f64::INFINITY,
            most: f64::NEG_INFINITY,
            ..Default::default()
        };
        let mut share = vec![(0.0, 0.0); flat.len()];
        for c in &cells {
            let [a, b] = c.stretches(&flat);
            if !(b > 0.0) {
                return Err(StretchError::Folds);
            }
            stretched.most = stretched.most.max(a - 1.0);
            stretched.least = stretched.least.min(b - 1.0);
            stretched.mean += c.area * 0.5 * ((a - 1.0).abs() + (b - 1.0).abs());
            stretched.area[0] += c.area;
            stretched.area[1] += c.area * a * b;
            let worst = if (a - 1.0).abs() > (b - 1.0).abs() {
                a - 1.0
            } else {
                b - 1.0
            };
            for k in c.of {
                share[k].0 += worst * c.area;
                share[k].1 += c.area;
            }
        }
        stretched.mean /= stretched.area[0];
        let outline = (face.loops.iter().flatten())
            .map(|c| &sheet.edges[c.edge])
            .map(|e| (e.curve.clone(), [e.t0, e.t1]))
            .collect();
        Ok(FlatSkin {
            surface: face.surface.clone(),
            net,
            flat,
            outline,
            size,
            stretched,
            share: share.iter().map(|s| s.0 / f64::max(s.1, 1e-300)).collect(),
        })
    }

    /// The triangles on the face with the change of length at each corner.
    pub fn shares(&self) -> impl Iterator<Item = ([DVec3; 3], [f64; 3])> + '_ {
        (self.net.tris.iter()).map(|t| (t.map(|k| self.net.points[k]), t.map(|k| self.share[k])))
    }

    /// The surface the face lies on.
    pub fn surface(&self) -> &Surface {
        &self.surface
    }

    /// A place about the middle of the face.
    pub fn middle(&self) -> DVec3 {
        let n = self.net.points.len() as f64;
        let mean = self.net.points.iter().copied().sum::<DVec3>() / n;
        let (t, at, _) = self.net.place(mean);
        let p = self.net.tris[t].map(|k| self.net.points[k]);
        p[0] * at.x + p[1] * at.y + p[2] * at.z
    }

    /// The borders of the face.
    pub fn outline(&self) -> &[Piece] {
        &self.outline
    }

    /// Laid with `point` of the face on the origin of a plane and `direction`
    /// there along its first axis.
    pub fn laid(&self, point: DVec3, direction: DVec3) -> Result<Laid<'_>, StretchError> {
        let (t, at, off) = self.net.place(point);
        if off > ON * 10.0 {
            return Err(StretchError::Off { distance: off });
        }
        let cell = Cell::new(&self.net, self.net.tris[t]);
        let p = cell.of.map(|k| self.net.points[k]);
        let x = (p[1] - p[0]).normalize_or_zero();
        let n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
        let own = DVec2::new(direction.dot(x), direction.dot(n.cross(x)));
        if own.length() < 1e-6 * direction.length().max(1e-300) {
            return Err(StretchError::Place);
        }
        let u = cell.of.map(|k| self.flat[k]);
        let first = (u[1] - u[0]) / cell.own[1].x;
        let second = (u[2] - u[0] - first * cell.own[2].x) / cell.own[2].y;
        let along = (first * own.x + second * own.y)
            .try_normalize()
            .ok_or(StretchError::Place)?;
        Ok(Laid {
            skin: self,
            origin: weighed(&(self.net.tris[t], at), &self.flat),
            along,
        })
    }
}

/// A flat face with its place in a plane.
pub struct Laid<'a> {
    skin: &'a FlatSkin,
    origin: DVec2,
    along: DVec2,
}

impl Laid<'_> {
    /// Curves of the face in `plane`.
    pub fn flatten(&self, pieces: &[Piece], plane: &Plane) -> Result<Vec<Piece>, StretchError> {
        let skin = self.skin;
        let go = |p: DVec3| {
            let (t, at, off) = skin.net.place(p);
            // A chord of the net is a little below the face.
            if off > ON + skin.net.sag {
                return Err(StretchError::Off { distance: off });
            }
            let q = weighed(&(skin.net.tris[t], at), &skin.flat) - self.origin;
            let q = DVec2::new(self.along.dot(q), self.along.perp_dot(q));
            Ok(plane.origin + plane.x * q.x + plane.y * q.y)
        };
        carried(pieces, skin.net.step, &go)
    }

    /// Curves of `plane` on the face.
    pub fn wrap(&self, pieces: &[Piece], plane: &Plane) -> Result<Vec<Piece>, StretchError> {
        let skin = self.skin;
        let go = |p: DVec3| {
            let q = DVec2::new(
                (p - plane.origin).dot(plane.x),
                (p - plane.origin).dot(plane.y),
            );
            let q = self.origin + self.along.rotate(q);
            let (t, at, off) = near_on(&skin.net.tris, |k| skin.flat[k].extend(0.0), q.extend(0.0));
            if off > 1e-3 * skin.size {
                return Err(StretchError::Beside);
            }
            let p = skin.net.tris[t].map(|k| skin.net.points[k]);
            let p = p[0] * at.x + p[1] * at.y + p[2] * at.z;
            Ok(skin.surface.closest(p).1)
        };
        let rough = carried(pieces, skin.net.step, &go)?;
        // Between its places the curve is only near the face: brought down onto
        // it all along, so that it can cut it.
        let onto = |piece: Piece| {
            let at = |t: f64| skin.surface.closest(piece.0.eval(t)).1;
            let knots = match &piece.0 {
                Curve::Bspline(b) => b.breaks(),
                _ => Vec::new(),
            };
            let inner = knots.get(1..knots.len().saturating_sub(1)).unwrap_or(&[]);
            match fit_between(&at, piece.1, inner, false, FIT) {
                Some(on) => (Curve::Bspline(Arc::new(on)), piece.1),
                None => piece,
            }
        };
        Ok(rough.into_iter().map(onto).collect())
    }
}

/// Places along a piece no farther apart than about `step`, and their
/// parameters.
fn spaced((curve, [t0, t1]): &Piece, step: f64) -> (Vec<DVec3>, Vec<f64>) {
    let rough: f64 = (0..64)
        .map(|k| {
            let at = |k: usize| curve.eval(t0 + (t1 - t0) * k as f64 / 64.0);
            at(k).distance(at(k + 1))
        })
        .sum();
    let n = ((rough / step).ceil() as usize).clamp(8, 400);
    let at: Vec<f64> = (0..=n)
        .map(|k| t0 + (t1 - t0) * k as f64 / n as f64)
        .collect();
    (at.iter().map(|t| curve.eval(*t)).collect(), at)
}

/// The pieces with every place sent by `go`. The net is flat between its
/// corners, so places about two of its steps apart say all it knows.
fn carried(
    pieces: &[Piece],
    step: f64,
    go: &dyn Fn(DVec3) -> Result<DVec3, StretchError>,
) -> Result<Vec<Piece>, StretchError> {
    pieces
        .iter()
        .map(|piece| {
            let (places, _) = spaced(piece, 2.0 * step);
            let to = places
                .iter()
                .map(|p| go(*p))
                .collect::<Result<Vec<_>, _>>()?;
            let long: f64 = to.windows(2).map(|w| w[0].distance(w[1])).sum();
            if long <= tol::LINEAR {
                return Err(StretchError::Place);
            }
            let made = BsplineCurve::interpolate(&to, &Interpolation::default())
                .map_err(|_| StretchError::Place)?;
            let range = made.domain();
            Ok((Curve::Bspline(Arc::new(made)), range))
        })
        .collect()
}
