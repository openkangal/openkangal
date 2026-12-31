// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tools moved against the springback, round by round, until the part that comes
//! out of them is the one that was drawn (docs/design/sheet-forming.md, "Tools that
//! are corrected"; displacement adjustment, after Lingbeek and others 2005).
//!
//! The wanted part is the sheet as the drawn tools close on it. What a round misses
//! at each place of the sheet is added to the tools there.

use crate::bead::shares;
use crate::course::follow;
use crate::fit::laid_on;
use crate::tool::nearest_in;
use crate::{Blank, Course, Formed, FormingError, Metal, Plan, Role};
use glam::DVec3;
use std::collections::BTreeMap;

/// What the correction is to reach.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wish {
    /// Times the tools are changed, up to 6.
    pub rounds: usize,
    /// The part may lie so far off, square to its faces, mm.
    pub tolerance: f64,
}

/// One round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Round {
    /// The largest distance off, square to the wanted faces, mm.
    pub off: f64,
    /// The mean one: the root of the mean of its squares, mm.
    pub mean: f64,
    /// The part of what is missed that goes into the tools after it.
    pub factor: f64,
}

#[derive(Clone, Debug)]
pub struct Corrected {
    /// The best round.
    pub formed: Formed,
    /// The first with the tools as drawn.
    pub rounds: Vec<Round>,
    pub best: usize,
    /// How far the tools of the best round lie off the drawn ones at each point
    /// of its sheet in the closed tools, mm.
    pub moved: Vec<[f64; 3]>,
    /// Two runs with drawn tools at other speeds differ by this, mm: a smaller
    /// tolerance than twice this cannot be told from noise.
    pub noise: f64,
    pub reached: bool,
    /// Faces of the tools that now look away from the stroke: they cannot be made
    /// or the part cannot come out.
    pub undercut: bool,
}

const MOST_ROUNDS: usize = 6;
/// The factor stays within these when it is worked out anew.
const FACTOR: [f64; 2] = [0.3, 1.5];
/// The other speed of the run that measures the noise.
const SLOWER: f64 = 0.9;
/// The sine of the draft a face needs that had one: 1 degree.
const DRAFT: f64 = 0.0175;

/// The part that is wanted, on the points of the first round.
struct Wanted {
    /// Where its points lay in the blank.
    flat: Vec<[f64; 2]>,
    at: Vec<DVec3>,
    normals: Vec<DVec3>,
    weights: Vec<f64>,
    triangles: Vec<[usize; 3]>,
}

/// A sheet looked up by where a point lay in the blank.
struct Lookup<'a> {
    formed: &'a Formed,
    triangles: &'a [[u32; 3]],
}

impl Lookup<'_> {
    /// The triangle and the shares of its corners there, or those nearest to it.
    fn place(&self, p: [f64; 2]) -> ([u32; 3], [f64; 3]) {
        let mut best = ([0; 3], [1.0, 0.0, 0.0], f64::NEG_INFINITY);
        for t in self.triangles {
            let c = t.map(|n| self.formed.flat[n as usize]);
            let Some(own) = shares(c, p) else { continue };
            let least = own.iter().copied().fold(f64::INFINITY, f64::min);
            if least > best.2 {
                best = (*t, own, least);
            }
            if least >= 0.0 {
                break;
            }
        }
        (best.0, best.1)
    }

    fn of(&self, points: &[[f64; 3]], p: [f64; 2]) -> DVec3 {
        let (t, s) = self.place(p);
        let own = t.iter().zip(s);
        own.map(|(n, s)| s * DVec3::from(points[*n as usize])).sum()
    }
}

fn let_go(f: &Formed) -> Result<Lookup<'_>, FormingError> {
    let released = f.released.as_ref();
    let own = released.ok_or_else(|| {
        FormingError::input("tools are corrected for the part out of them: let it go at the end")
    })?;
    Ok(Lookup {
        formed: f,
        triangles: &own.triangles,
    })
}

impl Wanted {
    fn of(f: &Formed) -> Result<Wanted, FormingError> {
        let own = let_go(f)?;
        let mut number: BTreeMap<u32, usize> = BTreeMap::new();
        for n in own.triangles.iter().flatten() {
            let next = number.len();
            number.entry(*n).or_insert(next);
        }
        let mut nodes = vec![0usize; number.len()];
        number.iter().for_each(|(n, k)| nodes[*k] = *n as usize);
        let at: Vec<DVec3> = (nodes.iter())
            .map(|n| DVec3::from(f.last().points[*n]))
            .collect();
        let triangles = own.triangles.iter().map(|t| t.map(|n| number[&n]));
        let triangles: Vec<[usize; 3]> = triangles.collect();
        let mut normals = vec![DVec3::ZERO; at.len()];
        let mut weights = vec![0.0; at.len()];
        for t in &triangles {
            let [a, b, c] = t.map(|n| at[n]);
            let own = 0.5 * (b - a).cross(c - a);
            for n in t {
                normals[*n] += own;
                weights[*n] += own.length() / 3.0;
            }
        }
        Ok(Wanted {
            flat: nodes.iter().map(|n| f.flat[*n]).collect(),
            normals: normals.iter().map(|n| n.normalize_or_zero()).collect(),
            at,
            weights,
            triangles,
        })
    }

    /// The part that came out, laid on this one as well as it goes.
    fn missed(&self, blank: &Blank, f: &Formed) -> Result<Vec<DVec3>, FormingError> {
        let own = let_go(f)?;
        let Some(released) = &f.released else {
            return Ok(Vec::new());
        };
        let points = &released.shape.points;
        let there: Vec<DVec3> = (self.flat.iter()).map(|p| own.of(points, *p)).collect();
        let laid = laid_on(&self.at, &there, &self.weights, &blank.mirrors);
        Ok((self.at.iter().zip(laid)).map(|(a, b)| *a - b).collect())
    }

    fn round(&self, missed: &[DVec3]) -> Round {
        let off = missed.iter().zip(&self.normals).map(|(e, n)| e.dot(*n));
        let (mut most, mut sum) = (0.0, 0.0);
        for (v, w) in off.zip(&self.weights) {
            most = kangal_field::larger(most, v.abs());
            sum += w * v * v;
        }
        Round {
            off: most,
            mean: (sum / self.weights.iter().sum::<f64>()).sqrt(),
            factor: 0.0,
        }
    }

    /// Once the mean with the neighbours, half its weight: noise of single places
    /// does not go into the tools.
    fn smoothed(&self, field: &[DVec3]) -> Vec<DVec3> {
        let mut sums = vec![(DVec3::ZERO, 0.0); field.len()];
        for t in &self.triangles {
            for k in 0..3 {
                for other in [t[(k + 1) % 3], t[(k + 2) % 3]] {
                    sums[t[k]].0 += field[other];
                    sums[t[k]].1 += 1.0;
                }
            }
        }
        let own = field.iter().zip(sums);
        own.map(|(v, (sum, n))| 0.5 * *v + 0.5 * sum / f64::max(n, 1.0))
            .collect()
    }

    /// The nearest place on it: the corners there with their shares, and how far.
    fn nearest(&self, p: DVec3) -> ([usize; 3], [f64; 3], f64) {
        let mut best = ([0; 3], [1.0, 0.0, 0.0], f64::INFINITY);
        for t in &self.triangles {
            let c = t.map(|n| self.at[n]);
            // No corner is that much nearer.
            let round = (c[1] - c[0]).length().max((c[2] - c[0]).length());
            if (p - c[0]).length() - round > best.2 {
                continue;
            }
            let q = nearest_in(&c, p);
            let far = p.distance(q);
            if far < best.2 {
                let normal = (c[1] - c[0]).cross(c[2] - c[0]);
                let part = |a: DVec3, b: DVec3| (a - q).cross(b - q).dot(normal);
                let own = [part(c[1], c[2]), part(c[2], c[0]), part(c[0], c[1])];
                let whole: f64 = own.iter().sum();
                best = (*t, own.map(|v| v / whole), far);
            }
        }
        best
    }
}

/// How the points of the tools of the last press follow the sheet: the corners
/// they hang on with their shares, and how much of it they follow.
type Follows = Vec<Vec<([usize; 3], [f64; 3], f64)>>;

fn follows(wanted: &Wanted, course: &Course, first: &Formed, thickness: f64) -> Follows {
    let Some(last) = course.stages.last() else {
        return Vec::new();
    };
    let stands: BTreeMap<u8, f64> = (first.stands.iter())
        .map(|(role, offset)| (*role as u8, *offset))
        .collect();
    let mut out: Follows = Vec::new();
    for t in &last.tools {
        let offset = stands.get(&(t.role as u8)).copied().unwrap_or(0.0);
        let lift = DVec3::new(0.0, 0.0, last.along() * offset);
        let own = t.points.iter().map(|p| DVec3::from(*p) + lift);
        out.push(own.map(|p| wanted.nearest(p)).collect());
    }
    // Beyond the part it fades out up to the blank holder, whose face stays, unless
    // the holder lies on the part itself.
    let holder = last.tools.iter().position(|t| t.role == Role::Holder);
    let room = holder.map(|k| out[k].iter().map(|f| f.2).fold(f64::INFINITY, f64::min));
    let room = room.filter(|r| *r > 2.0 * thickness);
    for f in out.iter_mut().flatten() {
        f.2 = match room {
            // The sheet is half a thickness away from a tool it lies on.
            Some(room) => fades((f.2 - 0.5 * thickness).max(0.0) / (room - 0.5 * thickness)),
            None => 1.0,
        };
    }
    out
}

/// 1 at 0 and 0 from 1 on, without a kink.
fn fades(x: f64) -> f64 {
    let x = x.min(1.0);
    (1.0 - x).powi(2) * (1.0 + 2.0 * x)
}

/// The course with the tools of its last press moved by `field`.
fn moved(course: &Course, follows: &Follows, field: &[DVec3], closed: f64) -> Course {
    let mut out = course.clone();
    if let Some(last) = out.stages.last_mut() {
        for (t, own) in last.tools.iter_mut().zip(follows) {
            for (p, (corners, shares, part)) in t.points.iter_mut().zip(own) {
                let by = corners.iter().zip(shares).map(|(n, s)| *s * field[*n]);
                let by = *part * by.sum::<DVec3>();
                *p = (DVec3::from(*p) + by).to_array();
            }
        }
        last.closes = Some(closed);
    }
    out
}

/// Does a face that had a draft look away from its stroke now?
fn is_undercut(before: &Course, now: &Course) -> bool {
    let (Some(a), Some(b)) = (before.stages.last(), now.stages.last()) else {
        return false;
    };
    let up = |t: &crate::Tool, n: &[u32; 3]| {
        let [p, q, r] = n.map(|n| DVec3::from(t.points[n as usize]));
        let facing = (q - p).cross(r - p).normalize_or_zero().z;
        match t.role {
            Role::Die => -a.along() * facing,
            Role::Punch | Role::Holder => a.along() * facing,
        }
    };
    a.tools.iter().zip(&b.tools).any(|(old, new)| {
        let mut all = old.triangles.iter();
        all.any(|n| up(old, n) > DRAFT && up(new, n) < 0.0)
    })
}

/// The next factor: that which would have taken away most of the first miss, when
/// the misses go down in a line with the way of the tools.
pub(crate) fn next_factor(last: f64, before: &[DVec3], now: &[DVec3], weights: &[f64]) -> f64 {
    let (mut top, mut below) = (0.0, 0.0);
    for ((a, b), w) in before.iter().zip(now).zip(weights) {
        let less = *a - *b;
        top += w * a.dot(less);
        below += w * less.length_squared();
    }
    let own = last * top / below;
    match own.is_finite() {
        true => own.clamp(FACTOR[0], FACTOR[1]),
        false => FACTOR[0],
    }
}

/// Forms the blank again and again and moves the tools of the last press by what the
/// part misses.
pub fn correct(
    blank: &Blank,
    metal: &Metal,
    course: &Course,
    plan: &Plan,
    wish: Wish,
    go_on: &mut dyn FnMut(f64) -> bool,
) -> Result<Corrected, FormingError> {
    if !(1..=MOST_ROUNDS).contains(&wish.rounds) || !(wish.tolerance > 0.0) {
        return Err(FormingError::input(
            "the tools are corrected in 1 to 6 rounds, to a tolerance above zero",
        ));
    }
    // One as drawn, one more for the noise, and the rounds.
    let runs = (wish.rounds + 2) as f64;
    let first = follow(blank, metal, course, plan, &mut |d| go_on(d / runs))?;
    let wanted = Wanted::of(&first)?;
    let mut missed = wanted.missed(blank, &first)?;
    let slower = Plan {
        speed: SLOWER * plan.speed,
        ..*plan
    };
    let again = follow(blank, metal, course, &slower, &mut |d| {
        go_on((1.0 + d) / runs)
    })?;
    let other = wanted.missed(blank, &again)?;
    let apart: Vec<DVec3> = missed.iter().zip(&other).map(|(a, b)| *a - *b).collect();
    let noise = wanted.round(&apart).off;
    let wish_off = wish.tolerance.max(2.0 * noise);

    let follows = follows(&wanted, course, &first, blank.thickness);
    let closed = first.closed;
    let mut rounds = vec![wanted.round(&missed)];
    let mut field = vec![DVec3::ZERO; wanted.at.len()];
    let mut best = (0, first, field.clone(), missed.clone());
    let mut factor = 1.0;
    for k in 1..=wish.rounds {
        let last = rounds.len() - 1;
        if rounds[best.0].off <= wish_off {
            break;
        }
        rounds[last].factor = factor;
        // From the best tools so far.
        let by = wanted.smoothed(&best.3);
        field = (best.2.iter().zip(&by))
            .map(|(f, e)| *f + factor * *e)
            .collect();
        let own = moved(course, &follows, &field, closed);
        let mut told = |d: f64| go_on((1.0 + k as f64 + d) / runs);
        let formed = follow(blank, metal, &own, plan, &mut told)?;
        missed = wanted.missed(blank, &formed)?;
        let now = wanted.round(&missed);
        rounds.push(now);
        let grew = now.mean >= rounds[best.0].mean;
        if k == 1 || grew {
            factor = next_factor(factor, &best.3, &missed, &wanted.weights);
        }
        if now.off < rounds[best.0].off {
            best = (k, formed, field.clone(), missed.clone());
        } else if !grew {
            // Better in the mean alone: that is as near as it comes.
            break;
        }
    }
    let (round, formed, field, _) = best;
    let own = moved(course, &follows, &field, closed);
    // Onto the points of the sheet of that round.
    let at_first = Lookup {
        formed: &Formed {
            flat: wanted.flat.clone(),
            ..Formed::default()
        },
        triangles: &(wanted.triangles.iter())
            .map(|t| t.map(|n| n as u32))
            .collect::<Vec<_>>(),
    }
    .on(&field, &formed);
    Ok(Corrected {
        reached: rounds[round].off <= wish.tolerance,
        undercut: is_undercut(course, &own),
        formed,
        rounds,
        best: round,
        moved: at_first,
        noise,
    })
}

impl Lookup<'_> {
    /// A field on its points at the points of another sheet that are left.
    fn on(&self, field: &[DVec3], other: &Formed) -> Vec<[f64; 3]> {
        let field: Vec<[f64; 3]> = field.iter().map(|v| v.to_array()).collect();
        let mut left = vec![false; other.flat.len()];
        if let Some(r) = &other.released {
            let own = r.triangles.iter().flatten();
            own.for_each(|n| left[*n as usize] = true);
        }
        let own = other.flat.iter().zip(left);
        own.map(|(p, left)| match left {
            true => self.of(&field, *p).to_array(),
            false => [0.0; 3],
        })
        .collect()
    }
}

#[cfg(test)]
#[path = "correct_tests.rs"]
mod tests;
