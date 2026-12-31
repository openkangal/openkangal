// SPDX-License-Identifier: AGPL-3.0-or-later
//! Triangulation of the rings of a face in its chart, and refinement.

use super::*;

/// The triangulation of rings of (plane position, point) pairs in `chart`,
/// refined to the chord tolerance; counter-clockwise seen from outside.
/// With `reversed` the rings run clockwise in the plane (a reversed face).
pub(super) fn triangulate_rings(
    chart: &Chart,
    surface: &Surface,
    mut rings: Vec<Vec<(DVec2, DVec3)>>,
    reversed: bool,
    steps: Steps,
    steiner: Vec<DVec2>,
) -> Vec<[DVec3; 3]> {
    if reversed {
        // Make the outer loop counter-clockwise in the plane.
        for r in &mut rings {
            r.reverse();
        }
    }
    rings.retain(|r| r.len() >= 3);
    if rings.is_empty() {
        return Vec::new();
    }
    let uv: Vec<DVec2> = rings.iter().flatten().map(|q| q.0).collect();
    let p: Vec<DVec3> = rings.iter().flatten().map(|q| q.1).collect();
    let (lo, hi) = uv
        .iter()
        .fold((uv[0], uv[0]), |(lo, hi), &q| (lo.min(q), hi.max(q)));
    // The parameter plane scaled at the face's centre (the other charts are
    // used as they are: their metric varies in direction).
    let scale = match chart {
        Chart::Param(..) => chart.metric((lo + hi) / 2.0),
        _ => DMat2::IDENTITY,
    };
    let scaled: Vec<DVec2> = if scale.determinant() > 0.0 {
        uv.iter().map(|&q| scale * q).collect()
    } else {
        uv.clone()
    };
    let lens: Vec<usize> = rings.iter().map(|r| r.len()).collect();
    let tris = constrained_delaunay(&scaled, &lens).unwrap_or_else(|| {
        let uv_rings: Vec<Vec<DVec2>> = rings
            .iter()
            .map(|r| r.iter().map(|q| q.0).collect())
            .collect();
        let (pts, poly) = merge_holes(&uv_rings[0], &uv_rings[1..]);
        ear_clip(&pts, poly)
    });
    let tol = chord_tolerance(surface, &p, steps);
    let coarse = CoarseBoundary::new(chart, &uv, &p, &lens, tol);
    let mut m = Mesh2::new(uv, p, tris);
    let edges = m.all_edges();
    m.legalize(edges, Some(chart));

    let mut last = 0;
    for q in steiner {
        // Grid points often lie exactly on an edge (boundary samples of
        // seams and circles share the grid's lines): insert them there too,
        // unless the edge is a loop segment.
        let stack = match m.locate_from(last, q) {
            Some(Location::Inside(i)) => {
                last = i;
                let v = m.add_point(q, chart.eval(q));
                m.insert_in(i, v)
            }
            Some(Location::OnEdge(i, k)) if m.n[i][k] != NONE => {
                last = i;
                let v = m.add_point(q, chart.eval(q));
                m.insert_on(i, k, v)
            }
            _ => continue,
        };
        m.legalize(stack, Some(chart));
    }

    let step = TAU / steps.turn() as f64;
    let max_tilt = (3.0 * step).min(FRAC_PI_4).cos();
    let param = matches!(chart, Chart::Param(..));
    // At a pole of a spline patch (a collapsed row) the surface normal of
    // the parameter chart is unreliable next to the pole: the tilt rule
    // would split there pass after pass. The chord error still applies.
    let spline = matches!(
        surface,
        Surface::Extrusion(_) | Surface::Sweep(_) | Surface::Bspline(_)
    );
    // The tolerance above follows the tightest place of the whole face. Where
    // a free-form face bends more gently it only has to be as smooth as a
    // cylinder of its own local radius: a gap is let through when the normal
    // turns by about one segment along the edge, up to a cap for the face.
    // A distance asked for holds everywhere alike.
    let local = match steps.sag {
        Some(_) => None,
        None => LocalTolerance::new(surface, &m.p, step, tol),
    };
    // The interior edge to split of triangle `i`, if it is too far from
    // the surface: its longest.
    let judge = |m: &Mesh2, pole: &[bool], normals: &[DVec3], i: usize| -> Option<usize> {
        let excess = |gap: f64, at: DVec3, ends: &[usize]| match &local {
            _ if gap <= coarse.allows(ends) => gap.min(tol),
            Some(l) if gap > tol && !ends.iter().any(|&v| pole[v]) => {
                l.judge(gap, at, ends.iter().map(|&v| normals[v]))
            }
            _ => gap,
        };
        let t = m.t[i];
        let q = t.map(|v| m.p[v]);
        if q[0] == q[1] || q[1] == q[2] || q[2] == q[0] {
            return None;
        }
        let mut error: f64 = 0.0;
        let mut boundary = 0;
        let mut on_coarse = false;
        let mut longest: Option<(usize, f64)> = None;
        // On a free-form face: the interior edge farthest from the surface
        // at its middle. Its own error is what splitting it cures; the
        // longest edge of a triangle long along a gentle direction would
        // be split again and again without curing the error across.
        let mut worst: Option<(usize, f64)> = None;
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            if m.n[i][k] == NONE {
                boundary += 1;
                on_coarse |= coarse.holds(a, b);
                continue;
            }
            // Edges must not span too much of a turn (in the parameter
            // plane: not at a pole, where `u` means nothing).
            let mid = (m.uv[a] + m.uv[b]) / 2.0;
            if !(pole[a] || pole[b]) && chart.turns_too_much(m.uv[a], m.uv[b]) {
                error = f64::INFINITY;
            }
            let off = chart.eval(mid) - (m.p[a] + m.p[b]) / 2.0;
            let at = chart.normal(mid);
            let own = excess(off.dot(at).abs(), at, &[a, b]);
            error = error.max(own);
            if spline && worst.is_none_or(|(_, e)| own > e) {
                worst = Some((k, own));
            }
            let len = chart.length(m.uv[a], m.uv[b], m.p[a], m.p[b]);
            if longest.is_none_or(|(_, l)| len > l) {
                longest = Some((k, len));
            }
        }
        let c = (m.uv[t[0]] + m.uv[t[1]] + m.uv[t[2]]) / 3.0;
        let off = chart.eval(c) - (q[0] + q[1] + q[2]) / 3.0;
        let at = chart.normal(c);
        error = error.max(excess(off.dot(at).abs(), at, &t));
        // A triangle of three consecutive boundary samples is as thin as
        // the boundary's sagitta; its tilt cannot be improved. Nor is the
        // normal of a needle (three almost collinear points) meaningful:
        // splitting it only makes more needles. Both are judged by the
        // chord error alone. So is a triangle on a coarse chord of the
        // boundary, which leans the more the nearer its tip is.
        let cross = (q[1] - q[0]).cross(q[2] - q[0]);
        let normal = cross.normalize_or_zero();
        let sq = (q[1] - q[0]).length_squared()
            + (q[2] - q[1]).length_squared()
            + (q[0] - q[2]).length_squared();
        let needle = cross.length() * 2.0 * 3f64.sqrt() < 0.05 * sq;
        let at_pole = spline && t.iter().any(|&v| pole[v]);
        // Where a free-form face tapers to a point (the corner of a boss's
        // foot fillet) the direction it bends in is by far the shorter one:
        // the edge to split for the tilt is the one along which the normal
        // turns most, the longest edge would be split without end.
        let mut bent: Option<(usize, f64)> = None;
        if boundary < 2 && !on_coarse && !needle && !at_pole && normal.dot(at) < max_tilt {
            error = f64::INFINITY;
            for k in (0..3).filter(|&k| spline && m.n[i][k] != NONE) {
                let ends = [t[k], t[(k + 1) % 3]].map(|v| chart.normal(m.uv[v]));
                let along = ends[0].dot(ends[1]);
                if along < max_tilt.sqrt() && bent.is_none_or(|(_, b)| along < b) {
                    bent = Some((k, along));
                }
            }
        }
        if error > tol {
            match worst {
                Some((k, e)) if e > tol => Some(k),
                _ => bent.or(longest).map(|(k, _)| k),
            }
        } else {
            None
        }
    };
    // Whether a point is at a pole, and the verdict on every triangle met
    // so far (the edge to split, by its corners in order): neither changes,
    // and most triangles pass from one pass to the next untouched.
    let mut pole: Vec<bool> = Vec::new();
    let mut judged: HashMap<[usize; 3], Option<usize>> = HashMap::new();
    // The normals at the points, where the local tolerance asks for them.
    let mut normals: Vec<DVec3> = Vec::new();
    let passes = match steps.sag {
        Some(_) => ASKED_PASSES,
        None => MAX_PASSES,
    };
    for _ in 0..passes {
        crate::interrupt::stop_here();
        if m.t.len() > MAX_TRIANGLES {
            break;
        }
        let new = &m.p[pole.len()..];
        let flags: Vec<bool> = if param {
            new.iter()
                .map(|&p| surface.pole_at(p, tol::LINEAR).is_some())
                .collect()
        } else {
            vec![false; new.len()]
        };
        pole.extend(flags);
        if local.is_some() {
            normals.extend(m.uv[normals.len()..].iter().map(|&w| chart.normal(w)));
        }
        // The longest interior edge of every triangle that is too far from
        // the surface, one split per pair of triangles per pass.
        let mut wanted: BTreeMap<(usize, usize), (usize, usize)> = BTreeMap::new();
        for i in 0..m.t.len() {
            let t = m.t[i];
            let split = match judged.get(&t) {
                Some(&split) => split,
                _ => {
                    let split = judge(&m, &pole, &normals, i);
                    judged.insert(t, split);
                    split
                }
            };
            if let Some(k) = split {
                let (a, b) = (t[k], t[(k + 1) % 3]);
                wanted.entry((a.min(b), a.max(b))).or_insert((i, k));
            }
        }
        if wanted.is_empty() {
            break;
        }
        let mut touched = vec![false; m.t.len()];
        let mut stack = Vec::new();
        for &(i, k) in wanted.values() {
            // The cap holds inside a pass too (each split adds two).
            if m.t.len() >= MAX_TRIANGLES {
                break;
            }
            let Some((j, _)) = m.opposite(i, k) else {
                continue;
            };
            // Triangles made by this pass count as touched.
            if j >= touched.len() || touched[i] || touched[j] {
                continue;
            }
            touched[i] = true;
            touched[j] = true;
            let (a, b) = (m.t[i][k], m.t[i][(k + 1) % 3]);
            let mid = (m.uv[a] + m.uv[b]) / 2.0;
            let v = m.add_point(mid, chart.eval(mid));
            stack.extend(m.insert_on(i, k, v));
        }
        m.legalize(stack, Some(chart));
    }

    m.t.iter()
        .map(|t| t.map(|v| m.p[v]))
        .filter(|q| q[0] != q[1] && q[1] != q[2] && q[2] != q[0])
        .map(|[a, b, c]| if reversed { [a, c, b] } else { [a, b, c] })
        .collect()
}

type Key = [u64; 3];

fn key(p: DVec3) -> Key {
    [p.x.to_bits(), p.y.to_bits(), p.z.to_bits()]
}

/// Rebuilds the fan of triangles around a pole.
///
/// In the parameter plane a pole is a segment, so a vertex may be joined to
/// two copies of it, which folds the mesh in space. The triangles touching
/// the pole are replaced by a fan from the pole over their boundary chain
/// minus the edges at the pole (the "link"). The fan has the same boundary
/// chain as the triangles it replaces, so the mesh stays closed; it is only
/// used when the link is a simple path or cycle.
pub(super) fn refan(tris: Vec<[DVec3; 3]>, pole: DVec3) -> Vec<[DVec3; 3]> {
    let pk = key(pole);
    let (around, mut rest): (Vec<_>, Vec<_>) = tris
        .into_iter()
        .partition(|t| t.iter().any(|&p| key(p) == pk));
    // Boundary chain of the triangles around the pole, opposite edges cancelled.
    let mut chain: BTreeMap<(Key, Key), i32> = BTreeMap::new();
    let mut point: HashMap<Key, DVec3> = HashMap::new();
    for t in &around {
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            point.insert(key(a), a);
            point.insert(key(b), b);
            let (ka, kb) = (key(a), key(b));
            if let Some(n) = chain.get_mut(&(kb, ka)) {
                *n -= 1;
                if *n == 0 {
                    chain.remove(&(kb, ka));
                }
            } else {
                *chain.entry((ka, kb)).or_default() += 1;
            }
        }
    }
    let link: Vec<(Key, Key)> = chain
        .keys()
        .filter(|(a, b)| *a != pk && *b != pk)
        .copied()
        .collect();
    let mut outs: HashMap<Key, usize> = HashMap::new();
    let mut ins: HashMap<Key, usize> = HashMap::new();
    for &(a, b) in &link {
        *outs.entry(a).or_default() += 1;
        *ins.entry(b).or_default() += 1;
    }
    let simple = chain.values().all(|&n| n == 1)
        && outs.values().all(|&n| n == 1)
        && ins.values().all(|&n| n == 1);
    if !simple {
        rest.extend(around);
        return rest;
    }
    rest.extend(link.iter().map(|(a, b)| [point[a], point[b], pole]));
    rest
}
