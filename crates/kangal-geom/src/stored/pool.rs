// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curves and surfaces, each written once. The states of a body one feature
//! after the other share most of theirs, so a second state costs little
//! more than its topology; read again, equal ones are one in memory too.

use super::bytes::{Damaged, Reader, Writer};
use crate::bspline::{Bspline, BsplineCurve, BsplineCurve2, BsplineSurface, Vector};
use crate::curve::{Circle, Curve, Ellipse, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::{End, MarchedCurve};
use crate::parallel;
use crate::spline::PlanarSpline;
use crate::surface::{Cone, Cylinder, Sphere, Surface, Torus};
use crate::sweep::SweepSurface;
use std::collections::HashMap;
use std::sync::Arc;

/// Curves and surfaces being written.
#[derive(Default)]
pub struct Pool {
    surfaces: Records,
    curves: Records,
}

/// Records in the order they came, equal ones once.
#[derive(Default)]
struct Records {
    index: HashMap<Arc<[u8]>, usize>,
    /// Shared values met before, by their address. They are not dropped
    /// while they are written: the bodies hold them.
    shared: HashMap<usize, Option<usize>>,
    all: Vec<Arc<[u8]>>,
}

impl Records {
    fn put(&mut self, record: Writer) -> Option<usize> {
        let bytes: Arc<[u8]> = record.finish()?.into();
        if let Some(&at) = self.index.get(&bytes) {
            return Some(at);
        }
        self.all.push(bytes.clone());
        self.index.insert(bytes, self.all.len() - 1);
        Some(self.all.len() - 1)
    }
}

fn address(curve_or_surface: *const ()) -> usize {
    curve_or_surface as usize
}

fn shared_surface(s: &Surface) -> Option<usize> {
    match s {
        Surface::Sweep(x) => Some(address(Arc::as_ptr(x).cast())),
        Surface::Bspline(x) => Some(address(Arc::as_ptr(x).cast())),
        _ => None,
    }
}

fn shared_curve(c: &Curve) -> Option<usize> {
    match c {
        Curve::Intersection(x) => Some(address(Arc::as_ptr(x).cast())),
        Curve::Bspline(x) => Some(address(Arc::as_ptr(x).cast())),
        _ => None,
    }
}

impl Pool {
    /// The place of `s` in the pool; `None` when it holds a value that
    /// cannot be kept or is no surface a body may have.
    pub fn surface(&mut self, s: &Surface) -> Option<usize> {
        let shared = shared_surface(s);
        if let Some(&at) = shared.and_then(|a| self.surfaces.shared.get(&a)) {
            return at;
        }
        let mut w = Writer::default();
        if s.validate().is_err() {
            w.spoil();
        }
        write_surface(&mut w, s);
        let at = self.surfaces.put(w);
        if let Some(a) = shared {
            self.surfaces.shared.insert(a, at);
        }
        at
    }

    /// The place of `c` in the pool, as [`Self::surface`].
    pub fn curve(&mut self, c: &Curve) -> Option<usize> {
        let shared = shared_curve(c);
        if let Some(&at) = shared.and_then(|a| self.curves.shared.get(&a)) {
            return at;
        }
        let mut w = Writer::default();
        if c.validate().is_err() {
            w.spoil();
        }
        self.write_curve(&mut w, c);
        let at = self.curves.put(w);
        if let Some(a) = shared {
            self.curves.shared.insert(a, at);
        }
        at
    }

    /// Writes the pool; everything that named a place in it comes after.
    pub fn write(&self, w: &mut Writer) {
        w.records(self.surfaces.all.iter().map(|r| &**r));
        w.records(self.curves.all.iter().map(|r| &**r));
    }

    fn write_curve(&mut self, w: &mut Writer, c: &Curve) {
        match c {
            Curve::Line(l) => {
                w.u8(0);
                w.vec3(l.origin);
                w.vec3(l.dir);
            }
            Curve::Circle(c) => {
                w.u8(1);
                [c.center, c.x, c.y].iter().for_each(|p| w.vec3(*p));
                w.f64(c.radius);
            }
            Curve::Ellipse(e) => {
                w.u8(2);
                [e.center, e.x, e.y].iter().for_each(|p| w.vec3(*p));
                w.f64(e.a);
                w.f64(e.b);
            }
            Curve::Intersection(m) => {
                w.u8(3);
                self.write_marched(w, m);
            }
            Curve::Spline(s) => {
                w.u8(4);
                write_planar(w, s);
            }
            Curve::Bspline(b) => {
                w.u8(5);
                write_bspline(w, b);
            }
        }
    }

    fn write_marched(&mut self, w: &mut Writer, m: &MarchedCurve) {
        w.place(self.surface(&m.a));
        w.place(self.surface(&m.b));
        w.index(m.points.len());
        m.points.iter().for_each(|p| w.vec3(*p));
        w.index(m.uv_a.len());
        m.uv_a.iter().for_each(|p| w.vec2(*p));
        w.index(m.uv_b.len());
        m.uv_b.iter().for_each(|p| w.vec2(*p));
        w.floats(&m.params);
        for end in [m.start, m.end] {
            match end {
                End::Closed => w.u8(0),
                End::Region => w.u8(1),
                End::Point(p) => {
                    w.u8(2);
                    w.vec3(p);
                }
            }
        }
        w.f64(m.deviation);
    }
}

fn write_frame(w: &mut Writer, f: &Frame) {
    [f.origin, f.x, f.y, f.z].iter().for_each(|p| w.vec3(*p));
}

fn write_bspline<P: Vector>(w: &mut Writer, b: &Bspline<P>) {
    w.index(b.degree());
    w.flag(b.is_periodic());
    w.floats(b.knots());
    w.index(b.points().len());
    for p in b.points() {
        (0..P::DIM).for_each(|i| w.f64(p.coord(i)));
    }
    write_weights(w, b.weights());
}

fn write_weights(w: &mut Writer, weights: Option<&[f64]>) {
    w.flag(weights.is_some());
    if let Some(x) = weights {
        w.floats(x);
    }
}

fn write_planar(w: &mut Writer, s: &PlanarSpline) {
    write_frame(w, &s.frame);
    write_bspline(w, &s.curve);
}

fn write_surface(w: &mut Writer, s: &Surface) {
    match s {
        Surface::Plane(p) => {
            w.u8(0);
            [p.origin, p.x, p.y].iter().for_each(|v| w.vec3(*v));
        }
        Surface::Cylinder(c) => {
            w.u8(1);
            write_frame(w, &c.frame);
            w.f64(c.radius);
        }
        Surface::Cone(c) => {
            w.u8(2);
            write_frame(w, &c.frame);
            w.f64(c.radius);
            w.f64(c.half_angle);
        }
        Surface::Sphere(s) => {
            w.u8(3);
            write_frame(w, &s.frame);
            w.f64(s.radius);
        }
        Surface::Torus(t) => {
            w.u8(4);
            write_frame(w, &t.frame);
            w.f64(t.major);
            w.f64(t.minor);
        }
        Surface::Extrusion(x) => {
            w.u8(5);
            write_planar(w, x);
        }
        Surface::Sweep(x) => {
            w.u8(6);
            let (rows, middle, period, joints) = x.definition();
            rows.iter().for_each(|r| write_bspline(w, r));
            write_bspline(w, middle);
            w.f64(period);
            w.floats(joints);
        }
        Surface::Bspline(b) => {
            w.u8(7);
            for dir in 0..2 {
                w.index(b.degree()[dir]);
                w.index(b.count()[dir]);
                w.flag(b.periodic()[dir]);
                w.floats(b.knots(dir));
            }
            w.index(b.points().len());
            b.points().iter().for_each(|p| w.vec3(*p));
            write_weights(w, b.weights());
        }
    }
}

/// Curves and surfaces read.
pub struct PoolReader {
    pub surfaces: Vec<Surface>,
    pub curves: Vec<Curve>,
}

impl PoolReader {
    /// Reads what [`Pool::write`] wrote, on all threads: a spline surface
    /// works out its closest-point seeds when it is made.
    pub fn read(r: &mut Reader) -> Result<PoolReader, Damaged> {
        let records = r.records()?;
        let surfaces: Vec<Surface> = parallel::map(records.len(), |i| surface_of(records[i]))
            .into_iter()
            .collect::<Result<_, _>>()?;
        let records = r.records()?;
        let curves = parallel::map(records.len(), |i| curve_of(records[i], &surfaces))
            .into_iter()
            .collect::<Result<_, _>>()?;
        Ok(PoolReader { surfaces, curves })
    }
}

/// The surface of `record`, when it is one a body may have.
fn surface_of(record: &[u8]) -> Result<Surface, Damaged> {
    let surface = whole(record, |r| read_surface(r))?;
    surface.validate().map_err(Damaged)?;
    Ok(surface)
}

/// The curve of `record`, as [`surface_of`].
fn curve_of(record: &[u8], surfaces: &[Surface]) -> Result<Curve, Damaged> {
    let curve = whole(record, |r| read_curve(r, surfaces))?;
    curve.validate().map_err(Damaged)?;
    Ok(curve)
}

/// Reads one record to its end.
pub fn whole<'a, T>(
    record: &'a [u8],
    read: impl FnOnce(&mut Reader<'a>) -> Result<T, Damaged>,
) -> Result<T, Damaged> {
    let mut r = Reader::new(record);
    let made = read(&mut r)?;
    r.end()?;
    Ok(made)
}

fn read_curve(r: &mut Reader, surfaces: &[Surface]) -> Result<Curve, Damaged> {
    Ok(match r.u8()? {
        0 => Curve::Line(Line {
            origin: r.vec3()?,
            dir: r.vec3()?,
        }),
        1 => Curve::Circle(Circle {
            center: r.vec3()?,
            x: r.vec3()?,
            y: r.vec3()?,
            radius: r.f64()?,
        }),
        2 => Curve::Ellipse(Ellipse {
            center: r.vec3()?,
            x: r.vec3()?,
            y: r.vec3()?,
            a: r.f64()?,
            b: r.f64()?,
        }),
        3 => Curve::Intersection(Arc::new(read_marched(r, surfaces)?)),
        4 => Curve::Spline(read_planar(r)?),
        5 => {
            let b: BsplineCurve = read_bspline(r)?;
            Curve::Bspline(Arc::new(b))
        }
        _ => return Err(Damaged("a curve of an unknown kind")),
    })
}

fn read_marched(r: &mut Reader, surfaces: &[Surface]) -> Result<MarchedCurve, Damaged> {
    let a = surfaces[r.index(surfaces.len())?].clone();
    let b = surfaces[r.index(surfaces.len())?].clone();
    let points = r.list(24, Reader::vec3)?;
    let uv_a = r.list(16, Reader::vec2)?;
    let uv_b = r.list(16, Reader::vec2)?;
    let params = r.floats()?;
    let mut end = || {
        Ok(match r.u8()? {
            0 => End::Closed,
            1 => End::Region,
            2 => End::Point(r.vec3()?),
            _ => return Err(Damaged("an end of an unknown kind")),
        })
    };
    let (start, end) = (end()?, end()?);
    let n = points.len();
    if n < 2 || uv_a.len() != n || uv_b.len() != n || params.len() != n {
        return Err(Damaged("an intersection curve of unequal lists"));
    }
    Ok(MarchedCurve {
        a,
        b,
        points,
        uv_a,
        uv_b,
        params,
        start,
        end,
        deviation: r.f64()?,
    })
}

fn read_frame(r: &mut Reader) -> Result<Frame, Damaged> {
    Ok(Frame {
        origin: r.vec3()?,
        x: r.vec3()?,
        y: r.vec3()?,
        z: r.vec3()?,
    })
}

fn read_bspline<P: Vector>(r: &mut Reader) -> Result<Bspline<P>, Damaged> {
    let degree = r.index(crate::bspline::MAX_DEGREE + 1)?;
    let periodic = r.flag()?;
    let knots = r.floats()?;
    let points = r.list(8 * P::DIM, |r| {
        let mut c = [0.0; 3];
        for x in c.iter_mut().take(P::DIM) {
            *x = r.f64()?;
        }
        Ok(P::from_coords(&c[..P::DIM]))
    })?;
    let weights = read_weights(r)?;
    let made = if periodic {
        Bspline::new_periodic(degree, knots, points, weights)
    } else {
        Bspline::new(degree, knots, points, weights)
    };
    made.map_err(|_| Damaged("not a B-spline curve"))
}

fn read_weights(r: &mut Reader) -> Result<Option<Vec<f64>>, Damaged> {
    r.flag()?.then(|| r.floats()).transpose()
}

fn read_planar(r: &mut Reader) -> Result<PlanarSpline, Damaged> {
    let frame = read_frame(r)?;
    let curve: BsplineCurve2 = read_bspline(r)?;
    Ok(PlanarSpline::new(frame, curve))
}

fn read_surface(r: &mut Reader) -> Result<Surface, Damaged> {
    Ok(match r.u8()? {
        0 => Surface::Plane(Plane {
            origin: r.vec3()?,
            x: r.vec3()?,
            y: r.vec3()?,
        }),
        1 => Surface::Cylinder(Cylinder {
            frame: read_frame(r)?,
            radius: r.f64()?,
        }),
        2 => Surface::Cone(Cone {
            frame: read_frame(r)?,
            radius: r.f64()?,
            half_angle: r.f64()?,
        }),
        3 => Surface::Sphere(Sphere {
            frame: read_frame(r)?,
            radius: r.f64()?,
        }),
        4 => Surface::Torus(Torus {
            frame: read_frame(r)?,
            major: r.f64()?,
            minor: r.f64()?,
        }),
        5 => Surface::Extrusion(read_planar(r)?),
        6 => {
            let rows = [read_bspline(r)?, read_bspline(r)?, read_bspline(r)?];
            let (middle, period, joints) = (read_bspline(r)?, r.f64()?, r.floats()?);
            let made = SweepSurface::from_definition(rows, middle, period, joints);
            Surface::Sweep(Arc::new(made.ok_or(Damaged("not a swept surface"))?))
        }
        7 => Surface::Bspline(Arc::new(read_bspline_surface(r)?)),
        _ => return Err(Damaged("a surface of an unknown kind")),
    })
}

fn read_bspline_surface(r: &mut Reader) -> Result<BsplineSurface, Damaged> {
    let mut direction = || {
        let degree = r.index(crate::bspline::MAX_DEGREE + 1)?;
        let count = r.index(usize::MAX)?;
        let periodic = r.flag()?;
        let knots = r.floats()?;
        if count >= knots.len() {
            return Err(Damaged("too few knots"));
        }
        Ok((degree, count, periodic, knots))
    };
    let (u, v) = (direction()?, direction()?);
    let points = r.list(24, Reader::vec3)?;
    if u.1.checked_mul(v.1) != Some(points.len()) {
        return Err(Damaged("not a net of control points"));
    }
    let weights = read_weights(r)?;
    BsplineSurface::new_periodic(
        [u.0, v.0],
        [u.3, v.3],
        [u.1, v.1],
        points,
        weights,
        [u.2, v.2],
    )
    .map_err(|_| Damaged("not a B-spline surface"))
}
