// SPDX-License-Identifier: AGPL-3.0-or-later
//! Constrained Delaunay triangulation of the loop points.

use super::*;

/// No two segments of the closed rings cross (touching at shared points is
/// allowed). A sweep over the segments sorted by their lowest `x`.
pub(super) fn rings_simple(rings: &[Vec<DVec2>]) -> bool {
    let mut segs: Vec<(DVec2, DVec2)> = rings
        .iter()
        .flat_map(|ring| {
            let n = ring.len();
            (0..n).map(move |i| (ring[i], ring[(i + 1) % n]))
        })
        .collect();
    segs.sort_by(|a, b| a.0.x.min(a.1.x).total_cmp(&b.0.x.min(b.1.x)));
    for (i, &(a, b)) in segs.iter().enumerate() {
        let hi = a.x.max(b.x);
        for &(c, d) in &segs[i + 1..] {
            if c.x.min(d.x) > hi {
                break;
            }
            if crosses(a, b, c, d) {
                return false;
            }
        }
    }
    true
}

/// Constrained Delaunay triangulation of closed rings (outer counter-
/// clockwise, holes clockwise) of the points `pts`, numbered ring after ring.
/// `None` when a ring segment cannot be recovered.
pub(super) fn constrained_delaunay(pts: &[DVec2], rings: &[usize]) -> Option<Vec<[usize; 3]>> {
    let n = pts.len();
    let (mut lo, mut hi) = (pts[0], pts[0]);
    for &q in pts {
        lo = lo.min(q);
        hi = hi.max(q);
    }
    let size = (hi - lo).max_element().max(1e-12);
    let (lo, hi) = (lo - DVec2::splat(4.0 * size), hi + DVec2::splat(4.0 * size));
    let mut uv = pts.to_vec();
    uv.extend([lo, DVec2::new(hi.x, lo.y), hi, DVec2::new(lo.x, hi.y)]);
    // Distinct placeholder points in space (no "same point" short cuts).
    let p = uv.iter().map(|q| q.extend(0.0)).collect();
    let mut m = Mesh2::new(uv, p, vec![[n, n + 1, n + 2], [n, n + 2, n + 3]]);
    let mut last = 0;
    for (v, &q) in pts.iter().enumerate() {
        let stack = match m.locate_from(last, q)? {
            Location::Inside(i) => {
                last = i;
                m.insert_in(i, v)
            }
            Location::OnEdge(i, k) => {
                last = i;
                m.insert_on(i, k, v)
            }
        };
        m.legalize(stack, None);
    }
    let mut constraints = HashSet::new();
    let mut start = 0;
    for &len in rings {
        for k in 0..len {
            let (a, b) = (start + k, start + (k + 1) % len);
            if !m.recover(a, b) {
                return None;
            }
            constraints.insert((a.min(b), a.max(b)));
        }
        start += len;
    }
    // Inside = an odd number of ring segments crossed from the outside.
    let mut depth = vec![usize::MAX; m.t.len()];
    let first = (0..m.t.len()).find(|&i| m.t[i].iter().any(|&v| v >= n))?;
    depth[first] = 0;
    let mut queue = VecDeque::from([first]);
    while let Some(i) = queue.pop_front() {
        for k in 0..3 {
            let j = m.n[i][k];
            if j == NONE || depth[j] != usize::MAX {
                continue;
            }
            let (a, b) = (m.t[i][k], m.t[i][(k + 1) % 3]);
            let crossing = constraints.contains(&(a.min(b), a.max(b)));
            depth[j] = depth[i] + crossing as usize;
            queue.push_back(j);
        }
    }
    Some(
        (0..m.t.len())
            .filter(|&i| depth[i] % 2 == 1 && depth[i] != usize::MAX)
            .map(|i| m.t[i])
            .collect(),
    )
}
