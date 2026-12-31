// SPDX-License-Identifier: AGPL-3.0-or-later
//! Convert to Solid (docs/design/implicit-core.md §14): a Generative Texture
//! result rebuilt as a B-rep solid, added to its body.
//!
//! The source's expression is meshed at the tolerance (dual contouring,
//! cells of twice it). Every triangle is traced down the expression to the
//! leaf, plane or sphere that makes the surface there (`kangal_implicit::trace`);
//! a leaf that is the distance of a B-rep body gives the body's face nearest
//! the triangle, at the level the expression takes it (0 for the body's own
//! face, the skin thickness inside it, a sleeve outside it): the region's
//! surface is that face's surface moved by the level. The kernel
//! (`kangal_kernel::mesh_solid`) keeps the triangles that lie on their
//! region's surface as exact faces and facets the rest under the face
//! budget.
//!
//! Faces: an exact face is named after the source face, copied by this
//! feature (`FaceName::copied`, the copy number telling the levels of one
//! face apart: 1 for a skin's inner wall as Shell names it, then 2, 3, ...
//! nearest the face first, 2 the face itself), pieces numbered in mesh
//! order; a facet is
//! `Facet.<n>`; a face of a plane or sphere of the expression itself is
//! `Side.<region + 1>`.
//!
//! Hook for step (c) (not built): the faceted regions are where a quad
//! remesh and NURBS fit would go; `RegionMesh` would carry their patches as
//! more regions with surfaces.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, SolidConversion};
use crate::implicit::{self, Made};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::{DMat3, DVec3};
use kangal_implicit::{Limits, Source, Tape, Tracer};
use kangal_kernel::mesh_solid::{
    mesh_solid, FaceSource, MeshSolidError, MeshSolidReport, MeshSolidSpec, RegionMesh, NO_REGION,
};
use kangal_kernel::solid_distance::{Feature, SolidDistance};
use kangal_kernel::surface::{Sphere, Surface};
use kangal_mesh::{MeshBody, Quality};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};

/// What a conversion made, for the dialog's readings and the tree.
#[derive(Clone, Debug)]
pub struct Converted {
    pub body: Arc<Body>,
    pub report: MeshSolidReport,
    /// Triangles of the mesh it was made from.
    pub triangles: usize,
    /// Exact faces by surface type: planes, cylinders, cones, spheres,
    /// tori, others.
    pub by_type: [usize; 6],
    pub seconds: f64,
}

/// The source of a region: a face of a B-rep body at a level, or a plane
/// or sphere of the expression.
#[derive(Clone, Debug)]
enum RegionOf {
    Face {
        body: Arc<Body>,
        face: usize,
        level: f64,
    },
    Primitive,
}

type Key = (usize, usize, i64, [i64; 12]);

/// The solid a Convert to Solid adds to its body; a tolerance the budget
/// cannot hold is the warning `warn_gt_solid_budget`.
pub fn tool(
    doc: &Document,
    built: &Build,
    def: &SolidConversion,
    me: FeatureId,
    note: &mut Option<Failure>,
) -> Result<Body, Failure> {
    let c = convert(doc, built, def, me)?;
    if !c.report.budget_held {
        *note = Some(implicit::raw(
            "warn_gt_solid_budget",
            format!("{} faces", c.body.solid.faces.len()),
        ));
    }
    Ok((*c.body).clone())
}

/// A conversion before its faces are named.
struct Solved {
    out: kangal_kernel::mesh_solid::MeshSolid,
    of: Vec<RegionOf>,
    triangles: usize,
    seconds: f64,
    /// The conversion named for each feature asked for (the dialog's OK
    /// asks before the feature has its id).
    named: Vec<(FeatureId, Converted)>,
}

/// The last conversions, by source result and definition: the dialog's OK
/// and the update that follows share one. A result whose document is closed
/// or whose source was made anew is let go.
type Last = (Weak<Made>, SolidConversion, Result<Solved, Failure>);
static LAST: Mutex<Vec<Last>> = Mutex::new(Vec::new());

/// How many conversions are kept.
const KEPT: usize = 4;

/// The kept conversions. A panic while they were held is no reason never to
/// convert again: they are only results.
fn kept() -> MutexGuard<'static, Vec<Last>> {
    let mut last = LAST.lock().unwrap_or_else(PoisonError::into_inner);
    last.retain(|(made, ..)| made.strong_count() > 0);
    last
}

/// Converts `def`'s source as feature `me`.
pub fn convert(
    doc: &Document,
    built: &Build,
    def: &SolidConversion,
    me: FeatureId,
) -> Result<Converted, Failure> {
    let source = def
        .source
        .ok_or_else(|| Failure::from("err_gt_convert_solid_no_source"))?;
    if !doc.feature(source).is_some_and(|_| doc.is_texture(source)) {
        return Err("err_gt_convert_solid_source".into());
    }
    if matches!(
        doc.feature(source).map(|f| &f.kind),
        Some(crate::doc::FeatureKind::Mesh(_))
    ) {
        return Err("err_gt_convert_solid_mesh".into());
    }
    if !(def.tolerance.is_finite() && def.tolerance > 0.0) {
        return Err("err_gt_tolerance".into());
    }
    if def.face_budget == 0 {
        return Err("err_gt_convert_solid_budget".into());
    }
    let made = implicit::made_of(built, source).ok_or_else(|| Failure::from("err_ref_missing"))?;
    let this = |(m, d, _): &Last| std::ptr::eq(m.as_ptr(), Arc::as_ptr(&made)) && d == def;
    if let Some((.., r)) = kept().iter_mut().find(|l| this(l)) {
        return named(r, me);
    }
    // Solved without the lock: a long conversion does not hold up the others.
    let mut r = solve(&made, def);
    // Stopped: no result to keep.
    if kangal_kernel::interrupt::stopped() {
        return Err("err_gt_convert_solid_failed".into());
    }
    let out = named(&mut r, me);
    let mut last = kept();
    if !last.iter().any(this) {
        last.push((Arc::downgrade(&made), def.clone(), r));
        if last.len() > KEPT {
            let _ = last.remove(0);
        }
    }
    out
}

/// The conversion `r` with its faces named for feature `me`.
fn named(r: &mut Result<Solved, Failure>, me: FeatureId) -> Result<Converted, Failure> {
    let solved = r.as_mut().map_err(|e| e.clone())?;
    if let Some((_, c)) = solved.named.iter().find(|(f, _)| *f == me) {
        return Ok(c.clone());
    }
    let c = name(solved, me);
    solved.named.push((me, c.clone()));
    Ok(c)
}

/// The solid of a result that is no feature (a graph's), within `tolerance`
/// and with about `faces` faces; the exact faces of its bodies stay with
/// `exact`.
pub(crate) fn solid_of(
    made: &Made,
    tolerance: f64,
    faces: u32,
    exact: bool,
) -> Result<kangal_kernel::brep::Solid, Failure> {
    let def = SolidConversion {
        tolerance,
        face_budget: faces.max(1),
        exact,
        ..SolidConversion::default()
    };
    if !(tolerance.is_finite() && tolerance > 0.0) {
        return Err("err_gt_tolerance".into());
    }
    solve(made, &def).map(|s| s.out.solid)
}

fn solve(made: &Made, def: &SolidConversion) -> Result<Solved, Failure> {
    #[cfg(not(target_arch = "wasm32"))]
    let start = std::time::Instant::now();
    let mesh = if made.mesh_only {
        made.mesh.clone()
    } else {
        made.whole()?;
        let tape = Tape::new(&made.graph, made.root)
            .map_err(|e| implicit::raw("err_gt_graph", e.to_string()))?;
        let (c, _) = implicit::mesh_within(
            &tape,
            made.bounds,
            2.0 * def.tolerance,
            Quality::Export,
            Limits::default().max_cells,
            0,
        )
        .map_err(implicit::mesh_failure)?;
        Arc::new(c.mesh)
    };
    if mesh.triangles.is_empty() {
        return Err("err_gt_empty".into());
    }
    let (regions, surfaces, of) = if def.exact && !made.mesh_only {
        classify(made, &mesh)
    } else {
        (
            vec![NO_REGION; mesh.triangles.len()],
            Vec::new(),
            Vec::new(),
        )
    };
    let out = mesh_solid(
        &RegionMesh {
            positions: &mesh.positions,
            triangles: &mesh.triangles,
            regions: &regions,
            surfaces: &surfaces,
        },
        &MeshSolidSpec {
            tolerance: def.tolerance,
            face_budget: def.face_budget as usize,
        },
    )
    .map_err(failure)?;
    Ok(Solved {
        out,
        of,
        triangles: mesh.triangles.len(),
        #[cfg(not(target_arch = "wasm32"))]
        seconds: start.elapsed().as_secs_f64(),
        #[cfg(target_arch = "wasm32")]
        seconds: 0.0,
        named: Vec::new(),
    })
}

/// `solved` with its faces named for feature `me`.
fn name(solved: &Solved, me: FeatureId) -> Converted {
    let out = &solved.out;
    let faces = names(me, &out.sources, &solved.of);
    let mut by_type = [0usize; 6];
    for (f, s) in out.solid.faces.iter().zip(&out.sources) {
        if matches!(s, FaceSource::Exact { .. }) {
            by_type[match f.surface {
                Surface::Plane(_) => 0,
                Surface::Cylinder(_) => 1,
                Surface::Cone(_) => 2,
                Surface::Sphere(_) => 3,
                Surface::Torus(_) => 4,
                _ => 5,
            }] += 1;
        }
    }
    Converted {
        body: Arc::new(Body::new(out.solid.clone(), faces)),
        report: out.report.clone(),
        triangles: solved.triangles,
        by_type,
        seconds: solved.seconds,
    }
}

fn failure(e: MeshSolidError) -> Failure {
    match e {
        MeshSolidError::NotClosed { .. } => {
            implicit::raw("err_gt_convert_solid_open", e.to_string())
        }
        _ => implicit::raw("err_gt_convert_solid_failed", e.to_string()),
    }
}

/// What the surface at one triangle comes from.
#[derive(Clone, Copy)]
enum Hit {
    /// Face `face` of source `source` (an index into `Made::sources`) at
    /// `level`, seen through `to_local`.
    Face {
        source: usize,
        face: usize,
        level: f64,
        to_local: kangal_implicit::Rigid,
    },
    Plane {
        normal: DVec3,
        offset: f64,
    },
    Sphere {
        center: DVec3,
        radius: f64,
    },
    None,
}

/// Triangles handed to one worker at a time.
const CLASSIFY_CHUNK: usize = 1024;

/// The region of every triangle of `mesh`, the regions' surfaces and
/// sources.
///
/// The sources are traced on the cores ([`kangal_implicit::par`]); the
/// regions are numbered after, in triangle order, so they are the same on
/// one thread or many.
fn classify(made: &Made, mesh: &MeshBody) -> (Vec<u32>, Vec<Option<Surface>>, Vec<RegionOf>) {
    let leaves = made.graph.leaves();
    // Each source's distance once, by its body.
    let mut by_body: HashMap<usize, Option<SolidDistance>> = HashMap::new();
    for src in &made.sources {
        by_body
            .entry(Arc::as_ptr(&src.body) as usize)
            .or_insert_with(|| SolidDistance::new(&src.body.solid).ok());
    }
    let source_of = |leaf: u32| {
        let l = leaves.get(leaf as usize)?;
        made.sources
            .iter()
            .position(|s| s.leaf == implicit::leaf_key(l))
    };
    let n = mesh.triangles.len();
    let hits: Vec<Hit> = kangal_implicit::par::map(
        n.div_ceil(CLASSIFY_CHUNK),
        || Tracer::new(&made.graph),
        |tracer, k| {
            mesh.triangles[k * CLASSIFY_CHUNK..((k + 1) * CLASSIFY_CHUNK).min(n)]
                .iter()
                .map(|tri| {
                    let c = tri
                        .iter()
                        .map(|&v| mesh.positions[v as usize])
                        .sum::<DVec3>()
                        / 3.0;
                    match tracer.trace(made.root, c).source {
                        Source::Leaf {
                            leaf,
                            level,
                            to_local,
                        } => {
                            let Some(source) = source_of(leaf) else {
                                return Hit::None;
                            };
                            let body = Arc::as_ptr(&made.sources[source].body) as usize;
                            let Some(Some(d)) = by_body.get(&body) else {
                                return Hit::None;
                            };
                            match d.nearest(to_local.local(c)).feature {
                                Feature::Face(face) => Hit::Face {
                                    source,
                                    face,
                                    level,
                                    to_local,
                                },
                                _ => Hit::None,
                            }
                        }
                        Source::Plane { normal, offset } => Hit::Plane { normal, offset },
                        Source::Sphere { center, radius } => Hit::Sphere { center, radius },
                        Source::Free => Hit::None,
                    }
                })
                .collect::<Vec<Hit>>()
        },
    )
    .concat();

    let mut index: HashMap<Key, u32> = HashMap::new();
    let mut surfaces: Vec<Option<Surface>> = Vec::new();
    let mut of: Vec<RegionOf> = Vec::new();
    let q = |v: f64| (v * 1e6).round() as i64;
    let regions = hits
        .into_iter()
        .map(|hit| match hit {
            Hit::Face {
                source,
                face,
                level,
                to_local,
            } => {
                let body = &made.sources[source].body;
                let m = to_local.rot.to_cols_array();
                let mut rigid = [0i64; 12];
                for (k, v) in m.iter().chain(to_local.shift.to_array().iter()).enumerate() {
                    rigid[k] = q(*v);
                }
                let key = (Arc::as_ptr(body) as usize, face, q(level), rigid);
                *index.entry(key).or_insert_with(|| {
                    surfaces.push(face_surface(
                        body,
                        face,
                        level,
                        to_local.rot,
                        to_local.shift,
                    ));
                    of.push(RegionOf::Face {
                        body: body.clone(),
                        face,
                        level,
                    });
                    surfaces.len() as u32 - 1
                })
            }
            Hit::Plane { normal, offset } => {
                let mut k = [0i64; 12];
                k[0] = 1;
                k[1] = q(normal.x);
                k[2] = q(normal.y);
                k[3] = q(normal.z);
                k[4] = q(offset);
                primitive(&mut index, &mut surfaces, &mut of, k, || {
                    let (x, y) = normal.any_orthonormal_pair();
                    Surface::Plane(kangal_kernel::geom::Plane {
                        origin: normal * offset,
                        x,
                        y,
                    })
                })
            }
            Hit::Sphere { center, radius } => {
                let mut k = [0i64; 12];
                k[0] = 2;
                k[1] = q(center.x);
                k[2] = q(center.y);
                k[3] = q(center.z);
                k[4] = q(radius);
                primitive(&mut index, &mut surfaces, &mut of, k, || {
                    Surface::Sphere(Sphere {
                        frame: kangal_kernel::geom::Frame {
                            origin: center,
                            ..kangal_kernel::geom::Frame::WORLD
                        },
                        radius,
                    })
                })
            }
            Hit::None => NO_REGION,
        })
        .collect();
    (regions, surfaces, of)
}

fn primitive(
    index: &mut HashMap<Key, u32>,
    surfaces: &mut Vec<Option<Surface>>,
    of: &mut Vec<RegionOf>,
    k: [i64; 12],
    make: impl FnOnce() -> Surface,
) -> u32 {
    let key = (0, 0, 0, k);
    *index.entry(key).or_insert_with(|| {
        surfaces.push(Some(make()));
        of.push(RegionOf::Primitive);
        surfaces.len() as u32 - 1
    })
}

/// Face `face` of `body` moved out by `level` (along the face's outward
/// normal), placed in the world by the inverse of `p ↦ rot·p + shift`.
/// `None` where the offset has no exact surface (a free-form face is used
/// at level 0 only).
fn face_surface(body: &Body, face: usize, level: f64, rot: DMat3, shift: DVec3) -> Option<Surface> {
    let f = body.solid.faces.get(face)?;
    let s = if level.abs() <= kangal_kernel::tol::LINEAR {
        f.surface.clone()
    } else {
        match f.surface {
            Surface::Plane(_)
            | Surface::Cylinder(_)
            | Surface::Cone(_)
            | Surface::Sphere(_)
            | Surface::Torus(_) => {
                let d = if f.reversed { -level } else { level };
                kangal_kernel::shell::offset_surface(&f.surface, d).ok()?
            }
            _ => return None,
        }
    };
    let identity = rot.abs_diff_eq(DMat3::IDENTITY, 1e-12) && shift.length() <= 1e-12;
    if identity {
        return Some(s);
    }
    let inv = rot.transpose();
    let t = kangal_kernel::transform::Transform::from_parts(inv, -(inv * shift))?;
    Some(s.transformed(&t))
}

/// The names of the faces of a conversion by `me`.
fn names(me: FeatureId, sources: &[FaceSource], of: &[RegionOf]) -> Vec<FaceName> {
    // The levels of every source face, nearest the face first.
    let mut levels: HashMap<(usize, usize), Vec<f64>> = HashMap::new();
    for r in of {
        if let RegionOf::Face { body, face, level } = r {
            levels
                .entry((Arc::as_ptr(body) as usize, *face))
                .or_default()
                .push(*level);
        }
    }
    for v in levels.values_mut() {
        v.sort_by(|a, b| a.abs().total_cmp(&b.abs()).then(a.total_cmp(b)));
        v.dedup();
    }
    // Copy number 1 is the inner wall, as Shell names it: the nearest level
    // inside the face (a skin's). The others are 2, 3, ... nearest first
    // (2 the face itself where it is kept).
    let number = |levels: &[f64], level: f64| -> u32 {
        let inner = levels.iter().position(|&l| l < 0.0);
        if inner.is_some_and(|i| levels[i] == level) {
            return 1;
        }
        let k = levels
            .iter()
            .enumerate()
            .filter(|&(i, _)| Some(i) != inner)
            .position(|(_, &l)| l == level)
            .unwrap_or(0);
        k as u32 + 2
    };
    // Faces in the order of their first triangle, so piece numbers follow
    // the mesh.
    let mut order: Vec<usize> = (0..sources.len()).collect();
    let first = |s: &FaceSource| match *s {
        FaceSource::Exact { piece, .. } => piece,
        FaceSource::Facet(t) => t,
    };
    order.sort_by_key(|&i| first(&sources[i]));
    let mut out: Vec<Option<FaceName>> = vec![None; sources.len()];
    let mut taken: std::collections::HashSet<FaceName> = Default::default();
    let mut facets = 0u32;
    for i in order {
        let mut name = match sources[i] {
            FaceSource::Exact { region, .. } => match &of[region as usize] {
                RegionOf::Face { body, face, level } => {
                    let number = number(&levels[&(Arc::as_ptr(body) as usize, *face)], *level);
                    match body.faces.get(*face) {
                        Some(n) => n.copied(me, number),
                        None => FaceName::new(me, Role::Side, ElementId(region + 1), 0),
                    }
                }
                RegionOf::Primitive => FaceName::new(me, Role::Side, ElementId(region + 1), 0),
            },
            FaceSource::Facet(_) => {
                facets += 1;
                FaceName::new(me, Role::Facet, ElementId(facets), 0)
            }
        };
        while !taken.insert(name) {
            name.piece += 1;
        }
        out[i] = Some(name);
    }
    out.into_iter()
        .map(|n| n.expect("every face named"))
        .collect()
}
