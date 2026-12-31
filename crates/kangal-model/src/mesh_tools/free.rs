// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form shapes from a mesh (docs/design/mesh-fit.md): a patch through a
//! region of it, a curve on it, a surface pulled to it. They are kept as dead
//! shapes: made once, like the datums of a fit.

use super::{triangle_at, MeshInput};
use crate::import::{DatumShape, StoredSolid};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::bspline::{fit_scattered, pull_to_points, FlatMap, ScatterError};
pub use kangal_kernel::bspline::{
    BsplineCurve, BsplineSurface, PullOptions, Pulled, ScatterOptions, Scattered,
};
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Mesh;
use kangal_mesh::fit::{region_points, way, Skin};
use kangal_voxel::threads;
use kangal_voxel::triangle_tree::Tree;
use std::sync::Arc;

/// Points of a region that are looked at, at most.
const MOST: usize = 20_000;

/// The points of `region` of `skin`, thinned evenly, with their directions.
fn places(skin: &Skin, region: &[u32]) -> (Vec<DVec3>, Vec<DVec3>) {
    let (points, normals) = region_points(skin, region);
    let step = points.len().div_ceil(MOST).max(1);
    let thin = |v: Vec<DVec3>| -> Vec<DVec3> { v.into_iter().step_by(step).collect() };
    (thin(points), thin(normals))
}

fn refused(e: &ScatterError) -> &'static str {
    match e {
        ScatterError::TooFew { .. } => "err_patch_few",
        ScatterError::Folded => "err_patch_folds",
        ScatterError::Stopped => "err_stopped",
        ScatterError::Solve(_) | ScatterError::Surface(_) => "err_patch_failed",
    }
}

/// The patch through `region`, and the points it was fitted to.
pub fn patch(
    skin: &Skin,
    region: &[u32],
    options: &ScatterOptions,
) -> Result<(Scattered, Vec<DVec3>), &'static str> {
    let (points, normals) = places(skin, region);
    if points.len() < 16 {
        return Err("err_patch_few");
    }
    let map = FlatMap::new(&points, &normals).ok_or("err_patch_turns")?;
    let found = fit_scattered(&points, &map, options).map_err(|e| refused(&e))?;
    Ok((found, points))
}

/// `s` pulled to the points of `mesh`, and those points.
pub fn pull(
    s: &BsplineSurface,
    mesh: &MeshInput,
    options: &PullOptions,
) -> Result<(Pulled, Vec<DVec3>), &'static str> {
    let points = mesh.parts().0;
    // Only what may lie near enough: the rest of a scan would thin it out.
    let (lo, hi) = s.bbox();
    let slack = match options.most {
        most if most > 0.0 => most,
        _ => f64::INFINITY,
    };
    let near = |p: &DVec3| (*p - p.clamp(lo, hi)).length() <= slack;
    let near: Vec<DVec3> = points.into_iter().filter(near).collect();
    let step = near.len().div_ceil(MOST).max(1);
    let points: Vec<DVec3> = near.into_iter().step_by(step).collect();
    let found = pull_to_points(s, &points, options).map_err(|e| match e {
        ScatterError::TooFew { .. } => "err_pull_few",
        e => refused(&e),
    })?;
    Ok((found, points))
}

/// How a curve goes between the places it was given.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CurveWish {
    /// The shortest way from place to place, with a corner at each; else one
    /// smooth curve through them all.
    pub shortest: bool,
    /// Back to the first place.
    pub closed: bool,
    /// How far the curve may leave the mesh, mm.
    pub tolerance: f64,
}

/// A curve on a mesh.
#[derive(Clone, Debug)]
pub struct OnMesh {
    /// One, or one from each place to the next.
    pub pieces: Vec<BsplineCurve>,
    pub length: f64,
    /// Its farthest from the mesh.
    pub largest: f64,
}

/// The nearest places of a mesh, for [`curve_on`].
pub struct Ground {
    skin: Arc<Skin>,
    tree: Tree,
}

impl Ground {
    pub fn new(skin: Arc<Skin>) -> Ground {
        let all = (0..skin.triangles() as u32).map(|t| skin.corners(t));
        let tree = Tree::new(all.collect());
        Ground { skin, tree }
    }

    pub fn foot(&self, p: DVec3) -> Option<DVec3> {
        self.tree.nearest(p, 1e6).map(|n| n.at)
    }
}

/// Points of a smooth curve between two places it was given, at most.
const BETWEEN: usize = 200;

/// The curve on the mesh through `places`.
pub fn curve_on(
    ground: &Ground,
    places: &[DVec3],
    wish: CurveWish,
) -> Result<OnMesh, &'static str> {
    if places.len() < if wish.closed { 3 } else { 2 } {
        return Err("err_curve_places");
    }
    let foot = |p: DVec3| ground.foot(p);
    let smoothed = |points: &[DVec3], closed: bool| {
        BsplineCurve::smoothed_points(points, closed, [None, None], 0.5 * wish.tolerance)
            .map(|made| made.curve)
            .map_err(|_| "err_curve_failed")
    };
    let mut ring = places.to_vec();
    if wish.closed {
        ring.push(places[0]);
    }
    let mut pieces = Vec::new();
    if wish.shortest {
        for ends in ring.windows(2) {
            let ends = [ends[0], ends[1]];
            let on = ends.map(|p| triangle_at(&ground.skin, p));
            let [Some(a), Some(b)] = on else {
                return Err("err_curve_failed");
            };
            let points = way(&ground.skin, [a, b], ends, &foot).ok_or("err_curve_apart")?;
            pieces.push(smoothed(&points, false)?);
        }
    } else {
        let free = BsplineCurve::through_points(places, wish.closed, [None, None])
            .map_err(|_| "err_curve_failed")?;
        let edge = kangal_mesh::fit::mean_edge(&ground.skin);
        let long: f64 = ring.windows(2).map(|w| w[0].distance(w[1])).sum();
        let most = BETWEEN * (ring.len() - 1);
        let steps = ((long / edge).ceil() as usize).clamp(8 * (ring.len() - 1), most.max(8));
        let [from, to] = free.domain();
        let at = |k: usize| free.eval(from + (to - from) * k as f64 / steps as f64);
        // A closed one names its first place once.
        let last = if wish.closed { steps } else { steps + 1 };
        let mut points = (0..last)
            .map(|k| foot(at(k)))
            .collect::<Option<Vec<DVec3>>>()
            .ok_or("err_curve_failed")?;
        points.dedup_by(|a, b| a.distance(*b) < 1e-6);
        pieces.push(smoothed(&points, wish.closed)?);
    }
    let (mut length, mut largest) = (0.0, 0.0_f64);
    for c in &pieces {
        const STEPS: usize = 400;
        let [from, to] = c.domain();
        let at = |k: usize| c.eval(from + (to - from) * k as f64 / STEPS as f64);
        let mut before = at(0);
        for k in 0..=STEPS {
            let p = at(k);
            length += p.distance(before);
            largest = largest.max(foot(p).map_or(0.0, |f| f.distance(p)));
            before = p;
        }
    }
    Ok(OnMesh {
        pieces,
        length,
        largest,
    })
}

/// A dead shape of `solid` made from the mesh named `source`.
fn dead(solid: &Solid, source: &str) -> Result<DatumShape, &'static str> {
    let shape = StoredSolid::of(solid).ok_or("err_patch_failed")?;
    Ok(DatumShape {
        source: source.to_owned(),
        shape: shape.into(),
        link: None,
    })
}

fn sheet(s: &BsplineSurface) -> Result<Solid, &'static str> {
    kangal_kernel::gsd_surface::grid_sheet(&[vec![s.clone()]], false, false)
        .map_err(|_| "err_patch_failed")
}

/// The picture of `s`.
pub fn sheet_mesh(s: &BsplineSurface) -> Result<Mesh, &'static str> {
    Ok(kangal_kernel::tess::tessellate(&sheet(s)?))
}

/// How far the corners of `triangles` lie from the surface pictured in `mesh`,
/// positive on the side it looks to.
pub fn distances(mesh: &Mesh, triangles: &[[DVec3; 3]]) -> Vec<[f64; 3]> {
    const SHARE: usize = 256;
    let tree = Tree::new(mesh.tris.iter().map(|t| t.p).collect());
    let off = |p: DVec3| {
        let near = tree.nearest(p, 1e6);
        near.map_or(0.0, |n| n.distance.copysign((p - n.at).dot(n.normal)))
    };
    let share = |k: usize| {
        let own = &triangles[k * SHARE..triangles.len().min((k + 1) * SHARE)];
        own.iter().map(|t| t.map(off)).collect::<Vec<_>>()
    };
    threads::map(triangles.len().div_ceil(SHARE), share).concat()
}

/// The sheet of `s`, as it is kept.
pub fn dead_sheet(s: &BsplineSurface, source: &str) -> Result<DatumShape, &'static str> {
    dead(&sheet(s)?, source)
}

/// The wire of `pieces`, as it is kept.
pub fn dead_wire(pieces: &[BsplineCurve], source: &str) -> Result<DatumShape, &'static str> {
    let whole = |c: &BsplineCurve| (Curve::Bspline(Arc::new(c.clone())), c.domain());
    let curves: Vec<_> = pieces.iter().map(whole).collect();
    let wire = kangal_kernel::body::wire(&curves).map_err(|_| "err_curve_failed")?;
    dead(&wire, source)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A dome of radius 50 over 60 by 60 mm, its points 1.5 mm apart.
    fn dome() -> Skin {
        let n = 41u32;
        let at = |i: u32, j: u32| {
            let (x, y) = (1.5 * f64::from(i) - 30.0, 1.5 * f64::from(j) - 30.0);
            DVec3::new(x, y, (2500.0 - x * x - y * y).sqrt())
        };
        let points = (0..n * n).map(|k| at(k / n, k % n)).collect();
        let mut triangles = Vec::new();
        for i in 0..n - 1 {
            for j in 0..n - 1 {
                let a = i * n + j;
                triangles.push([a, a + n, a + n + 1]);
                triangles.push([a, a + n + 1, a + 1]);
            }
        }
        Skin::new(points, &triangles).unwrap()
    }

    #[test]
    fn a_patch_follows_a_dome_and_is_kept_as_a_sheet() {
        let skin = dome();
        let all: Vec<u32> = (0..skin.triangles() as u32).collect();
        let options = ScatterOptions {
            degree: 3,
            spans: [2, 2],
            smooth: 1e-6,
            noise: 0.0,
            tolerance: 0.01,
            refine: true,
        };
        let (found, points) = patch(&skin, &all, &options).unwrap();
        assert_eq!(points.len(), 41 * 41);
        assert!(found.largest < 0.03, "{}", found.largest);
        let kept = dead_sheet(&found.surface, "scan.stl").unwrap();
        assert_eq!(kept.base_name(), "Surface");
        let solid = kept.shape.solid().unwrap();
        assert_eq!((solid.faces.len(), solid.edges.len()), (1, 4));
        assert_eq!(
            patch(&skin, &all[..4], &options).err(),
            Some("err_patch_few")
        );
    }

    #[test]
    fn a_curve_stays_on_the_dome() {
        let ground = Ground::new(Arc::new(dome()));
        let at = |a: f64| {
            let p = DVec3::new(20.0 * a.cos(), 20.0 * a.sin(), 2100f64.sqrt());
            ground.foot(p).unwrap()
        };
        let places: Vec<DVec3> = (0..8).map(|k| at(f64::from(k) / 8.0 * TAU)).collect();
        let wish = CurveWish {
            shortest: false,
            closed: true,
            tolerance: 0.05,
        };
        let round = curve_on(&ground, &places, wish).unwrap();
        // A circle of radius 20.
        assert!((round.length - 20.0 * TAU).abs() < 0.3, "{}", round.length);
        assert!(round.largest < 0.06, "{}", round.largest);
        assert_eq!(dead_wire(&round.pieces, "").unwrap().base_name(), "Curve");
        let wish = CurveWish {
            shortest: true,
            ..wish
        };
        let short = curve_on(&ground, &places, wish).unwrap();
        assert_eq!(short.pieces.len(), 8);
        assert!(short.length < round.length);
        assert_eq!(dead_wire(&short.pieces, "").unwrap().shape.edges.len(), 8);
        let one = curve_on(&ground, &places[..1], wish);
        assert_eq!(one.err(), Some("err_curve_places"));
    }
}
