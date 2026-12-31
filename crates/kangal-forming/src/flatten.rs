// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blank a finished shape was made of, in one step.
//!
//! It is the flat sheet whose stresses are in balance in the finished shape,
//! its edges free, the metal straining straight from flat to finished with
//! its volume kept (after Guo, Batoz and others 1990, "the inverse
//! approach"). Bending, friction and the blank holder are left out, so it
//! says how large the blank is and roughly how the thickness spreads, not
//! whether the part can be made.
//!
//! Every point of the metal may slide along the finished shape, so what is to
//! vanish is the force at each point along the shape there. The unknowns are
//! the flat places of the points: a point that slides one way over the shape
//! has come from a place further back in the blank. They move under what is
//! out of balance until they rest (dynamic relaxation, Underwood 1983), from
//! a first guess without a triangle upside down ([`crate::start`]).
//!
//! The sheet of the least work is not that one. Its edge would creep inwards
//! to save metal, and where the sheet is pressed together a few triangles
//! would take all of it and leave the others as they were. In balance the
//! thicker place carries more, so the strain spreads.

use crate::start::{start, Loops};
use crate::{FormingError, Metal};
use glam::DVec3;

const MOST_STEPS: usize = 50_000;
/// After how many steps the masses are taken anew.
const ANEW: usize = 20;
/// It rests when no point has further to go than this part of the size of
/// the shape.
const STILL: f64 = 1e-4;
/// The part of its thickness below which a sheet has torn. No triangle
/// carries as if it were thinner: the thinnest would take all of the strain.
const TORN: f64 = 0.8;

#[derive(Clone, Debug, PartialEq)]
pub struct Flattened {
    /// The flat place of each point of the shape, turned so that it lies as
    /// the shape seen from above does.
    pub points: Vec<[f64; 2]>,
    /// The outer edge first, then the holes; numbers of points, the sheet on
    /// the left.
    pub outline: Vec<Vec<u32>>,
    /// mm².
    pub area: f64,
    /// At each point: thickness of the shape, larger and smaller strain.
    pub thickness: Vec<f64>,
    pub major: Vec<f64>,
    pub minor: Vec<f64>,
    /// Did it come to rest by itself?
    pub settled: bool,
}

/// A triangle of the finished shape.
struct Piece {
    nodes: [u32; 3],
    area: f64,
    /// Slopes of the corner shares over the triangle laid flat.
    grad: [[f64; 2]; 3],
    /// From the axes of the triangle laid flat to those of each corner, the
    /// triangle turned into the plane of the shape there.
    into: [[[f64; 2]; 2]; 3],
}

/// The even strain from the two in the sheet: `k sqrt(a² + b² + 2 q a b)`.
#[derive(Clone, Copy)]
struct Even {
    k: f64,
    q: f64,
}

impl Even {
    fn new(mean_r: f64) -> Even {
        Even {
            k: (1.0 + mean_r) / (1.0 + 2.0 * mean_r).sqrt(),
            q: mean_r / (1.0 + mean_r),
        }
    }

    fn of(self, [a, b]: [f64; 2]) -> f64 {
        self.k * (a * a + b * b + 2.0 * self.q * a * b).max(0.0).sqrt()
    }
}

struct Work<'a> {
    metal: &'a Metal,
    even: Even,
    pieces: Vec<Piece>,
    count: usize,
}

/// `J` from the shape to the flat sheet, and its two stretches with the
/// direction of the first in the shape.
fn stretches(j: [[f64; 2]; 2]) -> Option<([f64; 2], [f64; 2])> {
    let det = j[0][0] * j[1][1] - j[0][1] * j[1][0];
    if !(det > 0.0) {
        return None;
    }
    let a = j[0][0] * j[0][0] + j[1][0] * j[1][0];
    let b = j[0][1] * j[0][1] + j[1][1] * j[1][1];
    let c = j[0][0] * j[0][1] + j[1][0] * j[1][1];
    let half = 0.5 * (a - b);
    let first = (0.5 * (a + b) + half.hypot(c)).sqrt();
    let angle = 0.5 * c.atan2(half);
    let (sin, cos) = angle.sin_cos();
    Some(([first, det / first], [cos, sin]))
}

impl Work<'_> {
    fn map(piece: &Piece, x: &[f64]) -> [[f64; 2]; 2] {
        let mut j = [[0.0; 2]; 2];
        for (n, g) in piece.nodes.iter().zip(piece.grad) {
            for a in 0..2 {
                let own = x[2 * *n as usize + a];
                j[a][0] += own * g[0];
                j[a][1] += own * g[1];
            }
        }
        j
    }

    /// The even stress over the even strain.
    fn over(&self, strain: f64) -> f64 {
        let young = self.metal.young;
        let first = self.metal.curve[0][1] / young;
        match strain <= first {
            true => young,
            false => self.metal.stress(strain - first).0 / strain,
        }
    }

    /// What each point resists with along the shape, for a sheet of
    /// thickness 1. `None` where a triangle lies upside down.
    fn at(&self, x: &[f64], now: &mut Now) -> Option<()> {
        now.force.fill([0.0; 2]);
        now.mass.fill(0.0);
        now.way.fill([[0.0; 2]; 2]);
        for p in &self.pieces {
            let j = Work::map(p, x);
            let ([s1, s2], [cos, sin]) = stretches(j)?;
            let e = [-s1.ln(), -s2.ln()];
            let even = self.even.of(e);
            let volume = p.area * kangal_field::larger(TORN, s1 * s2);
            let q = self.even.q;
            let stiff = volume * self.over(even) * self.even.k * self.even.k;
            // The metal is pulled back over the shape when its place in the
            // blank goes on, so the stress counts the other way round.
            let g1 = -stiff * (e[0] + q * e[1]);
            let g2 = -stiff * (e[1] + q * e[0]);
            let m = [
                g1 * cos * cos + g2 * sin * sin,
                (g1 - g2) * cos * sin,
                g1 * sin * sin + g2 * cos * cos,
            ];
            let slope = p.grad.map(|g| g[0].hypot(g[1]));
            let all: f64 = slope.iter().sum();
            for (k, n) in p.nodes.iter().enumerate() {
                let (n, g, into) = (*n as usize, p.grad[k], &p.into[k]);
                let own = [m[0] * g[0] + m[1] * g[1], m[1] * g[0] + m[2] * g[1]];
                for a in 0..2 {
                    now.force[n][a] += into[a][0] * own[0] + into[a][1] * own[1];
                    for b in 0..2 {
                        let part = j[a][0] * into[b][0] + j[a][1] * into[b][1];
                        now.way[n][a][b] += p.area * part;
                    }
                }
                // Short enough a step for the stiffest answer around.
                now.mass[n] += stiff * (1.0 + q) * (1.0 + even) * slope[k] * all;
            }
        }
        now.force
            .iter()
            .all(|f| f.iter().all(|v| v.is_finite()))
            .then_some(())
    }

    /// The part of the way along `d` after which the first triangle has no
    /// area left.
    fn room(&self, x: &[f64], d: &[f64]) -> f64 {
        let mut most = f64::INFINITY;
        for p in &self.pieces {
            let (j, k) = (Work::map(p, x), Work::map(p, d));
            let c = j[0][0] * j[1][1] - j[0][1] * j[1][0];
            let a = k[0][0] * k[1][1] - k[0][1] * k[1][0];
            let b = j[0][0] * k[1][1] + k[0][0] * j[1][1] - j[0][1] * k[1][0] - k[0][1] * j[1][0];
            // The first t above zero with a t² + b t + c = 0; c > 0.
            let under = b * b - 4.0 * a * c;
            if under < 0.0 {
                continue;
            }
            let far = -b + under.sqrt();
            // Written so that neither a near zero nor cancelling hurts.
            let roots = [2.0 * c / far, 2.0 * c / (-b - under.sqrt())];
            for t in roots.into_iter().filter(|t| *t > 0.0) {
                most = most.min(t);
            }
        }
        most
    }
}

/// What [`Work::at`] finds at each point.
struct Now {
    /// Along the two axes of the shape there.
    force: Vec<[f64; 2]>,
    /// That with which a step of 1 is short enough.
    mass: Vec<f64>,
    /// From a way along the shape to one in the blank, times the area around.
    way: Vec<[[f64; 2]; 2]>,
}

/// Moves the points until what they resist with is in balance. `true`: they
/// came to rest.
fn settle(
    work: &Work,
    x: &mut [f64],
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<bool, FormingError> {
    let count = work.count;
    let mut around = vec![0.0; count];
    for p in &work.pieces {
        p.nodes.iter().for_each(|n| around[*n as usize] += p.area);
    }
    let area: f64 = work.pieces.iter().map(|p| p.area).sum();
    let near = STILL * area.sqrt();
    let mut now = Now {
        force: vec![[0.0; 2]; count],
        mass: vec![0.0; count],
        way: vec![[[0.0; 2]; 2]; count],
    };
    let mut before = now.force.clone();
    let mut mass = now.mass.clone();
    // Along the shape, and the way in the blank that belongs to it.
    let mut speeds = vec![[0.0; 2]; count];
    let mut flat = vec![0.0; 2 * count];
    // For how much of a swing there was nearly nothing left to go.
    let mut still = 0.0;
    for step in 0..MOST_STEPS {
        work.at(x, &mut now)
            .ok_or_else(|| FormingError::input("the shape cannot be laid flat"))?;
        if step % ANEW == 0 {
            mass.clone_from(&now.mass);
        }
        let (mut stiff, mut moving) = (0.0, 0.0);
        for n in 0..count {
            for (a, v) in speeds[n].iter().enumerate() {
                stiff += v * (now.force[n][a] - before[n][a]);
                moving += mass[n] * v * v;
            }
        }
        if step > 0 && moving == 0.0 {
            return Ok(true);
        }
        // The slowest swing in the way it goes, as an angle in a step, by
        // Rayleigh's quotient of the last way.
        let swing = match step {
            0 => 0.0,
            _ => (stiff / moving).max(0.0).sqrt().min(1.0),
        };
        before.clone_from(&now.force);
        for n in 0..count {
            // A node of no element does not move.
            if around[n] == 0.0 || mass[n] == 0.0 {
                continue;
            }
            for (a, v) in speeds[n].iter_mut().enumerate() {
                let push = now.force[n][a] / mass[n];
                *v = match step {
                    0 => -0.5 * push,
                    _ => ((1.0 - swing) * *v - push) / (1.0 + swing),
                };
            }
            for a in 0..2 {
                flat[2 * n + a] = {
                    let (way, v) = (now.way[n][a], speeds[n]);
                    (way[0] * v[0] + way[1] * v[1]) / around[n]
                };
            }
        }
        let part = (0.5 * work.room(x, &flat)).min(1.0);
        x.iter_mut().zip(&flat).for_each(|(x, v)| *x += part * v);
        let mut fastest = 0.0;
        for v in speeds.iter_mut().flatten() {
            *v *= part;
            fastest = kangal_field::larger(fastest, v.abs());
        }
        // Damped as much as the slowest swing needs, what is left to go is
        // the speed over the swing; small for half a swing, it rests.
        still = match fastest < near * swing {
            true => still + swing,
            false => 0.0,
        };
        if still > std::f64::consts::PI {
            return Ok(true);
        }
        if step % 100 == 0 && !go_on(step as f64 / MOST_STEPS as f64) {
            return Err(FormingError::Stopped);
        }
    }
    Ok(false)
}

/// The direction across the shape at each point, of length 1.
fn normals(shape: &[DVec3], triangles: &[[u32; 3]]) -> Vec<DVec3> {
    let mut out = vec![DVec3::ZERO; shape.len()];
    for t in triangles {
        let [a, b, c] = t.map(|n| shape[n as usize]);
        let own = (b - a).cross(c - a);
        t.iter().for_each(|n| out[*n as usize] += own);
    }
    out.into_iter().map(DVec3::normalize_or_zero).collect()
}

/// Turns `v` as the shortest turn from `a` to `b` does, both of length 1.
fn turned(a: DVec3, b: DVec3, v: DVec3) -> DVec3 {
    let (axis, cos) = (a.cross(b), a.dot(b));
    v * cos + axis.cross(v) + axis * (axis.dot(v) / (1.0 + cos))
}

fn piece(points: &[DVec3], normals: &[DVec3], nodes: [u32; 3]) -> Option<Piece> {
    let [a, b, c] = nodes.map(|n| points[n as usize]);
    let (u, v) = (b - a, c - a);
    let along = u.try_normalize()?;
    let area = 0.5 * u.cross(v).length();
    let longest = u.length().max(v.length()).max((c - b).length());
    if area <= 1e-9 * longest * longest {
        return None;
    }
    let flat = [
        [0.0, 0.0],
        [u.length(), 0.0],
        [v.dot(along), 2.0 * area / u.length()],
    ];
    let grad = std::array::from_fn(|k| {
        let (p, q): ([f64; 2], [f64; 2]) = (flat[(k + 1) % 3], flat[(k + 2) % 3]);
        [(p[1] - q[1]) / (2.0 * area), (q[0] - p[0]) / (2.0 * area)]
    });
    let across = u.cross(v) / (2.0 * area);
    let into = nodes.map(|n| {
        let mut own = normals[n as usize];
        if own.dot(across) < -0.99 || own == DVec3::ZERO {
            // The shape is folded together here; there is no plane to it.
            own = across;
        }
        let first = own.any_orthonormal_vector();
        let axes = [first, own.cross(first)];
        let sides = [along, across.cross(along)].map(|s| turned(across, own, s));
        axes.map(|a| sides.map(|s| a.dot(s)))
    });
    Some(Piece {
        nodes,
        area,
        grad,
        into,
    })
}

/// Turns and moves the flat sheet to lie as the shape does from above.
fn laid(x: &[f64], shape: &[DVec3]) -> Vec<[f64; 2]> {
    let count = shape.len() as f64;
    let mean = shape.iter().sum::<DVec3>() / count;
    let sum = |k: usize| x.iter().skip(k).step_by(2).sum::<f64>() / count;
    let own = [sum(0), sum(1)];
    let (mut cos, mut sin) = (0.0, 0.0);
    let all = || x.chunks_exact(2).map(|p| [p[0] - own[0], p[1] - own[1]]);
    for (p, s) in all().zip(shape) {
        let q = *s - mean;
        cos += p[0] * q.x + p[1] * q.y;
        sin += p[0] * q.y - p[1] * q.x;
    }
    let size = cos.hypot(sin);
    let (cos, sin) = match size > 0.0 {
        true => (cos / size, sin / size),
        false => (1.0, 0.0),
    };
    all()
        .map(|p| {
            [
                mean.x + cos * p[0] - sin * p[1],
                mean.y + sin * p[0] + cos * p[1],
            ]
        })
        .collect()
}

/// The blank of the shape `points` with `triangles`, anticlockwise seen from
/// one side; z is the direction it was drawn in. `thickness` is that of the
/// blank.
pub fn flatten(
    points: &[[f64; 3]],
    triangles: &[[u32; 3]],
    thickness: f64,
    metal: &Metal,
    mean_r: f64,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Flattened, FormingError> {
    metal.check()?;
    if !(thickness > 0.0 && mean_r > 0.0) {
        return Err(FormingError::input(
            "the sheet needs a thickness and an r-value above zero",
        ));
    }
    let shape: Vec<DVec3> = points.iter().copied().map(DVec3::from_array).collect();
    let loops = Loops::of(points.len(), triangles)?;
    // Seen from below the outer edge runs the other way; turned over it is
    // the same sheet.
    let high: f64 = triangles
        .iter()
        .map(|t| {
            let [a, b, c] = t.map(|n| shape[n as usize]);
            (b - a).cross(c - a).z
        })
        .sum();
    let over = |t: &[u32; 3]| match high < 0.0 {
        true => [t[0], t[2], t[1]],
        false => *t,
    };
    let triangles: Vec<[u32; 3]> = triangles.iter().map(over).collect();
    let loops = match high < 0.0 {
        true => loops.turned(),
        false => loops,
    }
    .sorted(&shape);
    let normals = normals(&shape, &triangles);
    let pieces = triangles.iter().map(|t| {
        piece(&shape, &normals, *t)
            .ok_or_else(|| FormingError::input("a triangle of the shape has no area"))
    });
    let work = Work {
        metal,
        even: Even::new(mean_r),
        pieces: pieces.collect::<Result<_, _>>()?,
        count: points.len(),
    };
    let area: f64 = work.pieces.iter().map(|p| p.area).sum();
    let mut x = start(&shape, &triangles, &loops, area)?;
    let settled = settle(&work, &mut x, go_on)?;

    let mut sum = vec![[0.0; 4]; points.len()];
    let mut flat_area = 0.0;
    for p in &work.pieces {
        let Some(([s1, s2], _)) = stretches(Work::map(p, &x)) else {
            continue;
        };
        flat_area += p.area * s1 * s2;
        // The least shortened way back is the least stretched way there.
        let (major, minor) = (-s2.ln(), -s1.ln());
        for n in p.nodes {
            let own = &mut sum[n as usize];
            for (s, v) in own.iter_mut().zip([major, minor, s1 * s2, 1.0]) {
                *s += p.area * v;
            }
        }
    }
    let mean = |k: usize| {
        sum.iter()
            .map(|s| s[k] / if s[3] == 0.0 { 1.0 } else { s[3] })
            .collect::<Vec<f64>>()
    };
    Ok(Flattened {
        points: laid(&x, &shape),
        outline: loops.all,
        area: flat_area,
        thickness: mean(2).into_iter().map(|v| v * thickness).collect(),
        major: mean(0),
        minor: mean(1),
        settled,
    })
}
