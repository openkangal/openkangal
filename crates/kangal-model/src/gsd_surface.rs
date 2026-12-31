// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sweep, Multi-sections Surface and Fill of Surface Design
//! (docs/design/surfaces.md §4): sheets in a geometrical set built on the skin
//! and the Coons patch ([`kangal_kernel::gsd_surface`]).
//!
//! - **Sweep** (Swept Surface Definition): an explicit profile
//!   moved along a guide curve; a line between two guide curves; a circle
//!   through three guide curves, or of a radius about a centre curve.
//! - **Multi-sections Surface**: the skin through two or more section
//!   curves in order, open or closed, coupled by ratio, tangency or
//!   vertices, each closed section from its closing point.
//! - **Fill**: the surface inside a closed boundary of curves (a planar
//!   face when they lie in a plane).
//!
//! Options: an explicit sweep's spine and angle law, line sweeps with lengths
//! or a draft direction, multi-sections guides and tangent supports at the end
//! sections, Fill tangent to supports and through a passing point.
//!
//! docs/design/gsd-depth.md: the remaining line, circle and
//! conic sweeps, values by a Knowledge Law; a spine, open ends and couplings
//! by hand for multi-sections; a continuity per boundary curve for Fill.
//!
//! Every curve input is a wire result, an edge, a sketch or a sketch
//! element; a box of several curves takes them in any order, end to end.
//! The faces are `Side` with their number (1, 2, ... in the order the
//! kernel makes them).

mod carry;
mod fill;
mod fill_even;
mod fill_joint;
mod sweep;

pub use carry::*;
pub use fill::*;
pub use fill_even::EvenFill;
pub use sweep::*;

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference, SectionCoupling};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use crate::wireframe::BodyOf;
use glam::DVec3;
use kangal_kernel::bspline::SkinError;
use kangal_kernel::gsd_surface::{self as ks, Chain, SectionInput, SupportFace, SurfError};
use kangal_kernel::surface::Surface;
use serde::{Deserialize, Serialize};

/// One section of a Multi-sections Surface.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdSection {
    /// The section curve.
    pub curve: Reference,
    /// A closed section's closing point: the start of its curve `i`
    /// (counted from 0 along the chain); `None`: the curve start nearest
    /// the previous section's closing point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closing: Option<u32>,
    /// Run the other way than the automatic direction.
    #[serde(default)]
    pub reversed: bool,
    /// A surface the Multi-sections Surface is tangent to at this section (a
    /// face, a sheet or a plane); used at the first and the last section.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tangent: Option<Reference>,
    /// It takes that surface's curvature there too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub curvature: bool,
    /// A point of a closed section to start it at, in place of `closing`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub closing_at: Option<Reference>,
    /// How long the surface keeps to `tangent`, 1 as by itself; parameter
    /// `Section.<n>\\Tension`.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub tension: f64,
}

/// A tension as the surface has it by itself.
pub(crate) fn one() -> f64 {
    1.0
}

pub(crate) fn is_one(x: &f64) -> bool {
    *x == 1.0
}

/// No smoothing.
pub(crate) fn is_zero(x: &f64) -> bool {
    *x == 0.0
}

impl GsdSection {
    pub fn new(curve: Reference) -> GsdSection {
        GsdSection {
            curve,
            closing: None,
            reversed: false,
            tangent: None,
            curvature: false,
            closing_at: None,
            tension: 1.0,
        }
    }
}

/// A Multi-sections Surface: the skin through sections.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct GsdMultiSections {
    pub sections: Vec<GsdSection>,
    pub coupling: SectionCoupling,
    /// Curves the surface passes through, each crossing every section.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guides: Vec<Reference>,
    /// The planes of the sections between the given ones are square to this
    /// curve.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spine: Option<Reference>,
    /// Not cut at the first (last) section: the surface runs on to the end of
    /// the spine, or of the guides.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub past_start: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub past_end: bool,
    /// Couplings by hand: per coupling a point on every section, in the order
    /// of the sections.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub couplings: Vec<Vec<Reference>>,
    /// Surfaces the guides lie on: beside such a guide the surface is tangent
    /// to them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub guide_supports: Vec<Reference>,
    /// It has their curvature there too.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub guides_curved: bool,
    /// mm the guides and the spine may be left by to smooth their corners, 0
    /// not at all; parameter `Deviation`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub smooth: f64,
    /// mm the finished sheet may be left by to have fewer control points, 0 not
    /// at all; parameter `Lighter`.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub lighter: f64,
    /// Between two sections, the sheet that can be laid flat; the coupling,
    /// guides, the spine and what the ends ask for are not read then.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unrolls: Option<Unrolls>,
}

/// A sheet that can be laid flat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Unrolls {
    /// Flat pieces with straight folds: about so many share out what bends.
    /// `None`: bent smoothly.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pieces: Option<u32>,
}

/// What a sheet made of flat pieces needs: folds and their sharpest angle.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Folds {
    pub count: usize,
    /// Radians.
    pub sharpest: f64,
}

impl GsdMultiSections {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.sections
            .iter()
            .flat_map(|s| {
                std::iter::once(&s.curve)
                    .chain(s.tangent.iter())
                    .chain(s.closing_at.iter())
            })
            .chain(self.guides.iter())
            .chain(self.guide_supports.iter())
            .chain(self.spine.iter())
            .chain(self.couplings.iter().flatten())
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.sections
            .iter_mut()
            .flat_map(|s| {
                std::iter::once(&mut s.curve)
                    .chain(s.tangent.iter_mut())
                    .chain(s.closing_at.iter_mut())
            })
            .chain(self.guides.iter_mut())
            .chain(self.guide_supports.iter_mut())
            .chain(self.spine.iter_mut())
            .chain(self.couplings.iter_mut().flatten())
    }
}

/// The sheet with every face `Side` of its number.
pub fn named(feature: FeatureId, solid: kangal_kernel::brep::Solid) -> Body {
    let names = (0..solid.faces.len())
        .map(|i| FaceName {
            feature,
            role: Role::Side,
            element: ElementId(i as u32 + 1),
            piece: 0,
            instance: None,
            seen: None,
        })
        .collect();
    Body::new(solid, names)
}

/// Why the kernel refused, in words.
pub fn failure(e: SurfError) -> Failure {
    let with = |key, text: String| Failure {
        key,
        detail: Some(Detail::raw(text)),
    };
    let key = match &e {
        SurfError::SpineMiss { section } => {
            return with("err_gsd_ms_spine_miss", format!("{}", section + 1))
        }
        SurfError::SpineOrder => "err_gsd_ms_spine_order",
        SurfError::NoLimit => "err_gsd_ms_no_limit",
        SurfError::CouplingPoints { .. } => "err_gsd_ms_coupling_points",
        SurfError::CouplingOff { coupling, section } => {
            return with(
                "err_gsd_ms_coupling_off",
                format!("{}, {}", coupling + 1, section + 1),
            )
        }
        SurfError::CouplingOrder { .. } => "err_gsd_ms_coupling_order",
        SurfError::GuideTangent {
            guide,
            section,
            angle,
        } => {
            let (section, guide, angle) = (section + 1, guide + 1, angle.to_degrees());
            return with(
                "err_gsd_ms_guide_tangent",
                format!("section {section}, guide {guide}: {angle:.2} deg"),
            );
        }
        SurfError::GuideBend { guide, section } => {
            return with(
                "err_gsd_ms_guide_bend",
                format!("section {}, guide {}", section + 1, guide + 1),
            )
        }
        SurfError::Tension => {
            let [low, high] = ks::TENSIONS;
            return with("err_gsd_tension", format!("{low} - {high}"));
        }
        SurfError::FillTension => "err_gsd_fill_tension",
        SurfError::PathLimit => "err_gsd_sweep_limit",
        SurfError::Deviation => "err_smooth_deviation",
        SurfError::NoShape { at } => {
            return with("err_gsd_sweep_no_shape", format!("{:.0} %", at * 100.0))
        }
        SurfError::ConicSpec => "err_gsd_sweep_conic",
        SurfError::GuidesApart => "err_gsd_sweep_apart",
        SurfError::FillCorners => "err_gsd_fill_corners",
        SurfError::FillSteep => "err_gsd_fill_steep",
        SurfError::FillOutside => "err_gsd_fill_outside",
        SurfError::NoRulings => "err_gsd_ms_unroll",
        SurfError::Pieces => "err_gsd_ms_pieces",
        SurfError::NotFitted { deviation } => {
            return with("err_gsd_surface_fit", format!("{deviation:.4} mm"))
        }
        SurfError::Empty => "err_gsd_surface_empty",
        SurfError::NotChained => "err_gsd_surface_chain",
        SurfError::GuideCorner => "err_gsd_sweep_guide_corner",
        SurfError::Open => "err_gsd_fill_open",
        SurfError::Collinear => "err_gsd_sweep_collinear",
        SurfError::Radius => "err_gsd_radius",
        SurfError::Scale => "err_gsd_sweep_scale",
        SurfError::NotFlat => "err_gsd_sweep_not_flat",
        SurfError::Anchors => "err_gsd_sweep_anchors",
        SurfError::NetworkFew => "err_gsd_network_few",
        SurfError::NetworkMiss { u, v, gap } => {
            return with(
                "err_gsd_network_miss",
                format!("{}, {} ({gap:.3} mm)", u + 1, v + 1),
            )
        }
        SurfError::NetworkOrder => "err_gsd_network_order",
        SurfError::NetworkTangent { curve, angle } => {
            return with(
                "err_gsd_network_tangent",
                format!("{} ({:.2} deg)", curve + 1, angle.to_degrees()),
            )
        }
        SurfError::NetworkCorner { angle } => {
            return with(
                "err_gsd_network_corner",
                format!("{:.2} deg", angle.to_degrees()),
            )
        }
        SurfError::NotRound => "err_gsd_sweep_not_round",
        SurfError::OpenAndClosed => "err_gsd_ms_mixed",
        SurfError::CornersApart => "err_form_corners",
        SurfError::Degenerate => "err_gsd_surface_degenerate",
        SurfError::GuideMiss { .. } => "err_gsd_ms_guide",
        SurfError::Length => "err_gsd_sweep_length",
        SurfError::DraftAlong => "err_gsd_sweep_draft_along",
        SurfError::Skin(SkinError::TooFewSections) => "err_gsd_ms_few_sections",
        SurfError::Skin(SkinError::MixedClosure) => "err_gsd_ms_mixed",
        SurfError::Skin(SkinError::ClosingPoint { .. }) => "err_gsd_ms_closing",
        SurfError::Skin(SkinError::CouplingCount { .. }) => "err_gsd_ms_coupling",
        SurfError::Skin(_) => {
            return Failure {
                key: "err_gsd_failed",
                detail: Some(Detail::raw(e.to_string())),
            }
        }
    };
    key.into()
}

/// The curves `refs` stand for, as one chain; `wrong` when one is not a
/// curve.
pub fn curves(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    refs: &[&Reference],
    wrong: &'static str,
) -> Result<Chain, Failure> {
    let mut geo = crate::wireframe::Geo::default();
    for r in refs {
        crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
    }
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err(wrong.into());
    }
    ks::chain(&geo.curves).map_err(failure)
}

/// Those of `faces` the curve lies on over its whole length; none when it
/// leaves them anywhere.
fn below(curve: &Chain, faces: &[SupportFace]) -> Vec<Surface> {
    (curve.curves.iter())
        .map(|c| fill::under(c, faces))
        .collect::<Option<Vec<_>>>()
        .map(|all| all.concat().into_iter().map(|f| f.surface).collect())
        .unwrap_or_default()
}

/// The sheet through the curves `first` and the curves `second` across them
/// ([`crate::shaping::Network`]).
pub(crate) fn network_sheet(
    doc: &Document,
    built: &Build,
    first: &[Reference],
    second: &[Reference],
    supports: &[Reference],
    tolerance: f64,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let family = |refs: &[Reference]| {
        refs.iter()
            .map(|r| curves(doc, built, body_of, &[r], "err_gsd_ms_curve"))
            .collect::<Result<Vec<Chain>, Failure>>()
    };
    let families = [family(first)?, family(second)?];
    let faces = supports
        .iter()
        .map(|r| support_faces(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    let below = (families.each_ref())
        .map(|family| family.iter().map(|c| below(c, &faces)).collect::<Vec<_>>());
    if !supports.is_empty() && below.iter().flatten().all(Vec::is_empty) {
        return Err("err_gsd_network_support_off".into());
    }
    let [us, vs] = &families;
    let solid = ks::network_within(us, vs, [&below[0], &below[1]], tolerance).map_err(failure)?;
    Ok(named(feature, solid))
}

/// The boundary curves `refs` as one chain, and for each of its curves the
/// place in `refs` of the one it comes from.
fn chain_with_owners(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    refs: &[Reference],
    wrong: &'static str,
) -> Result<(Chain, Vec<usize>), Failure> {
    let all: Vec<&Reference> = refs.iter().collect();
    let chain = curves(doc, built, body_of, &all, wrong)?;
    if refs.len() == 1 {
        let owners = vec![0; chain.curves.len()];
        return Ok((chain, owners));
    }
    // The chain puts the pieces in order and may turn them round: told by
    // the middle of each.
    let own = refs
        .iter()
        .map(|r| curves(doc, built, body_of, &[r], wrong))
        .collect::<Result<Vec<_>, _>>()?;
    let owners = chain
        .curves
        .iter()
        .map(|c| {
            let [a, b] = c.domain();
            let p = c.eval(a + (b - a) * 0.45);
            let away = |x: &Chain| {
                x.curves
                    .iter()
                    .map(|c| c.closest(p).1.distance(p))
                    .fold(f64::INFINITY, f64::min)
            };
            (0..own.len())
                .min_by(|&i, &j| away(&own[i]).total_cmp(&away(&own[j])))
                .unwrap_or(0)
        })
        .collect();
    Ok((chain, owners))
}

/// The faces of a support (a face, a sheet or a plane).
fn support_faces(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<Vec<SupportFace>, Failure> {
    let geo = support_geo(doc, built, body_of, r)?;
    Ok(geo
        .faces
        .iter()
        .map(|(b, f)| SupportFace::of(&b.solid, *f))
        .chain(geo.planes.iter().map(|p| SupportFace::plane(*p)))
        .collect())
}

/// The surfaces a support reference stands for, and nothing else.
fn support_geo(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<crate::wireframe::Geo, Failure> {
    let mut geo = crate::wireframe::Geo::default();
    crate::wireframe::gather(doc, built, body_of, r, &mut geo)?;
    if !geo.has_surfaces() || !geo.curves.is_empty() || !geo.points.is_empty() {
        return Err("err_gsd_support".into());
    }
    Ok(geo)
}

/// How far a plane reaches as the support of a sweep, mm.
const PLANE_REACH: f64 = 1e4;

/// The faces of a support as one body, for the sweeps that touch it.
fn support_sheet(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<kangal_kernel::brep::Solid, Failure> {
    let geo = support_geo(doc, built, body_of, r)?;
    let mut parts = Vec::new();
    for (b, f) in &geo.faces {
        parts.push(
            kangal_kernel::body::extract_faces(&b.solid, &[*f])
                .map_err(|_| Failure::from("err_gsd_support"))?
                .sheet,
        );
    }
    for p in &geo.planes {
        let reach = [-PLANE_REACH, PLANE_REACH];
        parts.push(
            kangal_kernel::body::surface_patch(&Surface::Plane(*p), reach, reach)
                .map_err(|_| Failure::from("err_gsd_support"))?,
        );
    }
    let refs: Vec<&kangal_kernel::brep::Solid> = parts.iter().collect();
    Ok(kangal_kernel::brep::Solid::side_by_side(&refs))
}

/// The one surface of a tangent support.
fn one_support(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Option<Reference>,
) -> Result<Option<Surface>, Failure> {
    let Some(r) = r else {
        return Ok(None);
    };
    match support_faces(doc, built, body_of, r)?.as_slice() {
        [one] => Ok(Some(one.surface.clone())),
        _ => Err("err_gsd_support_one".into()),
    }
}

/// The direction a reference gives (a line, an edge, a plane's normal).
#[doc(hidden)]
pub fn direction(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    feature: FeatureId,
    r: &Reference,
) -> Result<DVec3, Failure> {
    let body = match r {
        Reference::Sub(_) => r.features().last().and_then(|&f| body_of(f)),
        _ => None,
    };
    // A feature not made yet (a new dialog's placeholder) has nothing
    // downstream of it.
    let me = doc.feature(feature).map(|f| f.id);
    crate::transformation::resolve(doc, built, body.as_deref(), me, r)?
        .direction()
        .and_then(|d| d.try_normalize())
        .ok_or_else(|| "err_gsd_sweep_direction".into())
}

/// The sheet a Multi-sections Surface makes, named for `feature`.
pub fn multi_sections(
    doc: &Document,
    built: &Build,
    def: &GsdMultiSections,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    multi_sections_told(doc, built, def, feature, body_of).map(|x| x.0)
}

/// The sheet between two sections that can be laid flat, and its folds.
pub fn unrolled(
    doc: &Document,
    built: &Build,
    def: &GsdMultiSections,
    how: Unrolls,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, Folds), Failure> {
    use kangal_kernel::unroll;
    let [first, second] = def.sections.as_slice() else {
        return Err("err_gsd_ms_unroll_two".into());
    };
    let run = |s: &GsdSection| curves(doc, built, body_of, &[&s.curve], "err_gsd_ms_curve");
    let way = match how.pieces {
        None => unroll::Unrolled::Smooth,
        Some(n) => unroll::Unrolled::Folded(n as usize),
    };
    let made = unroll::unrolled(&run(first)?, &run(second)?, way).map_err(failure)?;
    let folds = Folds {
        count: made.folds.len(),
        sharpest: made.folds.iter().copied().fold(0.0, f64::max),
    };
    Ok((named(feature, made.sheet), folds))
}

/// [`multi_sections`] with what having fewer control points did.
pub fn multi_sections_told(
    doc: &Document,
    built: &Build,
    def: &GsdMultiSections,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, Option<ks::Lightened>), Failure> {
    if def.sections.len() < 2 {
        return Err("err_gsd_ms_few_sections".into());
    }
    if let Some(how) = def.unrolls {
        return unrolled(doc, built, def, how, feature, body_of).map(|x| (x.0, None));
    }
    let sections = def
        .sections
        .iter()
        .map(|s| {
            let chain = curves(doc, built, body_of, &[&s.curve], "err_gsd_ms_curve")?;
            let (chain, closing) = match &s.closing_at {
                Some(p) if chain.closed => {
                    let p = crate::wireframe::point(doc, built, body_of, p)?;
                    (ks::started_at(&chain, p).map_err(failure)?, Some(0))
                }
                _ => (chain, s.closing.map(|i| i as usize)),
            };
            Ok(SectionInput {
                chain,
                closing,
                reversed: s.reversed,
            })
        })
        .collect::<Result<Vec<_>, Failure>>()?;
    let guides = def
        .guides
        .iter()
        .map(|r| curves(doc, built, body_of, &[r], "err_gsd_ms_curve"))
        .collect::<Result<Vec<_>, Failure>>()?;
    let faces = def
        .guide_supports
        .iter()
        .map(|r| support_faces(doc, built, body_of, r))
        .collect::<Result<Vec<_>, _>>()?
        .concat();
    // Told by the guides as they are drawn: a smoothed one leaves its support.
    let guide_supports: Vec<Vec<Surface>> = guides.iter().map(|g| below(g, &faces)).collect();
    if !faces.is_empty() && guide_supports.iter().all(Vec::is_empty) {
        return Err("err_gsd_ms_guide_support_off".into());
    }
    let smoothed = |c: &Chain| ks::smoothed(c, def.smooth).map_err(failure);
    let guides = guides.iter().map(smoothed).collect::<Result<_, _>>()?;
    let ends = (def.sections.first(), def.sections.last());
    let opts = ks::MultiOptions {
        guides,
        guide_supports,
        guides_curved: def.guides_curved,
        guide_slack: def.smooth,
        tension: [ends.0, ends.1].map(|s| s.map_or(1.0, |s| s.tension)),
        start_support: one_support(doc, built, body_of, &ends.0.and_then(|s| s.tangent.clone()))?,
        end_support: one_support(doc, built, body_of, &ends.1.and_then(|s| s.tangent.clone()))?,
        spine: def
            .spine
            .as_ref()
            .map(|r| smoothed(&curves(doc, built, body_of, &[r], "err_gsd_ms_curve")?))
            .transpose()?,
        past_start: def.past_start,
        past_end: def.past_end,
        couplings: def
            .couplings
            .iter()
            .map(|c| {
                c.iter()
                    .map(|r| crate::wireframe::point(doc, built, body_of, r))
                    .collect()
            })
            .collect::<Result<Vec<_>, Failure>>()?,
    };
    let coupling = def.coupling.kernel();
    let curved = [ends.0, ends.1].map(|s| s.is_some_and(|s| s.curvature && s.tangent.is_some()));
    let solid = ks::multi_sections_curved(&sections, coupling, &opts, curved).map_err(failure)?;
    let (solid, light) = sweep::thinned(solid, def.lighter);
    Ok((named(feature, solid), light))
}
