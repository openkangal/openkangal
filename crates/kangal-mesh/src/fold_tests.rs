// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesher's fold invariant: no two triangles folded back onto each other,
//! on the shapes that tempt it (sharp concave features the grid cannot
//! resolve), and the tolerance kept where a thin wall meets a bore.

use super::*;
use glam::DVec3;
use kangal_implicit::{Graph, Limits, NodeId, Tape};

/// Meshed at export quality: the raw mesh's folds (dual contouring with
/// the fold fixing off) and the conversion.
fn meshed(g: &Graph, root: NodeId, lo: DVec3, hi: DVec3, cell: f64) -> (usize, Converted) {
    let t = Tape::new(g, root).expect("tape");
    let pad = DVec3::splat(2.0 * cell);
    let mut spec = ContourSpec::export(lo - pad, hi + pad, cell);
    spec.fix_folds = false;
    let raw = contour(&t, &spec).expect("contour").0.folds(FOLD_COS).len();
    let c = convert(&t, lo, hi, cell, Quality::Export, Limits::default()).expect("convert");
    eprintln!(
        "raw folds {raw}; {} triangles, folds {}, fixed {:?} then {:?}, refined {:?}, deviation {}",
        c.mesh.triangles.len(),
        c.folds,
        c.stats.folds,
        c.refolded,
        c.refined,
        c.deviation
    );
    assert!(c.topology.is_watertight(), "{:?}", c.topology);
    assert!(c.topology.is_manifold(), "{:?}", c.topology);
    (raw, c)
}

#[test]
fn folds_finds_two_triangles_lying_on_each_other() {
    // Two triangles on one side of their edge, in one plane: a fin.
    let mesh = MeshBody {
        positions: vec![
            DVec3::ZERO,
            DVec3::X,
            DVec3::new(0.3, 1.0, 0.0),
            DVec3::new(0.6, 0.8, 0.0),
        ],
        triangles: vec![[0, 1, 2], [1, 0, 3]],
    };
    let folds = mesh.folds(FOLD_COS);
    assert_eq!(folds.len(), 1, "{folds:?}");
    assert_eq!(folds[0].edge, (0, 1));
    assert_eq!(folds[0].triangles, [0, 1]);
    assert!(folds[0].cos < -0.999);
    // Opened up: no fold.
    let mut open = mesh.clone();
    open.positions[3].y = -0.8;
    assert!(open.folds(FOLD_COS).is_empty());
}

/// The mounting plate's field in small: a box filled with a gyroid of cell
/// 10 and wall 1 inside a skin of 1.5, a pocket and a bore on grid planes
/// at a cell of 1.
fn pocketed_plate(g: &mut Graph) -> NodeId {
    let block = g
        .cuboid_between(DVec3::ZERO, DVec3::new(40.0, 30.0, 20.0))
        .unwrap();
    let gyroid = g.gyroid(10.0, 1.0).unwrap();
    let inner = g.intersection(gyroid, block).unwrap();
    let skin = g.shell(block, 3.0).unwrap();
    let skin = g.intersection(skin, block).unwrap();
    let plate = g.union(inner, skin).unwrap();
    let pocket = g
        .cuboid_between(DVec3::new(10.0, 5.0, 15.0), DVec3::new(30.0, 25.0, 25.0))
        .unwrap();
    let pocketed = g.difference(plate, pocket).unwrap();
    let bore = g.cylinder(3.3, 50.0).unwrap();
    let bore = g.translate(bore, DVec3::new(5.0, 5.0, 10.0)).unwrap();
    g.difference(pocketed, bore).unwrap()
}

/// Open: the cleanup (`finish`) collapses the slivers of several cells'
/// vertices on one grid corner where the skin's inner planes and the
/// pocket's floor lie on grid planes, and tangles a few patches in those
/// planes (513 folds after it); the fixing leaves about ten, all in a
/// plane (implicit-core.md §15). The bound keeps them from growing.
const PLATE_FOLDS_LEFT: usize = 16;

#[test]
fn a_pocketed_gyroid_plate_meshes_almost_without_folds() {
    let mut g = Graph::new();
    let root = pocketed_plate(&mut g);
    let (lo, hi) = (DVec3::splat(-1.0), DVec3::new(41.0, 31.0, 21.0));
    let (raw, c) = meshed(&g, root, lo, hi, 1.0);
    assert!(raw > 0, "the shape folds as meshed raw");
    assert!(c.folds <= PLATE_FOLDS_LEFT, "{:?}", c.mesh.folds(FOLD_COS));
    assert!(c.deviation <= 0.5 * 1.0, "deviation {}", c.deviation);
}

#[test]
fn a_lattice_node_meshes_without_folds() {
    // Three struts and a diagonal meeting at a node: concave creases all
    // round it, as at the octet truss's nodes.
    let mut g = Graph::new();
    let x = g.cylinder(1.0, 12.0).unwrap();
    let x = g.rotate(x, DVec3::Y, std::f64::consts::FRAC_PI_2).unwrap();
    let y = g.cylinder(1.0, 12.0).unwrap();
    let y = g.rotate(y, DVec3::X, std::f64::consts::FRAC_PI_2).unwrap();
    let z = g.cylinder(1.0, 12.0).unwrap();
    let d = g.cylinder(1.0, 12.0).unwrap();
    let d = g.rotate(d, DVec3::new(1.0, -1.0, 0.0), 0.95).unwrap();
    let node = g.union_all(&[x, y, z, d]).unwrap();
    let (lo, hi) = (DVec3::splat(-6.5), DVec3::splat(6.5));
    let (_, c) = meshed(&g, node, lo, hi, 0.4);
    assert_eq!(c.folds, 0, "{:?}", c.mesh.folds(FOLD_COS));
    assert!(c.deviation <= 0.5 * 0.4, "deviation {}", c.deviation);
}
