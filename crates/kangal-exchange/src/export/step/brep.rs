// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies to STEP B-rep entities (docs/design/step-export.md).
//!
//! | kernel | STEP |
//! |--------|------|
//! | a lump of a solid | `MANIFOLD_SOLID_BREP` of a `CLOSED_SHELL`; with voids `BREP_WITH_VOIDS`, each void an `ORIENTED_CLOSED_SHELL` (`.F.`) of its faces turned over |
//! | the shells of a sheet | `SHELL_BASED_SURFACE_MODEL` of `OPEN_SHELL`s (a closed one `CLOSED_SHELL`) |
//! | the edges and points of a wire or point body | `GEOMETRIC_CURVE_SET` of bounded curves (`TRIMMED_CURVE` of a line, circle or ellipse; a B-spline cut to the edge) and `CARTESIAN_POINT`s |
//! | a face | `ADVANCED_FACE`: `same_sense` false for a reversed face; the first loop `FACE_OUTER_BOUND`, the others `FACE_BOUND`, each an `EDGE_LOOP` of `ORIENTED_EDGE`s (orientation false: the co-edge runs against its edge) |
//! | an edge | `EDGE_CURVE` between two `VERTEX_POINT`s, `same_sense` true: the curve runs from the start vertex to the end vertex |
//! | `Plane`, `Cylinder`, `Sphere`, `Torus` | `PLANE`, `CYLINDRICAL_SURFACE`, `SPHERICAL_SURFACE`, `TOROIDAL_SURFACE` on the same frame (the same parametrisation and normal) |
//! | `Cone` | `CONICAL_SURFACE`; a cone narrowing along its axis is written about the opposite axis with a positive semi-angle (the same normal) |
//! | `Extrusion` (a planar spline padded) | `SURFACE_OF_LINEAR_EXTRUSION` of the spline in space |
//! | `Bspline`, `Sweep` | `B_SPLINE_SURFACE_WITH_KNOTS` (rational: the complex instance with `RATIONAL_B_SPLINE_SURFACE`); a periodic direction written clamped, which is the same surface |
//! | `Line`, `Circle`, `Ellipse` | `LINE`, `CIRCLE`, `ELLIPSE` |
//! | `Bspline` curve, a planar `Spline` | `B_SPLINE_CURVE_WITH_KNOTS` cut exactly to the edge (rational: with `RATIONAL_B_SPLINE_CURVE`) |
//! | `Intersection` (a marched curve) | a cubic B-spline fitted within the tolerance |
//! | a mesh body | a faceted B-rep: one `ADVANCED_FACE` on a `PLANE` per triangle, the triangles' sides `LINE` edges; closed and manifold, a solid, else a sheet |
//!
//! Every surface keeps the kernel's parametrisation, so `same_sense` is
//! simply the face's orientation and our reader gives back the same faces.

use super::text::{real, refs, Writer};
use super::Body;
use glam::DVec3;
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;
use std::collections::HashMap;

/// What a body became: its top items, and its faces by index (for their
/// colours).
#[derive(Clone, Debug, Default)]
pub struct Made {
    /// `MANIFOLD_SOLID_BREP` / `BREP_WITH_VOIDS`.
    pub solids: Vec<u64>,
    /// `SHELL_BASED_SURFACE_MODEL`.
    pub sheets: Vec<u64>,
    /// `GEOMETRIC_CURVE_SET`.
    pub wires: Vec<u64>,
    /// The `ADVANCED_FACE` of each face of the body's solid.
    pub faces: Vec<u64>,
}

/// Writes body `b`; `tol` bounds the fitted curves.
pub fn body(w: &mut Writer, b: &Body, tol: f64) -> Result<Made, String> {
    if let Some(mesh) = &b.mesh {
        return faceted(w, &b.name, mesh);
    }
    let mut t = Topo {
        w,
        s: &b.solid,
        tol: tol.max(kangal_kernel::tol::LINEAR),
        vertices: vec![None; b.solid.vertices.len()],
        edges: vec![None; b.solid.edges.len()],
    };
    let mut made = Made {
        faces: vec![0; b.solid.faces.len()],
        ..Made::default()
    };
    match b.solid.kind() {
        Some(BodyKind::Solid) => {
            for lump in &b.solid.lumps {
                let Some((&outer, voids)) = lump.shells.split_first() else {
                    continue;
                };
                let shell = t.shell(outer, false, true, &mut made.faces)?;
                let id = if voids.is_empty() {
                    t.w.add(format!(
                        "MANIFOLD_SOLID_BREP({},#{shell})",
                        super::text::string(&b.name)
                    ))
                } else {
                    let mut vs = Vec::new();
                    for &v in voids {
                        let inner = t.shell(v, true, true, &mut made.faces)?;
                        vs.push(t.w.add(format!("ORIENTED_CLOSED_SHELL('',*,#{inner},.F.)")));
                    }
                    t.w.add(format!(
                        "BREP_WITH_VOIDS({},#{shell},{})",
                        super::text::string(&b.name),
                        refs(&vs)
                    ))
                };
                made.solids.push(id);
            }
        }
        Some(BodyKind::Sheet) => {
            let mut shells = Vec::new();
            if b.solid.shells.is_empty() {
                let faces: Vec<usize> = (0..b.solid.faces.len()).collect();
                shells.push(t.faces_shell(&faces, &mut made.faces)?);
            } else {
                for sh in 0..b.solid.shells.len() {
                    let closed = t.is_closed(&b.solid.shells[sh].faces);
                    shells.push(t.shell(sh, false, closed, &mut made.faces)?);
                }
            }
            made.sheets.push(t.w.add(format!(
                "SHELL_BASED_SURFACE_MODEL({},{})",
                super::text::string(&b.name),
                refs(&shells)
            )));
        }
        Some(BodyKind::Wire | BodyKind::Point) => {
            let mut items = Vec::new();
            let mut used = vec![false; b.solid.vertices.len()];
            for e in &b.solid.edges {
                used[e.start] = true;
                used[e.end] = true;
                items.push(t.bounded(&e.curve, e.t0, e.t1)?);
            }
            for (v, p) in b.solid.vertices.iter().enumerate() {
                if !used[v] {
                    items.push(t.w.point(*p));
                }
            }
            made.wires.push(t.w.add(format!(
                "GEOMETRIC_CURVE_SET({},{})",
                super::text::string(&b.name),
                refs(&items)
            )));
        }
        None => {}
    }
    Ok(made)
}

struct Topo<'a> {
    w: &'a mut Writer,
    s: &'a Solid,
    tol: f64,
    vertices: Vec<Option<u64>>,
    edges: Vec<Option<u64>>,
}

impl Topo<'_> {
    fn vertex(&mut self, v: usize) -> u64 {
        if let Some(id) = self.vertices[v] {
            return id;
        }
        let p = self.w.point(self.s.vertices[v]);
        let id = self.w.add(format!("VERTEX_POINT('',#{p})"));
        self.vertices[v] = Some(id);
        id
    }

    fn edge(&mut self, e: usize) -> Result<u64, String> {
        if let Some(id) = self.edges[e] {
            return Ok(id);
        }
        let edge = &self.s.edges[e];
        let a = self.vertex(edge.start);
        let b = self.vertex(edge.end);
        let c = self.curve(&edge.curve, edge.t0, edge.t1)?;
        let id = self.w.add(format!("EDGE_CURVE('',#{a},#{b},#{c},.T.)"));
        self.edges[e] = Some(id);
        Ok(id)
    }

    /// The curve of an edge running from `t0` to `t1`: analytic curves
    /// whole (the vertices bound them), B-splines cut to the edge.
    fn curve(&mut self, curve: &Curve, t0: f64, t1: f64) -> Result<u64, String> {
        match curve {
            Curve::Line(l) => {
                let o = self.w.point(l.origin);
                let d = self.w.direction(l.dir);
                let v = self.w.add(format!("VECTOR('',#{d},1.)"));
                Ok(self.w.add(format!("LINE('',#{o},#{v})")))
            }
            Curve::Circle(c) => {
                let a = self.w.placement(c.center, c.x.cross(c.y), c.x);
                Ok(self.w.add(format!("CIRCLE('',#{a},{})", real(c.radius))))
            }
            Curve::Ellipse(e) => {
                let a = self.w.placement(e.center, e.x.cross(e.y), e.x);
                Ok(self
                    .w
                    .add(format!("ELLIPSE('',#{a},{},{})", real(e.a), real(e.b))))
            }
            Curve::Bspline(b) => {
                let piece = cut(b, t0, t1)?;
                Ok(bspline_curve(self.w, &piece))
            }
            Curve::Spline(ps) => {
                let lifted = ps.curve.lift(|q| ps.lift(q));
                let piece = cut(&lifted, t0, t1)?;
                Ok(bspline_curve(self.w, &piece))
            }
            Curve::Intersection(_) => {
                let fit = BsplineCurve::approximate(|t| curve.eval(t), t0, t1, false, 3, self.tol)
                    .map_err(|e| format!("an intersection curve could not be fitted: {e}"))?;
                Ok(bspline_curve(self.w, &fit.curve))
            }
        }
    }

    /// A curve bounded from `t0` to `t1`, as a wireframe holds it.
    fn bounded(&mut self, curve: &Curve, t0: f64, t1: f64) -> Result<u64, String> {
        match curve {
            Curve::Line(_) | Curve::Circle(_) | Curve::Ellipse(_) => {
                let basis = self.curve(curve, t0, t1)?;
                let a = self.w.point(curve.eval(t0));
                let b = self.w.point(curve.eval(t1));
                Ok(self.w.add(format!(
                    "TRIMMED_CURVE('',#{basis},(#{a},PARAMETER_VALUE({})),(#{b},PARAMETER_VALUE({})),.T.,.PARAMETER.)",
                    real(t0),
                    real(t1)
                )))
            }
            _ => self.curve(curve, t0, t1),
        }
    }

    fn surface(&mut self, s: &Surface) -> Result<u64, String> {
        Ok(match s {
            Surface::Plane(p) => {
                let a = self.w.placement(p.origin, p.x.cross(p.y), p.x);
                self.w.add(format!("PLANE('',#{a})"))
            }
            Surface::Cylinder(c) => {
                let a = self.w.placement(c.frame.origin, c.frame.z, c.frame.x);
                self.w
                    .add(format!("CYLINDRICAL_SURFACE('',#{a},{})", real(c.radius)))
            }
            Surface::Cone(c) => {
                // STEP's semi-angle is positive: a cone narrowing along
                // its axis is the same cone about the opposite axis (with
                // x kept, y and the angle turn; the normal stays).
                let z = if c.half_angle >= 0.0 {
                    c.frame.z
                } else {
                    -c.frame.z
                };
                let a = self.w.placement(c.frame.origin, z, c.frame.x);
                self.w.add(format!(
                    "CONICAL_SURFACE('',#{a},{},{})",
                    real(c.radius),
                    real(c.half_angle.abs())
                ))
            }
            Surface::Sphere(sp) => {
                let a = self.w.placement(sp.frame.origin, sp.frame.z, sp.frame.x);
                self.w
                    .add(format!("SPHERICAL_SURFACE('',#{a},{})", real(sp.radius)))
            }
            Surface::Torus(t) => {
                let a = self.w.placement(t.frame.origin, t.frame.z, t.frame.x);
                self.w.add(format!(
                    "TOROIDAL_SURFACE('',#{a},{},{})",
                    real(t.major),
                    real(t.minor)
                ))
            }
            Surface::Extrusion(x) => {
                let c = x.curve.lift(|q| x.lift(q)).to_clamped();
                let c = bspline_curve(self.w, &c);
                let d = self.w.direction(x.frame.z);
                let v = self.w.add(format!("VECTOR('',#{d},1.)"));
                self.w
                    .add(format!("SURFACE_OF_LINEAR_EXTRUSION('',#{c},#{v})"))
            }
            Surface::Sweep(x) => {
                let b = x
                    .to_bspline()
                    .ok_or("a swept surface has no B-spline form")?;
                bspline_surface(self.w, &b)?
            }
            Surface::Bspline(b) => bspline_surface(self.w, b)?,
        })
    }

    /// The face `f`; `flipped`: written turned over (the faces of a void,
    /// which its oriented shell turns back).
    fn face(&mut self, f: usize, flipped: bool) -> Result<u64, String> {
        let face = &self.s.faces[f];
        let mut bounds = Vec::with_capacity(face.loops.len());
        for (k, l) in face.loops.iter().enumerate() {
            let mut oes = Vec::with_capacity(l.len());
            for ce in l {
                let e = self.edge(ce.edge)?;
                oes.push(self.w.add(format!(
                    "ORIENTED_EDGE('',*,*,#{e},{})",
                    if ce.reversed { ".F." } else { ".T." }
                )));
            }
            let lp = self.w.add(format!("EDGE_LOOP('',{})", refs(&oes)));
            let kind = if k == 0 {
                "FACE_OUTER_BOUND"
            } else {
                "FACE_BOUND"
            };
            let sense = if flipped { ".F." } else { ".T." };
            bounds.push(self.w.add(format!("{kind}('',#{lp},{sense})")));
        }
        let s = self.surface(&face.surface)?;
        let same = face.reversed == flipped;
        Ok(self.w.add(format!(
            "ADVANCED_FACE('',{},#{s},{})",
            refs(&bounds),
            if same { ".T." } else { ".F." }
        )))
    }

    /// Do the faces `faces` use every one of their edges twice?
    fn is_closed(&self, faces: &[usize]) -> bool {
        let mut n: HashMap<usize, usize> = HashMap::new();
        for &f in faces {
            for ce in self.s.faces[f].loops.iter().flatten() {
                *n.entry(ce.edge).or_default() += 1;
            }
        }
        !n.is_empty() && n.values().all(|&c| c == 2)
    }

    /// Shell `sh` (`closed`: a `CLOSED_SHELL`, else an `OPEN_SHELL`).
    fn shell(
        &mut self,
        sh: usize,
        flipped: bool,
        closed: bool,
        out: &mut [u64],
    ) -> Result<u64, String> {
        let mut ids = Vec::new();
        for &f in &self.s.shells[sh].faces {
            let id = self.face(f, flipped)?;
            out[f] = id;
            ids.push(id);
        }
        let kind = if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
        Ok(self.w.add(format!("{kind}('',{})", refs(&ids))))
    }

    fn faces_shell(&mut self, faces: &[usize], out: &mut [u64]) -> Result<u64, String> {
        let closed = self.is_closed(faces);
        let mut ids = Vec::new();
        for &f in faces {
            let id = self.face(f, false)?;
            out[f] = id;
            ids.push(id);
        }
        let kind = if closed { "CLOSED_SHELL" } else { "OPEN_SHELL" };
        Ok(self.w.add(format!("{kind}('',{})", refs(&ids))))
    }
}

/// The piece of `b` from `t0` to `t1`, clamped, exactly.
fn cut(b: &BsplineCurve, t0: f64, t1: f64) -> Result<BsplineCurve, String> {
    let [d0, d1] = b.domain();
    let whole = |a: f64, c: f64| {
        (a - d0).abs() <= 1e-12 * (d1 - d0).max(1.0) && c >= d1 - 1e-12 * (d1 - d0).max(1.0)
    };
    if b.is_periodic() {
        let period = d1 - d0;
        if t1 - t0 >= period - 1e-12 * period.max(1.0) {
            return b.open_at(t0).map_err(|e| e.to_string());
        }
        return b.segment(t0, t1).map_err(|e| e.to_string());
    }
    if whole(t0, t1) {
        return Ok(b.clone());
    }
    b.segment(t0, t1).map_err(|e| e.to_string())
}

/// Distinct knots and their multiplicities.
fn compress(knots: &[f64]) -> (Vec<usize>, Vec<f64>) {
    let mut mults: Vec<usize> = Vec::new();
    let mut values: Vec<f64> = Vec::new();
    for &k in knots {
        match values.last() {
            Some(&v) if v == k => *mults.last_mut().unwrap() += 1,
            _ => {
                values.push(k);
                mults.push(1);
            }
        }
    }
    (mults, values)
}

fn ints(v: &[usize]) -> String {
    super::text::list(v.iter().map(|m| m.to_string()))
}

fn reals(v: &[f64]) -> String {
    super::text::list(v.iter().map(|&x| real(x)))
}

fn logical(b: bool) -> &'static str {
    if b {
        ".T."
    } else {
        ".F."
    }
}

/// `B_SPLINE_CURVE_WITH_KNOTS` of a clamped curve (rational: the complex
/// instance).
fn bspline_curve(w: &mut Writer, b: &BsplineCurve) -> u64 {
    let b = b.to_clamped();
    let pts: Vec<u64> = b.points().iter().map(|&p| w.point(p)).collect();
    let (mults, values) = compress(b.knots());
    let [d0, d1] = b.domain();
    let closed = logical(b.eval(d0).distance(b.eval(d1)) <= kangal_kernel::tol::LINEAR);
    let p = b.degree();
    match b.weights() {
        None => w.add(format!(
            "B_SPLINE_CURVE_WITH_KNOTS('',{p},{},.UNSPECIFIED.,{closed},.F.,{},{},.UNSPECIFIED.)",
            refs(&pts),
            ints(&mults),
            reals(&values)
        )),
        Some(ws) => w.add(format!(
            "(BOUNDED_CURVE()B_SPLINE_CURVE({p},{},.UNSPECIFIED.,{closed},.F.)\
             B_SPLINE_CURVE_WITH_KNOTS({},{},.UNSPECIFIED.)CURVE()GEOMETRIC_REPRESENTATION_ITEM()\
             RATIONAL_B_SPLINE_CURVE({})REPRESENTATION_ITEM(''))",
            refs(&pts),
            ints(&mults),
            reals(&values),
            reals(ws)
        )),
    }
}

/// `B_SPLINE_SURFACE_WITH_KNOTS`, a periodic direction clamped (rational:
/// the complex instance).
fn bspline_surface(w: &mut Writer, s: &BsplineSurface) -> Result<u64, String> {
    let s = if s.periodic() != [false, false] {
        let [u, v] = s.domain();
        s.sub_patch(u, v).map_err(|e| e.to_string())?
    } else {
        s.clone()
    };
    let [p, q] = s.degree();
    let [nu, nv] = s.count();
    let mut rows = Vec::with_capacity(nu);
    for i in 0..nu {
        let row: Vec<u64> = (0..nv).map(|j| w.point(s.points()[i * nv + j])).collect();
        rows.push(refs(&row));
    }
    let net = super::text::list(rows);
    let (mu, ku) = compress(s.knots(0));
    let (mv, kv) = compress(s.knots(1));
    let closes = |dir: usize| -> bool {
        let (n, across) = if dir == 0 { (nu, nv) } else { (nv, nu) };
        let at = |a: usize, b: usize| if dir == 0 { a * nv + b } else { b * nv + a };
        (0..across).all(|j| {
            s.points()[at(0, j)].distance(s.points()[at(n - 1, j)]) <= kangal_kernel::tol::LINEAR
        })
    };
    let (uc, vc) = (logical(closes(0)), logical(closes(1)));
    Ok(match s.weights() {
        None => w.add(format!(
            "B_SPLINE_SURFACE_WITH_KNOTS('',{p},{q},{net},.UNSPECIFIED.,{uc},{vc},.F.,{},{},{},{},.UNSPECIFIED.)",
            ints(&mu),
            ints(&mv),
            reals(&ku),
            reals(&kv)
        )),
        Some(ws) => {
            let wrows: Vec<String> = (0..nu).map(|i| reals(&ws[i * nv..(i + 1) * nv])).collect();
            w.add(format!(
                "(BOUNDED_SURFACE()B_SPLINE_SURFACE({p},{q},{net},.UNSPECIFIED.,{uc},{vc},.F.)\
                 B_SPLINE_SURFACE_WITH_KNOTS({},{},{},{},.UNSPECIFIED.)GEOMETRIC_REPRESENTATION_ITEM()\
                 RATIONAL_B_SPLINE_SURFACE({})REPRESENTATION_ITEM('')SURFACE())",
                ints(&mu),
                ints(&mv),
                reals(&ku),
                reals(&kv),
                super::text::list(wrows)
            ))
        }
    })
}

/// Has the triangle no area, so no plane?
fn is_flat(t: &[u32; 3], at: &[DVec3]) -> bool {
    let [a, b, c] = t.map(|i| at[i as usize]);
    (b - a).cross(c - a).try_normalize().is_none()
}

/// Turns the longest side of every triangle of no area: with the triangle
/// across that side it makes two that cover the same place, and the mesh
/// stays closed. One without a single neighbour there is left.
fn turn_flat(triangles: &mut [[u32; 3]], at: &[DVec3]) {
    let mut flat: Vec<usize> = (0..triangles.len())
        .filter(|&t| is_flat(&triangles[t], at))
        .collect();
    if flat.is_empty() {
        return;
    }
    let mut sides: HashMap<(u32, u32), usize> = HashMap::new();
    let mut twice: std::collections::HashSet<(u32, u32)> = Default::default();
    for (i, t) in triangles.iter().enumerate() {
        for k in 0..3 {
            let side = (t[k], t[(k + 1) % 3]);
            if sides.insert(side, i).is_some() {
                twice.insert(side);
            }
        }
    }
    // Each turn can flatten the neighbour; that one is turned next.
    let mut left = 4 * triangles.len();
    while let Some(i) = flat.pop() {
        let t = triangles[i];
        let length = |k: usize| at[t[k] as usize].distance_squared(at[t[(k + 1) % 3] as usize]);
        let k = (0..3).fold(0, |m, k| if length(k) > length(m) { k } else { m });
        let (a, b, c) = (t[k], t[(k + 1) % 3], t[(k + 2) % 3]);
        if left == 0 || twice.contains(&(a, b)) || twice.contains(&(b, a)) {
            continue;
        }
        left -= 1;
        let Some(&j) = sides.get(&(b, a)) else {
            continue;
        };
        let Some(&d) = triangles[j].iter().find(|&&v| v != a && v != b) else {
            continue;
        };
        // The new side must not be there already.
        if d == c || sides.contains_key(&(c, d)) || sides.contains_key(&(d, c)) {
            continue;
        }
        sides.remove(&(a, b));
        sides.remove(&(b, a));
        for (n, new) in [(i, [c, a, d]), (j, [d, b, c])] {
            triangles[n] = new;
            for k in 0..3 {
                sides.insert((new[k], new[(k + 1) % 3]), n);
            }
            if is_flat(&new, at) {
                flat.push(n);
            }
        }
    }
}

/// A mesh body as a faceted B-rep: one planar face per triangle, the
/// vertices welded; a closed manifold mesh is a solid, any other a sheet.
fn faceted(w: &mut Writer, name: &str, mesh: &kangal_kernel::geom::Mesh) -> Result<Made, String> {
    let mut welded = crate::export::weld(mesh);
    turn_flat(&mut welded.triangles, &welded.vertices);
    let mut made = Made::default();
    if welded.triangles.is_empty() {
        return Ok(made);
    }
    // Each undirected side and the uses of it in each direction, by the
    // triangles that become faces: a flat one that is left has no plane, and
    // what is closed only with it is no solid.
    let mut uses: HashMap<(u32, u32), [usize; 2]> = HashMap::new();
    for t in &welded.triangles {
        if is_flat(t, &welded.vertices) {
            continue;
        }
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let key = (a.min(b), a.max(b));
            uses.entry(key).or_insert([0, 0])[usize::from(a > b)] += 1;
        }
    }
    if uses.is_empty() {
        return Ok(made);
    }
    let closed = uses.values().all(|u| *u == [1, 1]);
    let vertices: Vec<u64> = welded
        .vertices
        .iter()
        .map(|&p| {
            let c = w.point(p);
            w.add(format!("VERTEX_POINT('',#{c})"))
        })
        .collect();
    let mut edges: HashMap<(u32, u32), u64> = HashMap::new();
    let mut faces = Vec::with_capacity(welded.triangles.len());
    for t in &welded.triangles {
        let p = t.map(|i| welded.vertices[i as usize]);
        let Some(n) = (p[1] - p[0]).cross(p[2] - p[0]).try_normalize() else {
            continue;
        };
        let mut oes = Vec::with_capacity(3);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let key = (a.min(b), a.max(b));
            let e = *edges.entry(key).or_insert_with(|| {
                let (pa, pb) = (
                    welded.vertices[key.0 as usize],
                    welded.vertices[key.1 as usize],
                );
                let o = w.point(pa);
                let d = w.direction((pb - pa).normalize_or_zero());
                let v = w.add(format!("VECTOR('',#{d},1.)"));
                let line = w.add(format!("LINE('',#{o},#{v})"));
                w.add(format!(
                    "EDGE_CURVE('',#{},#{},#{line},.T.)",
                    vertices[key.0 as usize], vertices[key.1 as usize]
                ))
            });
            oes.push(w.add(format!("ORIENTED_EDGE('',*,*,#{e},{})", logical(a < b))));
        }
        let lp = w.add(format!("EDGE_LOOP('',{})", refs(&oes)));
        let bound = w.add(format!("FACE_OUTER_BOUND('',#{lp},.T.)"));
        let x = (p[1] - p[0]).normalize();
        let plane = w.placement(p[0], n, x);
        let s = w.add(format!("PLANE('',#{plane})"));
        faces.push(w.add(format!("ADVANCED_FACE('',(#{bound}),#{s},.T.)")));
    }
    let n = super::text::string(name);
    if closed {
        let shell = w.add(format!("CLOSED_SHELL('',{})", refs(&faces)));
        made.solids
            .push(w.add(format!("MANIFOLD_SOLID_BREP({n},#{shell})")));
    } else {
        let shell = w.add(format!("OPEN_SHELL('',{})", refs(&faces)));
        made.sheets
            .push(w.add(format!("SHELL_BASED_SURFACE_MODEL({n},(#{shell}))")));
    }
    Ok(made)
}
