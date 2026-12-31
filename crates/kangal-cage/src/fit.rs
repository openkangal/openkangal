// SPDX-License-Identifier: AGPL-3.0-or-later
//! A closed cage of four-sided faces drawn to a given skin until its own
//! smooth skin lies on it (docs/design/cage.md, "Round a scan").
//!
//! Every place of the smooth skin is a sum of the points of the cage. The sums
//! of the places at the corners after two refinements are worked out once; then
//! the nearest places on the given skin are looked up and the points solved for
//! by least squares, by turns. A small share holds the change of the points
//! smooth, not the points themselves, so it takes nothing from the fit.

use crate::cage::{key, sides, Cage, CageError};
use glam::DVec3;
use std::collections::{BTreeMap, HashMap};

/// Faces at the most: the solution takes the square of their number in memory.
pub const MOST_FITTED: usize = 1500;
/// Rounds that even the points out along the given skin.
const EVEN: usize = 5;
/// Rounds of looking up the nearest places and solving.
const ROUNDS: usize = 12;
/// The share of the smoothness of the change.
const SMOOTH: f64 = 1e-4;

/// How far the smooth skin lies off the given one, at places closer by one
/// refinement than those it was drawn to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Off {
    pub rms: f64,
    pub worst: f64,
}

/// A sum of points of the cage, by their numbers.
type Sum = Vec<(u32, f64)>;

fn added(parts: &[(&Sum, f64)]) -> Sum {
    let mut all: BTreeMap<u32, f64> = BTreeMap::new();
    for (sum, share) in parts {
        for (k, v) in sum.iter() {
            *all.entry(*k).or_insert(0.0) += v * share;
        }
    }
    all.into_iter().collect()
}

/// A closed smooth mesh of four-sided faces whose points are sums of those of
/// the cage.
struct Sums {
    points: Vec<Sum>,
    faces: Vec<[usize; 4]>,
}

impl Sums {
    fn of(cage: &Cage) -> Option<Sums> {
        let four = |f: &Vec<u32>| <[u32; 4]>::try_from(f.as_slice()).ok();
        let faces: Option<Vec<[u32; 4]>> = cage.faces.iter().map(four).collect();
        Some(Sums {
            points: (0..cage.points.len() as u32)
                .map(|k| vec![(k, 1.0)])
                .collect(),
            faces: faces?.into_iter().map(|f| f.map(|p| p as usize)).collect(),
        })
    }

    /// The rule of docs/design/cage.md §1 without sharp edges.
    fn refined(&self) -> Sums {
        let n = self.points.len();
        let middle: Vec<Sum> = (self.faces.iter())
            .map(|f| added(&f.map(|p| (&self.points[p], 0.25))))
            .collect();
        // The edges, each with its faces.
        let mut number: HashMap<[usize; 2], usize> = HashMap::new();
        let mut edges: Vec<([usize; 2], Vec<usize>)> = Vec::new();
        let mut fans: Vec<Vec<usize>> = vec![Vec::new(); n];
        for (k, f) in self.faces.iter().enumerate() {
            for (a, b) in sides(f) {
                fans[a].push(k);
                let at = *number.entry(key(a, b)).or_insert_with(|| {
                    edges.push((key(a, b), Vec::new()));
                    edges.len() - 1
                });
                edges[at].1.push(k);
            }
        }
        let mut spokes: Vec<Vec<usize>> = vec![Vec::new(); n];
        for ([a, b], _) in &edges {
            spokes[*a].push(*b);
            spokes[*b].push(*a);
        }
        let mut points: Vec<Sum> = Vec::with_capacity(n + edges.len() + self.faces.len());
        for (k, p) in self.points.iter().enumerate() {
            let m = spokes[k].len() as f64;
            // The middles of the edges hold the point itself by a half each.
            let mut parts = vec![(p, (m - 3.0) / m + 1.0 / m)];
            parts.extend(spokes[k].iter().map(|q| (&self.points[*q], 1.0 / (m * m))));
            parts.extend(fans[k].iter().map(|f| (&middle[*f], 1.0 / (m * m))));
            points.push(added(&parts));
        }
        for ([a, b], beside) in &edges {
            let mut parts = vec![(&self.points[*a], 0.25), (&self.points[*b], 0.25)];
            parts.extend(beside.iter().map(|f| (&middle[*f], 0.25)));
            points.push(added(&parts));
        }
        points.extend(middle);
        let on = |a: usize, b: usize| n + number[&key(a, b)];
        let mut faces = Vec::with_capacity(4 * self.faces.len());
        for (k, f) in self.faces.iter().enumerate() {
            let centre = n + edges.len() + k;
            for c in 0..4 {
                let [p, after, before] = [f[c], f[(c + 1) % 4], f[(c + 3) % 4]];
                faces.push([p, on(p, after), centre, on(before, p)]);
            }
        }
        Sums { points, faces }
    }

    /// The places of the smooth skin at the points.
    fn on_skin(&self) -> Vec<Sum> {
        let n = self.points.len();
        let mut parts: Vec<Vec<(&Sum, f64)>> = vec![Vec::new(); n];
        let mut edges = vec![0usize; n];
        // On a closed mesh each point has as many faces as edges, and each of
        // its edges leaves it in just one of them.
        for f in &self.faces {
            for c in 0..4 {
                edges[f[c]] += 1;
                parts[f[c]].push((&self.points[f[(c + 1) % 4]], 4.0));
                parts[f[c]].push((&self.points[f[(c + 2) % 4]], 1.0));
            }
        }
        (0..n)
            .map(|k| {
                let m = edges[k] as f64;
                parts[k].push((&self.points[k], m * m));
                let mut sum = added(&parts[k]);
                sum.iter_mut().for_each(|(_, v)| *v /= m * (m + 5.0));
                sum
            })
            .collect()
    }
}

fn placed(sums: &[Sum], points: &[DVec3]) -> Vec<DVec3> {
    let one = |s: &Sum| s.iter().map(|(k, v)| points[*k as usize] * *v).sum();
    sums.iter().map(one).collect()
}

/// Everything about the cage but its points.
fn checked(cage: &Cage) -> Result<Sums, CageError> {
    cage.check()?;
    if cage.faces.len() > MOST_FITTED {
        return Err(CageError::TooFine);
    }
    // A point no face uses has no place on the skin.
    let mut is_used = vec![false; cage.points.len()];
    (cage.faces.iter().flatten()).for_each(|p| is_used[*p as usize] = true);
    let plain = cage.creases.is_empty() && cage.corners.is_empty() && is_used.iter().all(|u| *u);
    match Sums::of(cage).filter(|_| plain && cage.is_closed()) {
        Some(sums) => Ok(sums),
        None => Err(CageError::BadValue),
    }
}

/// The points at the other ends of the edges of each.
fn beside(cage: &Cage) -> Vec<Vec<usize>> {
    let mut out = vec![Vec::new(); cage.points.len()];
    for [a, b] in cage.edges() {
        out[a as usize].push(b as usize);
        out[b as usize].push(a as usize);
    }
    out
}

/// `cage` drawn to the skin whose nearest place to a point is `foot`. It is
/// closed and smooth, all its faces have four sides.
pub fn drawn_to(cage: &Cage, foot: &dyn Fn(DVec3) -> DVec3) -> Result<Cage, CageError> {
    let sums = checked(cage)?.refined().refined().on_skin();
    let n = cage.points.len();
    let near = beside(cage);
    let mut x = cage.points.clone();
    for _ in 0..EVEN {
        let mean = |k: usize| near[k].iter().map(|q| x[*q]).sum::<DVec3>() / near[k].len() as f64;
        x = (0..n).map(|k| foot(0.5 * (x[k] + mean(k)))).collect();
    }
    // The sums of squares: of the places, and of each point less the mean of
    // those beside it.
    let count = sums.len() as f64;
    let mut m = Square::new(n);
    for s in &sums {
        for (i, a) in s {
            for (j, b) in s {
                m.add(*i as usize, *j as usize, a * b / count);
            }
        }
    }
    let rough: Vec<Sum> = (0..n)
        .map(|k| {
            let share = -1.0 / near[k].len() as f64;
            let own = std::iter::once((k as u32, 1.0));
            own.chain(near[k].iter().map(|q| (*q as u32, share)))
                .collect()
        })
        .collect();
    let size: f64 = rough.iter().flatten().map(|(_, v)| v * v).sum();
    let mu = SMOOTH * m.trace() / size;
    for s in &rough {
        for (i, a) in s {
            for (j, b) in s {
                m.add(*i as usize, *j as usize, mu * a * b);
            }
        }
    }
    let factor = m.factored().ok_or(CageError::NotThrough)?;
    for _ in 0..ROUNDS {
        let mut right = vec![DVec3::ZERO; n];
        for (s, at) in sums.iter().zip(placed(&sums, &x)) {
            let wanted = foot(at) / count;
            s.iter()
                .for_each(|(k, v)| right[*k as usize] += wanted * *v);
        }
        for (s, was) in rough.iter().zip(placed(&rough, &x)) {
            s.iter()
                .for_each(|(k, v)| right[*k as usize] += was * (mu * *v));
        }
        factor.solve(&mut right);
        x = right;
        if x.iter().any(|p| !p.is_finite()) {
            return Err(CageError::NotThrough);
        }
    }
    Ok(Cage {
        points: x,
        ..cage.clone()
    })
}

/// How far the smooth skin of `cage` lies off that of `foot`.
pub fn off(cage: &Cage, foot: &dyn Fn(DVec3) -> DVec3) -> Result<Off, CageError> {
    let sums = checked(cage)?.refined().refined().refined().on_skin();
    let (mut sum, mut worst) = (0.0, 0.0f64);
    for p in placed(&sums, &cage.points) {
        let d = p.distance_squared(foot(p));
        sum += d;
        worst = worst.max(d);
    }
    if !sum.is_finite() {
        // The other skin has no place there.
        return Err(CageError::NotThrough);
    }
    Ok(Off {
        rms: (sum / sums.len() as f64).sqrt(),
        worst: worst.sqrt(),
    })
}

/// A symmetric matrix, its lower half by rows.
struct Square {
    n: usize,
    values: Vec<f64>,
}

impl Square {
    fn new(n: usize) -> Square {
        Square {
            n,
            values: vec![0.0; n * (n + 1) / 2],
        }
    }

    /// Counts what stands above the diagonal once, below it.
    fn add(&mut self, i: usize, j: usize, v: f64) {
        if j <= i {
            self.values[i * (i + 1) / 2 + j] += v;
        }
    }

    fn trace(&self) -> f64 {
        (0..self.n).map(|i| self.values[i * (i + 3) / 2]).sum()
    }

    /// As a lower triangle times itself turned; `None` when it is not sound.
    fn factored(mut self) -> Option<Square> {
        for i in 0..self.n {
            let (before, own) = self.values.split_at_mut(i * (i + 1) / 2);
            for j in 0..i {
                let at = j * (j + 1) / 2;
                let row = &before[at..=at + j];
                let sum: f64 = row[..j].iter().zip(&own[..j]).map(|(a, b)| a * b).sum();
                own[j] = (own[j] - sum) / row[j];
            }
            let left = own[i] - own[..i].iter().map(|v| v * v).sum::<f64>();
            if left.is_nan() || left <= 0.0 {
                return None;
            }
            own[i] = left.sqrt();
        }
        Some(self)
    }

    /// With a factor: the unknowns in place of the right side.
    fn solve(&self, b: &mut [DVec3]) {
        let row = |i: usize| &self.values[i * (i + 1) / 2..][..=i];
        for i in 0..self.n {
            let own = row(i);
            let sum: DVec3 = own[..i].iter().zip(&b[..i]).map(|(a, x)| *x * *a).sum();
            b[i] = (b[i] - sum) / own[i];
        }
        for i in (0..self.n).rev() {
            let own = row(i);
            let x = b[i] / own[i];
            b[i] = x;
            b[..i].iter_mut().zip(own).for_each(|(p, a)| *p -= x * *a);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{block, on_skin};

    /// The sums give the places the rules of the mesh give.
    #[test]
    fn sums_follow_the_rules_of_the_mesh() {
        let mut cage = block(DVec3::ZERO, DVec3::new(30.0, 20.0, 10.0), [3, 2, 1]).unwrap();
        cage.points[0] *= 1.4;
        let sums = Sums::of(&cage).unwrap();
        let once = placed(&sums.on_skin(), &cage.points);
        let twice = placed(&sums.refined().on_skin(), &cage.points);
        for (k, p) in on_skin(&cage).unwrap().into_iter().enumerate() {
            assert!(p.distance(once[k]) < 1e-12);
            // A refinement leaves the skin where it was.
            assert!(p.distance(twice[k]) < 1e-12);
        }
    }

    #[test]
    fn a_matrix_is_solved() {
        let rows = [[4.0, 2.0, 0.6], [2.0, 5.0, 1.0], [0.6, 1.0, 3.0]];
        let mut m = Square::new(3);
        for (i, row) in rows.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                m.add(i, j, *v);
            }
        }
        assert_eq!(m.trace(), 12.0);
        let x = [1.0, -2.0, 0.5];
        let right = rows.map(|r| r.iter().zip(x).map(|(a, b)| a * b).sum::<f64>());
        let mut b = right.map(|v| DVec3::new(v, 2.0 * v, 0.0));
        m.factored().unwrap().solve(&mut b);
        for (b, x) in b.iter().zip(x) {
            assert!(b.distance(DVec3::new(x, 2.0 * x, 0.0)) < 1e-12);
        }
        let mut bad = Square::new(1);
        bad.add(0, 0, -1.0);
        assert!(bad.factored().is_none());
    }

    /// A box of four faces along each side drawn to a ball it is not far from.
    #[test]
    fn a_box_is_drawn_to_a_ball() {
        let foot = |p: DVec3| p.normalize_or(DVec3::X) * 20.0;
        let start = block(DVec3::ZERO, DVec3::splat(24.0), [4; 3]).unwrap();
        let drawn = drawn_to(&start, &foot).unwrap();
        let far = off(&drawn, &foot).unwrap();
        assert!(far.rms < 0.05 && far.worst < 0.2, "{far:?}");
        assert!(far.rms < 0.1 * off(&start, &foot).unwrap().rms);
        // An open cage, or one with sharp edges, is not drawn.
        let mut open = start.clone();
        open.faces.pop();
        assert_eq!(drawn_to(&open, &foot), Err(CageError::BadValue));
        let mut sharp = start;
        sharp.set_sharp(sharp.edges()[0], 1.0);
        assert_eq!(off(&sharp, &foot), Err(CageError::BadValue));
    }
}
