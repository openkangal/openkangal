// SPDX-License-Identifier: AGPL-3.0-or-later
//! IGES 5.3 writer: solids, sheets, wires and points as B-rep or trimmed
//! surfaces (docs/design/import.md, "IGES writing").
//!
//! Two styles, both in millimetres (units flag 2):
//!
//! - [`Style::Trimmed`], the default (`.igs`): every face a trimmed
//!   surface (144). Its surface is the exact rational B-spline (128) of the
//!   face's surface over the face's parameter box, turned round in `u` for
//!   a reversed face so that its normal points out of the material; its
//!   boundaries are curves on that surface (142) with the model-space
//!   curve (a 102 of the loop's edges, the one preferred) and a
//!   parameter-space polyline. Read by almost every system.
//! - [`Style::Brep`]: each lump a manifold solid B-rep object (186) with its
//!   shells (514, closed), faces (510), loops (508), one edge list (504)
//!   and one vertex list (502) per body; the analytic surfaces as 190,
//!   192, 194, 196, 198 (form 1, parametrised), the others as 128. Sheets
//!   are written as trimmed surfaces in both styles.
//!
//! Curves: lines are 110; circles 100 on a 124 placing their plane;
//! ellipses and B-splines exact 126; intersection and planar spline curves
//! 126 fitted within the tolerance. Wires are their edges' curves, points
//! 116.
//!
//! The file: an 80-column start, global, directory, parameter and
//! terminate section; parameters delimited by `,` and `;`; strings as
//! Hollerith constants.

use glam::{DVec2, DVec3};
use kangal_kernel::brep::{reversed_loop, BodyKind, CoEdge, Solid};
use kangal_kernel::bspline::{BsplineCurve, BsplineSurface};
use kangal_kernel::curve::Curve;
use kangal_kernel::surface::Surface;
use kangal_kernel::uv::{edge_samples, loop_uv};
use std::f64::consts::TAU;

/// How solids are written.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Style {
    /// Trimmed surfaces (144): read by almost every system.
    Trimmed,
    /// Manifold solid B-rep objects (186): topology kept.
    Brep,
}

/// One parameter.
#[derive(Clone, Debug)]
enum P {
    I(i64),
    R(f64),
    /// A pointer to the entity with this directory number.
    D(u32),
    /// A string (written as a Hollerith constant).
    H(String),
}

struct Ent {
    kind: u32,
    form: i32,
    transform: u32,
    /// Status: subordinate switch and entity use flag.
    dependent: bool,
    parametric: bool,
    params: Vec<P>,
    label: String,
    /// The colour number field: 0 none, negative a pointer to a colour
    /// definition (314).
    colour: i64,
}

struct W {
    /// What the file states: the tolerance of its fits, or the widest gap of
    /// a body, mm.
    accuracy: f64,
    ents: Vec<Ent>,
    tol: f64,
    extent: f64,
}

/// A real as IGES writes it: always with a decimal point.
fn real(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0.0".into();
    }
    if v.abs() >= 1e-4 && v.abs() < 1e15 {
        let s = format!("{v:.12}");
        let s = s.trim_end_matches('0');
        return if s.ends_with('.') {
            format!("{s}0")
        } else {
            s.to_owned()
        };
    }
    let s = format!("{v:.14E}");
    let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
    let m = m.trim_end_matches('0');
    let m = if m.ends_with('.') {
        format!("{m}0")
    } else {
        m.to_owned()
    };
    format!("{m}E{e}")
}

fn hollerith(s: &str) -> String {
    let clean: String = s
        .chars()
        .map(|c| {
            if c.is_ascii() && !c.is_ascii_control() {
                c
            } else {
                '_'
            }
        })
        .collect();
    format!("{}H{}", clean.len(), clean)
}

impl W {
    fn add(&mut self, kind: u32, form: i32, params: Vec<P>) -> u32 {
        self.ents.push(Ent {
            kind,
            form,
            transform: 0,
            dependent: true,
            parametric: false,
            params,
            label: String::new(),
            colour: 0,
        });
        2 * self.ents.len() as u32 - 1
    }

    fn ent(&mut self, de: u32) -> &mut Ent {
        &mut self.ents[(de as usize - 1) / 2]
    }

    fn grow(&mut self, p: DVec3) {
        self.extent = self.extent.max(p.abs().max_element());
    }

    fn xyz(&mut self, out: &mut Vec<P>, p: DVec3) {
        self.grow(p);
        out.extend([P::R(p.x), P::R(p.y), P::R(p.z)]);
    }

    fn point(&mut self, p: DVec3) -> u32 {
        let mut ps = Vec::new();
        self.xyz(&mut ps, p);
        ps.push(P::I(0));
        self.add(116, 0, ps)
    }

    fn direction(&mut self, d: DVec3) -> u32 {
        self.add(123, 0, vec![P::R(d.x), P::R(d.y), P::R(d.z)])
    }

    /// 124 from the plane frame `x`, `y` (orthonormal) at `o`.
    fn matrix(&mut self, x: DVec3, y: DVec3, o: DVec3) -> u32 {
        let z = x.cross(y);
        let mut ps = Vec::with_capacity(12);
        for r in 0..3 {
            ps.extend([P::R(x[r]), P::R(y[r]), P::R(z[r]), P::R(o[r])]);
        }
        self.add(124, 0, ps)
    }

    /// 126 of a curve in space (`parametric`: a parameter-space curve,
    /// z = 0).
    fn bspline_curve(&mut self, b: &BsplineCurve, parametric: bool) -> u32 {
        let b = b.to_clamped();
        let p = b.degree();
        let n = b.points().len();
        let [d0, d1] = b.domain();
        let closed = b.eval(d0).distance(b.eval(d1)) <= self.tol;
        let mut ps = vec![
            P::I(n as i64 - 1),
            P::I(p as i64),
            P::I(i64::from(parametric)),
            P::I(i64::from(closed)),
            P::I(i64::from(b.weights().is_none())),
            P::I(0),
        ];
        ps.extend(b.knots().iter().map(|&k| P::R(k)));
        match b.weights() {
            Some(w) => ps.extend(w.iter().map(|&w| P::R(w))),
            None => ps.extend((0..n).map(|_| P::R(1.0))),
        }
        for &q in b.points() {
            if parametric {
                ps.extend([P::R(q.x), P::R(q.y), P::R(0.0)]);
            } else {
                self.xyz(&mut ps, q);
            }
        }
        ps.extend([P::R(d0), P::R(d1)]);
        if parametric {
            ps.extend([P::R(0.0), P::R(0.0), P::R(1.0)]);
        } else {
            ps.extend([P::R(0.0), P::R(0.0), P::R(0.0)]);
        }
        let de = self.add(126, 0, ps);
        self.ent(de).parametric = parametric;
        de
    }

    /// The entity of `curve` from `t0` to `t1`.
    fn curve(&mut self, curve: &Curve, t0: f64, t1: f64) -> Result<u32, String> {
        Ok(match curve {
            Curve::Line(_) => {
                let (a, b) = (curve.eval(t0), curve.eval(t1));
                let mut ps = Vec::new();
                self.xyz(&mut ps, a);
                self.xyz(&mut ps, b);
                self.add(110, 0, ps)
            }
            Curve::Circle(c) => {
                let m = self.matrix(c.x, c.y, c.center);
                let full = t1 - t0 >= TAU - 1e-12;
                let at = |t: f64| DVec2::new(t.cos(), t.sin()) * c.radius;
                let (s, e) = (at(t0), if full { at(t0) } else { at(t1) });
                self.grow(c.center + DVec3::splat(c.radius));
                let de = self.add(
                    100,
                    0,
                    [0.0, 0.0, 0.0, s.x, s.y, e.x, e.y].map(P::R).to_vec(),
                );
                self.ent(de).transform = m;
                de
            }
            Curve::Ellipse(_) | Curve::Bspline(_) => {
                let (b, _) = BsplineCurve::from_curve(curve, t0, t1).map_err(|e| e.to_string())?;
                self.bspline_curve(&b, false)
            }
            Curve::Intersection(_) | Curve::Spline(_) => {
                let fit = BsplineCurve::approximate(|t| curve.eval(t), t0, t1, false, 3, self.tol)
                    .map_err(|e| e.to_string())?;
                self.bspline_curve(&fit.curve, false)
            }
        })
    }

    /// 128 of a B-spline surface.
    fn bspline_surface(&mut self, s: &BsplineSurface) -> Result<u32, String> {
        let s = if s.periodic() != [false, false] {
            let [u, v] = s.domain();
            s.sub_patch(u, v).map_err(|e| e.to_string())?
        } else {
            s.clone()
        };
        let [p, q] = s.degree();
        let [nu, nv] = s.count();
        let [[u0, u1], [v0, v1]] = s.domain();
        let rational = s.weights().is_some();
        let mut ps = vec![
            P::I(nu as i64 - 1),
            P::I(nv as i64 - 1),
            P::I(p as i64),
            P::I(q as i64),
            P::I(0),
            P::I(0),
            P::I(i64::from(!rational)),
            P::I(0),
            P::I(0),
        ];
        ps.extend(s.knots(0).iter().map(|&k| P::R(k)));
        ps.extend(s.knots(1).iter().map(|&k| P::R(k)));
        // The file runs the first index fastest.
        for j in 0..nv {
            for i in 0..nu {
                ps.push(P::R(s.weights().map_or(1.0, |w| w[i * nv + j])));
            }
        }
        for j in 0..nv {
            for i in 0..nu {
                let pt = s.points()[i * nv + j];
                self.xyz(&mut ps, pt);
            }
        }
        ps.extend([P::R(u0), P::R(u1), P::R(v0), P::R(v1)]);
        Ok(self.add(128, 0, ps))
    }

    /// The analytic entity of a surface (B-rep style), else its 128 over
    /// `box_uv`.
    fn surface(&mut self, s: &Surface, box_uv: [[f64; 2]; 2]) -> Result<u32, String> {
        Ok(match s {
            Surface::Plane(pl) => {
                let o = self.point(pl.origin);
                let n = self.direction(pl.x.cross(pl.y));
                let r = self.direction(pl.x);
                self.add(190, 1, vec![P::D(o), P::D(n), P::D(r)])
            }
            Surface::Cylinder(c) => {
                let o = self.point(c.frame.origin);
                let a = self.direction(c.frame.z);
                let r = self.direction(c.frame.x);
                self.add(192, 1, vec![P::D(o), P::D(a), P::R(c.radius), P::D(r)])
            }
            Surface::Cone(c) => {
                // The file's cone opens along its axis.
                let axis = if c.half_angle >= 0.0 {
                    c.frame.z
                } else {
                    -c.frame.z
                };
                let o = self.point(c.frame.origin);
                let a = self.direction(axis);
                let r = self.direction(c.frame.x);
                self.add(
                    194,
                    1,
                    vec![
                        P::D(o),
                        P::D(a),
                        P::R(c.radius),
                        P::R(c.half_angle.abs().to_degrees()),
                        P::D(r),
                    ],
                )
            }
            Surface::Sphere(sp) => {
                let o = self.point(sp.frame.origin);
                let a = self.direction(sp.frame.z);
                let r = self.direction(sp.frame.x);
                self.add(196, 1, vec![P::D(o), P::R(sp.radius), P::D(a), P::D(r)])
            }
            Surface::Torus(t) => {
                let o = self.point(t.frame.origin);
                let a = self.direction(t.frame.z);
                let r = self.direction(t.frame.x);
                self.add(
                    198,
                    1,
                    vec![P::D(o), P::D(a), P::R(t.major), P::R(t.minor), P::D(r)],
                )
            }
            _ => {
                let (b, _) = nurbs(s, box_uv)?;
                self.bspline_surface(&b)?
            }
        })
    }

    /// A loop's model-space curves in loop order, as a 102.
    fn model_loop(&mut self, solid: &Solid, lp: &[CoEdge]) -> Result<u32, String> {
        let mut segs = Vec::with_capacity(lp.len());
        for ce in lp {
            let e = &solid.edges[ce.edge];
            let de = if ce.reversed {
                let (c, [a, b]) = e.curve.reversed_over([e.t0, e.t1]);
                self.curve(&c, a, b)?
            } else {
                self.curve(&e.curve, e.t0, e.t1)?
            };
            segs.push(P::D(de));
        }
        let mut ps = vec![P::I(segs.len() as i64)];
        ps.extend(segs);
        Ok(self.add(102, 0, ps))
    }

    /// The trimmed surface of `face`.
    fn trimmed(&mut self, solid: &Solid, f: usize, samples: &[Vec<DVec3>]) -> Result<u32, String> {
        let face = &solid.faces[f];
        let mut uvs = Vec::with_capacity(face.loops.len());
        for l in &face.loops {
            uvs.push(loop_uv(face, l, samples).map_err(|e| e.to_string())?);
        }
        kangal_kernel::uv::align_holes(&face.surface, &mut uvs);
        let polys: Vec<Vec<DVec2>> = uvs
            .into_iter()
            .map(|l| l.into_iter().map(|q| q.uv).collect())
            .collect();
        let mut lo = DVec2::splat(f64::INFINITY);
        let mut hi = DVec2::splat(f64::NEG_INFINITY);
        for q in polys.iter().flatten() {
            lo = lo.min(*q);
            hi = hi.max(*q);
        }
        let box_uv = padded(&face.surface, lo, hi);
        let (mut b, map) = nurbs(&face.surface, box_uv)?;
        if face.reversed {
            b = b.reversed(0);
        }
        let s = self.bspline_surface(&b)?;
        let mut bounds = Vec::with_capacity(face.loops.len());
        for (l, poly) in face.loops.iter().zip(&polys) {
            let c = self.model_loop(solid, l)?;
            // The loop in the 128's parameters, closed.
            let mut pts: Vec<DVec2> = poly
                .iter()
                .map(|&q| {
                    let mut st = map(q);
                    if face.reversed {
                        st.x = b.reversed_param(0, st.x);
                    }
                    st
                })
                .collect();
            if let Some(&first) = pts.first() {
                pts.push(first);
            }
            pts.dedup_by(|a, b| a.distance(*b) <= 1e-12);
            let bp = if pts.len() >= 2 {
                let ts: Vec<f64> = (0..pts.len()).map(|i| i as f64).collect();
                let mut knots = vec![0.0];
                knots.extend(ts.iter().copied());
                knots.push(ts[ts.len() - 1]);
                let poly =
                    BsplineCurve::new(1, knots, pts.iter().map(|q| q.extend(0.0)).collect(), None)
                        .map_err(|e| e.to_string())?;
                self.bspline_curve(&poly, true)
            } else {
                0
            };
            bounds.push(self.add(142, 0, vec![P::I(0), P::D(s), P::D(bp), P::D(c), P::I(2)]));
        }
        let mut ps = vec![
            P::D(s),
            P::I(1),
            P::I(bounds.len() as i64 - 1),
            P::D(bounds[0]),
        ];
        ps.extend(bounds[1..].iter().map(|&d| P::D(d)));
        Ok(self.add(144, 0, ps))
    }

    /// The lumps of `solid` as 186s.
    fn brep(&mut self, solid: &Solid) -> Result<Vec<u32>, String> {
        let samples = edge_samples(solid, kangal_kernel::CIRCLE_SEGMENTS);
        let mut vps = vec![P::I(solid.vertices.len() as i64)];
        for &v in &solid.vertices {
            self.xyz(&mut vps, v);
        }
        let vl = self.add(502, 1, vps);
        let mut eps = vec![P::I(solid.edges.len() as i64)];
        for e in &solid.edges {
            let c = self.curve(&e.curve, e.t0, e.t1)?;
            eps.extend([
                P::D(c),
                P::D(vl),
                P::I(e.start as i64 + 1),
                P::D(vl),
                P::I(e.end as i64 + 1),
            ]);
        }
        let el = self.add(504, 1, eps);
        let mut face_de = Vec::with_capacity(solid.faces.len());
        for face in &solid.faces {
            let mut lo = DVec2::splat(f64::INFINITY);
            let mut hi = DVec2::splat(f64::NEG_INFINITY);
            let mut uvs: Vec<_> = face
                .loops
                .iter()
                .filter_map(|l| loop_uv(face, l, &samples).ok())
                .collect();
            kangal_kernel::uv::align_holes(&face.surface, &mut uvs);
            for q in uvs.iter().flatten() {
                lo = lo.min(q.uv);
                hi = hi.max(q.uv);
            }
            let s = self.surface(&face.surface, padded(&face.surface, lo, hi))?;
            let mut loops = Vec::with_capacity(face.loops.len());
            for l in &face.loops {
                // Loops run about the surface's normal in the file.
                let l = if face.reversed {
                    reversed_loop(l)
                } else {
                    l.clone()
                };
                let mut ps = vec![P::I(l.len() as i64)];
                for ce in &l {
                    ps.extend([
                        P::I(0),
                        P::D(el),
                        P::I(ce.edge as i64 + 1),
                        P::I(i64::from(!ce.reversed)),
                        P::I(0),
                    ]);
                }
                loops.push(self.add(508, 1, ps));
            }
            let mut ps = vec![P::D(s), P::I(loops.len() as i64), P::I(1)];
            ps.extend(loops.iter().map(|&d| P::D(d)));
            face_de.push(self.add(510, 1, ps));
        }
        let shell = |w: &mut W, sh: usize| {
            let faces = &solid.shells[sh].faces;
            let mut ps = vec![P::I(faces.len() as i64)];
            for &f in faces {
                ps.extend([P::D(face_de[f]), P::I(i64::from(!solid.faces[f].reversed))]);
            }
            w.add(514, 1, ps)
        };
        let mut out = Vec::new();
        for lump in &solid.lumps {
            let outer = shell(self, lump.shells[0]);
            let mut ps = vec![P::D(outer), P::I(1), P::I(lump.shells.len() as i64 - 1)];
            for &v in &lump.shells[1..] {
                let d = shell(self, v);
                ps.extend([P::D(d), P::I(1)]);
            }
            out.push(self.add(186, 0, ps));
        }
        Ok(out)
    }

    fn file(&self, file_name: &str) -> Vec<u8> {
        let mut out = String::new();
        let mut seq = [0usize; 4];
        let mut line = |out: &mut String, text: &str, section: char, k: usize| {
            seq[k] += 1;
            out.push_str(&format!("{text:<72}{section}{:>7}\n", seq[k]));
        };
        line(
            &mut out,
            concat!(
                kangal_base::name::shown!(),
                " IGES 5.3 file: solids, sheets and wires in millimetres."
            ),
            'S',
            0,
        );
        let stamp = stamp();
        let version = format!("{} {}", kangal_base::name::SHOWN, env!("CARGO_PKG_VERSION"));
        let global = [
            "1H,".to_owned(),
            "1H;".to_owned(),
            hollerith(&crate::import::stem(file_name)),
            hollerith(file_name),
            hollerith(kangal_base::name::SHOWN),
            hollerith(&version),
            "32".into(),
            "38".into(),
            "6".into(),
            "308".into(),
            "15".into(),
            hollerith(&crate::import::stem(file_name)),
            "1.0".into(),
            "2".into(),
            "2HMM".into(),
            "1".into(),
            "1.0".into(),
            hollerith(&stamp),
            real(self.accuracy),
            real(self.extent.max(1.0)),
            String::new(),
            String::new(),
            "11".into(),
            "0".into(),
            hollerith(&stamp),
        ];
        for text in wrap(&global.iter().map(String::as_str).collect::<Vec<_>>(), 72) {
            line(&mut out, &text, 'G', 1);
        }
        // Parameter data first, to know each entity's first line and count.
        let mut p_lines: Vec<(String, u32)> = Vec::new();
        let mut at = Vec::with_capacity(self.ents.len());
        for (i, e) in self.ents.iter().enumerate() {
            let de = 2 * i as u32 + 1;
            let mut words = vec![e.kind.to_string()];
            words.extend(e.params.iter().map(|p| match p {
                P::I(v) => v.to_string(),
                P::R(v) => real(*v),
                P::D(d) => d.to_string(),
                P::H(text) => hollerith(text),
            }));
            let lines = wrap(&words.iter().map(String::as_str).collect::<Vec<_>>(), 64);
            at.push((p_lines.len() + 1, lines.len()));
            p_lines.extend(lines.into_iter().map(|l| (l, de)));
        }
        for (i, e) in self.ents.iter().enumerate() {
            let (first, count) = at[i];
            let status = format!(
                "{:02}{:02}{:02}{:02}",
                0,
                u8::from(e.dependent),
                if e.parametric {
                    5
                } else if e.kind == 124 {
                    2
                } else {
                    0
                },
                if e.dependent { 1 } else { 0 }
            );
            let a = format!(
                "{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}",
                e.kind, first, 0, 0, 0, 0, e.transform, 0, status
            );
            line(&mut out, &a, 'D', 2);
            let label: String = e
                .label
                .chars()
                .filter(char::is_ascii_graphic)
                .take(8)
                .collect();
            let b = format!(
                "{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}{:>8}",
                e.kind, 0, e.colour, count, e.form, "", "", label, 0
            );
            line(&mut out, &b, 'D', 2);
        }
        for (text, de) in &p_lines {
            let t = format!("{text:<64} {de:>7}");
            line(&mut out, &t, 'P', 3);
        }
        let t = format!("S{:>7}G{:>7}D{:>7}P{:>7}", seq[0], seq[1], seq[2], seq[3]);
        out.push_str(&format!("{t:<72}T{:>7}\n", 1));
        out.into_bytes()
    }
}

/// The face's parameter box widened a little (so its boundary lies
/// inside), kept within a period, the sphere's poles and the cone's
/// apex.
fn padded(s: &Surface, lo: DVec2, hi: DVec2) -> [[f64; 2]; 2] {
    if !(lo.is_finite() && hi.is_finite()) {
        return [[0.0, 1.0], [0.0, 1.0]];
    }
    let d = s.domain();
    let pad = |a: f64, b: f64, range: [f64; 2], period: Option<f64>| -> [f64; 2] {
        let m = ((b - a) * 0.01).max(1e-6);
        let (mut a, mut b) = (a - m, b + m);
        if let Some(p) = period {
            if b - a > p {
                let c = 0.5 * (a + b);
                a = c - 0.5 * p;
                b = c + 0.5 * p;
            }
        } else {
            a = a.max(range[0]);
            b = b.min(range[1]);
        }
        [a, b]
    };
    let u = pad(lo.x, hi.x, d.u, d.u_period);
    let mut v = pad(lo.y, hi.y, d.v, d.v_period);
    if let Surface::Cone(c) = s {
        // One nappe: stay on the side of the apex the face is on.
        let apex = c.apex_v();
        if lo.y >= apex {
            v[0] = v[0].max(apex);
        } else {
            v[1] = v[1].min(apex);
        }
    }
    [u, v]
}

/// The exact B-spline of `s` over `box_uv` and the map from the
/// surface's parameters to the B-spline's.
fn nurbs(
    s: &Surface,
    box_uv: [[f64; 2]; 2],
) -> Result<(BsplineSurface, Box<dyn Fn(DVec2) -> DVec2>), String> {
    match s {
        Surface::Bspline(b) => {
            let b = if b.periodic() != [false, false] {
                let [u, v] = b.domain();
                b.sub_patch(u, v).map_err(|e| e.to_string())?
            } else {
                (**b).clone()
            };
            Ok((b, Box::new(|q| q)))
        }
        Surface::Sweep(x) => {
            let b = x
                .to_bspline()
                .ok_or("a swept surface with no B-spline form")?;
            let b = if b.periodic() != [false, false] {
                let [u, v] = b.domain();
                b.sub_patch(u, v).map_err(|e| e.to_string())?
            } else {
                (*b).clone()
            };
            Ok((b, Box::new(|q| q)))
        }
        Surface::Extrusion(x) => {
            let c = x.curve.to_clamped();
            let f = x.frame;
            let [v0, v1] = box_uv[1];
            let n = c.points().len();
            let mut points = Vec::with_capacity(2 * n);
            let mut weights = Vec::with_capacity(2 * n);
            for (i, p) in c.points().iter().enumerate() {
                let q = f.origin + f.x * p.x + f.y * p.y;
                points.push(q + f.z * v0);
                points.push(q + f.z * v1);
                let w = c.weights().map_or(1.0, |w| w[i]);
                weights.push(w);
                weights.push(w);
            }
            let b = BsplineSurface::new(
                [c.degree(), 1],
                [c.knots().to_vec(), vec![v0, v0, v1, v1]],
                [n, 2],
                points,
                c.weights().is_some().then_some(weights),
            )
            .map_err(|e| e.to_string())?;
            Ok((b, Box::new(|q| q)))
        }
        _ => {
            let patch =
                BsplineSurface::from_surface(s, box_uv[0], box_uv[1]).map_err(|e| e.to_string())?;
            let (u, v) = (patch.u.clone(), patch.v.clone());
            Ok((
                patch.surface,
                Box::new(move |q: DVec2| DVec2::new(u.to_nurbs(q.x), v.to_nurbs(q.y))),
            ))
        }
    }
}

/// Free-format words joined by `,`, ended by `;`, in lines of at most
/// `width` columns; a word longer than a line (a long string) is split.
fn wrap(words: &[&str], width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    let mut cur = String::new();
    for (i, w) in words.iter().enumerate() {
        let d = if i + 1 == words.len() { ';' } else { ',' };
        let mut item = format!("{w}{d}");
        if cur.len() + item.len() > width && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
        }
        while item.len() > width {
            let rest = item.split_off(width);
            lines.push(item);
            item = rest;
        }
        cur.push_str(&item);
    }
    if !cur.is_empty() {
        lines.push(cur);
    }
    lines
}

/// The time of writing as IGES has it (`YYYYMMDD.HHNNSS`), or a fixed one
/// without a clock.
fn stamp() -> String {
    let t = crate::platform::now_utc().unwrap_or_else(|| "1970-01-01T00:00:00Z".into());
    let digits: String = t.chars().filter(char::is_ascii_digit).collect();
    format!(
        "{}.{}",
        &digits[..8.min(digits.len())],
        digits.get(8..14).unwrap_or("000000")
    )
}

/// The IGES file of `bodies` (name, body), with curves fitted within
/// `tol` (mm) where they cannot be written exactly.
pub fn write(
    bodies: &[(String, Solid)],
    style: Style,
    file_name: &str,
    tol: f64,
) -> Result<Vec<u8>, String> {
    write_coloured(bodies, &[], style, file_name, tol)
}

/// [`write`] with a colour for each body (`colours[i]` for `bodies[i]`;
/// missing or `None`: no colour): a colour definition entity (314, its
/// name the material's when given, else empty) that the body's entities
/// point to.
pub fn write_coloured(
    bodies: &[(String, Solid)],
    colours: &[Option<([u8; 3], Option<String>)>],
    style: Style,
    file_name: &str,
    tol: f64,
) -> Result<Vec<u8>, String> {
    let mut w = W {
        ents: Vec::new(),
        tol: tol.max(kangal_kernel::tol::LINEAR),
        accuracy: (bodies.iter())
            .map(|(_, body)| body.accuracy())
            .fold(tol, f64::max),
        extent: 0.0,
    };
    let mut roots = Vec::new();
    // Colour definitions, each once.
    let mut palette: std::collections::HashMap<([u8; 3], Option<String>), u32> =
        std::collections::HashMap::new();
    for (index, (name, body)) in bodies.iter().enumerate() {
        let mut mine = Vec::new();
        match body.kind() {
            Some(BodyKind::Solid) if style == Style::Brep => mine.extend(w.brep(body)?),
            Some(BodyKind::Solid | BodyKind::Sheet) => {
                let samples = edge_samples(body, kangal_kernel::CIRCLE_SEGMENTS);
                for f in 0..body.faces.len() {
                    mine.push(w.trimmed(body, f, &samples)?);
                }
            }
            Some(BodyKind::Wire) => {
                for e in &body.edges {
                    mine.push(w.curve(&e.curve, e.t0, e.t1)?);
                }
            }
            Some(BodyKind::Point) => {
                for &v in &body.vertices {
                    mine.push(w.point(v));
                }
            }
            None => {}
        }
        let colour = match colours.get(index).cloned().flatten() {
            Some((rgb, cname)) => {
                let pct = |c: u8| P::R((f64::from(c) / 255.0 * 100.0 * 1e4).round() / 1e4);
                let cname = cname.filter(|n| !n.is_empty());
                let mut ps = vec![pct(rgb[0]), pct(rgb[1]), pct(rgb[2])];
                if let Some(n) = &cname {
                    ps.push(P::H(n.clone()));
                }
                let de = *palette.entry((rgb, cname)).or_insert_with(|| {
                    let de = w.add(314, 0, ps);
                    w.ent(de).dependent = false;
                    de
                });
                -i64::from(de)
            }
            None => 0,
        };
        for &de in &mine {
            let e = w.ent(de);
            e.label = name.clone();
            e.colour = colour;
        }
        roots.extend(mine);
    }
    for de in roots {
        w.ent(de).dependent = false;
    }
    Ok(w.file(file_name))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_always_have_a_point() {
        assert_eq!(real(1.0), "1.0");
        assert_eq!(real(-2.5), "-2.5");
        assert_eq!(real(0.0), "0.0");
        assert!(real(1e-7).contains('.') && real(1e-7).contains('E'));
        assert_eq!(real(25.4), "25.4");
    }

    #[test]
    fn words_wrap_at_the_column_and_end_with_the_record_delimiter() {
        let lines = wrap(&["110", "1.0", "2.0"], 64);
        assert_eq!(lines, vec!["110,1.0,2.0;".to_owned()]);
        let long = "x".repeat(100);
        let lines = wrap(&[&long], 72);
        assert!(lines.iter().all(|l| l.len() <= 72));
        assert_eq!(lines.concat(), format!("{long};"));
    }
}
