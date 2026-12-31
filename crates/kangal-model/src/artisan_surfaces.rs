// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface nodes of Artisan (artisan-core.md §13): open or closed planar curves
//! extruded into a surface, a profile swept along a path, a pipe about a centre
//! curve, and a face divided into a U × V grid of points, frames and cells.

use crate::artisan_geometry::Profile;
use crate::artisan_geometry::Shape;
use crate::artisan_nodes::{
    chained_pieces, common_profile, input_shape, list, list_shapes, node, num, opt, port, shape,
};
use crate::build::SKETCH_TOL;
use crate::sketch::SketchEntity as Curve2;
use glam::{DVec2, DVec3};
use kangal_artisan::node::{Call, Group, NodeDef};
use kangal_artisan::{GeometryKind, Path, Plane as EPlane, Tree, Value, ValueType as T};
use kangal_kernel::body::extrude_sheet;
use kangal_kernel::curve::Curve;
use kangal_kernel::face_grid::{Cell, FaceGrid};
use kangal_kernel::geom::Plane;
use kangal_kernel::gsd_surface::{self as gsd, SurfError};
use kangal_kernel::profile::find_paths;
use kangal_kernel::radius_law::RadiusLaw;
use kangal_kernel::tol;

/// The most cells one Divide surface makes.
pub const MAX_CELLS: i64 = 4096;

pub(crate) fn surface_error(what: &str, e: SurfError) -> String {
    match e {
        SurfError::GuideCorner => {
            format!("no {what}: the path has a sharp corner; round it first (Fillet curve corners)")
        }
        e => format!("no {what}: {e}"),
    }
}

// ---- Extrude ----

fn extrude(c: &mut Call) -> Result<(), String> {
    let shapes = list_shapes(c, 0)?;
    let dir = c.vec3(1)?;
    let h = c.num(2)?;
    let symmetric = c.bool(3)?;
    if !h.is_finite() || h.abs() <= tol::LINEAR {
        return Err(format!("the height must not be zero (it is {h})"));
    }
    if shapes.is_empty() {
        c.warn("no curve");
        return Ok(());
    }
    // Straight lines on one line span no plane of their own: the plane
    // through them and the direction is theirs (a single line extruded is
    // the commonest open profile).
    let p = match common_profile(&shapes) {
        Ok(p) => p,
        Err(e) => collinear_lines_profile(&shapes, dir).ok_or(e)?,
    };
    let dir = if dir.length() <= tol::LINEAR {
        p.plane.normal()
    } else {
        dir
    };
    let curves: Vec<Curve2> = p
        .curves
        .iter()
        .filter(|cv| !matches!(cv, Curve2::Point { .. }))
        .cloned()
        .collect();
    let paths = find_paths(&curves, SKETCH_TOL).map_err(|e| format!("no surface: {e}"))?;
    let (h0, h1) = if symmetric {
        (-h.abs() / 2.0, h.abs() / 2.0)
    } else if h > 0.0 {
        (0.0, h)
    } else {
        (h, 0.0)
    };
    let (sheet, _) =
        extrude_sheet(&p.plane, &paths, dir, h0, h1).map_err(|e| format!("no surface: {e}"))?;
    let s = Shape::new(GeometryKind::Surface, sheet, None)?;
    c.set(0, s.into_value());
    Ok(())
}

/// The profile of curves that are all straight lines on one line, in a
/// plane through them that `dir` leaves; None when they are not, or when `dir` is
/// zero or along them.
fn collinear_lines_profile(shapes: &[kangal_artisan::Geometry], dir: DVec3) -> Option<Profile> {
    let mut ends = Vec::new();
    for g in shapes {
        let s = shape(g);
        if s.kind != GeometryKind::Curve {
            return None;
        }
        for (curve, [t0, t1]) in chained_pieces(&s.solid) {
            match curve {
                Curve::Line(l) => ends.push((l.eval(t0), l.eval(t1))),
                _ => return None,
            }
        }
    }
    let (o, b) = *ends.first()?;
    let x = (b - o).try_normalize()?;
    let off = |p: DVec3| (p - o).reject_from_normalized(x).length() <= tol::LINEAR;
    if !ends.iter().all(|&(a, b)| off(a) && off(b)) {
        return None;
    }
    // The plane holds the lines and stands square to the direction's part
    // across them, so the direction leaves it.
    let y = dir.cross(x).try_normalize()?;
    let plane = Plane { origin: o, x, y };
    let curves = ends
        .iter()
        .map(|&(a, b)| Curve2::Line {
            a: plane.project(a),
            b: plane.project(b),
        })
        .collect();
    Some(Profile { plane, curves })
}

// ---- Sweep and pipe ----

pub(crate) fn chain_of(c: &Call, i: usize) -> Result<gsd::Chain, String> {
    input_shape(c, i, &[GeometryKind::Curve], |s| {
        let pieces = chained_pieces(&s.solid);
        gsd::chain(&pieces).map_err(|e| match e {
            SurfError::Empty => format!("input '{}' has no edge", c.port(i)),
            e => format!(
                "input '{}' must be one curve whose pieces meet end to end: {e}",
                c.port(i)
            ),
        })
    })
}

fn sweep(c: &mut Call) -> Result<(), String> {
    let profile = chain_of(c, 0)?;
    let path = chain_of(c, 1)?;
    let sheet = gsd::sweep_explicit(&profile, &path).map_err(|e| surface_error("sweep", e))?;
    let s = Shape::new(GeometryKind::Surface, sheet, None)?;
    c.set(0, s.into_value());
    Ok(())
}

fn pipe(c: &mut Call) -> Result<(), String> {
    let centre = chain_of(c, 0)?;
    let r = c.num(1)?;
    let cap = c.bool(2)?;
    if !r.is_finite() || r <= tol::LINEAR {
        return Err(format!("the radius must be above zero (it is {r})"));
    }
    let sheet = gsd::sweep_circle(&centre, r).map_err(|e| surface_error("pipe", e))?;
    let s = if cap && !centre.closed {
        let closed = kangal_kernel::surface_solid::close(&sheet)
            .map_err(|e| format!("the pipe's ends cannot be closed: {e}"))?;
        Shape::new(GeometryKind::Body, closed.solid, None)?
    } else {
        Shape::new(GeometryKind::Surface, sheet, None)?
    };
    c.set(0, s.into_value());
    Ok(())
}

fn pipe_variable(c: &mut Call) -> Result<(), String> {
    let centre = chain_of(c, 0)?;
    let numbers = |i: usize| -> Result<Vec<f64>, String> {
        c.list(i)
            .iter()
            .map(|v| match kangal_artisan::convert(v, T::Number)? {
                Value::Number(x) => Ok(x),
                _ => unreachable!("converted to a number"),
            })
            .collect()
    };
    let mut at = numbers(2)?;
    // The default, one negative place: spread evenly.
    if matches!(at.as_slice(), [x] if *x < 0.0) {
        at.clear();
    }
    let law = RadiusLaw::new(&numbers(1)?, &at).map_err(|e| e.to_string())?;
    let cap = c.bool(3)?;
    let sheet =
        gsd::sweep_circle_law(&centre, &|s| law.at(s)).map_err(|e| surface_error("pipe", e))?;
    let s = if cap && !centre.closed {
        let closed = kangal_kernel::surface_solid::close(&sheet)
            .map_err(|e| format!("the pipe's ends cannot be closed: {e}"))?;
        Shape::new(GeometryKind::Body, closed.solid, None)?
    } else {
        Shape::new(GeometryKind::Surface, sheet, None)?
    };
    c.set(0, s.into_value());
    Ok(())
}

// ---- Divide surface ----

pub(crate) fn frame(grid: &FaceGrid, uv: DVec2) -> EPlane {
    let n = grid.normal(uv);
    let [du, dv] = grid.directions(uv);
    let x = if du.length() > 0.5 { du } else { dv };
    // Square to the normal (the u direction is not always square to v).
    let x = (x - n * x.dot(n))
        .try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector());
    EPlane {
        origin: grid.point(uv),
        x,
        y: n.cross(x),
    }
}

/// Samples per cell when lines are spaced by length.
const LENGTH_SAMPLES: usize = 64;

/// `n + 1` parameters over `range` that cut the curve `at` into `n` parts
/// of equal length (measured along a fine polyline, the parameter between
/// samples taken linearly). A curve of no length is cut by parameter.
fn length_lines(range: [f64; 2], n: usize, at: impl Fn(f64) -> DVec3) -> Vec<f64> {
    let m = LENGTH_SAMPLES * n.max(1);
    let ts: Vec<f64> = (0..=m)
        .map(|k| range[0] + (range[1] - range[0]) * k as f64 / m as f64)
        .collect();
    let mut run = vec![0.0f64; m + 1];
    for k in 1..=m {
        run[k] = run[k - 1] + at(ts[k - 1]).distance(at(ts[k]));
    }
    let total = run[m];
    (0..=n)
        .map(|i| {
            if !(total > tol::LINEAR) {
                return range[0] + (range[1] - range[0]) * i as f64 / n as f64;
            }
            let want = total * i as f64 / n as f64;
            let k = run.partition_point(|&r| r < want).clamp(1, m);
            let (a, b) = (run[k - 1], run[k]);
            let f = if b > a { (want - a) / (b - a) } else { 0.0 };
            ts[k - 1] + (ts[k] - ts[k - 1]) * f.clamp(0.0, 1.0)
        })
        .collect()
}

fn divide(c: &mut Call) -> Result<(), String> {
    let face = c.int(1)?;
    let (nu, nv) = (c.int(2)?, c.int(3)?);
    let centres = match c.option_text("at").as_str() {
        "corners" => false,
        "centres" => true,
        other => return Err(format!("'{other}' is not corners or centres")),
    };
    let by_length = match c.option_text("spacing").as_str() {
        "parameter" => false,
        "length" => true,
        other => return Err(format!("'{other}' is not parameter or length")),
    };
    if nu < 1 || nv < 1 {
        c.warn("a division needs at least one cell each way; nothing is made");
        return Ok(());
    }
    if nu.saturating_mul(nv) > MAX_CELLS {
        return Err(format!(
            "a division of {nu} x {nv} cells is above the limit of {MAX_CELLS}"
        ));
    }
    let grid = input_shape(c, 0, &[GeometryKind::Surface, GeometryKind::Body], |s| {
        let n = s.solid.faces.len();
        if face < 0 || face as usize >= n {
            return Err(format!(
                "there is no face {face}: the {} has {n} faces (0 to {})",
                s.kind.name(),
                n.saturating_sub(1)
            ));
        }
        FaceGrid::new(&s.solid, face as usize).map_err(|e| e.to_string())
    })?;
    let (u, v) = (grid.u(), grid.v());
    // The cell lines: equal steps of the parameters, or of the length
    // along the middle iso-curve each way.
    let (us, vs) = if by_length {
        let mid = DVec2::new(0.5 * (u[0] + u[1]), 0.5 * (v[0] + v[1]));
        (
            length_lines(u, nu as usize, |t| grid.point(DVec2::new(t, mid.y))),
            length_lines(v, nv as usize, |t| grid.point(DVec2::new(mid.x, t))),
        )
    } else {
        (
            (0..=nu)
                .map(|i| u[0] + (u[1] - u[0]) * i as f64 / nu as f64)
                .collect::<Vec<f64>>(),
            (0..=nv)
                .map(|j| v[0] + (v[1] - v[0]) * j as f64 / nv as f64)
                .collect::<Vec<f64>>(),
        )
    };
    // Position `i` (a cell line, or half way between two for a centre).
    let at = |lines: &[f64], i: f64| {
        let k = i.floor() as usize;
        if k + 1 >= lines.len() {
            lines[lines.len() - 1]
        } else {
            lines[k] + (lines[k + 1] - lines[k]) * (i - k as f64)
        }
    };
    let (mut points, mut normals, mut frames, mut uvs) =
        (Tree::new(), Tree::new(), Tree::new(), Tree::new());
    let (cols, rows, shift) = if centres {
        (nu, nv, 0.5)
    } else {
        (nu + 1, nv + 1, 0.0)
    };
    let mut off = 0usize;
    for i in 0..cols {
        if c.cancelled() {
            return Ok(());
        }
        let path = Path::new(&[i as u32]);
        let (mut p, mut n, mut f, mut q) = (vec![], vec![], vec![], vec![]);
        for j in 0..rows {
            let uv = DVec2::new(at(&us, i as f64 + shift), at(&vs, j as f64 + shift));
            if !grid.contains(uv) {
                off += 1;
                continue;
            }
            p.push(Value::Point(grid.point(uv)));
            n.push(Value::Vector(grid.normal(uv)));
            f.push(Value::Plane(frame(&grid, uv)));
            q.push(Value::Point(DVec3::new(uv.x, uv.y, 0.0)));
        }
        points.append(path.clone(), p);
        normals.append(path.clone(), n);
        frames.append(path.clone(), f);
        uvs.append(path, q);
    }
    let mut cells = Vec::new();
    let mut crossed = 0usize;
    for i in 0..nu {
        for j in 0..nv {
            if c.cancelled() {
                return Ok(());
            }
            let cu = [us[i as usize], us[i as usize + 1]];
            let cv = [vs[j as usize], vs[j as usize + 1]];
            match grid.cell(cu, cv).map_err(|e| e.to_string())? {
                Cell::Inside(sheet) => {
                    cells.push(Shape::new(GeometryKind::Surface, sheet, None)?.into_value())
                }
                Cell::Outside => {}
                Cell::Crossed => crossed += 1,
            }
        }
    }
    if off > 0 {
        c.warn(format!(
            "{off} points fall outside the face and are left out"
        ));
    }
    if crossed > 0 {
        c.warn(format!(
            "{crossed} cells are crossed by the face's boundary and are left out of 'cells'"
        ));
    }
    c.set_tree(0, points);
    c.set_tree(1, normals);
    c.set_tree(2, frames);
    c.set_tree(3, uvs);
    c.set_list(4, cells);
    Ok(())
}

/// The surface nodes, for the part's registry.
pub fn surface_nodes() -> Vec<NodeDef> {
    let g = Group::Surfaces;
    let tree = |name, ty, summary| {
        kangal_artisan::PortSpec::new(name, ty, kangal_artisan::Access::Tree, summary)
    };
    vec![
        node(
            "surface.extrude@1",
            "Extrude surface",
            g,
            "Pushes planar curves, open or closed, along a direction into a surface, as the Extrude surface tool does: a line gives a flat strip, a closed curve a tube open at both ends.",
            vec![
                list("curves", T::Curve, "The curves, all in one plane."),
                port("direction", T::Vector, "The direction; zero pushes along the plane's normal.")
                    .default(Value::Vector(DVec3::ZERO)),
                port("height", T::Number, "How far, in mm; negative goes the other way.")
                    .default(num(10.0)),
                port("symmetric", T::Bool, "Half the height on each side of the plane.")
                    .default(Value::Bool(false)),
            ],
            vec![port("surface", T::Surface, "The surface.")],
            vec![],
            extrude,
        ),
        node(
            "surface.sweep@1",
            "Sweep",
            g,
            "Sweeps a profile curve along a path curve, as an explicit Sweep does: the profile as it is placed (usually at the path's start) is carried along the path, turning with it.",
            vec![
                port("profile", T::Curve, "The profile, placed where the path starts."),
                port("path", T::Curve, "The path; its pieces meet end to end."),
            ],
            vec![port("surface", T::Surface, "The swept surface.")],
            vec![],
            sweep,
        ),
        node(
            "surface.pipe@1",
            "Pipe",
            g,
            "Sweeps a circle of a radius about a centre curve, as a circle Sweep does; the centre curve must be smooth (round its corners first). Capped, an open pipe is closed into a body.",
            vec![
                port("curve", T::Curve, "The centre curve, without sharp corners."),
                port("radius", T::Number, "The pipe's radius, in mm.").default(num(2.0)),
                port("cap", T::Bool, "Close the two ends into a body.")
                    .default(Value::Bool(false)),
            ],
            vec![port("geometry", T::Geometry, "The pipe: a surface, or a body when capped.")],
            vec![],
            pipe,
        ),
        node(
            "surface.divide@1",
            "Divide surface",
            g,
            "Divides one face of a surface or body into a grid of U x V cells over its parameters (or by equal lengths), and gives the points, normals and frames at the cell corners (or centres), one branch per U column, with the cells inside the face as surfaces. Points off a trimmed face are left out.",
            vec![
                port("surface", T::Geometry, "The surface or body."),
                port("face", T::Integer, "Which face (0 for a one-face surface).")
                    .default(Value::Integer(0)),
                port("u", T::Integer, "Cells along U.").default(Value::Integer(4)),
                port("v", T::Integer, "Cells along V.").default(Value::Integer(4)),
            ],
            vec![
                tree("points", T::Point, "The points, a branch per U column."),
                tree("normals", T::Vector, "The face's outward unit normal at each point."),
                tree("frames", T::Plane, "A plane at each point: x along U, its normal the face's."),
                tree("uv", T::Point, "The parameters of each point, as x and y."),
                list("cells", T::Surface, "The cells that lie inside the face, as surfaces."),
            ],
            vec![
                opt(
                    "at",
                    Value::Text("corners".into()),
                    "corners: the (U+1) x (V+1) cell corners; centres: the U x V cell centres.",
                ),
                opt(
                    "spacing",
                    Value::Text("parameter".into()),
                    "parameter: equal steps of the face's parameters; length: equal lengths along the face's middle curve each way (even cells on a face whose parameters run unevenly).",
                ),
            ],
            divide,
        ),
        node(
            "surface.pipe_variable@1",
            "Variable pipe",
            g,
            "Sweeps a circle about a smooth centre curve with a radius that changes along it: each radius at its place (a fraction of the curve's length, 0 at the start, 1 at the end; spread evenly when no places are given), a smooth step between them. Capped, an open pipe is closed into a body.",
            vec![
                port("curve", T::Curve, "The centre curve, without sharp corners."),
                list("radii", T::Number, "The radii, in mm, in order along the curve.")
                    .default(num(2.0)),
                list("at", T::Number, "Where each radius is, as fractions of the curve's length (0 to 1, growing); the default -1 spreads them evenly from start to end.")
                    .default(num(-1.0)),
                port("cap", T::Bool, "Close the two ends into a body.")
                    .default(Value::Bool(false)),
            ],
            vec![port("geometry", T::Geometry, "The pipe: a surface, or a body when capped.")],
            vec![],
            pipe_variable,
        ),
    ]
}
