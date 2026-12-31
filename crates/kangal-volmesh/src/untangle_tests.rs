// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `untangle`.

use super::*;
use crate::quality::jacobian_ratio;
use kangal_field::TET_EDGES;

/// A unit corner tet and its mirror image below, as Tet10: nodes, elements,
/// chord midpoints and the node of edge (0, 1) of both.
fn two_tets() -> (Vec<[f64; 3]>, Vec<u32>, Vec<DVec3>) {
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z, -DVec3::Z];
    let mut nodes: Vec<[f64; 3]> = corners.iter().map(|p| p.to_array()).collect();
    let (mut conn, mut straight) = (Vec::new(), Vec::new());
    let mut mids: BTreeMap<(u32, u32), u32> = BTreeMap::new();
    for t in [[0u32, 1, 2, 3], [1, 0, 2, 4]] {
        conn.extend(t);
        for (a, b) in TET_EDGES {
            let key = (t[a].min(t[b]), t[a].max(t[b]));
            let n = *mids.entry(key).or_insert_with(|| {
                let m = (corners[key.0 as usize] + corners[key.1 as usize]) * 0.5;
                nodes.push(m.to_array());
                straight.push(m);
                nodes.len() as u32 - 1
            });
            conn.push(n);
        }
    }
    (nodes, conn, straight)
}

fn worst(nodes: &[[f64; 3]], conn: &[u32]) -> f64 {
    conn.chunks(10)
        .map(|c| {
            let mut x = [DVec3::ZERO; 10];
            for (x, &n) in x.iter_mut().zip(c) {
                *x = DVec3::from(nodes[n as usize]);
            }
            scaled_jacobian(&x)
        })
        .fold(f64::INFINITY, f64::min)
}

#[test]
fn straight_elements_are_left_alone() {
    let (mut nodes, conn, straight) = two_tets();
    let before = nodes.clone();
    let u = untangle(
        &mut nodes,
        &conn,
        &straight,
        5,
        &vec![false; straight.len()],
    );
    assert_eq!(u.worst, 1.0);
    assert!(u.pulled.is_empty());
    assert_eq!(nodes, before);
}

/// An edge bulging into its elements far enough to fold them is pulled back
/// to the limit, and only that node moves.
#[test]
fn a_folded_element_gets_its_curved_node_back_and_no_other() {
    let (mut nodes, conn, straight) = two_tets();
    let n = conn[4] as usize;
    nodes[n] = [0.5, 0.45, 0.0];
    let before = nodes.clone();
    assert!(worst(&nodes, &conn) < 0.0, "the case is no fold");
    let u = untangle(
        &mut nodes,
        &conn,
        &straight,
        5,
        &vec![false; straight.len()],
    );
    assert_eq!(u.pulled, [n as u32]);
    assert!(u.worst >= LIMIT, "{}", u.worst);
    assert!((worst(&nodes, &conn) - u.worst).abs() < 1e-12);
    assert!(nodes[n][1] > 0.0, "less would have done");
    for (i, (a, b)) in nodes.iter().zip(&before).enumerate() {
        assert!(i == n || a == b, "node {i} moved");
    }
}

/// An element that is sound at its corners, edge middles and face centres, and folded
/// between them: a computation meets the fold at one of its integration points.
#[test]
fn a_fold_between_the_places_looked_at_is_put_right() {
    let corners = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
    let straight = TET_EDGES.map(|(a, b)| (corners[a] + corners[b]) * 0.5);
    let off = [
        [0.3, 0.0, 0.0],
        [0.3, 0.0, 0.2],
        [0.0, 0.0, -0.2],
        [0.0; 3],
        [0.0, 0.2, -0.2],
        [-0.3, 0.0, 0.0],
    ];
    let mut nodes: Vec<[f64; 3]> = corners.iter().map(|p| p.to_array()).collect();
    let bent = straight.iter().zip(off).map(|(m, d)| *m + DVec3::from(d));
    nodes.extend(bent.map(|p| p.to_array()));
    let x: [DVec3; 10] = std::array::from_fn(|i| DVec3::from(nodes[i]));
    assert!(jacobian_ratio(&x) > 0.05 && scaled_jacobian(&x) < -0.2);
    let conn: Vec<u32> = (0..10).collect();
    let u = untangle(&mut nodes, &conn, &straight, 4, &[false; 6]);
    assert!(u.worst >= LIMIT && !u.pulled.is_empty(), "{}", u.worst);
    assert!((worst(&nodes, &conn) - u.worst).abs() < 1e-12);
}

/// Where the other mid-side nodes are free they give way, and the curved one
/// stays on the geometry.
#[test]
fn inside_nodes_give_way_first() {
    let (mut nodes, conn, straight) = two_tets();
    let n = conn[4] as usize;
    nodes[n] = [0.5, 0.24, 0.0];
    let before = worst(&nodes, &conn);
    assert!(before < WEAK);
    let free: Vec<bool> = (0..straight.len()).map(|i| i + 5 != n).collect();
    let u = untangle(&mut nodes, &conn, &straight, 5, &free);
    assert!(u.worst > before + 0.02, "{} from {before}", u.worst);
    assert_eq!(nodes[n], [0.5, 0.24, 0.0]);
    assert!(u.pulled.is_empty());
}

/// A block of 48 elements with wildly bent edges, a third of its mid-side
/// nodes free: whatever gives way, every element ends valid.
#[test]
fn a_block_of_folded_elements_ends_valid() {
    let mut seed = 5u64;
    let mut rnd = || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 11) as f64 / (1u64 << 53) as f64 - 0.5
    };
    let grid = [0.0, 1.0, 2.0];
    let m = kangal_field::generate::box_tet4(&grid, &grid, &grid);
    for _ in 0..10 {
        let mut nodes = m.nodes.clone();
        let first_mid = nodes.len();
        let (mut conn, mut straight, mut free) = (Vec::new(), Vec::new(), Vec::new());
        let mut mids: BTreeMap<(u32, u32), u32> = BTreeMap::new();
        for t in m.blocks[0].conn.chunks(4) {
            conn.extend(t);
            for (a, b) in TET_EDGES {
                let key = (t[a].min(t[b]), t[a].max(t[b]));
                let n = *mids.entry(key).or_insert_with(|| {
                    let ends = [key.0, key.1].map(|x| DVec3::from(m.nodes[x as usize]));
                    let mid = (ends[0] + ends[1]) * 0.5;
                    let bent = rnd() > -0.2;
                    let off = DVec3::new(rnd(), rnd(), rnd()) * 0.9;
                    nodes.push(if bent { mid + off } else { mid }.to_array());
                    straight.push(mid);
                    free.push(!bent);
                    nodes.len() as u32 - 1
                });
                conn.push(n);
            }
        }
        assert!(worst(&nodes, &conn) < 0.0, "nothing is folded");
        let u = untangle(&mut nodes, &conn, &straight, first_mid, &free);
        assert!(u.worst >= LIMIT, "{}", u.worst);
        assert!((worst(&nodes, &conn) - u.worst).abs() < 1e-12);
    }
}
