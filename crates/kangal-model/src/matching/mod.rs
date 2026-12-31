// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which element of a solid is which of another one (docs/design/naming.md,
//! "Lost picks, mended"): all are compared at once, each pair by how far its
//! place, size, direction, radius and neighbours differ, and every answer says
//! how sure it is. Nothing is decided here for a feature: a doubt is told.

mod assign;
mod faces;
#[cfg(test)]
mod tests;

use crate::naming::{Seen, SeenKind};
pub(crate) use assign::assign;
use glam::DVec3;

pub(crate) use faces::{between, elements, faces_of, only_like, ordered};

/// How sure a partner must be to be proposed: the usual measure, a likelihood
/// ratio of e^4.5 to the next best answer.
pub const SURE: f64 = 9.0;
/// What staying alone costs an element. Two alone cost as much as the worst
/// pair that is taken.
const ALONE: f64 = 8.0;
/// The largest share of one property in a score: one that is far off does not
/// rule a pair out by itself.
const CAP: f64 = 9.0;
const FORBIDDEN: f64 = 1e6;
/// How far apart two places, lengths or radii that are the same may lie, mm.
const SAME: f64 = 1e-3;
/// Elements that hang together through their likely partners, at most: more
/// are not weighed against each other, they are asked about.
const TOGETHER: usize = 160;

/// An element: what it looks like, and which others of its solid it touches.
#[derive(Clone, Debug)]
pub struct Item {
    pub seen: Seen,
    pub around: Vec<usize>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// The very element, and the only one.
    Same,
    /// Changed, but clearly this one.
    Propose,
    /// One of [`Match::near`]; which, nobody can tell from here.
    Ask,
    /// Nothing near it is like it.
    Gone,
}

/// What became of an element of the old solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Match {
    pub verdict: Verdict,
    /// Its partner in the new solid; `None` unless `Same` or `Propose`.
    pub to: Option<usize>,
    /// How much the partner differs (0: not at all).
    pub score: f64,
    /// How much worse the best answer without this partner is.
    pub margin: f64,
    /// All that it could be, the likeliest first, with their scores.
    pub near: Vec<(usize, f64)>,
}

fn point(v: [f64; 3]) -> DVec3 {
    DVec3::from_array(v)
}

/// The angle between the directions of two of one kind; only a plane has two
/// sides.
fn turned(a: &Seen, b: &Seen) -> f64 {
    let (x, y) = (point(a.dir), point(b.dir));
    if x == DVec3::ZERO || y == DVec3::ZERO {
        return 0.0;
    }
    let angle = x.cross(y).length().atan2(x.dot(y));
    match a.kind {
        SeenKind::Plane => angle,
        _ => angle.min(std::f64::consts::PI - angle),
    }
}

/// How far `new` is from being `old`: a sum of squares of usual deviations, a
/// place off by an eighth of the size, a size off by the root of 2, a direction
/// off by 5 degrees, a radius off by a tenth. `None`: it cannot be.
pub fn score(old: &Seen, new: &Seen) -> Option<f64> {
    if old.kind != new.kind || (old.radius < 0.0) != (new.radius < 0.0) {
        return None;
    }
    let part = |x: f64| (x * x).min(CAP);
    let size = old.size.max(new.size);
    let apart = point(old.at).distance(point(new.at));
    let away = apart / (size / 8.0).max(SAME);
    // Of a corner nothing but its place says which it is.
    if old.kind == SeenKind::Corner {
        return (away * away).is_finite().then_some(away * away);
    }
    let mut sum = part(away);
    if old.size > 0.0 && new.size > 0.0 {
        sum += part((new.size / old.size).ln() / (0.5 * std::f64::consts::LN_2));
    }
    sum += part(turned(old, new).to_degrees() / 5.0);
    if old.radius != 0.0 && new.radius != 0.0 {
        sum += part((new.radius / old.radius).ln() / 0.1);
    }
    sum.is_finite().then_some(sum)
}

/// The very element, unchanged?
pub(crate) fn is_same(a: &Seen, b: &Seen) -> bool {
    a.kind == b.kind
        && point(a.at).distance(point(b.at)) <= SAME
        && (a.kind == SeenKind::Corner || (a.size - b.size).abs() <= SAME)
        && (a.radius - b.radius).abs() <= SAME
        && turned(a, b) <= 1e-6
}

/// The pairs of the same element, each the only one on both sides.
fn unchanged(old: &[Item], new: &[Item]) -> Vec<Option<usize>> {
    let mut claimed = vec![0usize; new.len()];
    let mut out = Vec::with_capacity(old.len());
    // By place along x, so that not every pair is compared.
    let mut order: Vec<usize> = (0..new.len()).collect();
    order.sort_by(|&i, &j| new[i].seen.at[0].total_cmp(&new[j].seen.at[0]));
    for a in old {
        let mut one = None;
        let mut count = 0;
        let x = a.seen.at[0];
        let first = order.partition_point(|&j| new[j].seen.at[0] < x - SAME);
        for &j in &order[first..] {
            if new[j].seen.at[0] > x + SAME {
                break;
            }
            if is_same(&a.seen, &new[j].seen) {
                claimed[j] += 1;
                count += 1;
                one = Some(j);
            }
        }
        out.push(one.filter(|_| count == 1));
    }
    for to in &mut out {
        *to = to.filter(|&j| claimed[j] == 1);
    }
    out
}

/// The share of the neighbours of `a` whose partners are known and do not
/// touch `b`, as a part of a score.
fn strangers(a: &Item, b: &Item, partner: &[Option<usize>]) -> f64 {
    let known: Vec<usize> = a.around.iter().filter_map(|&k| partner[k]).collect();
    if known.is_empty() {
        return 0.0;
    }
    let missed = known.iter().filter(|j| !b.around.contains(j)).count();
    let share = missed as f64 / known.len() as f64;
    (share / 0.25).powi(2).min(CAP)
}

/// Those of the old and new elements that hang together through pairs that
/// could be: each group can be answered by itself.
fn groups(costs: &[Vec<(usize, f64)>], rows: &[usize], many: usize) -> Vec<Vec<usize>> {
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); many];
    for &i in rows {
        for &(j, _) in &costs[i] {
            users[j].push(i);
        }
    }
    let mut done = vec![false; costs.len()];
    let mut out = Vec::new();
    for &first in rows {
        if done[first] {
            continue;
        }
        done[first] = true;
        let (mut group, mut next) = (vec![first], 0);
        while let Some(&i) = group.get(next) {
            next += 1;
            for &(j, _) in &costs[i] {
                for &k in &users[j] {
                    if !done[k] {
                        done[k] = true;
                        group.push(k);
                    }
                }
            }
        }
        out.push(group);
    }
    out
}

/// The answers for the old elements `rows`, which have the likely partners
/// `costs`: `(old, partner, score, margin)`.
fn answered(costs: &[Vec<(usize, f64)>], rows: &[usize]) -> Vec<(usize, Option<usize>, f64, f64)> {
    let mut columns: Vec<usize> = rows.iter().flat_map(|&i| &costs[i]).map(|c| c.0).collect();
    columns.sort_unstable();
    columns.dedup();
    let (n, m) = (rows.len(), columns.len());
    if m == 0 {
        return rows
            .iter()
            .map(|&i| (i, None, ALONE, f64::INFINITY))
            .collect();
    }
    if n + m > TOGETHER {
        return rows.iter().map(|&i| (i, None, ALONE, 0.0)).collect();
    }
    // A place to stay alone for each of both sides.
    let mut table = vec![vec![FORBIDDEN; n + m]; n + m];
    for (row, &i) in rows.iter().enumerate() {
        for &(j, q) in &costs[i] {
            if let Ok(column) = columns.binary_search(&j) {
                table[row][column] = q;
            }
        }
        table[row][m + row] = ALONE;
    }
    for j in 0..m {
        table[n + j][j] = ALONE;
        for k in 0..n {
            table[n + j][m + k] = 0.0;
        }
    }
    let (best, sum) = assign(&table);
    (0..n)
        .map(|row| {
            let own = table[row][best[row]];
            table[row][best[row]] = FORBIDDEN;
            let (_, other) = assign(&table);
            table[row][best[row]] = own;
            let to = columns.get(best[row]).copied();
            (rows[row], to, own, (other - sum).max(0.0))
        })
        .collect()
}

/// What became of every element of `old` in `new`. `sure`: how clear a partner
/// must be to be proposed ([`SURE`]). The answer does not depend on the order of
/// `new`.
pub fn matched(old: &[Item], new: &[Item], sure: f64) -> Vec<Match> {
    let same = unchanged(old, new);
    let mut taken = vec![false; new.len()];
    same.iter().flatten().for_each(|&j| taken[j] = true);
    let rows: Vec<usize> = (0..old.len()).filter(|&i| same[i].is_none()).collect();
    let mut costs: Vec<Vec<(usize, f64)>> = vec![Vec::new(); old.len()];
    for &i in &rows {
        let all = (0..new.len()).filter(|&j| !taken[j]);
        let scored = all.filter_map(|j| Some((j, score(&old[i].seen, &new[j].seen)?)));
        costs[i] = scored.filter(|c| c.1 <= 2.0 * ALONE).collect();
    }
    let answer = |costs: &[Vec<(usize, f64)>]| -> Vec<(usize, Option<usize>, f64, f64)> {
        groups(costs, &rows, new.len())
            .iter()
            .flat_map(|g| answered(costs, g))
            .collect()
    };
    // Once by looks alone, once more with the neighbours that gave. A third
    // time would only confirm a wrong beginning.
    let mut partner = same.clone();
    for (i, to, ..) in answer(&costs) {
        partner[i] = to;
    }
    for &i in &rows {
        for (j, q) in &mut costs[i] {
            *q += strangers(&old[i], &new[*j], &partner);
        }
        costs[i].retain(|c| c.1 <= 2.0 * ALONE);
        costs[i].sort_by(|a, b| a.1.total_cmp(&b.1).then(a.0.cmp(&b.0)));
    }
    let mut out: Vec<Match> = (same.iter())
        .map(|to| Match {
            verdict: Verdict::Same,
            to: *to,
            score: 0.0,
            margin: f64::INFINITY,
            near: to.iter().map(|&j| (j, 0.0)).collect(),
        })
        .collect();
    for (i, to, score, margin) in answer(&costs) {
        let near = std::mem::take(&mut costs[i]);
        let verdict = match to {
            _ if near.is_empty() => Verdict::Gone,
            Some(_) if margin >= sure => Verdict::Propose,
            _ => Verdict::Ask,
        };
        out[i] = Match {
            verdict,
            to: to.filter(|_| verdict == Verdict::Propose),
            score,
            margin,
            near,
        };
    }
    out
}
