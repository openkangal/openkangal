// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which hatching each part of a section has (docs/design/drawing-parts.md,
//! "Hatching"): parts that touch in the cut differ, a part looks alike in all
//! views of the drawing, and what is too thin to hatch is filled.

use crate::drawing::{Drawing, ItemId, ViewCache};
use glam::DVec2;
use std::collections::{BTreeMap, BTreeSet};

/// Outlines nearer than this on paper, mm, touch,
const TOUCH: f64 = 0.7;
/// when they do over more than this.
const OVER: f64 = 1.0;
/// Narrower than this on average on paper, mm, a cut face is thin.
const THIN: f64 = 1.0;

/// Look `k`: how far the lines are turned, degrees, and the factor on their
/// spacing. A part with five neighbours or fewer needs the first six only.
pub fn look(k: usize) -> (f64, f64) {
    const LOOKS: [(f64, f64); 10] = [
        (0.0, 1.0),
        (90.0, 1.0),
        (0.0, 0.6),
        (90.0, 0.6),
        (0.0, 1.6),
        (90.0, 1.6),
        (0.0, 0.4),
        (90.0, 0.4),
        (0.0, 2.5),
        (90.0, 2.5),
    ];
    LOOKS[k % LOOKS.len()]
}

type Face = Vec<Vec<[f64; 2]>>;

fn points(l: &[[f64; 2]]) -> impl Iterator<Item = DVec2> + '_ {
    l.iter().map(|p| DVec2::from_array(*p))
}

/// The sides of all loops of `face`.
fn sides(face: &Face) -> Vec<(DVec2, DVec2)> {
    let of = |l: &Vec<[f64; 2]>| {
        let p: Vec<DVec2> = points(l).collect();
        let n = p.len();
        (0..n).map(|i| (p[i], p[(i + 1) % n])).collect::<Vec<_>>()
    };
    face.iter().flat_map(of).collect()
}

/// The area of `face`: its holes run the other way round.
pub fn area(face: &Face) -> f64 {
    let twice: f64 = sides(face).iter().map(|(a, b)| a.perp_dot(*b)).sum();
    twice.abs() / 2.0
}

/// Is `face` too thin at `scale` for lines to be seen in it?
pub fn is_thin(face: &Face, scale: f64) -> bool {
    let round: f64 = sides(face).iter().map(|(a, b)| a.distance(*b)).sum();
    round > 0.0 && 2.0 * area(face) / round * scale < THIN
}

fn off(p: DVec2, (a, b): (DVec2, DVec2)) -> f64 {
    let d = b - a;
    let t = match d.length_squared() {
        l if l > 0.0 => ((p - a).dot(d) / l).clamp(0.0, 1.0),
        _ => 0.0,
    };
    p.distance(a + d * t)
}

/// Do the outlines `a` and `b` run beside each other at `scale`?
fn touch(a: &[(DVec2, DVec2)], b: &[(DVec2, DVec2)], scale: f64) -> bool {
    let near = TOUCH / scale;
    let ends = |s: &[(DVec2, DVec2)]| {
        let all = s.iter().flat_map(|(a, b)| [*a, *b]);
        all.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        })
    };
    let (lo, hi) = ends(b);
    let (lo, hi) = (lo - near, hi + near);
    let mut along = 0.0;
    for (p, q) in a {
        let long = p.distance(*q);
        if p.max(*q).cmplt(lo).any() || p.min(*q).cmpgt(hi).any() || long <= 0.0 {
            continue;
        }
        // Pieces of half the distance that counts, not without end.
        let n = (2.0 * long / near).ceil().clamp(1.0, 2000.0) as usize;
        let step = long / n as f64;
        for k in 0..n {
            let at = p.lerp(*q, (k as f64 + 0.5) / n as f64);
            if b.iter().any(|s| off(at, *s) < near) {
                along += step;
            }
        }
        if along * scale > OVER {
            return true;
        }
    }
    false
}

/// The look of each part, `areas` being what is cut of it: the largest first,
/// each the first look no neighbour in `touching` has. One in `given` comes
/// before the others and keeps its look unless a neighbour has it.
fn assign(
    areas: &BTreeMap<usize, f64>,
    touching: &BTreeSet<(usize, usize)>,
    given: &BTreeMap<usize, usize>,
) -> BTreeMap<usize, usize> {
    let mut order: Vec<(&usize, &f64)> = areas.iter().collect();
    order.sort_by(|a, b| {
        let first = |p: &usize| !given.contains_key(p);
        (first(a.0).cmp(&first(b.0))).then(b.1.total_cmp(a.1))
    });
    let mut out = BTreeMap::new();
    for (p, _) in order {
        let taken: BTreeSet<usize> = (touching.iter())
            .filter_map(|(a, b)| match (a == p, b == p) {
                (true, _) => out.get(b).copied(),
                (_, true) => out.get(a).copied(),
                _ => None,
            })
            .collect();
        let own = given.get(p).filter(|k| !taken.contains(k)).copied();
        let free = own.or_else(|| (0..).find(|k| !taken.contains(k)));
        out.insert(*p, free.unwrap_or(0));
    }
    out
}

/// The part of each cut face of `cache`.
fn parts(cache: &ViewCache) -> Vec<usize> {
    let of = |i| cache.hatch_parts.get(i).copied().unwrap_or(0);
    (0..cache.hatch.len()).map(of).collect()
}

/// Gives every cut face of `cache`, drawn at `scale`, its look; none when all
/// are of one part.
pub fn choose(cache: &mut ViewCache, scale: f64, given: &BTreeMap<usize, usize>) {
    let parts = parts(cache);
    let mut areas: BTreeMap<usize, f64> = BTreeMap::new();
    let mut outlines: BTreeMap<usize, Vec<(DVec2, DVec2)>> = BTreeMap::new();
    for (face, part) in cache.hatch.iter().zip(&parts) {
        *areas.entry(*part).or_default() += area(face);
        outlines.entry(*part).or_default().extend(sides(face));
    }
    if areas.len() < 2 {
        cache.hatch_looks.clear();
        return;
    }
    let all: Vec<_> = outlines.iter().collect();
    let mut touching = BTreeSet::new();
    for (i, (p, a)) in all.iter().enumerate() {
        for (q, b) in &all[i + 1..] {
            if touch(a, b, scale.max(1e-9)) {
                touching.insert((**p, **q));
            }
        }
    }
    let looks = assign(&areas, &touching, given);
    cache.hatch_looks = parts.iter().map(|p| looks[p]).collect();
}

/// Gives the parts cut in view `id` of `d` the looks they have in the other
/// views of the same document.
pub fn settle(d: &mut Drawing, id: ItemId) {
    let Some((_, v)) = d.view(id) else {
        return;
    };
    let source = v.source.clone();
    let mut given = BTreeMap::new();
    for o in d.views().filter(|o| o.id != id && o.source == source) {
        for (p, k) in parts(&o.cache).into_iter().zip(&o.cache.hatch_looks) {
            given.entry(p).or_insert(*k);
        }
    }
    if let Some(v) = d.view_mut(id).filter(|v| !v.cache.hatch.is_empty()) {
        choose(&mut v.cache, v.scale, &given);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn block(x: f64, y: f64, w: f64, h: f64) -> Face {
        vec![vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]]
    }

    #[test]
    fn touching_parts_differ_and_the_largest_choose_first() {
        // Case 900, shaft 400, ring 80, ball 60, seal 20: the ring touches the
        // case, the shaft and the ball, the seal the case and the shaft.
        let areas = BTreeMap::from([(0, 900.0), (1, 400.0), (2, 80.0), (3, 60.0), (4, 20.0)]);
        let touching = BTreeSet::from([(0, 2), (1, 2), (2, 3), (0, 4), (1, 4)]);
        let looks = assign(&areas, &touching, &BTreeMap::new());
        let turned: Vec<f64> = looks.values().map(|k| 45.0 + look(*k).0).collect();
        assert_eq!(turned, [45.0, 45.0, 135.0, 45.0, 135.0]);
        // The ring had the first look in another view: its neighbours go on.
        let looks = assign(&areas, &touching, &BTreeMap::from([(2, 0)]));
        assert_eq!((looks[&2], looks[&0], looks[&1], looks[&3]), (0, 1, 1, 1));
    }

    #[test]
    fn a_face_beside_another_touches_it() {
        let mut cache = ViewCache {
            hatch: vec![
                block(0.0, 0.0, 20.0, 10.0),
                block(20.0, 0.0, 10.0, 10.0),
                block(33.0, 0.0, 5.0, 10.0),
            ],
            hatch_parts: vec![0, 1, 2],
            ..ViewCache::default()
        };
        choose(&mut cache, 1.0, &BTreeMap::new());
        assert_eq!(cache.hatch_looks, [0, 1, 0]);
        // At 1:5 a gap of 3 mm is 0.6 mm on paper.
        choose(&mut cache, 0.2, &BTreeMap::new());
        assert_eq!(cache.hatch_looks, [0, 1, 0]);
        cache.hatch.remove(1);
        cache.hatch_parts.remove(1);
        choose(&mut cache, 0.2, &BTreeMap::new());
        assert_eq!(cache.hatch_looks, [0, 0], "13 mm are far apart");
    }

    #[test]
    fn a_seal_at_one_to_five_is_filled() {
        // 1 x 30: 2 * 30 / 62 / 5 = 0.1935 mm on paper.
        let seal = block(0.0, 0.0, 1.0, 30.0);
        assert!(is_thin(&seal, 0.2));
        assert!(!is_thin(&seal, 2.0));
    }
}
