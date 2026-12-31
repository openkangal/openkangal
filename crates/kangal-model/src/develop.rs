// SPDX-License-Identifier: AGPL-3.0-or-later
//! Develop of Surface Design (docs/design/develop.md): flat curves
//! wrapped onto a surface that bends in one direction, and curves of such a
//! surface unrolled into a plane. Lengths and angles stay.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::develop::stretch::{FlatSkin, StretchError};
use kangal_kernel::develop::{self as kd, DevelopError, Rolled};
use kangal_kernel::geom::Plane;
use kangal_kernel::surface::Surface;
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};

/// Which way curves go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DevelopWay {
    /// From a plane onto the surface.
    #[default]
    Wrap,
    /// From the surface into a plane.
    Unroll,
}

impl DevelopWay {
    pub const ALL: [DevelopWay; 2] = [DevelopWay::Wrap, DevelopWay::Unroll];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] = &["opt_develop_wrap", "opt_develop_unroll"];
}

/// Curves developed. The flat side lies against the surface with the plane's
/// origin on `point` and its first axis along `direction`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GsdDevelop {
    #[serde(default)]
    pub way: DevelopWay,
    /// Unrolling with `stretch` it may be absent.
    pub curve: Option<Reference>,
    /// One face, or a surface of one face.
    pub surface: Option<Reference>,
    /// The flat side. `None`: the plane of the sketch the curve is of, else
    /// the plane it lies in; unrolling, the tangent plane at `point`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plane: Option<Reference>,
    /// `None`: the place of the surface nearest to the plane's origin;
    /// unrolling, where the curve starts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub point: Option<Reference>,
    /// `None`: the plane's first axis; unrolling, across the rulings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// The flat side seen from its other face: the picture mirrored.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub mirrored: bool,
    /// The surface bends two ways: laid flat with the least stretch. Without a
    /// curve the outline of the surface is unrolled.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stretch: Option<LeastStretch>,
}

/// How a surface that bends two ways is laid flat.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LeastStretch {
    /// A curve on the surface along which lengths stay.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub keep: Option<Reference>,
}

impl GsdDevelop {
    fn refs(&self) -> impl Iterator<Item = &Reference> {
        [
            &self.curve,
            &self.surface,
            &self.plane,
            &self.point,
            &self.direction,
        ]
        .into_iter()
        .flatten()
        .chain(self.stretch.iter().flat_map(|s| &s.keep))
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.refs().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [
            &mut self.curve,
            &mut self.surface,
            &mut self.plane,
            &mut self.point,
            &mut self.direction,
        ]
        .into_iter()
        .flatten()
        .chain(self.stretch.iter_mut().flat_map(|s| &mut s.keep))
    }
}

fn failed(e: DevelopError) -> Failure {
    let key = match &e {
        DevelopError::NotDevelopable => "err_develop_surface",
        DevelopError::Stretches { share } => {
            return Failure {
                key: "err_develop_stretch",
                detail: Some(Detail::raw(format!("{:.3} %", share * 100.0))),
            }
        }
        DevelopError::FlatPart => "err_develop_flat",
        DevelopError::Unread => "err_develop_rulings",
        DevelopError::BadPoint => "err_develop_point",
        DevelopError::BadDirection => "err_develop_direction",
        DevelopError::Off { distance, .. } => {
            return Failure {
                key: "err_develop_off",
                detail: Some(Detail::raw(format!("{distance:.4} mm"))),
            }
        }
        DevelopError::PastEnd { .. } => "err_develop_past_end",
        DevelopError::Tip { .. } => "err_develop_tip",
        DevelopError::NotFitted { .. } => {
            return Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// The plane the curves of `r` were drawn on, or lie in.
fn own_plane(
    doc: &Document,
    built: &Build,
    r: &Reference,
    pieces: &[Piece],
) -> Result<Plane, Failure> {
    let sketch = match r {
        Reference::Plane(id) | Reference::Element { sketch: id, .. } => Some(*id),
        _ => None,
    };
    let sketch = sketch.filter(|&id| {
        doc.feature(id)
            .is_some_and(|f| matches!(f.kind, FeatureKind::Sketch(_)))
    });
    if let Some(id) = sketch {
        return crate::build::sketch_plane(doc, built, id).map_err(Failure::from);
    }
    let normal = kangal_kernel::gsd_wire::plane_normal(pieces)
        .ok_or(Failure::from("err_develop_no_plane"))?;
    let (curve, [t0, _]) = &pieces[0];
    Ok(across(
        curve.eval(*t0),
        normal,
        normal.any_orthonormal_vector(),
    ))
}

/// The plane at `origin` square to `normal`, its first axis along `x`.
fn across(origin: DVec3, normal: DVec3, x: DVec3) -> Plane {
    let n = normal.normalize();
    let x = (x - n * x.dot(n))
        .try_normalize()
        .unwrap_or_else(|| n.any_orthonormal_vector());
    Plane {
        origin,
        x,
        y: n.cross(x),
    }
}

/// The place of `surface` nearest to the origin of `plane`. An origin on the
/// axis is as near all round: then the place the plane looks at.
fn facing(surface: &Surface, plane: &Plane) -> DVec3 {
    let (o, n) = (plane.origin, plane.normal().normalize());
    let foot = |p: DVec3| surface.closest(p).1;
    let (ahead, behind) = (foot(o + n * 1e-2), foot(o - n * 1e-2));
    if ahead.distance(behind) > 1.0 {
        ahead
    } else {
        foot(o)
    }
}

fn unstretched(e: StretchError) -> Failure {
    let key = match e {
        StretchError::OneFace => "err_develop_one_face",
        StretchError::Closed => "err_develop_closed",
        StretchError::Folds => "err_develop_folds",
        StretchError::Beside => "err_develop_past_end",
        StretchError::Place => "err_develop_direction",
        StretchError::Off { distance } => {
            return Failure {
                key: "err_develop_off",
                detail: Some(Detail::raw(format!("{distance:.4} mm"))),
            }
        }
    };
    key.into()
}

/// The surface of `def` laid flat with the least stretch.
pub fn flat_skin(
    doc: &Document,
    built: &Build,
    def: &GsdDevelop,
    body_of: BodyOf,
) -> Result<FlatSkin, Failure> {
    let on = def.surface.as_ref().ok_or("err_gsd_missing")?;
    let keep = def.stretch.as_ref().and_then(|s| s.keep.as_ref());
    let keep = match keep {
        Some(r) => {
            let geo = wf::gather_all(doc, built, body_of, [r])?;
            if geo.curves.is_empty() || geo.has_surfaces() {
                return Err("err_gsd_curve_input".into());
            }
            geo.curves
        }
        None => Vec::new(),
    };
    let support = wf::gather_all(doc, built, body_of, [on])?;
    let [(body, face)] = support.faces.as_slice() else {
        return Err("err_develop_one_face".into());
    };
    let sheet = kangal_kernel::body::extract_faces(&body.solid, &[*face])
        .map_err(|_| Failure::from("err_develop_one_face"))?
        .sheet;
    FlatSkin::new(&sheet, &keep).map_err(unstretched)
}

/// [`develop`] with the least stretch, and what is left of it.
fn stretched(
    doc: &Document,
    built: &Build,
    def: &GsdDevelop,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, FlatSkin), Failure> {
    let skin = flat_skin(doc, built, def, body_of)?;
    let wrap = def.way == DevelopWay::Wrap;
    let pieces = match &def.curve {
        Some(r) => {
            let geo = wf::gather_all(doc, built, body_of, [r])?;
            if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
                return Err("err_gsd_curve_input".into());
            }
            geo.curves
        }
        None if wrap => return Err("err_gsd_missing".into()),
        None => skin.outline().to_vec(),
    };
    let surface = skin.surface();
    let mut plane = match (&def.plane, &def.curve) {
        (Some(r), _) => Some(wf::plane(doc, built, body_of, r)?),
        (None, Some(r)) if wrap => Some(own_plane(doc, built, r, &pieces)?),
        _ => None,
    };
    let point = match (&def.point, &plane) {
        (Some(r), _) => surface.closest(wf::point(doc, built, body_of, r)?).1,
        (None, Some(p)) if wrap => facing(surface, p),
        // The pattern about its middle.
        _ => surface.closest(skin.middle()).1,
    };
    let uv = surface.closest(point).0;
    let normal = surface.normal(uv).normalize_or_zero();
    let along = |d: DVec3| d - normal * d.dot(normal);
    let direction = match (&def.direction, &plane) {
        (Some(r), _) => crate::gsd_surface::direction(doc, built, body_of, feature, r)
            .map_err(|_| Failure::from("err_gsd_direction"))?,
        (None, Some(p)) if along(p.x).length() > 1e-6 * p.x.length() => p.x,
        _ => surface.d1(uv)[0],
    };
    let laid = skin.laid(point, direction).map_err(unstretched)?;
    let mut flat = plane
        .take()
        .unwrap_or_else(|| across(point, normal, direction));
    if def.mirrored {
        flat.x = -flat.x;
    }
    let made = if wrap {
        laid.wrap(&pieces, &flat)
    } else {
        laid.flatten(&pieces, &flat)
    };
    let body = wf::wire_body(feature, &made.map_err(unstretched)?)?;
    Ok((body, skin))
}

/// [`develop`] with the flat surface, when it is laid with the least stretch.
pub fn develop_told(
    doc: &Document,
    built: &Build,
    def: &GsdDevelop,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, Option<FlatSkin>), Failure> {
    if def.stretch.is_some() {
        let (body, skin) = stretched(doc, built, def, feature, body_of)?;
        return Ok((body, Some(skin)));
    }
    develop(doc, built, def, feature, body_of).map(|b| (b, None))
}

/// The wire a Develop makes.
pub fn develop(
    doc: &Document,
    built: &Build,
    def: &GsdDevelop,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    if def.stretch.is_some() {
        return stretched(doc, built, def, feature, body_of).map(|x| x.0);
    }
    let curve = def.curve.as_ref().ok_or("err_gsd_missing")?;
    let on = def.surface.as_ref().ok_or("err_gsd_missing")?;
    let geo = wf::gather_all(doc, built, body_of, [curve])?;
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_curve_input".into());
    }
    let pieces = geo.curves;
    let support = wf::gather_all(doc, built, body_of, [on])?;
    let [(body, face)] = support.faces.as_slice() else {
        return Err("err_develop_one_face".into());
    };
    let surface = &body.solid.faces[*face].surface;
    let wrap = def.way == DevelopWay::Wrap;
    let given = |r: &Option<Reference>| {
        r.as_ref()
            .map(|r| wf::plane(doc, built, body_of, r))
            .transpose()
    };
    let mut plane = match given(&def.plane)? {
        Some(p) => Some(p),
        None if wrap => Some(own_plane(doc, built, curve, &pieces)?),
        None => None,
    };
    let point = match (&def.point, &plane) {
        (Some(r), _) => surface.closest(wf::point(doc, built, body_of, r)?).1,
        (None, Some(p)) if wrap => facing(surface, p),
        _ => surface.closest(pieces[0].0.eval(pieces[0].1[0])).1,
    };
    let uv = surface.closest(point).0;
    let round = kd::across_rulings(surface, uv);
    let direction = match (&def.direction, &plane) {
        (Some(r), _) => crate::gsd_surface::direction(doc, built, body_of, feature, r)
            .map_err(|_| Failure::from("err_gsd_direction"))?,
        // A first axis square to the surface says nothing of the turn.
        (None, Some(p)) => {
            let n = surface.normal(uv).normalize_or_zero();
            let along = p.x - n * p.x.dot(n);
            if along.length() > 1e-6 * p.x.length() {
                along
            } else {
                round
            }
        }
        (None, None) => round,
    };
    let rolled = Rolled::new(surface, point, direction).map_err(failed)?;
    let mut flat = plane
        .take()
        .unwrap_or_else(|| across(point, surface.normal(uv), direction));
    if def.mirrored {
        flat.x = -flat.x;
    }
    let made = match def.way {
        DevelopWay::Wrap => kd::wrap(&pieces, &flat, &rolled),
        DevelopWay::Unroll => kd::develop(&pieces, &rolled, &flat),
    };
    wf::wire_body(feature, &made.map_err(failed)?)
}
