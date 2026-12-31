// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids made from surfaces (docs/design/cutting-tools.md): the kernel of
//! Thick Surface ([`thicken`]) and Close Surface ([`close`]).
//!
//! **Thicken.** A sheet of several faces without sharp edges is moved both
//! ways as it hangs together and closed along its free edges
//! ([`crate::thicken_smooth`]). Otherwise every face of the sheet becomes a
//! slab between its offsets by `front` along its outward normal and `back`
//! against it, and the slabs are united. A planar face's slab is the prism of its boundary (lines,
//! arcs and circles) along the normal; a face of a cylinder, cone, sphere
//! or torus bounded by two meridians and two parallels (an extruded or
//! revolved line or arc, a sphere's band) is the revolution of its section
//! between the two offsets of the profile, closed square to the face.
//! A free-form (B-spline) face bounded by a rectangle of its parameters is
//! its patch offset both ways and closed by four ruled walls. Other faces
//! (trimmed free-form faces, faces with other boundaries) have no slab: one
//! alone is moved like a sheet without sharp edges, several with sharp edges
//! as a whole when their corners are to be mitred
//! ([`crate::thicken_smooth::thicken_mitred`]), else they are refused
//! ([`ThickenError::Unsupported`]). Slabs of faces that meet at an
//! angle overlap inside the corner and leave a notch outside it, unless
//! [`thicken_faces`] is asked to close it ([`crate::wall_corners`]).
//!
//! **Close.** A closed sheet becomes the solid it bounds. An open sheet is
//! closed first by a planar face on every free boundary that lies in a plane (a
//! tube gets its two end caps), and by the surface of a Fill
//! ([`crate::gsd_surface::fill`]) on one that is not. The filled cap is bounded
//! by the sheet's own edges; a Fill whose boundary strays from them past the
//! tolerance leaves an invalid solid, refused.

use crate::boolean::{unite, BooleanError, BooleanResult};
use crate::brep::{BodyKind, CoEdge, Face, FaceId, Lump, Solid};
use crate::check::{check_sheet, check_solid, Defect};
use crate::curve::Curve;
use crate::geom::Plane;
use crate::prism::{prism, FaceTag};
use crate::profile::{find_loops, regions, Curve2, Loop, Region};
use crate::revolve::revolve;
use crate::surface::Surface;
use crate::tess::{tessellate, tessellate_with};
use crate::thicken_smooth::{thicken_mitred, thicken_smooth};
use crate::tol;
use crate::wall_corners::{self, WallCorners};
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;
use std::fmt;

/// Why a sheet could not be thickened.
#[derive(Clone, Debug, PartialEq)]
pub enum ThickenError {
    /// Not a sheet, or a sheet without faces.
    NotSheet,
    InvalidInput(Vec<Defect>),
    /// `front + back` is not positive.
    BadThickness,
    /// Face `face` is of a kind the slabs do not handle yet.
    Unsupported {
        face: FaceId,
    },
    /// The inner side of a cylindrical face would pass its axis.
    TooThick {
        face: FaceId,
    },
    /// An outer corner at face `face` cannot be closed as asked.
    Corner {
        face: FaceId,
        what: &'static str,
    },
    /// The wall runs into itself at these faces, or one of them vanishes.
    DoesNotFit {
        faces: Vec<FaceId>,
    },
    /// The slabs could not be united.
    Boolean(BooleanError),
}

impl fmt::Display for ThickenError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThickenError::NotSheet => write!(f, "not a sheet"),
            ThickenError::InvalidInput(d) => write!(f, "invalid sheet: {}", crate::check::said(d)),
            ThickenError::BadThickness => write!(f, "the two offsets give no thickness"),
            ThickenError::Unsupported { face } => write!(f, "face {face} cannot be thickened yet"),
            ThickenError::TooThick { face } => write!(f, "face {face}: offset past the axis"),
            ThickenError::Corner { face, what } => write!(f, "a corner at face {face}: {what}"),
            ThickenError::DoesNotFit { faces } => {
                write!(f, "the wall does not fit at faces {faces:?}")
            }
            ThickenError::Boolean(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for ThickenError {}

/// What made a face of a thickened sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlabFace {
    /// The offset of sheet face `face` in front (along its normal).
    Front { face: FaceId },
    /// The offset behind.
    Back { face: FaceId },
    /// A side of the slab of `face`: the `k`-th boundary curve.
    Side { face: FaceId, k: usize },
}

/// A thickened sheet: the solid and, for each of its faces, what made it.
#[derive(Clone, Debug, PartialEq)]
pub struct Thickened {
    pub solid: Solid,
    pub faces: Vec<SlabFace>,
}

/// The boundary of a planar face as profile curves in `plane`.
fn planar_curves(sheet: &Solid, face: &Face, plane: &Plane) -> Option<Vec<Curve2>> {
    let n = plane.normal();
    let mut out = Vec::new();
    for ce in face.loops.iter().flatten() {
        let e = &sheet.edges[ce.edge];
        match &e.curve {
            Curve::Line(_) => out.push(Curve2::Line {
                a: plane.project(e.eval(e.t0)),
                b: plane.project(e.eval(e.t1)),
            }),
            Curve::Circle(c) => {
                if c.normal().cross(n).length() > 1e-9 {
                    return None;
                }
                let center = plane.project(c.center);
                if e.is_closed() || (e.t1 - e.t0) >= TAU - 1e-9 {
                    out.push(Curve2::Circle {
                        center,
                        radius: c.radius,
                    });
                } else {
                    let (a, b) = (plane.project(e.eval(e.t0)), plane.project(e.eval(e.t1)));
                    // Counter-clockwise in the plane's frame.
                    let (start, end) = if c.normal().dot(n) > 0.0 {
                        (a, b)
                    } else {
                        (b, a)
                    };
                    out.push(Curve2::Arc { center, start, end });
                }
            }
            _ => return None,
        }
    }
    Some(out)
}

/// The slab of planar face `f`.
fn planar_slab(
    sheet: &Solid,
    f: FaceId,
    front: f64,
    back: f64,
) -> Result<(Solid, Vec<SlabFace>), ThickenError> {
    let face = &sheet.faces[f];
    let plane = face.plane().ok_or(ThickenError::Unsupported { face: f })?;
    let curves = planar_curves(sheet, face, &plane).ok_or(ThickenError::Unsupported { face: f })?;
    let loops: Vec<Loop> = find_loops(&curves, 10.0 * tol::LINEAR);
    let regs: Vec<Region> = regions(&loops);
    if regs.len() != 1 {
        return Err(ThickenError::Unsupported { face: f });
    }
    let (solid, tags) = prism(&plane, &regs, -back, front);
    let faces = tags
        .iter()
        .map(|t| match t {
            FaceTag::StartCap { .. } => SlabFace::Back { face: f },
            FaceTag::EndCap { .. } => SlabFace::Front { face: f },
            FaceTag::Side { curve } => SlabFace::Side { face: f, k: *curve },
        })
        .collect();
    Ok((solid, faces))
}

/// The slab of face `f` of a surface of revolution (a cylinder, cone,
/// sphere or torus) bounded by two meridians and two parallels (an
/// extruded or revolved arc, a sphere's band, ...; the whole turn too): its
/// section in the meridian half-plane at the first meridian, between the
/// profile offset by `front` along the outward normal and by `back`
/// against it and closed by the normals at the two parallels, turned about
/// the axis over the face's angle. The normals at the parallels make the
/// slab's sides square to the face, as a Thick Surface's sides are.
fn revolution_slab(
    sheet: &Solid,
    f: FaceId,
    front: f64,
    back: f64,
) -> Result<(Solid, Vec<SlabFace>), ThickenError> {
    let face = &sheet.faces[f];
    let unsupported = ThickenError::Unsupported { face: f };
    let (frame, centre) = match &face.surface {
        Surface::Cylinder(c) => (c.frame, None),
        Surface::Cone(c) => (c.frame, None),
        Surface::Sphere(s) => (s.frame, Some((DVec2::ZERO, s.radius))),
        Surface::Torus(t) => (t.frame, Some((DVec2::new(t.major, 0.0), t.minor))),
        _ => return Err(unsupported),
    };
    let chart = crate::boolean::chart::FaceChart::new(&sheet.vertices, &sheet.edges, face)
        .map_err(|_| ThickenError::Unsupported { face: f })?;
    let (lo, hi) = (chart.lo, chart.hi);
    let span = hi - lo;
    // A rectangle in the parameter plane: its area fills the bounds.
    let area: f64 = chart
        .polys
        .iter()
        .map(|p| crate::boolean::chart::area(p))
        .sum::<f64>()
        .abs();
    if span.x <= tol::PARAM
        || span.y <= tol::PARAM
        || (centre.is_some() && span.y >= TAU - tol::PARAM)
        || (area - span.x * span.y).abs() > 1e-6 * span.x * span.y
    {
        return Err(unsupported);
    }
    let (s, co) = lo.x.sin_cos();
    let radial = frame.x * co + frame.y * s;
    let plane = Plane {
        origin: frame.origin,
        x: radial,
        y: frame.z,
    };
    let to_2d = |p: DVec3| {
        let d = p - frame.origin;
        DVec2::new(d.dot(radial), d.dot(frame.z))
    };
    // The profile point and the outward normal (in the half-plane) at `v`:
    // square to the profile's tangent (defined at a pole too, where the
    // surface normal is not), on the side of the face's outward normal at
    // the middle parallel.
    let to_dir = |d: DVec3| DVec2::new(d.dot(radial), d.dot(frame.z));
    let tangent = |v: f64| to_dir(face.surface.d1(DVec2::new(lo.x, v))[1]).normalize_or_zero();
    let mid = 0.5 * (lo.y + hi.y);
    let outward = face.surface.normal(DVec2::new(lo.x, mid));
    let outward = to_dir(if face.reversed { -outward } else { outward });
    let sign = if tangent(mid).perp().dot(outward) >= 0.0 {
        1.0
    } else {
        -1.0
    };
    let at = |v: f64| {
        let p = to_2d(face.surface.eval(DVec2::new(lo.x, v)));
        (p, tangent(v).perp() * sign)
    };
    let (p0, n0) = at(lo.y);
    let (p1, n1) = at(hi.y);
    if n0 == DVec2::ZERO || n1 == DVec2::ZERO {
        return Err(unsupported);
    }
    // A point on the axis (a pole) is put exactly on it.
    let snap = |q: DVec2| {
        if q.x.abs() <= tol::LINEAR {
            DVec2::new(0.0, q.y)
        } else {
            q
        }
    };
    let (f0, f1) = (snap(p0 + n0 * front), snap(p1 + n1 * front));
    let (b0, b1) = (snap(p0 - n0 * back), snap(p1 - n1 * back));
    // Nothing of the section may reach past the axis.
    if [f0, f1, b0, b1].iter().any(|q| q.x < -tol::LINEAR) {
        return Err(ThickenError::TooThick { face: f });
    }
    // An offset arc runs counter-clockwise from the lower parallel when
    // it lies on the side of the profile away from the centre (the
    // offset grows the circle), clockwise otherwise.
    let arc = |a: DVec2, b: DVec2| -> Result<Curve2, ThickenError> {
        let (c, _) = centre.ok_or(ThickenError::Unsupported { face: f })?;
        let r = a.distance(c);
        if r <= 10.0 * tol::LINEAR {
            return Err(ThickenError::TooThick { face: f });
        }
        let ccw = (p1 - c).perp_dot(p0 - c) < 0.0;
        Ok(if ccw {
            Curve2::Arc {
                center: c,
                start: a,
                end: b,
            }
        } else {
            Curve2::Arc {
                center: c,
                start: b,
                end: a,
            }
        })
    };
    let side = |a: DVec2, b: DVec2| -> Result<Curve2, ThickenError> {
        if centre.is_some() {
            arc(a, b)
        } else {
            Ok(Curve2::Line { a, b })
        }
    };
    // Curve 0 the side at the lower parallel, 1 the front, 2 the side at
    // the upper parallel, 3 the back.
    let curves = vec![
        Curve2::Line { a: b0, b: f0 },
        side(f0, f1)?,
        Curve2::Line { a: f1, b: b1 },
        side(b0, b1)?,
    ];
    let loops: Vec<Loop> = find_loops(&curves, 10.0 * tol::LINEAR);
    let regs: Vec<Region> = regions(&loops);
    if regs.len() != 1 {
        return Err(unsupported);
    }
    let angle = span.x.min(TAU);
    let (solid, tags) = revolve(&plane, &regs, DVec2::ZERO, DVec2::Y, angle)
        .map_err(|_| ThickenError::Unsupported { face: f })?;
    let faces = tags
        .iter()
        .map(|t| match t {
            FaceTag::Side { curve: 1 } => SlabFace::Front { face: f },
            FaceTag::Side { curve: 3 } => SlabFace::Back { face: f },
            FaceTag::Side { curve } => SlabFace::Side { face: f, k: *curve },
            FaceTag::StartCap { .. } => SlabFace::Side { face: f, k: 4 },
            FaceTag::EndCap { .. } => SlabFace::Side { face: f, k: 5 },
        })
        .collect();
    Ok((solid, faces))
}

/// The slab of a free-form face `f` (a B-spline surface) bounded by a rectangle
/// of its parameters (a patch of Fill, Sweep, Multi-sections, or a sub-patch):
/// the patch offset in front and behind ([`crate::shell::offset_surface`],
/// fitted within its tolerance) and closed by four walls, each the Coons patch
/// of the two offset boundary curves and the straight lines between their ends
/// (a ruled surface).
fn bspline_slab(
    sheet: &Solid,
    f: FaceId,
    front: f64,
    back: f64,
) -> Result<(Solid, Vec<SlabFace>), ThickenError> {
    use crate::bspline::{coons, BsplineCurve};
    use std::sync::Arc;
    let face = &sheet.faces[f];
    let unsupported = ThickenError::Unsupported { face: f };
    let Surface::Bspline(b) = &face.surface else {
        return Err(unsupported);
    };
    let chart = crate::boolean::chart::FaceChart::new(&sheet.vertices, &sheet.edges, face)
        .map_err(|_| ThickenError::Unsupported { face: f })?;
    let (lo, hi) = (chart.lo, chart.hi);
    let span = hi - lo;
    let area: f64 = chart
        .polys
        .iter()
        .map(|p| crate::boolean::chart::area(p))
        .sum::<f64>()
        .abs();
    if span.x <= tol::PARAM
        || span.y <= tol::PARAM
        || (area - span.x * span.y).abs() > 1e-6 * span.x * span.y
    {
        return Err(unsupported);
    }
    let patch = b
        .sub_patch([lo.x, hi.x], [lo.y, hi.y])
        .map_err(|_| ThickenError::Unsupported { face: f })?;
    let patch = Surface::Bspline(Arc::new(patch));
    // Along the face's outward normal: the surface's, or against it.
    let sign = if face.reversed { -1.0 } else { 1.0 };
    let offset = |d: f64| -> Result<Arc<crate::bspline::BsplineSurface>, ThickenError> {
        if d.abs() <= tol::LINEAR {
            if let Surface::Bspline(p) = &patch {
                return Ok(p.clone());
            }
        }
        match crate::shell::offset_surface(&patch, sign * d) {
            // A fitted offset may run on past the patch (its extension, for
            // shell walls to grow into); with the same parameters over the
            // patch's domain, it is cut back to that.
            Ok(Surface::Bspline(p)) => {
                let [du, dv] = match &patch {
                    Surface::Bspline(b) => b.domain(),
                    _ => p.domain(),
                };
                if p.domain() == [du, dv] {
                    Ok(p)
                } else {
                    p.sub_patch(du, dv)
                        .map(Arc::new)
                        .map_err(|_| ThickenError::Unsupported { face: f })
                }
            }
            Ok(_) => Err(ThickenError::Unsupported { face: f }),
            Err(_) => Err(ThickenError::TooThick { face: f }),
        }
    };
    let (fs, bs) = (offset(front)?, offset(-back)?);
    let mut s = Solid::default();
    // Corners `[i][j]` at u = lo/hi (i) and v = lo/hi (j) of each side.
    let corners = |p: &crate::bspline::BsplineSurface| -> [[DVec3; 2]; 2] {
        let [du, dv] = p.domain();
        [0, 1].map(|i| [0, 1].map(|j| p.eval(DVec2::new(du[i], dv[j]))))
    };
    let (fc, bc) = (corners(&fs), corners(&bs));
    let fv = fc.map(|row| row.map(|p| s.add_vertex(p)));
    let bv = bc.map(|row| row.map(|p| s.add_vertex(p)));
    // The four boundary curves of a side: v = lo, u = hi, v = hi, u = lo,
    // each run with its parameter increasing.
    let isos = |p: &crate::bspline::BsplineSurface| -> Result<[BsplineCurve; 4], ThickenError> {
        let [du, dv] = p.domain();
        Ok([
            p.iso(1, dv[0])
                .map_err(|_| ThickenError::Unsupported { face: f })?,
            p.iso(0, du[1])
                .map_err(|_| ThickenError::Unsupported { face: f })?,
            p.iso(1, dv[1])
                .map_err(|_| ThickenError::Unsupported { face: f })?,
            p.iso(0, du[0])
                .map_err(|_| ThickenError::Unsupported { face: f })?,
        ])
    };
    let (fi, bi) = (isos(&fs)?, isos(&bs)?);
    // Ends of boundary k: (i, j) of its start and of its end.
    const ENDS: [[(usize, usize); 2]; 4] = [
        [(0, 0), (1, 0)],
        [(1, 0), (1, 1)],
        [(0, 1), (1, 1)],
        [(0, 0), (0, 1)],
    ];
    let add_iso = |s: &mut Solid, c: &BsplineCurve, v: &[[usize; 2]; 2], k: usize| {
        let [(i0, j0), (i1, j1)] = ENDS[k];
        s.add_edge(
            Curve::Bspline(Arc::new(c.clone())),
            c.domain(),
            v[i0][j0],
            v[i1][j1],
            false,
        )
    };
    let fe: Vec<usize> = (0..4).map(|k| add_iso(&mut s, &fi[k], &fv, k)).collect();
    let be: Vec<usize> = (0..4).map(|k| add_iso(&mut s, &bi[k], &bv, k)).collect();
    // The lines from each front corner to the back one.
    let mut lines = [[0usize; 2]; 2];
    let mut line_curves: [[Option<BsplineCurve>; 2]; 2] = Default::default();
    for i in 0..2 {
        for j in 0..2 {
            let (a, z) = (fc[i][j], bc[i][j]);
            if a.distance(z) <= 10.0 * tol::LINEAR {
                return Err(ThickenError::BadThickness);
            }
            lines[i][j] = s.add_edge(
                Curve::Line(crate::curve::Line::through(a, z)),
                [0.0, a.distance(z)],
                fv[i][j],
                bv[i][j],
                false,
            );
            line_curves[i][j] = Some(
                BsplineCurve::line_segment(a, z, 0.0, 1.0)
                    .map_err(|_| ThickenError::Unsupported { face: f })?,
            );
        }
    }
    let mut tags = Vec::new();
    let quad = |e: [usize; 4]| {
        vec![
            CoEdge::fwd(e[0]),
            CoEdge::fwd(e[1]),
            CoEdge::rev(e[2]),
            CoEdge::rev(e[3]),
        ]
    };
    let mut faces = Vec::new();
    faces.push(s.add_face(
        Surface::Bspline(fs.clone()),
        false,
        vec![quad([fe[0], fe[1], fe[2], fe[3]])],
    ));
    tags.push(SlabFace::Front { face: f });
    faces.push(s.add_face(
        Surface::Bspline(bs.clone()),
        false,
        vec![quad([be[0], be[1], be[2], be[3]])],
    ));
    tags.push(SlabFace::Back { face: f });
    for k in 0..4 {
        let [(i0, j0), (i1, j1)] = ENDS[k];
        let d0 = line_curves[i0][j0].as_ref().expect("made");
        let d1 = line_curves[i1][j1].as_ref().expect("made");
        let wall =
            coons(&fi[k], &bi[k], d0, d1).map_err(|_| ThickenError::Unsupported { face: f })?;
        faces.push(s.add_face(
            Surface::Bspline(Arc::new(wall)),
            false,
            vec![quad([fe[k], lines[i1][j1], be[k], lines[i0][j0]])],
        ));
        tags.push(SlabFace::Side { face: f, k });
    }
    s.add_lump(faces);
    crate::body::assign_shells(&mut s);
    crate::body::orient_sheet(&mut s).map_err(|_| ThickenError::Unsupported { face: f })?;
    let mut probe = s.clone();
    probe.lumps = vec![Lump {
        shells: (0..probe.shells.len()).collect(),
    }];
    if inside_out(&probe) {
        s.invert_faces();
    }
    s.lumps = vec![Lump {
        shells: (0..s.shells.len()).collect(),
    }];
    check_solid(&s).map_err(|_| ThickenError::Unsupported { face: f })?;
    Ok((s, tags))
}

/// The sheet thickened by `front` along the outward normal of its faces
/// and `back` against it (either may be 0 or negative, their sum must be
/// positive).
pub fn thicken(sheet: &Solid, front: f64, back: f64) -> Result<Thickened, ThickenError> {
    even(sheet, front, back, WallCorners::Open)
}

/// The same thickness everywhere.
fn even(
    sheet: &Solid,
    front: f64,
    back: f64,
    corners: WallCorners,
) -> Result<Thickened, ThickenError> {
    if sheet.kind() != Some(BodyKind::Sheet) || sheet.faces.is_empty() {
        return Err(ThickenError::NotSheet);
    }
    check_sheet(sheet).map_err(ThickenError::InvalidInput)?;
    if !(front + back).is_finite() || front + back <= 10.0 * tol::LINEAR {
        return Err(ThickenError::BadThickness);
    }
    let all = vec![[front, back]; sheet.faces.len()];
    // A single face has a slab of its own kind; several, or one that has
    // none, are moved as they hang together, and only a sheet with sharp
    // edges is put together from slabs.
    if sheet.faces.len() == 1 {
        return match slabs(sheet, &all, corners) {
            Err(ThickenError::Unsupported { .. }) => thicken_smooth(sheet, front, back),
            made => made,
        };
    }
    match thicken_smooth(sheet, front, back) {
        Err(ThickenError::Unsupported { .. }) => with_corners(sheet, &all, corners),
        made => made,
    }
}

/// [`thicken`] with offsets of their own (front, back) for the faces `own`:
/// the slabs of the faces, each as thick as it is asked for, united. Where
/// two thicknesses meet there is a step; `corners` says how the outer side of
/// an angle is closed.
pub fn thicken_faces(
    sheet: &Solid,
    front: f64,
    back: f64,
    own: &[(FaceId, [f64; 2])],
    corners: WallCorners,
) -> Result<Thickened, ThickenError> {
    let mut all = vec![[front, back]; sheet.faces.len()];
    for &(f, offsets) in own {
        *all.get_mut(f)
            .ok_or(ThickenError::Unsupported { face: f })? = offsets;
    }
    if all.windows(2).all(|w| w[0] == w[1]) {
        let [front, back] = all.first().copied().unwrap_or([front, back]);
        return even(sheet, front, back, corners);
    }
    if sheet.kind() != Some(BodyKind::Sheet) {
        return Err(ThickenError::NotSheet);
    }
    check_sheet(sheet).map_err(ThickenError::InvalidInput)?;
    let thick = |[f, b]: &[f64; 2]| (f + b).is_finite() && f + b > 10.0 * tol::LINEAR;
    if !all.iter().all(thick) {
        return Err(ThickenError::BadThickness);
    }
    with_corners(sheet, &all, corners)
}

/// The wall on a sheet with sharp edges: put together from the slabs of its
/// faces, or, where a face has none or a corner runs along a free curve, with
/// all its faces moved at once. That closes the corners by a mitre, so it is
/// only done when one is asked for.
fn with_corners(
    sheet: &Solid,
    offsets: &[[f64; 2]],
    corners: WallCorners,
) -> Result<Thickened, ThickenError> {
    let first = match slabs(sheet, offsets, corners) {
        Err(e) if corners == WallCorners::Mitred => e,
        made => return made,
    };
    thicken_mitred(sheet, offsets).map_err(|e| match (&first, &e) {
        // The slabs say more about what stands in the way.
        (ThickenError::Corner { .. } | ThickenError::TooThick { .. }, _)
        | (_, ThickenError::Unsupported { .. }) => first.clone(),
        _ => e,
    })
}

/// The slabs of the faces, each with its offsets (front, back), united with
/// the pieces at the outer corners.
fn slabs(
    sheet: &Solid,
    offsets: &[[f64; 2]],
    corners: WallCorners,
) -> Result<Thickened, ThickenError> {
    let mut made = wall_corners::pieces(sheet, offsets, corners)?;
    for (f, &[front, back]) in offsets.iter().enumerate() {
        made.push(match sheet.faces[f].surface {
            Surface::Plane(_) => planar_slab(sheet, f, front, back)?,
            Surface::Cylinder(_) | Surface::Cone(_) | Surface::Sphere(_) | Surface::Torus(_) => {
                revolution_slab(sheet, f, front, back)?
            }
            Surface::Bspline(_) => bspline_slab(sheet, f, front, back)?,
            _ => return Err(ThickenError::Unsupported { face: f }),
        });
    }
    let mut acc: Option<Thickened> = None;
    for (slab, faces) in made {
        acc = Some(match acc {
            None => Thickened { solid: slab, faces },
            Some(a) => match unite(&a.solid, &slab).map_err(ThickenError::Boolean)? {
                BooleanResult::Empty => return Err(ThickenError::BadThickness),
                BooleanResult::Solid { solid, history } => {
                    let faces = history
                        .faces
                        .iter()
                        .map(|o| match o.source.operand {
                            crate::boolean::Operand::A => a.faces[o.source.face],
                            crate::boolean::Operand::B => faces[o.source.face],
                        })
                        .collect();
                    Thickened { solid, faces }
                }
            },
        });
    }
    acc.ok_or(ThickenError::NotSheet)
}

/// Why a sheet could not be closed.
#[derive(Clone, Debug, PartialEq)]
pub enum CloseError {
    NotSheet,
    InvalidInput(Vec<Defect>),
    /// A free boundary does not lie in a plane, or does not form loops.
    OpenBoundary,
    /// The closed shell does not bound a valid solid.
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for CloseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            CloseError::NotSheet => write!(f, "not a sheet"),
            CloseError::InvalidInput(d) => write!(f, "invalid sheet: {}", crate::check::said(d)),
            CloseError::OpenBoundary => write!(f, "a free boundary is not planar"),
            CloseError::InvalidResult(d) => write!(f, "invalid result: {}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for CloseError {}

/// A closed sheet: the solid and how many caps were added (the faces after
/// the sheet's own, which keep their indices).
#[derive(Clone, Debug, PartialEq)]
pub struct Closed {
    pub solid: Solid,
    pub caps: usize,
}

/// The loops of the free boundary, each as the co-edges a cap uses (the
/// free edges the other way round), in order.
fn free_loops(s: &Solid) -> Result<Vec<Vec<CoEdge>>, CloseError> {
    let free = s.free_edges();
    let mut caps: Vec<CoEdge> = Vec::new();
    for face in &s.faces {
        for ce in face.loops.iter().flatten() {
            if free.contains(&ce.edge) {
                caps.push(CoEdge {
                    edge: ce.edge,
                    reversed: !ce.reversed,
                });
            }
        }
    }
    let mut used = vec![false; caps.len()];
    let mut loops = Vec::new();
    for i in 0..caps.len() {
        if used[i] {
            continue;
        }
        used[i] = true;
        let first = s.coedge_start(caps[i]);
        let mut lp = vec![caps[i]];
        let mut at = s.coedge_end(caps[i]);
        while at != first {
            let next = (0..caps.len())
                .find(|&j| !used[j] && s.coedge_start(caps[j]) == at)
                .ok_or(CloseError::OpenBoundary)?;
            used[next] = true;
            lp.push(caps[next]);
            at = s.coedge_end(caps[next]);
        }
        loops.push(lp);
    }
    Ok(loops)
}

/// Points along a loop, in its direction.
fn loop_points(s: &Solid, lp: &[CoEdge]) -> Vec<DVec3> {
    let mut pts = Vec::new();
    for ce in lp {
        let e = &s.edges[ce.edge];
        let n = if matches!(e.curve, Curve::Line(_)) {
            1
        } else {
            16
        };
        for k in 0..n {
            let t = k as f64 / n as f64;
            let t = if ce.reversed { 1.0 - t } else { t };
            pts.push(e.eval(e.t0 + (e.t1 - e.t0) * t));
        }
    }
    pts
}

/// The area vector of a closed polygon (Newell): its direction is the
/// normal about which the polygon runs counter-clockwise.
fn area_vector(pts: &[DVec3]) -> DVec3 {
    let mut a = DVec3::ZERO;
    for k in 0..pts.len() {
        a += pts[k].cross(pts[(k + 1) % pts.len()]);
    }
    0.5 * a
}

/// A cap on the non-planar loop `lp` (co-edges of `s`, running counter-
/// clockwise about `area`, its area vector): the surface of
/// Surface Design's Fill of the loop
/// ([`crate::gsd_surface::fill`], a Coons patch of four sides), bounded by
/// the loop's own edges, facing the side `area` points to.
fn fill_cap(s: &mut Solid, lp: &[CoEdge], area: DVec3) -> Result<(), CloseError> {
    let pieces: Vec<crate::wireframe::Piece> = lp
        .iter()
        .map(|ce| {
            let e = &s.edges[ce.edge];
            let range = if ce.reversed {
                [e.t1, e.t0]
            } else {
                [e.t0, e.t1]
            };
            (e.curve.clone(), range)
        })
        .collect();
    let chain = crate::gsd_surface::chain(&pieces).map_err(|_| CloseError::OpenBoundary)?;
    let filled = crate::gsd_surface::fill(&chain).map_err(|_| CloseError::OpenBoundary)?;
    let [face] = &filled.faces[..] else {
        return Err(CloseError::OpenBoundary);
    };
    // The patch's normal at an inner point against the loop's turn.
    let chart = crate::boolean::chart::FaceChart::new(&filled.vertices, &filled.edges, face)
        .map_err(|_| CloseError::OpenBoundary)?;
    let mid = 0.5 * (chart.lo + chart.hi);
    let reversed = face.surface.normal(mid).dot(area) < 0.0;
    s.add_face(face.surface.clone(), reversed, vec![lp.to_vec()]);
    Ok(())
}

/// Segments per turn of the light meshes [`inside_out`] tries first.
const LIGHT_SEGMENTS: [usize; 2] = [12, 24];

/// Whether the closed shells of `probe` (each consistently oriented) face
/// inward: their mesh encloses a negative volume. A light mesh decides when its
/// volume is clearly away from zero: the chord error, and with it the volume
/// error, falls with the square of the segment count, so the change from the
/// coarser to the finer light mesh bounds the finer one's error (a third of
/// it); the sign is taken when the volume is over six times that. Otherwise
/// (thin walls, where the mesh error could reach the volume) the display mesh
/// decides, which takes long on the tube faces of a thin pipe.
fn inside_out(probe: &Solid) -> bool {
    let [coarse, finer] = LIGHT_SEGMENTS.map(|n| tessellate_with(probe, n).volume());
    if coarse.signum() == finer.signum() && finer.abs() > 2.0 * (coarse - finer).abs() {
        return finer < 0.0;
    }
    tessellate(probe).volume() < 0.0
}

/// The sheet filled into a solid: closed as it is, or after caps on its free
/// boundaries: planar ones, or filled ones where a boundary is not planar.
pub fn close(sheet: &Solid) -> Result<Closed, CloseError> {
    closed(sheet, true)
}

/// [`close`] with planar caps only: a boundary that is not planar is refused.
pub(crate) fn close_flat(sheet: &Solid) -> Result<Closed, CloseError> {
    closed(sheet, false)
}

fn closed(sheet: &Solid, may_fill: bool) -> Result<Closed, CloseError> {
    if sheet.kind() != Some(BodyKind::Sheet) || sheet.faces.is_empty() {
        return Err(CloseError::NotSheet);
    }
    check_sheet(sheet).map_err(CloseError::InvalidInput)?;
    let mut s = sheet.clone();
    let loops = free_loops(&s)?;
    // Each loop's plane: a point, the unit area normal and the area. A
    // loop that is not planar gets a filled cap of its own.
    let mut planes = Vec::new();
    let mut done = vec![false; loops.len()];
    let mut caps = 0;
    for (i, lp) in loops.iter().enumerate() {
        let pts = loop_points(&s, lp);
        let a = area_vector(&pts);
        let c = pts.iter().copied().sum::<DVec3>() / pts.len() as f64;
        let off = a.try_normalize().map(|n| {
            pts.iter()
                .map(|p| (*p - c).dot(n).abs())
                .fold(0.0, f64::max)
        });
        match off {
            Some(off) if off <= 10.0 * tol::LINEAR => {}
            _ if !may_fill => return Err(CloseError::OpenBoundary),
            _ => {
                fill_cap(&mut s, lp, a)?;
                done[i] = true;
                caps += 1;
            }
        }
        planes.push((c, a.normalize_or_zero(), a.length()));
    }
    // Loops in one plane make one cap: the largest is its outer loop, the
    // others (running the other way) its holes.
    let mut order: Vec<usize> = (0..loops.len()).collect();
    order.sort_by(|&a, &b| planes[b].2.total_cmp(&planes[a].2));
    for &i in &order {
        if done[i] {
            continue;
        }
        done[i] = true;
        let (c, n, _) = planes[i];
        let mut cap_loops = vec![loops[i].clone()];
        for &j in &order {
            if done[j] {
                continue;
            }
            let (cj, nj, _) = planes[j];
            if nj.dot(n) < -1.0 + 1e-9 && (cj - c).dot(n).abs() <= 10.0 * tol::LINEAR {
                done[j] = true;
                cap_loops.push(loops[j].clone());
            }
        }
        let x = n.any_orthonormal_vector();
        let plane = Plane {
            origin: c,
            x,
            y: n.cross(x),
        };
        s.add_face(Surface::Plane(plane), false, cap_loops);
        caps += 1;
    }
    crate::body::assign_shells(&mut s);
    // Outward: a shell of negative volume is inside out.
    let mut probe = s.clone();
    probe.lumps = (0..probe.shells.len())
        .map(|k| Lump { shells: vec![k] })
        .collect();
    if inside_out(&probe) {
        s.invert_faces();
    }
    s.lumps = (0..s.shells.len())
        .map(|k| Lump { shells: vec![k] })
        .collect();
    check_solid(&s).map_err(CloseError::InvalidResult)?;
    Ok(Closed { solid: s, caps })
}

#[cfg(test)]
#[path = "surface_solid_tests.rs"]
mod tests;
