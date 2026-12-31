// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP B-rep entities to kernel solids (AP203, AP214, AP242).
//!
//! | STEP | kernel |
//! |------|--------|
//! | `MANIFOLD_SOLID_BREP`, `BREP_WITH_VOIDS` | a lump (voids: more shells) |
//! | `CLOSED_SHELL`, `OPEN_SHELL`, their oriented forms, `CONNECTED_FACE_SET` | a shell |
//! | `ADVANCED_FACE` (`FACE_SURFACE`) | a face; `same_sense` false is `reversed` |
//! | `FACE_OUTER_BOUND`, `FACE_BOUND` + `EDGE_LOOP` | a loop, the outer first; a bound with orientation false runs the other way |
//! | `ORIENTED_EDGE` | a co-edge, `reversed` = not its orientation |
//! | `EDGE_CURVE` | an edge; `same_sense` false runs the curve the other way |
//! | `VERTEX_POINT` | a vertex |
//! | `PLANE`, `CYLINDRICAL_SURFACE`, `CONICAL_SURFACE`, `SPHERICAL_SURFACE`, `TOROIDAL_SURFACE` | the analytic surfaces |
//! | `LINE`, `CIRCLE`, `ELLIPSE` | the analytic curves |
//! | `SURFACE_CURVE`, `SEAM_CURVE`, `INTERSECTION_CURVE` | their 3D curve (the `PCURVE`s are not needed) |
//! | B-spline curves and surfaces, swept and offset surfaces, `TRIMMED_CURVE` | see [`super::spline`] |
//!
//! Healing, the cheap kind: vertices closer than the merge tolerance are
//! one; a vertex is moved onto the curves of its edges (the mean of its
//! projections), closing small gaps; a line edge is rebuilt through its
//! vertices; an edge that shrinks to a point is dropped from its loops; an
//! edge used twice by one face is its seam; a B-spline surface closed in a
//! direction is made periodic there; an edge off its faces is refitted onto
//! them, or keeps the gap the file leaves there ([`super::gaps`]); a solid whose shells come out
//! inside out (negative volume) is turned over. What is left must pass
//! `check_solid`, or the solid is refused.

use super::gaps::Healed;
use super::parse::{Entity, Graph, Param};
use super::spline;
use super::Units;
use crate::import::bounds::{behind, grid_cell, Budget, DEPTH};
use crate::import::taken::{Limit, Log, Taking};
use crate::import::ImportError;
use glam::DVec3;
use kangal_kernel::brep::{reversed_loop, CoEdge, Solid};
use kangal_kernel::bspline::BsplineCurve;
use kangal_kernel::curve::{Circle, Curve, Ellipse, Line};
use kangal_kernel::geom::{Frame, Plane};
use kangal_kernel::interrupt;
use kangal_kernel::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use kangal_kernel::tol;
use std::collections::{BTreeMap, HashMap};
use std::f64::consts::TAU;

/// The analytic surfaces and curves the mapping reads.
const SURFACES: &[&str] = &[
    "PLANE",
    "CYLINDRICAL_SURFACE",
    "CONICAL_SURFACE",
    "SPHERICAL_SURFACE",
    "TOROIDAL_SURFACE",
];
const CURVES: &[&str] = &["LINE", "CIRCLE", "ELLIPSE"];
/// Curves read through their 3D curve (the first attribute after the name).
const ON_SURFACE: &[&str] = &["SURFACE_CURVE", "SEAM_CURVE", "INTERSECTION_CURVE"];

/// The parameters of instance `id` as entity `name`.
pub(super) fn params<'a>(g: &'a Graph, id: u64, name: &str) -> Result<&'a [Param], ImportError> {
    g.get(id)
        .and_then(|e| e.record(name))
        .map(|r| r.params.as_slice())
        .ok_or_else(|| missing(id, name))
}

pub(super) fn missing(id: u64, name: &str) -> ImportError {
    ImportError::new("err_step_bad_entity", format!("#{id}: {name} expected"))
}

fn arg(ps: &[Param], i: usize, id: u64, name: &str) -> Result<Param, ImportError> {
    ps.get(i).cloned().ok_or_else(|| missing(id, name))
}

pub(super) fn reference(ps: &[Param], i: usize, id: u64, name: &str) -> Result<u64, ImportError> {
    arg(ps, i, id, name)?
        .as_ref_id()
        .ok_or_else(|| missing(id, name))
}

pub(super) fn number(ps: &[Param], i: usize, id: u64, name: &str) -> Result<f64, ImportError> {
    arg(ps, i, id, name)?
        .as_f64()
        .filter(|v| v.is_finite())
        .ok_or_else(|| missing(id, name))
}

fn list(ps: &[Param], i: usize, id: u64, name: &str) -> Result<Vec<Param>, ImportError> {
    Ok(arg(ps, i, id, name)?
        .as_list()
        .ok_or_else(|| missing(id, name))?
        .to_vec())
}

fn triple(ps: &[Param], id: u64, name: &str) -> Result<DVec3, ImportError> {
    let c = list(ps, 1, id, name)?;
    let n = |k: usize| match c.get(k) {
        Some(Param::Real(v)) if !v.is_finite() => Err(ImportError::new(
            "err_step_bad_geometry",
            format!("#{id}: a coordinate too large to be read"),
        )),
        given => given
            .and_then(Param::as_f64)
            .ok_or_else(|| missing(id, name)),
    };
    // A 2D point has no z (it is not in space: refused by the caller's use).
    let z = if c.len() > 2 { n(2)? } else { 0.0 };
    Ok(DVec3::new(n(0)?, n(1)?, z))
}

/// Reads the geometry of one file in millimetres.
pub struct Reader<'a> {
    pub g: &'a Graph,
    pub units: Units,
    pub how: Taking,
    /// What became of the surfaces read so far.
    pub log: Log,
}

impl<'a> Reader<'a> {
    pub fn new(g: &'a Graph, units: Units, how: Taking) -> Self {
        Reader {
            g,
            units,
            how,
            log: Log::default(),
        }
    }

    /// The distance within which points are one (mm).
    pub fn merge(&self) -> f64 {
        self.units.uncertainty.clamp(tol::LINEAR, 1e-2)
    }

    pub fn point(&self, id: u64) -> Result<DVec3, ImportError> {
        let ps = params(self.g, id, "CARTESIAN_POINT")?;
        Ok(triple(ps, id, "CARTESIAN_POINT")? * self.units.length)
    }

    pub fn direction(&self, id: u64) -> Result<DVec3, ImportError> {
        let ps = params(self.g, id, "DIRECTION")?;
        triple(ps, id, "DIRECTION")?
            .try_normalize()
            .ok_or_else(|| missing(id, "DIRECTION"))
    }

    /// `AXIS2_PLACEMENT_3D(name, location, axis, ref_direction)`; a missing
    /// axis is +Z, a missing reference direction is +X (or any direction
    /// across the axis).
    pub fn placement(&self, id: u64) -> Result<Frame, ImportError> {
        const N: &str = "AXIS2_PLACEMENT_3D";
        let ps = params(self.g, id, N)?;
        let origin = self.point(reference(ps, 1, id, N)?)?;
        let axis = match ps.get(2).and_then(Param::as_ref_id) {
            Some(d) => self.direction(d)?,
            None => DVec3::Z,
        };
        let x = match ps.get(3).and_then(Param::as_ref_id) {
            Some(d) => self.direction(d)?,
            None => DVec3::X,
        };
        Frame::new(origin, axis, x)
            .or_else(|| Frame::new(origin, axis, axis.any_orthogonal_vector()))
            .ok_or_else(|| missing(id, N))
    }

    fn length(&self, ps: &[Param], i: usize, id: u64, name: &str) -> Result<f64, ImportError> {
        Ok(number(ps, i, id, name)? * self.units.length)
    }

    pub fn surface(&self, id: u64) -> Result<Surface, ImportError> {
        self.surface_near(id, &[])
    }

    /// The surface `id`; `hint` holds points of the face on it, which
    /// bound the surfaces made by sweeping a line.
    pub fn surface_near(&self, id: u64, hint: &[DVec3]) -> Result<Surface, ImportError> {
        let e = self.g.get(id).ok_or_else(|| missing(id, "surface"))?;
        let name = e.records[0].name.as_str();
        let ps = e.records[0].params.as_slice();
        let frame = || self.placement(reference(ps, 1, id, name)?);
        let surface = match name {
            _ if spline::is_bspline_surface(e) => self.bspline_surface(id, e)?,
            "SURFACE_OF_LINEAR_EXTRUSION" => self.extrusion(id, ps, hint)?,
            "SURFACE_OF_REVOLUTION" => self.revolution(id, ps, hint)?,
            "OFFSET_SURFACE" => self.offset(id, ps, hint)?,
            "PLANE" => {
                let f = frame()?;
                Surface::Plane(Plane {
                    origin: f.origin,
                    x: f.x,
                    y: f.y,
                })
            }
            "CYLINDRICAL_SURFACE" => Surface::Cylinder(Cylinder {
                frame: frame()?,
                radius: self.length(ps, 2, id, name)?,
            }),
            "CONICAL_SURFACE" => Surface::Cone(Cone {
                frame: frame()?,
                radius: self.length(ps, 2, id, name)?,
                half_angle: number(ps, 3, id, name)? * self.units.angle,
            }),
            "SPHERICAL_SURFACE" => Surface::Sphere(Sphere {
                frame: frame()?,
                radius: self.length(ps, 2, id, name)?,
            }),
            "TOROIDAL_SURFACE" => Surface::Torus(Torus {
                frame: frame()?,
                major: self.length(ps, 2, id, name)?,
                minor: self.length(ps, 3, id, name)?,
            }),
            _ => return Err(unmapped(&[(e.type_name(), 1)])),
        };
        surface
            .validate()
            .map_err(|why| ImportError::new("err_step_bad_geometry", format!("#{id}: {why}")))?;
        Ok(surface)
    }

    pub fn curve(&self, id: u64) -> Result<Curve, ImportError> {
        let e = self.g.get(id).ok_or_else(|| missing(id, "curve"))?;
        let name = e.records[0].name.as_str();
        let ps = e.records[0].params.as_slice();
        Ok(match name {
            _ if spline::is_bspline_curve(e) => self.bspline_curve(id, e)?,
            // The basis curve: the edge's vertices bound it.
            "TRIMMED_CURVE" => {
                let c = self.curve(reference(ps, 1, id, name)?)?;
                if ps.get(4).and_then(Param::as_bool) == Some(false) {
                    flipped(c)
                } else {
                    c
                }
            }
            "LINE" => {
                let origin = self.point(reference(ps, 1, id, name)?)?;
                let v = reference(ps, 2, id, name)?;
                let vp = params(self.g, v, "VECTOR")?;
                let dir = self.direction(reference(vp, 1, v, "VECTOR")?)?;
                Curve::Line(Line { origin, dir })
            }
            "CIRCLE" => {
                let f = self.placement(reference(ps, 1, id, name)?)?;
                Curve::Circle(Circle {
                    center: f.origin,
                    x: f.x,
                    y: f.y,
                    radius: self.length(ps, 2, id, name)?,
                })
            }
            "ELLIPSE" => {
                let f = self.placement(reference(ps, 1, id, name)?)?;
                Curve::Ellipse(Ellipse {
                    center: f.origin,
                    x: f.x,
                    y: f.y,
                    a: self.length(ps, 2, id, name)?,
                    b: self.length(ps, 3, id, name)?,
                })
            }
            // The 3D curve; the curves on the surfaces are not needed.
            _ if ON_SURFACE.contains(&name) => self.curve(reference(ps, 1, id, name)?)?,
            _ => return Err(unmapped(&[(e.type_name(), 1)])),
        })
    }
}

/// The refusal of entities the kernel cannot hold yet, with their counts.
pub fn unmapped(found: &[(String, usize)]) -> ImportError {
    let detail = found
        .iter()
        .map(|(n, c)| format!("{n} ({c})"))
        .collect::<Vec<_>>()
        .join(", ");
    ImportError::new("err_step_unmapped", detail)
}

/// The curve run the other way: `t ↦ −t` for circles and ellipses (their
/// `y` turned over), the direction turned for lines, a B-spline reversed.
fn flipped(c: Curve) -> Curve {
    match c {
        Curve::Line(l) => Curve::Line(Line {
            origin: l.origin,
            dir: -l.dir,
        }),
        Curve::Circle(c) => Curve::Circle(Circle { y: -c.y, ..c }),
        Curve::Ellipse(e) => Curve::Ellipse(Ellipse { y: -e.y, ..e }),
        Curve::Bspline(b) => Curve::Bspline(std::sync::Arc::new(b.reversed())),
        other => other,
    }
}

/// The first entity below surface `id` the mapping does not read.
fn surface_unmapped(g: &Graph, id: u64, depth: usize) -> Option<(u64, &Entity)> {
    let e = g.get(id)?;
    if spline::is_bspline_surface(e) {
        return None;
    }
    let r = &e.records[0];
    let below = |k: usize| r.params.get(k).and_then(Param::as_ref_id);
    match r.name.as_str() {
        _ if e.records.len() > 1 => Some((id, e)),
        n if SURFACES.contains(&n) => None,
        _ if depth > 8 => Some((id, e)),
        "SURFACE_OF_LINEAR_EXTRUSION" | "SURFACE_OF_REVOLUTION" => {
            below(1).and_then(|c| curve_unmapped(g, c, depth + 1))
        }
        "OFFSET_SURFACE" => below(1).and_then(|s| surface_unmapped(g, s, depth + 1)),
        _ => Some((id, e)),
    }
}

/// The first entity below curve `id` the mapping does not read.
fn curve_unmapped(g: &Graph, id: u64, depth: usize) -> Option<(u64, &Entity)> {
    let e = g.get(id)?;
    if spline::is_bspline_curve(e) {
        return None;
    }
    let r = &e.records[0];
    match r.name.as_str() {
        _ if e.records.len() > 1 => Some((id, e)),
        n if CURVES.contains(&n) => None,
        _ if depth > 8 => Some((id, e)),
        n if ON_SURFACE.contains(&n) || n == "TRIMMED_CURVE" => r
            .params
            .get(1)
            .and_then(Param::as_ref_id)
            .and_then(|c| curve_unmapped(g, c, depth + 1)),
        _ => Some((id, e)),
    }
}

/// Counts the surfaces and curves below `shells` that the mapping does not
/// read, by entity name: the whole list is refused at once.
fn scan_unmapped(g: &Graph, faces: &[u64]) -> Vec<(String, usize)> {
    let mut seen: BTreeMap<String, std::collections::BTreeSet<u64>> = BTreeMap::new();
    let mut note = |e: &Entity, id: u64| {
        seen.entry(e.type_name()).or_default().insert(id);
    };
    for &f in faces {
        let Some(face) = g.get(f) else { continue };
        let Some(r) = face.records.first() else {
            continue;
        };
        if !matches!(r.name.as_str(), "ADVANCED_FACE" | "FACE_SURFACE") {
            note(face, f);
            continue;
        }
        if let Some(s) = r.params.get(2).and_then(Param::as_ref_id) {
            if let Some((id, e)) = surface_unmapped(g, s, 0) {
                note(e, id);
            }
        }
        for b in r.params.get(1).and_then(Param::as_list).unwrap_or(&[]) {
            let Some(loop_id) = b
                .as_ref_id()
                .and_then(|b| g.get(b)?.records.first()?.params.get(1)?.as_ref_id())
            else {
                continue;
            };
            let Some(lp) = g.get(loop_id) else { continue };
            if lp.is("VERTEX_LOOP") {
                continue;
            }
            if !lp.is("EDGE_LOOP") {
                note(lp, loop_id);
                continue;
            }
            for oe in lp.records[0]
                .params
                .get(1)
                .and_then(Param::as_list)
                .unwrap_or(&[])
            {
                let Some(ec) = oe.as_ref_id().and_then(|oe| {
                    g.get(oe)?
                        .record("ORIENTED_EDGE")?
                        .params
                        .get(3)?
                        .as_ref_id()
                }) else {
                    continue;
                };
                let Some(c) = g
                    .get(ec)
                    .and_then(|e| e.record("EDGE_CURVE"))
                    .and_then(|r| r.params.get(3))
                    .and_then(Param::as_ref_id)
                else {
                    continue;
                };
                if let Some((id, e)) = curve_unmapped(g, c, 0) {
                    note(e, id);
                }
            }
        }
    }
    seen.into_iter().map(|(n, ids)| (n, ids.len())).collect()
}

/// An edge as read, before the vertices are healed.
pub(crate) struct RawEdge {
    pub(crate) curve: Curve,
    pub(crate) start: usize,
    pub(crate) end: usize,
}

/// Builds the solids of the `MANIFOLD_SOLID_BREP`s (and `BREP_WITH_VOIDS`)
/// `breps`.
pub struct Builder<'a> {
    r: Reader<'a>,
    solid: Solid,
    /// Merge tolerance (mm).
    merge: f64,
    vertex_of: HashMap<u64, usize>,
    edge_of: HashMap<u64, Option<usize>>,
    raw: Vec<RawEdge>,
    /// The vertices by cell of the merge grid.
    grid: HashMap<(i64, i64, i64), Vec<usize>>,
    /// The STEP id of each face of `solid`, by index (for its colour).
    step_faces: Vec<u64>,
    /// The faces, bounds and edges it may still take.
    budget: Budget,
}

impl<'a> Builder<'a> {
    pub fn new(g: &'a Graph, units: Units, how: Taking) -> Self {
        let r = Reader::new(g, units, how);
        Builder {
            solid: Solid::default(),
            merge: r.merge(),
            r,
            vertex_of: HashMap::new(),
            edge_of: HashMap::new(),
            raw: Vec::new(),
            grid: HashMap::new(),
            step_faces: Vec::new(),
            budget: Budget::of(g.entities.len()),
        }
    }

    fn cell(&self, p: DVec3) -> (i64, i64, i64) {
        grid_cell(p, 2.0 * self.merge)
    }

    /// Entity `id` is used `times` more.
    fn spend(&self, id: u64, times: usize) -> Result<(), ImportError> {
        self.budget.spend(times).then_some(()).ok_or_else(|| {
            let why = "its faces and edges are used far more often than a solid can";
            ImportError::new("err_step_bad_entity", format!("#{id}: {why}"))
        })
    }

    /// The vertex at `p`: one already there within the merge tolerance, or
    /// a new one.
    fn vertex_at(&mut self, p: DVec3) -> usize {
        let (cx, cy, cz) = self.cell(p);
        for dx in -1..=1 {
            for dy in -1..=1 {
                for dz in -1..=1 {
                    if let Some(vs) = self.grid.get(&(cx + dx, cy + dy, cz + dz)) {
                        for &v in vs {
                            if self.solid.vertices[v].distance(p) <= self.merge {
                                return v;
                            }
                        }
                    }
                }
            }
        }
        let v = self.solid.add_vertex(p);
        self.grid.entry((cx, cy, cz)).or_default().push(v);
        v
    }

    fn vertex(&mut self, id: u64) -> Result<usize, ImportError> {
        let g = self.r.g;
        if let Some(&v) = self.vertex_of.get(&id) {
            return Ok(v);
        }
        let ps = params(g, id, "VERTEX_POINT")?;
        let p = self.r.point(reference(ps, 1, id, "VERTEX_POINT")?)?;
        let v = self.vertex_at(p);
        self.vertex_of.insert(id, v);
        Ok(v)
    }

    /// The raw edge of `EDGE_CURVE` `id` (`None`: it shrinks to a point).
    fn edge(&mut self, id: u64) -> Result<Option<usize>, ImportError> {
        let g = self.r.g;
        if let Some(&e) = self.edge_of.get(&id) {
            return Ok(e);
        }
        const N: &str = "EDGE_CURVE";
        let ps = params(g, id, N)?.to_vec();
        let start = self.vertex(reference(&ps, 1, id, N)?)?;
        let end = self.vertex(reference(&ps, 2, id, N)?)?;
        let mut curve = self.r.curve(reference(&ps, 3, id, N)?)?;
        if arg(&ps, 4, id, N)?.as_bool() == Some(false) {
            curve = flipped(curve);
        }
        let e = if start == end && matches!(curve, Curve::Line(_)) {
            None
        } else {
            self.raw.push(RawEdge { curve, start, end });
            Some(self.raw.len() - 1)
        };
        self.edge_of.insert(id, e);
        Ok(e)
    }

    /// One loop of a face: its co-edges over raw edges.
    fn bound(&mut self, id: u64) -> Result<(bool, Vec<CoEdge>), ImportError> {
        let g = self.r.g;
        let e = g.get(id).ok_or_else(|| missing(id, "FACE_BOUND"))?;
        let outer = e.is("FACE_OUTER_BOUND");
        let r = e
            .record("FACE_OUTER_BOUND")
            .or_else(|| e.record("FACE_BOUND"))
            .ok_or_else(|| missing(id, "FACE_BOUND"))?;
        let ps = r.params.clone();
        let loop_id = reference(&ps, 1, id, "FACE_BOUND")?;
        let forward = arg(&ps, 2, id, "FACE_BOUND")?.as_bool() != Some(false);
        let lp = self
            .r
            .g
            .get(loop_id)
            .ok_or_else(|| missing(loop_id, "EDGE_LOOP"))?;
        // A loop of one vertex (a cone apex, a sphere pole) adds nothing:
        // the kernel's poles are vertices of the other loops.
        if lp.is("VERTEX_LOOP") {
            return Ok((outer, Vec::new()));
        }
        let edges = list(params(g, loop_id, "EDGE_LOOP")?, 1, loop_id, "EDGE_LOOP")?;
        self.spend(id, 1 + edges.len())?;
        let mut coedges = Vec::new();
        for oe in edges {
            let oe = oe
                .as_ref_id()
                .ok_or_else(|| missing(loop_id, "ORIENTED_EDGE"))?;
            let ops = params(g, oe, "ORIENTED_EDGE")?.to_vec();
            let ec = reference(&ops, 3, oe, "ORIENTED_EDGE")?;
            let along = arg(&ops, 4, oe, "ORIENTED_EDGE")?.as_bool() != Some(false);
            if let Some(edge) = self.edge(ec)? {
                coedges.push(CoEdge {
                    edge,
                    reversed: !along,
                });
            }
        }
        if !forward {
            coedges = reversed_loop(&coedges);
        }
        Ok((outer, coedges))
    }

    /// The face `ADVANCED_FACE(name, bounds, surface, same_sense)`.
    fn face(&mut self, id: u64) -> Result<usize, ImportError> {
        let g = self.r.g;
        let e = g.get(id).ok_or_else(|| missing(id, "ADVANCED_FACE"))?;
        let r = e
            .record("ADVANCED_FACE")
            .or_else(|| e.record("FACE_SURFACE"))
            .ok_or_else(|| missing(id, "ADVANCED_FACE"))?;
        let ps = r.params.clone();
        self.spend(id, 1)?;
        let same_sense = arg(&ps, 3, id, "ADVANCED_FACE")?.as_bool() != Some(false);
        let mut loops: Vec<(bool, Vec<CoEdge>)> = Vec::new();
        for b in list(&ps, 1, id, "ADVANCED_FACE")? {
            let b = b.as_ref_id().ok_or_else(|| missing(id, "FACE_BOUND"))?;
            let l = self.bound(b)?;
            if !l.1.is_empty() {
                loops.push(l);
            }
        }
        let hint: Vec<DVec3> = loops
            .iter()
            .flat_map(|l| l.1.iter())
            .flat_map(|ce| [self.raw[ce.edge].start, self.raw[ce.edge].end])
            .map(|v| self.solid.vertices[v])
            .collect();
        let surface = self
            .r
            .surface_near(reference(&ps, 2, id, "ADVANCED_FACE")?, &hint)?;
        // The outer bound first: the one marked so, else (a plane) the
        // largest, else the first.
        if let Some(k) = loops.iter().position(|l| l.0) {
            loops.swap(0, k);
        } else if matches!(surface, Surface::Plane(_)) && loops.len() > 1 {
            let size = |l: &Vec<CoEdge>| {
                let pts: Vec<DVec3> = l
                    .iter()
                    .map(|ce| self.solid.vertices[self.raw[ce.edge].start])
                    .collect();
                let lo = pts.iter().fold(DVec3::INFINITY, |a, p| a.min(*p));
                let hi = pts.iter().fold(DVec3::NEG_INFINITY, |a, p| a.max(*p));
                (hi - lo).length()
            };
            let k = (0..loops.len())
                .max_by(|&a, &b| size(&loops[a].1).total_cmp(&size(&loops[b].1)))
                .unwrap_or(0);
            loops.swap(0, k);
        }
        self.step_faces.push(id);
        Ok(self.solid.add_face(
            surface,
            !same_sense,
            loops.into_iter().map(|l| l.1).collect(),
        ))
    }

    /// The faces of a shell and whether they face as the shell does; oriented
    /// shells lead to the shell they turn.
    pub(super) fn shell_faces(&self, mut id: u64) -> Result<(Vec<u64>, bool), ImportError> {
        let g = self.r.g;
        let shell = |id: u64| g.get(id).ok_or_else(|| missing(id, "CLOSED_SHELL"));
        let mut e = shell(id)?;
        let mut faces_as_it = true;
        for deep in 0.. {
            let turned = |e: &'a Entity| {
                e.record("ORIENTED_CLOSED_SHELL")
                    .or_else(|| e.record("ORIENTED_OPEN_SHELL"))
            };
            let Some(r) = turned(e) else {
                break;
            };
            if deep == DEPTH {
                let why = format!("#{id}: shells that point to each other");
                return Err(ImportError::new("err_step_bad_entity", why));
            }
            faces_as_it ^= r.params.get(3).and_then(Param::as_bool) == Some(false);
            let inner = r.params.get(2).and_then(Param::as_ref_id);
            id = inner.ok_or_else(|| missing(id, "CLOSED_SHELL"))?;
            e = shell(id)?;
        }
        // Written in several records, the faces stand in that of the set.
        let r = ["CONNECTED_FACE_SET", "CLOSED_SHELL", "OPEN_SHELL"]
            .iter()
            .find_map(|n| e.record(n))
            .ok_or_else(|| unmapped(&[(e.type_name(), 1)]))?;
        let faces = r
            .params
            .iter()
            .find_map(Param::as_list)
            .ok_or_else(|| missing(id, "CLOSED_SHELL"))?
            .iter()
            .filter_map(Param::as_ref_id)
            .collect();
        Ok((faces, faces_as_it))
    }

    /// Adds the solid `MANIFOLD_SOLID_BREP` or `BREP_WITH_VOIDS` `id`.
    pub fn add_brep(&mut self, id: u64, tell: &dyn Fn(usize, usize)) -> Result<(), ImportError> {
        let g = self.r.g;
        let e = g
            .get(id)
            .ok_or_else(|| missing(id, "MANIFOLD_SOLID_BREP"))?;
        let r = e
            .record("BREP_WITH_VOIDS")
            .or_else(|| e.record("MANIFOLD_SOLID_BREP"))
            .ok_or_else(|| missing(id, "MANIFOLD_SOLID_BREP"))?;
        let ps = r.params.clone();
        let mut shells = vec![self.shell_faces(reference(&ps, 1, id, "MANIFOLD_SOLID_BREP")?)?];
        if let Some(voids) = ps.get(2).and_then(Param::as_list) {
            for v in voids.iter().filter_map(Param::as_ref_id) {
                shells.push(self.shell_faces(v)?);
            }
        }
        let all: Vec<u64> = shells.iter().flat_map(|s| s.0.iter().copied()).collect();
        let found = scan_unmapped(g, &all);
        if !found.is_empty() {
            return Err(unmapped(&found));
        }
        let mut lump = None;
        for (k, (faces, along)) in shells.into_iter().enumerate() {
            let mut ids = Vec::with_capacity(faces.len());
            for f in faces {
                interrupt::stopped();
                tell(self.solid.faces.len(), all.len());
                let face = self.face(f)?;
                // A void read against its orientation: its faces turn over
                // (they face into the void, out of the material).
                if !along {
                    self.solid.faces[face].invert();
                }
                ids.push(face);
            }
            if k == 0 {
                lump = Some(self.solid.add_lump(ids));
            } else if let Some(l) = lump {
                self.solid.add_void(l, ids);
            }
        }
        Ok(())
    }

    /// Adds the faces of `shells`, with no lump: a sheet.
    pub(super) fn add_shells(&mut self, shells: &[u64]) -> Result<(), ImportError> {
        for &shell in shells {
            let (faces, along) = self.shell_faces(shell)?;
            self.add_faces(&faces, along)?;
        }
        Ok(())
    }

    /// Adds `faces`, turned over unless they face `along`.
    pub(super) fn add_faces(&mut self, faces: &[u64], along: bool) -> Result<(), ImportError> {
        let found = scan_unmapped(self.r.g, faces);
        if !found.is_empty() {
            return Err(unmapped(&found));
        }
        for &f in faces {
            interrupt::stopped();
            let face = self.face(f)?;
            if !along {
                self.solid.faces[face].invert();
            }
        }
        Ok(())
    }

    /// Adds edge `id` on its own.
    pub(super) fn add_edge(&mut self, id: u64) -> Result<(), ImportError> {
        self.edge(id).map(|_| ())
    }

    /// Adds a curve over `range`; its ends meet those of the others within the
    /// merge distance. One shorter than that is no curve.
    pub(super) fn add_curve(&mut self, curve: Curve, [t0, t1]: [f64; 2]) {
        let whole = (curve.period()).is_some_and(|p| (t1 - t0 - p).abs() <= tol::PARAM);
        let [a, mid, b] = [t0, 0.5 * (t0 + t1), t1].map(|t| curve.eval(t));
        if a.distance(b) <= self.merge && a.distance(mid) <= self.merge {
            return;
        }
        let start = self.vertex_at(a);
        let end = if whole { start } else { self.vertex_at(b) };
        self.raw.push(RawEdge { curve, start, end });
    }

    /// Heals the edges of the curves added: the wire, or nothing when all of
    /// them were too short.
    pub(super) fn finish_wire(self) -> Result<Option<(Solid, Healed)>, ImportError> {
        if self.raw.is_empty() {
            return Ok(None);
        }
        let limit = Limit::of(self.r.units.stated);
        let (mut wire, healed) = heal_edges(self.solid, self.raw, self.merge, limit.mm)?;
        without_lone_vertices(&mut wire);
        Ok(Some((checked(wire)?, healed)))
    }

    /// Heals the edges of the faces added and turns those that look to the
    /// other side than their neighbours: the sheet, checked.
    pub(super) fn finish_sheet(self) -> Result<Sheet, ImportError> {
        let limit = Limit::of(self.r.units.stated);
        let (mut sheet, mut healed) = heal_edges(self.solid, self.raw, self.merge, limit.mm)?;
        healed.surfaces = self.r.log.get();
        kangal_kernel::body::assign_shells(&mut sheet);
        let turned = kangal_kernel::body::orient_sheet(&mut sheet)
            .map_err(|e| ImportError::new("err_step_bad_solid", e.to_string()))?;
        Ok(Sheet {
            sheet: checked(sheet)?,
            entities: self.step_faces,
            healed,
            turned: turned.len(),
        })
    }

    /// Heals the vertices and makes the edges; the finished solid, checked,
    /// and what was done to its edges.
    pub fn finish(self) -> Result<(Solid, Healed), ImportError> {
        let limit = Limit::of(self.r.units.stated);
        let (solid, mut healed) = heal_edges(self.solid, self.raw, self.merge, limit.mm)?;
        healed.surfaces = self.r.log.get();
        let solid = checked(solid).map_err(|mut e| {
            let more = self.r.log.why_open().into_iter().chain([limit.said()]);
            more.for_each(|why| e.detail = format!("{}; {why}", e.detail));
            e
        })?;
        Ok((solid, healed))
    }
}

/// A skin as read: with the entity of every face, and how many faces were
/// turned to agree with their neighbours.
pub(super) struct Sheet {
    pub sheet: Solid,
    pub entities: Vec<u64>,
    pub healed: Healed,
    pub turned: usize,
}

/// Takes out the vertices no edge ends at (those of an edge of no length).
fn without_lone_vertices(wire: &mut Solid) {
    let mut place = vec![usize::MAX; wire.vertices.len()];
    let mut kept = Vec::new();
    for e in &mut wire.edges {
        for v in [&mut e.start, &mut e.end] {
            if place[*v] == usize::MAX {
                place[*v] = kept.len();
                kept.push(wire.vertices[*v]);
            }
            *v = place[*v];
        }
    }
    wire.vertices = kept;
}

/// The edges of `raw` made in `solid` (whose faces use them by index), the
/// vertices healed onto them first, B-spline edges refitted onto their faces
/// and seams marked: the healing every reader shares (STEP, IGES). An edge
/// keeps a gap of at most `widest` mm.
pub(crate) fn heal_edges(
    mut solid: Solid,
    raw: Vec<RawEdge>,
    merge: f64,
    widest: f64,
) -> Result<(Solid, Healed), ImportError> {
    // Each vertex onto the curves of its edges: the mean of its
    // projections (lines are rebuilt through their vertices below).
    let mut sum = vec![(DVec3::ZERO, 0usize); solid.vertices.len()];
    for e in &raw {
        if matches!(e.curve, Curve::Line(_)) {
            continue;
        }
        for v in [e.start, e.end] {
            let p = solid.vertices[v];
            let (_, q) = e.curve.closest(p);
            if q.distance(p) <= 10.0 * merge {
                sum[v].0 += q;
                sum[v].1 += 1;
            }
        }
    }
    for (v, (s, n)) in sum.into_iter().enumerate() {
        if n > 0 {
            solid.vertices[v] = s / n as f64;
        }
    }
    let no_length = || {
        let why = "an edge has no length along its curve".to_owned();
        ImportError::new("err_step_bad_geometry", why)
    };
    for e in raw {
        let (a, b) = (solid.vertices[e.start], solid.vertices[e.end]);
        let (curve, t0, t1) = match e.curve {
            Curve::Line(_) => (Curve::Line(Line::through(a, b)), 0.0, a.distance(b)),
            // A B-spline edge: from its start to its end along it; a
            // closed one whole. A clamped curve closed by its ends
            // starts and ends at its seam.
            Curve::Bspline(ref s) => {
                let [d0, d1] = s.domain();
                let period = d1 - d0;
                let c = e.curve.clone();
                if s.is_periodic() {
                    let t0 = c.project(a);
                    let t1 = if e.start == e.end {
                        t0 + period
                    } else {
                        c.project(b)
                    };
                    let t1 = behind(t1, t0 + tol::PARAM, period).ok_or_else(no_length)?;
                    (c, t0, t1)
                } else if e.start == e.end {
                    // A closed edge on a clamped curve (STEP has no
                    // periodic curves): the kernel keeps closed edges on
                    // periodic curves, so the curve is fitted again closed,
                    // well within the tolerance.
                    let f = |t: f64| s.eval(t);
                    match BsplineCurve::approximate(f, d0, d1, true, 3, 0.1 * tol::LINEAR) {
                        Ok(fit) => {
                            let [n0, n1] = fit.curve.domain();
                            (Curve::Bspline(std::sync::Arc::new(fit.curve)), n0, n1)
                        }
                        Err(_) => (c, d0, d1),
                    }
                } else {
                    let closed = c.eval(d0).distance(c.eval(d1)) <= merge;
                    let seam = |p: DVec3| closed && p.distance(c.eval(d0)) <= 10.0 * merge;
                    let t0 = if seam(a) { d0 } else { c.project_in(a, d0, d1) };
                    let t1 = if seam(b) { d1 } else { c.project_in(b, d0, d1) };
                    if t1 <= t0 + tol::PARAM {
                        return Err(ImportError::new(
                            "err_step_bad_geometry",
                            format!("an edge runs backwards along its B-spline ({t0} to {t1})"),
                        ));
                    }
                    (c, t0, t1)
                }
            }
            c => {
                let t0 = c.project(a);
                let t1 = if e.start == e.end {
                    t0 + TAU
                } else {
                    c.project(b)
                };
                let t1 = behind(t1, t0 + tol::PARAM, TAU).ok_or_else(no_length)?;
                (c, t0, t1)
            }
        };
        solid.add_edge(curve, [t0, t1], e.start, e.end, false);
    }
    let healed = super::gaps::meet(&mut solid, widest);
    // An edge used twice by one face is its seam.
    for f in 0..solid.faces.len() {
        let mut count: HashMap<usize, usize> = HashMap::new();
        for ce in solid.faces[f].loops.iter().flatten() {
            *count.entry(ce.edge).or_default() += 1;
        }
        for (e, n) in count {
            if n == 2 {
                solid.edges[e].seam = true;
            }
        }
    }
    Ok((solid, healed))
}

/// The finished body, checked as what it is: a solid turned over when it
/// comes out inside out, then `check_solid`; a sheet `check_sheet`; a wire
/// `check_wire`.
pub(crate) fn checked(mut solid: Solid) -> Result<Solid, ImportError> {
    use kangal_kernel::brep::BodyKind;
    if let Some(why) = super::super::bounds::too_large(&solid.vertices) {
        return Err(why);
    }
    let result = match solid.kind() {
        Some(BodyKind::Solid) => {
            // Inside out: turned over.
            if kangal_kernel::measure::solid_properties(&solid).is_some_and(|p| p.volume < 0.0) {
                solid.invert_faces();
            }
            kangal_kernel::check::check_solid(&solid)
        }
        Some(BodyKind::Sheet) => kangal_kernel::check::check_sheet(&solid),
        _ => kangal_kernel::check::check_wire(&solid),
    };
    if let Err(defects) = result {
        return Err(ImportError::new(
            "err_step_bad_solid",
            kangal_kernel::check::said(&defects),
        ));
    }
    Ok(solid)
}

/// The solid of brep `id`, what was done to its edges and the STEP id of each
/// of its faces (by index). `tell` hears of every face: how many are read, of
/// how many.
pub fn solid(
    g: &Graph,
    units: Units,
    id: u64,
    how: Taking,
    tell: &dyn Fn(usize, usize),
) -> Result<(Solid, Healed, Vec<u64>), ImportError> {
    let mut b = Builder::new(g, units, how);
    b.add_brep(id, tell)?;
    let faces = std::mem::take(&mut b.step_faces);
    let (solid, healed) = b.finish()?;
    Ok((solid, healed, faces))
}
