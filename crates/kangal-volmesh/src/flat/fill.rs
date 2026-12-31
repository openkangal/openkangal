// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fills what the lines enclose: triangles between the given sides, points
//! in the middle of the circles of those that are too large or too thin (J.
//! Ruppert, J. Algorithms 18 (1995) 548; sides themselves stay as they are),
//! then the nodes between the corners.

use super::delaunay::{Blocked, Triangles, NONE};
use super::lines::{Lines, Side};
use super::plane::{add, cross, distance, dot, length, mix, polar, sub, times, P};
use super::{line_name, Domain, FlatMeshError, FlatMeshed};
use std::collections::HashMap;

/// The circle of a triangle over the wanted size; 0.577 for even sides.
const LARGE: f64 = 0.72;
/// The circle over the shortest side; from 1 on angles are below 30°.
const THIN: f64 = 1.25;
/// The points of the triangle around everything come first.
const BEFORE: u32 = 3;
const MOST: usize = 400_000;

fn failed<T>(why: &str) -> Result<T, FlatMeshError> {
    Err(FlatMeshError::Failed(why.into()))
}

fn sorted(a: u32, b: u32) -> [u32; 2] {
    if a < b {
        [a, b]
    } else {
        [b, a]
    }
}

/// The middle of the circle through three points, and its radius.
fn circle([a, b, c]: [P; 3]) -> (P, f64) {
    let (u, v) = (sub(b, a), sub(c, a));
    let d = 2.0 * cross(u, v);
    let (uu, vv) = (dot(u, u), dot(v, v));
    let m = [(v[1] * uu - u[1] * vv) / d, (u[0] * vv - v[0] * uu) / d];
    (add(a, m), length(m))
}

/// Puts the sides into the triangles. Drawn sides that cross where nobody saw
/// it are cut there; those of rays and circles may not be.
fn sides(t: &mut Triangles, firm: &[Side], drawn: &[Side]) -> Result<(), FlatMeshError> {
    let ends = |s: &Side| s.ends.map(|n| n + BEFORE);
    for s in firm {
        let [a, b] = ends(s);
        if t.force(a, b).is_err() {
            return failed("its boundary could not be made; draw the bodies without overlaps");
        }
    }
    let kept: std::collections::HashSet<[u32; 2]> = firm
        .iter()
        .map(|s| {
            let [a, b] = ends(s);
            sorted(a, b)
        })
        .collect();
    let mut open: Vec<[u32; 2]> = drawn.iter().map(ends).collect();
    let mut left = 20 * open.len() + 1000;
    while let Some([a, b]) = open.pop() {
        left -= 1;
        if left == 0 {
            return failed("the outlines cross each other too often");
        }
        if a == b {
            continue;
        }
        match t.force(a, b) {
            Ok(()) => {}
            Err(Blocked::Through(v)) => open.extend([[a, v], [v, b]]),
            Err(Blocked::Stuck) => return failed("a side of an outline could not be made"),
            Err(Blocked::By([u, v])) => {
                let p = [a, b, u, v].map(|n| t.points[n as usize]);
                let Some((s, _)) = super::plane::crossing([p[0], p[1]], [p[2], p[3]]) else {
                    return failed("a side of an outline could not be made");
                };
                let at = mix(p[0], p[1], s);
                // Beside an end of the other side the way goes through that end.
                let tiny = 1e-9 * distance(p[2], p[3]).max(distance(p[0], p[1]));
                if let Some(k) = [2, 3].into_iter().find(|k| distance(at, p[*k]) <= tiny) {
                    let n = [u, v][k - 2];
                    open.extend([[a, n], [n, b]]);
                    continue;
                }
                if kept.contains(&sorted(u, v)) {
                    return failed("an outline crosses the end of the sector unseen");
                }
                t.mark(u, v, false);
                let Some(n) = t.insert(at) else {
                    return failed("two outlines cross too close to a corner");
                };
                open.extend([[u, n], [n, v], [a, n], [n, b]]);
            }
        }
    }
    Ok(())
}

fn refine(t: &mut Triangles, lines: &Lines) -> Result<(), FlatMeshError> {
    let mut open: Vec<u32> = (0..t.tris.len() as u32).collect();
    let mut next = 0;
    while next < open.len() {
        let at = open[next];
        next += 1;
        let tri = t.tris[at as usize];
        if !tri.alive || !tri.inside {
            continue;
        }
        let c = t.corners(at);
        let (middle, r) = circle(c);
        let shortest = (0..3)
            .map(|k| distance(c[k], c[(k + 1) % 3]))
            .fold(f64::INFINITY, f64::min);
        let own = times(1.0 / 3.0, add(c[0], add(c[1], c[2])));
        if r <= LARGE * lines.sizes.at(own) && r <= THIN * shortest || !r.is_finite() {
            continue;
        }
        let Some(home) = t.find(middle, Some(at), true) else {
            continue;
        };
        if !t.tris[home as usize].inside {
            continue;
        }
        let Some((cavity, rim)) = t.cavity(middle, home) else {
            continue;
        };
        // Too close to a side that stays: a thin triangle would come of it.
        let close = rim.iter().any(|(n, k)| {
            let tri = &t.tris[*n as usize];
            let [a, b] = [1, 2].map(|i| t.points[tri.v[(k + i) % 3] as usize]);
            tri.fixed[*k] && dot(sub(a, middle), sub(b, middle)) < 0.0
        });
        if close {
            continue;
        }
        let first = t.tris.len() as u32;
        if t.fill(middle, &cavity, &rim).is_some() {
            open.extend(first..t.tris.len() as u32);
        }
        if t.points.len() > MOST {
            return failed("it gets too many triangles; use larger ones");
        }
    }
    Ok(())
}

/// Which outline each piece between sides lies in.
fn regions(t: &Triangles, d: &Domain) -> Result<Vec<Option<u32>>, FlatMeshError> {
    let mut out = vec![None; t.tris.len()];
    let mut seen = vec![false; t.tris.len()];
    let size = |n: u32| {
        let c = t.corners(n);
        0.5 * cross(sub(c[1], c[0]), sub(c[2], c[0]))
    };
    for start in 0..t.tris.len() as u32 {
        if seen[start as usize] || !t.tris[start as usize].inside {
            continue;
        }
        let mut piece = vec![start];
        seen[start as usize] = true;
        let mut i = 0;
        while i < piece.len() {
            let tri = &t.tris[piece[i] as usize];
            i += 1;
            for k in 0..3 {
                let n = tri.n[k];
                if n != NONE && !tri.fixed[k] && !seen[n as usize] {
                    seen[n as usize] = true;
                    piece.push(n);
                }
            }
        }
        let area: f64 = piece.iter().map(|n| size(*n)).sum();
        let largest = piece
            .iter()
            .copied()
            .max_by(|a, b| size(*a).total_cmp(&size(*b)));
        let c = t.corners(largest.expect("a piece has a triangle"));
        let p = times(1.0 / 3.0, add(c[0], add(c[1], c[2])));
        let mut on = (0..d.outlines.len()).filter(|i| d.outlines[*i].has(p));
        let own = on.next();
        // Slivers come of circles drawn as polygons.
        if let (Some(a), Some(b), true) = (own, on.next(), area > 60.0 * d.off * area.sqrt()) {
            return Err(FlatMeshError::Overlap([a, b]));
        }
        for n in piece {
            out[n as usize] = own.map(|i| i as u32);
        }
    }
    Ok(out)
}

/// Gives the marked sides their names; each belongs to the triangle of the
/// outline whose mark it is. `place`: the node of each point.
fn name(out: &mut FlatMeshed, lines: &Lines, place: &[u32]) -> Result<(), FlatMeshError> {
    let marked = || lines.others.iter().filter(|s| s.of[0].is_some());
    if marked().next().is_none() {
        return Ok(());
    }
    let mut at: HashMap<[u32; 2], Vec<(u32, u8)>> = HashMap::new();
    for (t, own) in (0u32..).zip(&out.mesh.triangles) {
        for k in 0..3u8 {
            let [a, b] = [own[usize::from(k)], own[usize::from((k + 1) % 3)]];
            at.entry(sorted(a, b)).or_default().push((t, k));
        }
    }
    for s in marked() {
        let [a, b] = s.ends.map(|n| place[(n + BEFORE) as usize]);
        let beside = at.get(&sorted(a, b)).map_or(&[][..], Vec::as_slice);
        for [outline, mark] in s.of.into_iter().flatten() {
            let own = |x: &&(u32, u8)| out.mesh.bodies[x.0 as usize] == outline;
            let Some(side) = beside.iter().find(own).copied() else {
                return failed("a side of an outline is not a side of its mesh");
            };
            let name = line_name([outline, mark]);
            out.mesh.sides.entry(name).or_default().push(side);
        }
    }
    Ok(())
}

/// Twice the area at a corner of a triangle with bent sides, over that of the
/// straight one, the least of the three.
fn bent(p: &[P; 6]) -> f64 {
    let straight = cross(sub(p[1], p[0]), sub(p[2], p[0]));
    (0..3)
        .map(|k| {
            let (a, b, c) = (p[k], p[(k + 1) % 3], p[(k + 2) % 3]);
            let (ab, ca) = (p[3 + k], p[3 + (k + 2) % 3]);
            let way = |end: P, middle: P| [0, 1].map(|i| 4.0 * middle[i] - 3.0 * a[i] - end[i]);
            cross(way(b, ab), way(c, ca)) / straight
        })
        .fold(f64::INFINITY, f64::min)
}

/// A place in the middle of what is meshed, and how far everything lies from
/// it at most.
fn around(d: &Domain) -> Result<(P, f64), FlatMeshError> {
    let Some(g) = d.gap else {
        let all = || d.outlines.iter().flat_map(|o| o.loops.iter().flatten());
        let end = |k: usize, f: fn(f64, f64) -> f64| all().map(|p| p[k]).reduce(f);
        let low = [end(0, f64::min), end(1, f64::min)];
        let high = [end(0, f64::max), end(1, f64::max)];
        let ([Some(a), Some(b)], [Some(c), Some(e)]) = (low, high) else {
            return failed("there is nothing to mesh");
        };
        return Ok((mix([a, b], [c, e], 0.5), distance([a, b], [c, e])));
    };
    let reach = if g.within { g.ring } else { g.outside };
    let middle = if g.is_sector {
        polar(0.5 * reach, g.start + 0.5 * g.span)
    } else {
        [0.0; 2]
    };
    Ok((middle, 2.0 * reach))
}

/// The area that has to be covered.
fn wanted(d: &Domain) -> f64 {
    match d.gap {
        Some(g) => {
            let reach = if g.within { g.ring } else { g.outside };
            let low = if g.within { 0.0 } else { g.ring };
            0.5 * g.span * (reach * reach - low * low)
        }
        None => d.outlines.iter().map(|o| o.area().0).sum(),
    }
}

pub(super) fn fill(d: &Domain, lines: Lines) -> Result<FlatMeshed, FlatMeshError> {
    let (middle, reach) = around(d)?;
    let mut t = Triangles::around(middle, reach);
    for p in &lines.points {
        if t.insert(*p).is_none() {
            return failed("two of its points coincide");
        }
    }
    let firm: Vec<Side> = [&lines.rays[0], &lines.rays[1], &lines.ring, &lines.rim]
        .into_iter()
        .flatten()
        .copied()
        .collect();
    sides(&mut t, &firm, &lines.others)?;
    // All round, the circle in the gap encloses what the other side fills.
    let is_hollow = d.gap.is_some_and(|g| !g.within && !g.is_sector);
    t.find_inside(is_hollow.then_some([0.0; 2]));
    refine(&mut t, &lines)?;
    let region = regions(&t, d)?;
    if d.gap.is_none() {
        // Holes and what lies between the bodies are nothing.
        for (tri, own) in t.tris.iter_mut().zip(&region) {
            tri.inside &= own.is_some();
        }
    }
    let covered: f64 = (0..t.tris.len() as u32)
        .filter(|n| t.tris[*n as usize].inside)
        .map(|n| {
            let c = t.corners(n);
            0.5 * cross(sub(c[1], c[0]), sub(c[2], c[0]))
        })
        .sum();
    // Straight sides on the circles leave a little out.
    let full = (covered / wanted(d) - 1.0).abs() <= 0.05;
    if !full {
        return failed("the triangles do not cover the section");
    }

    let air = d.outlines.len() as u32;
    let mut out = FlatMeshed {
        air,
        ..FlatMeshed::default()
    };
    let mut place = vec![u32::MAX; t.points.len()];
    let mut number = |v: u32, nodes: &mut Vec<P>| {
        let own = &mut place[v as usize];
        if *own == u32::MAX {
            *own = nodes.len() as u32;
            nodes.push(t.points[v as usize]);
        }
        *own
    };
    let given: HashMap<[u32; 2], P> = (firm.iter().chain(&lines.others))
        .map(|s| (sorted(s.ends[0] + BEFORE, s.ends[1] + BEFORE), s.middle))
        .collect();
    let mut between: HashMap<[u32; 2], u32> = HashMap::new();
    for (n, tri) in t.tris.iter().enumerate().filter(|(_, t)| t.inside) {
        let corners = tri.v.map(|v| number(v, &mut out.mesh.nodes));
        let middles = [0, 1, 2].map(|k| {
            let (a, b) = (tri.v[k], tri.v[(k + 1) % 3]);
            let key = sorted(a, b);
            *between.entry(key).or_insert_with(|| {
                let [pa, pb] = [a, b].map(|v| t.points[v as usize]);
                let p = given.get(&key).copied().unwrap_or_else(|| mix(pa, pb, 0.5));
                out.mesh.nodes.push(p);
                out.mesh.nodes.len() as u32 - 1
            })
        });
        let all = [corners, middles].concat();
        out.mesh.triangles.push(all.try_into().expect("six nodes"));
        out.mesh.bodies.push(region[n].unwrap_or(air));
    }
    let firm: std::collections::HashSet<u32> = firm
        .iter()
        .filter_map(|s| between.get(&sorted(s.ends[0] + BEFORE, s.ends[1] + BEFORE)))
        .copied()
        .collect();
    // A side bent more than its neighbours allow becomes straight.
    for i in 0..out.mesh.triangles.len() {
        let tri = out.mesh.triangles[i];
        if bent(&tri.map(|n| out.mesh.nodes[n as usize])) < 0.2 {
            for k in 0..3 {
                let m = tri[3 + k];
                if !firm.contains(&m) {
                    let [a, b] = [tri[k], tri[(k + 1) % 3]].map(|n| out.mesh.nodes[n as usize]);
                    out.mesh.nodes[m as usize] = mix(a, b, 0.5);
                }
            }
        }
    }
    let on = |s: &Side| -> Option<[u32; 3]> {
        let ends = s.ends.map(|n| n + BEFORE);
        let middle = between.get(&sorted(ends[0], ends[1]))?;
        Some([place[ends[0] as usize], *middle, place[ends[1] as usize]])
    };
    let all = |sides: &[Side]| -> Result<Vec<[u32; 3]>, FlatMeshError> {
        let own: Option<Vec<_>> = sides.iter().map(on).collect();
        own.map_or_else(|| failed("a part of its boundary is missing"), Ok)
    };
    out.ring = all(&lines.ring)?
        .iter()
        .flat_map(|[a, m, _]| [*a, *m])
        .collect();
    out.rim = all(&lines.rim)?.concat();
    let [first, second] = [all(&lines.rays[0])?, all(&lines.rays[1])?];
    for (a, b) in first.iter().zip(&second) {
        out.pairs.extend((0..3).map(|k| [b[k], a[k]]));
    }
    out.pairs.sort_unstable();
    out.pairs.dedup();
    if d.gap.is_some_and(|g| g.is_sector && g.within) {
        out.tip = first.first().map(|s| s[0]);
        out.pairs.retain(|[b, a]| a != b);
    }
    name(&mut out, &lines, &place)?;
    Ok(out)
}
