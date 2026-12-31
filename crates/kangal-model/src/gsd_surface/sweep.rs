// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sweep of Surface Design (docs/design/surfaces.md §4; the
//! profile types, supports and laws of docs/design/gsd-depth.md §3).

use super::{curves, direction, failure, named, support_sheet, HoldBy, ProfileCarry, SweepPlace};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::law::formula_failed;
use crate::params::ParamKind;
use crate::wireframe::BodyOf;
use kangal_kernel::brep::Solid;
use kangal_kernel::gsd_surface::{
    self as ks, Carry, Chain, CircleShape, ConicSpec, Fold, Hang, HeldBy, Lightened, LineShape,
    PathLimit, PathLimits, Tangency, Value,
};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

/// The profile type and subtype of a Sweep (in the dialog's order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SweepType {
    /// A profile along a guide curve.
    #[default]
    Explicit,
    /// A line between two guide curves (subtype Two limits).
    Line,
    /// A circle through three guide curves.
    CircleThreeGuides,
    /// A circle of a radius about a centre curve.
    CircleCenterRadius,
    /// A line from a guide curve at an angle to a draft direction (subtype With
    /// draft direction).
    LineDraft,
    /// A line from a guide to a middle curve and as far beyond it (subtype
    /// Limit and middle).
    LineMiddle,
    /// A line from a guide at an angle to the surface it lies on (With
    /// reference surface).
    LineSurface,
    /// A line from a guide at an angle to the direction of another curve (With
    /// reference curve).
    LineCurve,
    /// A line from a guide to where it touches a surface (With tangency
    /// surface).
    LineTangent,
    /// An arc of a radius between two guides (Two guides and radius).
    CircleGuidesRadius,
    /// An arc about a centre curve between two angles from a reference curve
    /// (Center and two angles).
    CircleAngles,
    /// An arc from a guide tangent to the surface it lies on, to a second guide
    /// (Two guides and tangency surface).
    CircleTangent,
    /// An arc of a radius from a guide to where it touches a surface (One guide
    /// and tangency surface).
    CircleToSurface,
    /// A conic between two guides, a tangency at each and a parameter.
    ConicTwoGuides,
    /// A conic through three guides with a tangency at both ends.
    ConicThreeGuides,
    /// A conic through four guides with a tangency at the first.
    ConicFourGuides,
    /// A conic through five guides.
    ConicFiveGuides,
}

impl SweepType {
    /// The dialog's Profile type list.
    pub const PROFILES: &'static [&'static str] = &[
        "opt_sweep_explicit",
        "opt_sweep_line",
        "opt_sweep_circle",
        "opt_sweep_conic",
    ];

    /// The subtypes of every profile type with their labels, in the dialog's
    /// order.
    const LINE: [(SweepType, &'static str); 6] = [
        (SweepType::Line, "opt_sweep_two_limits"),
        (SweepType::LineMiddle, "opt_sweep_limit_middle"),
        (SweepType::LineSurface, "opt_sweep_reference_surface"),
        (SweepType::LineCurve, "opt_sweep_reference_curve"),
        (SweepType::LineTangent, "opt_sweep_tangency_surface"),
        (SweepType::LineDraft, "opt_sweep_draft"),
    ];
    const CIRCLE: [(SweepType, &'static str); 6] = [
        (SweepType::CircleThreeGuides, "opt_sweep_three_guides"),
        (SweepType::CircleGuidesRadius, "opt_sweep_guides_radius"),
        (SweepType::CircleAngles, "opt_sweep_center_angles"),
        (SweepType::CircleCenterRadius, "opt_sweep_center_radius"),
        (SweepType::CircleTangent, "opt_sweep_guides_tangency"),
        (SweepType::CircleToSurface, "opt_sweep_guide_tangency"),
    ];
    const CONIC: [(SweepType, &'static str); 4] = [
        (SweepType::ConicTwoGuides, "opt_sweep_conic2"),
        (SweepType::ConicThreeGuides, "opt_sweep_conic3"),
        (SweepType::ConicFourGuides, "opt_sweep_conic4"),
        (SweepType::ConicFiveGuides, "opt_sweep_conic5"),
    ];
    pub const LINE_SUBTYPES: &'static [&'static str] = &labels(&SweepType::LINE);
    pub const CIRCLE_SUBTYPES: &'static [&'static str] = &labels(&SweepType::CIRCLE);
    pub const CONIC_SUBTYPES: &'static [&'static str] = &labels(&SweepType::CONIC);

    /// The subtypes offered for the Profile type `profile`.
    fn family(profile: usize) -> &'static [(SweepType, &'static str)] {
        match profile {
            1 => &SweepType::LINE,
            2 => &SweepType::CIRCLE,
            3 => &SweepType::CONIC,
            _ => &[],
        }
    }

    /// The Subtype list for this type (empty for an explicit profile).
    pub fn subtypes(self) -> &'static [&'static str] {
        match self.profile() {
            1 => SweepType::LINE_SUBTYPES,
            2 => SweepType::CIRCLE_SUBTYPES,
            3 => SweepType::CONIC_SUBTYPES,
            _ => &[],
        }
    }

    /// The type at row `subtype` of the Subtype list of `profile`.
    pub fn at(profile: usize, subtype: usize) -> SweepType {
        SweepType::family(profile)
            .get(subtype)
            .map_or(SweepType::Explicit, |x| x.0)
    }

    /// The row of the Subtype list.
    pub fn subtype(self) -> usize {
        SweepType::family(self.profile())
            .iter()
            .position(|x| x.0 == self)
            .unwrap_or(0)
    }

    /// The row of the Profile type list.
    pub fn profile(self) -> usize {
        (1..=3)
            .find(|&p| SweepType::family(p).iter().any(|x| x.0 == self))
            .unwrap_or(0)
    }
}

const fn labels<const N: usize>(rows: &[(SweepType, &'static str); N]) -> [&'static str; N] {
    let mut out = [""; N];
    let mut i = 0;
    while i < N {
        out[i] = rows[i].1;
        i += 1;
    }
    out
}

/// A Sweep: a profile swept along guides.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdSweep {
    pub kind: SweepType,
    /// The profile of an explicit sweep.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub profile: Option<Reference>,
    /// The guide curve (the first of a line or circle sweep; the centre
    /// curve of a circle about one).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide: Option<Reference>,
    /// The second guide curve (line and three-guide circle sweeps).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide2: Option<Reference>,
    /// The third guide curve (three-guide circle sweep).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide3: Option<Reference>,
    /// mm, the circle about a centre curve; parameter `Radius`.
    pub radius: f64,
    /// The spine of an explicit sweep: the profile planes square to it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spine: Option<Reference>,
    /// The draft direction of a line sweep with one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// Radians the profile of an explicit sweep is turned about the guide at
    /// its start; parameter `Angle`.
    #[serde(default, skip_serializing_if = "zero")]
    pub angle: f64,
    /// Radians at the end, for a Linear or S type law; parameter
    /// `EndAngle`.
    #[serde(default, skip_serializing_if = "zero")]
    pub angle_end: f64,
    #[serde(default)]
    pub law: SweepLaw,
    /// mm a line sweep's rulings run on past the first guide (with a draft
    /// direction: to one side of the guide); parameter `Length1`.
    #[serde(default, skip_serializing_if = "zero")]
    pub length1: f64,
    /// mm past the second guide (with a draft direction: to the other side);
    /// parameter `Length2`.
    #[serde(default, skip_serializing_if = "zero")]
    pub length2: f64,
    /// Radians between the draft direction and the rulings; parameter
    /// `DraftAngle`.
    #[serde(default, skip_serializing_if = "zero")]
    pub draft: f64,
    /// The fourth and fifth guides of a conic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide4: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub guide5: Option<Reference>,
    /// The surface a line or circle refers to or touches, or a conic is tangent
    /// to at its first guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support: Option<Reference>,
    /// The surface a conic is tangent to at its last guide.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub support2: Option<Reference>,
    /// Between 0 and 1, the conic between two guides: 0.5 a parabola, less an
    /// ellipse, more a hyperbola; parameter `Parameter`.
    #[serde(default = "parabola", skip_serializing_if = "is_parabola")]
    pub parameter: f64,
    /// Which of the possible sheets, from 0: the side a line, a centre lies on,
    /// the long way round an arc.
    #[serde(default, skip_serializing_if = "first")]
    pub solution: u32,
    /// Laws (Knowledge) that give the angle, the radius and the two lengths
    /// along the guide in place of the values.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle_by: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius_by: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length1_by: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length2_by: Option<Reference>,
    /// How an explicit profile is held and sized along the guide.
    #[serde(default, skip_serializing_if = "ProfileCarry::is_default")]
    pub carry: ProfileCarry,
    /// A point or a plane the sweep starts (ends) at on its spine, or on its
    /// first guide without one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit1: Option<Reference>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit2: Option<Reference>,
    /// mm the guides and the spine may be left by to smooth their corners and
    /// jumps of curvature, 0 not at all; parameter `Deviation`.
    #[serde(default, skip_serializing_if = "zero")]
    pub smooth: f64,
    /// Radians the draft ends at, for a Linear or S type law; parameter
    /// `EndDraftAngle`.
    #[serde(default, skip_serializing_if = "zero")]
    pub draft_end: f64,
    #[serde(default, skip_serializing_if = "constant")]
    pub draft_law: SweepLaw,
    /// A Law for the draft in place of these.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub draft_by: Option<Reference>,
    /// The draft is the lean of the wall against the direction, however the
    /// guide climbs; else the angle of its rulings in the plane square to the
    /// guide.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub wall: bool,
    /// A Law (a plain number) for the parameter of the conic between two guides.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parameter_by: Option<Reference>,
    /// The angle, the draft or the radius at places of the path, in place of its
    /// one value; between them it runs smoothly.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<SweepPlace>,
    /// mm the finished sheet may be left by to have fewer control points, 0 not
    /// at all; parameter `Lighter`.
    #[serde(default, skip_serializing_if = "zero")]
    pub lighter: f64,
    /// An explicit sweep of a closed profile with corners has a face for each
    /// curve of the profile. Set for every new sweep. One from a file without it
    /// keeps its two faces that run over the corners: what was built on them
    /// later finds them by their number.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub by_curve: bool,
}

fn constant(x: &SweepLaw) -> bool {
    *x == SweepLaw::Constant
}

fn parabola() -> f64 {
    0.5
}

fn is_parabola(x: &f64) -> bool {
    *x == 0.5
}

fn first(x: &u32) -> bool {
    *x == 0
}

fn zero(x: &f64) -> bool {
    *x == 0.0
}

/// How the angle of an explicit sweep runs along the guide (the
/// angular law).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SweepLaw {
    /// The start angle throughout.
    #[default]
    Constant,
    /// From the start angle to the end angle in proportion to the length.
    Linear,
    /// From the start angle to the end angle by a smooth step.
    SType,
}

impl SweepLaw {
    pub const ALL: [SweepLaw; 3] = [SweepLaw::Constant, SweepLaw::Linear, SweepLaw::SType];
    /// The dialog's Law list.
    pub const LABELS: &'static [&'static str] = &[
        "opt_sweep_law_constant",
        "opt_sweep_law_linear",
        "opt_sweep_law_s",
    ];

    /// The value from `a` to `b` this way.
    pub(crate) fn between(self, a: f64, b: f64) -> Value {
        match self {
            SweepLaw::Constant => Value::Constant(a),
            SweepLaw::Linear => Value::Linear(a, b),
            SweepLaw::SType => Value::SType(a, b),
        }
    }

    pub(crate) fn kernel(self) -> ks::AngleLaw {
        match self {
            SweepLaw::Constant => ks::AngleLaw::Constant,
            SweepLaw::Linear => ks::AngleLaw::Linear,
            SweepLaw::SType => ks::AngleLaw::SType,
        }
    }
}

/// The Knowledge Law `r` over `0..1`, giving `kind`.
pub(crate) fn law_value(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
    kind: ParamKind,
) -> Result<Value, Failure> {
    let law = r
        .features()
        .last()
        .and_then(|&f| doc.feature(f))
        .and_then(|f| match &f.kind {
            FeatureKind::Law(l) => Some(l),
            _ => None,
        })
        .ok_or("err_law_missing")?;
    if law.output != kind {
        return Err(match kind {
            ParamKind::Angle => "err_gsd_sweep_law_angle",
            ParamKind::Length => "err_gsd_sweep_law_length",
            _ => "err_gsd_sweep_law_number",
        }
        .into());
    }
    // Tried along the way: an error later would only say "no shape".
    let f = law.follow(doc, built, body_of)?;
    for k in 0..=16 {
        f(f64::from(k) / 16.0).map_err(formula_failed)?;
    }
    Ok(Value::Law(Arc::new(move |x| f(x).unwrap_or(f64::NAN))))
}

impl Default for GsdSweep {
    /// An explicit sweep; 10 mm for a circle (unverified against the
    /// reference).
    fn default() -> GsdSweep {
        GsdSweep {
            kind: SweepType::Explicit,
            profile: None,
            guide: None,
            guide2: None,
            guide3: None,
            radius: 10.0,
            spine: None,
            direction: None,
            angle: 0.0,
            angle_end: 0.0,
            law: SweepLaw::Constant,
            length1: 0.0,
            length2: 0.0,
            draft: 0.0,
            guide4: None,
            guide5: None,
            support: None,
            support2: None,
            parameter: parabola(),
            solution: 0,
            angle_by: None,
            radius_by: None,
            length1_by: None,
            length2_by: None,
            carry: ProfileCarry::default(),
            limit1: None,
            limit2: None,
            smooth: 0.0,
            draft_end: 0.0,
            draft_law: SweepLaw::Constant,
            draft_by: None,
            wall: false,
            parameter_by: None,
            places: Vec::new(),
            lighter: 0.0,
            by_curve: true,
        }
    }
}

impl GsdSweep {
    /// What a place of the path may give: an angle, a length or nothing.
    pub fn placed_kind(&self) -> Option<ParamKind> {
        match self.kind {
            SweepType::Explicit if self.carry.hold == HoldBy::TwoGuides => None,
            SweepType::Explicit
            | SweepType::LineSurface
            | SweepType::LineCurve
            | SweepType::LineDraft => Some(ParamKind::Angle),
            SweepType::CircleCenterRadius
            | SweepType::CircleGuidesRadius
            | SweepType::CircleToSurface => Some(ParamKind::Length),
            _ => None,
        }
    }

    fn has_places(&self) -> bool {
        !self.places.is_empty() && self.placed_kind().is_some()
    }

    fn all(&self) -> impl Iterator<Item = &Reference> + '_ {
        self.profile
            .iter()
            .chain(self.guide.iter())
            .chain(self.guide2.iter())
            .chain(self.guide3.iter())
            .chain(self.spine.iter())
            .chain(self.direction.iter())
            .chain(self.guide4.iter())
            .chain(self.guide5.iter())
            .chain(self.support.iter())
            .chain(self.support2.iter())
            .chain(self.angle_by.iter())
            .chain(self.radius_by.iter())
            .chain(self.length1_by.iter())
            .chain(self.length2_by.iter())
            .chain(self.carry.scale_by.iter())
            .chain(self.limit1.iter())
            .chain(self.limit2.iter())
            .chain(self.carry.anchor.iter())
            .chain(self.carry.anchor2.iter())
            .chain(self.draft_by.iter())
            .chain(self.parameter_by.iter())
            .chain(self.places.iter().map(|p| &p.at))
    }

    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.all().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.profile
            .iter_mut()
            .chain(self.guide.iter_mut())
            .chain(self.guide2.iter_mut())
            .chain(self.guide3.iter_mut())
            .chain(self.spine.iter_mut())
            .chain(self.direction.iter_mut())
            .chain(self.guide4.iter_mut())
            .chain(self.guide5.iter_mut())
            .chain(self.support.iter_mut())
            .chain(self.support2.iter_mut())
            .chain(self.angle_by.iter_mut())
            .chain(self.radius_by.iter_mut())
            .chain(self.length1_by.iter_mut())
            .chain(self.length2_by.iter_mut())
            .chain(self.carry.scale_by.iter_mut())
            .chain(self.limit1.iter_mut())
            .chain(self.limit2.iter_mut())
            .chain(self.carry.anchor.iter_mut())
            .chain(self.carry.anchor2.iter_mut())
            .chain(self.draft_by.iter_mut())
            .chain(self.parameter_by.iter_mut())
            .chain(self.places.iter_mut().map(|p| &mut p.at))
    }
}

/// The inputs of a Sweep read from the document.
struct Inputs<'a> {
    doc: &'a Document,
    built: &'a Build,
    body_of: BodyOf<'a>,
    def: &'a GsdSweep,
    feature: FeatureId,
}

impl Inputs<'_> {
    /// A guide, a spine: smoothed as asked for.
    fn chain(&self, r: &Option<Reference>) -> Result<Chain, Failure> {
        ks::smoothed(&self.drawn(r)?, self.def.smooth).map_err(failure)
    }

    /// The curve as it is drawn.
    fn drawn(&self, r: &Option<Reference>) -> Result<Chain, Failure> {
        let r = r.as_ref().ok_or("err_gsd_missing")?;
        curves(
            self.doc,
            self.built,
            self.body_of,
            &[r],
            "err_gsd_sweep_curve",
        )
    }

    /// Where the sweep starts and ends on its path.
    fn limits(&self) -> Result<PathLimits, Failure> {
        let at = |r: &Option<Reference>| -> Result<Option<PathLimit>, Failure> {
            let Some(r) = r else { return Ok(None) };
            let (doc, built, body_of) = (self.doc, self.built, self.body_of);
            if let Ok(p) = crate::wireframe::point(doc, built, body_of, r) {
                return Ok(Some(PathLimit::Point(p)));
            }
            let p = crate::wireframe::plane(doc, built, body_of, r)
                .map_err(|_| Failure::from("err_gsd_box_limit"))?;
            Ok(Some(PathLimit::Plane {
                at: p.origin,
                normal: p.normal(),
            }))
        };
        Ok([at(&self.def.limit1)?, at(&self.def.limit2)?])
    }

    fn sheet(&self, r: &Option<Reference>) -> Result<Solid, Failure> {
        let r = r.as_ref().ok_or("err_gsd_missing")?;
        support_sheet(self.doc, self.built, self.body_of, r)
    }

    /// The Knowledge Law `r` over the sweep, giving `kind`.
    fn law(&self, r: &Reference, kind: ParamKind) -> Result<Value, Failure> {
        law_value(self.doc, self.built, self.body_of, r, kind)
    }

    /// The value the places of the path give, `None` without any.
    fn at_places(&self) -> Result<Option<Value>, Failure> {
        let def = self.def;
        if !def.has_places() {
            return Ok(None);
        }
        let points = (def.places.iter())
            .map(|p| crate::wireframe::point(self.doc, self.built, self.body_of, &p.at))
            .collect::<Result<Vec<_>, Failure>>()?;
        let mut guides = vec![self.chain(&def.guide)?];
        if def.guide2.is_some() {
            guides.push(self.chain(&def.guide2)?);
        }
        let guides: Vec<&Chain> = guides.iter().collect();
        let spine = def.spine.is_some().then(|| self.chain(&def.spine));
        let spine = spine.transpose()?;
        let shares =
            ks::shares(&guides, spine.as_ref(), &self.limits()?, &points).map_err(failure)?;
        let angle = def.placed_kind() == Some(ParamKind::Angle);
        let value = |p: &SweepPlace| if angle { p.angle } else { p.radius };
        let through = shares.into_iter().zip(def.places.iter().map(value));
        Ok(Some(Value::through(through.collect())))
    }

    /// The draft along the sweep.
    fn draft(&self) -> Result<Value, Failure> {
        let def = self.def;
        if let Some(r) = &def.draft_by {
            return self.law(r, ParamKind::Angle);
        }
        if let Some(v) = self.at_places()? {
            return Ok(v);
        }
        Ok(def.draft_law.between(def.draft, def.draft_end))
    }

    fn radius(&self) -> Result<Value, Failure> {
        if self.def.radius_by.is_none() {
            if let Some(v) = self.at_places()? {
                return Ok(v);
            }
        }
        self.length(&self.def.radius_by, self.def.radius)
    }

    /// The profile where the sweep starts: as drawn, or moved there by itself.
    fn profile(&self, guide: &Chain, spine: Option<&Chain>) -> Result<Chain, Failure> {
        let carry = &self.def.carry;
        let drawn = self.drawn(&self.def.profile)?;
        if !carry.moved {
            return Ok(drawn);
        }
        let point = |r: &Option<Reference>| {
            (r.as_ref())
                .map(|r| crate::wireframe::point(self.doc, self.built, self.body_of, r))
                .transpose()
        };
        let second = match carry.hold {
            HoldBy::TwoGuides => Some(self.chain(&self.def.guide2)?),
            _ => None,
        };
        let other = point(&carry.anchor2)?;
        let hang = Hang {
            anchor: point(&carry.anchor)?,
            second: second.as_ref().map(|c| (c, other)),
            width_only: carry.width_only,
        };
        ks::hung(&drawn, guide, spine, &hang).map_err(failure)
    }

    /// The angle along the sweep.
    fn angle(&self) -> Result<Value, Failure> {
        if self.def.angle_by.is_none() {
            if let Some(v) = self.at_places()? {
                return Ok(v);
            }
        }
        let (a, b) = (self.def.angle, self.def.angle_end);
        match (&self.def.angle_by, self.def.law) {
            (Some(r), _) => self.law(r, ParamKind::Angle),
            (None, law) => Ok(law.between(a, b)),
        }
    }

    fn length(&self, by: &Option<Reference>, value: f64) -> Result<Value, Failure> {
        by.as_ref().map_or(Ok(Value::Constant(value)), |r| {
            self.law(r, ParamKind::Length)
        })
    }

    /// `f` of the profile, the guide and how an explicit sweep carries the one
    /// along the other.
    fn carried<R>(
        &self,
        spine: Option<&Chain>,
        f: impl FnOnce(&Chain, &Chain, &Carry<'_>) -> Result<R, ks::SurfError>,
    ) -> Result<R, Failure> {
        let def = self.def;
        let carry = &def.carry;
        let guide = self.chain(&def.guide)?;
        let sheet = match carry.hold {
            HoldBy::Surface => Some(self.sheet(&def.support)?),
            _ => None,
        };
        let second = match carry.hold {
            HoldBy::TwoGuides => Some(self.chain(&def.guide2)?),
            _ => None,
        };
        let held = match (carry.hold, &sheet, &second) {
            (HoldBy::Surface, Some(s), _) => HeldBy::Surface(s),
            (HoldBy::TwoGuides, _, Some(second)) => HeldBy::Guide {
                second,
                uniform: !carry.width_only,
            },
            (HoldBy::Direction, ..) => {
                let d = def.direction.as_ref().ok_or("err_gsd_missing")?;
                HeldBy::Direction(direction(
                    self.doc,
                    self.built,
                    self.body_of,
                    self.feature,
                    d,
                )?)
            }
            _ => HeldBy::Frame,
        };
        let scale = match &carry.scale_by {
            Some(r) => self.law(r, ParamKind::Real)?,
            None => carry.size(),
        };
        let angle = match carry.hold {
            HoldBy::TwoGuides => Value::Constant(0.0),
            _ => self.angle()?,
        };
        let carry = Carry {
            spine,
            held,
            angle,
            scale,
            limits: self.limits()?,
            leave_folds: carry.leave_folds,
        };
        f(&self.profile(&guide, spine)?, &guide, &carry).map_err(failure)
    }

    /// A line sweep other than the plain two.
    fn line(&self, spine: Option<&Chain>) -> Result<Solid, Failure> {
        let def = self.def;
        let guide = self.chain(&def.guide)?;
        let (l1, l2) = (
            self.length(&def.length1_by, def.length1)?,
            self.length(&def.length2_by, def.length2)?,
        );
        let made = |shape: LineShape<'_>| {
            ks::sweep_line_shape(&guide, spine, &shape, &l1, &l2, def.solution).map_err(failure)
        };
        match def.kind {
            SweepType::LineMiddle => made(LineShape::LimitMiddle {
                middle: &self.chain(&def.guide2)?,
            }),
            SweepType::LineSurface => made(LineShape::ReferenceSurface {
                support: &self.sheet(&def.support)?,
                angle: self.angle()?,
            }),
            SweepType::LineCurve => made(LineShape::ReferenceCurve {
                curve: &self.chain(&def.guide2)?,
                angle: self.angle()?,
            }),
            SweepType::LineTangent => made(LineShape::TangencySurface {
                support: &self.sheet(&def.support)?,
            }),
            SweepType::LineDraft => {
                let d = def.direction.as_ref().ok_or("err_gsd_missing")?;
                let direction = direction(self.doc, self.built, self.body_of, self.feature, d)?;
                let angle = self.draft()?;
                made(match def.wall {
                    true => LineShape::Wall { direction, angle },
                    false => LineShape::Draft { direction, angle },
                })
            }
            _ => made(LineShape::TwoLimits {
                second: &self.chain(&def.guide2)?,
            }),
        }
    }

    fn circle(&self, spine: Option<&Chain>) -> Result<Solid, Failure> {
        let def = self.def;
        let guide = self.chain(&def.guide)?;
        let radius = || self.radius();
        let made = |shape: CircleShape<'_>| {
            ks::sweep_circle_shape(&guide, spine, &shape, def.solution).map_err(failure)
        };
        match def.kind {
            SweepType::CircleGuidesRadius => made(CircleShape::TwoGuidesRadius {
                second: &self.chain(&def.guide2)?,
                radius: radius()?,
            }),
            SweepType::CircleAngles => made(CircleShape::CenterAngles {
                reference: &self.chain(&def.guide2)?,
                start: Value::Constant(def.angle),
                end: Value::Constant(def.angle_end),
            }),
            SweepType::CircleTangent => made(CircleShape::TangentGuide {
                support: &self.sheet(&def.support)?,
                second: &self.chain(&def.guide2)?,
            }),
            SweepType::CircleToSurface => made(CircleShape::GuideTangency {
                support: &self.sheet(&def.support)?,
                radius: radius()?,
            }),
            _ => ks::sweep_pipe_law(&guide, spine, &radius()?).map_err(failure),
        }
    }

    fn conic(&self, spine: Option<&Chain>) -> Result<Solid, Failure> {
        let def = self.def;
        let all = [
            &def.guide,
            &def.guide2,
            &def.guide3,
            &def.guide4,
            &def.guide5,
        ];
        let (n, first, last) = match def.kind {
            SweepType::ConicTwoGuides => (2, true, true),
            SweepType::ConicThreeGuides => (3, true, true),
            SweepType::ConicFourGuides => (4, true, false),
            _ => (5, false, false),
        };
        let guides = all[..n]
            .iter()
            .map(|r| self.chain(r))
            .collect::<Result<Vec<_>, _>>()?;
        let sheet = |on: bool, r| on.then(|| self.sheet(r)).transpose();
        let supports = [sheet(first, &def.support)?, sheet(last, &def.support2)?];
        let spec = ConicSpec {
            guides: guides.iter().collect(),
            start: hold(&supports[0], def.angle),
            end: hold(&supports[1], def.angle_end),
            parameter: match &def.parameter_by {
                Some(r) => self.law(r, ParamKind::Real)?,
                None => Value::Constant(def.parameter),
            },
        };
        ks::sweep_conic(&spec, spine).map_err(failure)
    }
}

fn hold(support: &Option<Solid>, angle: f64) -> Option<Tangency<'_>> {
    support.as_ref().map(|support| Tangency { support, angle })
}

/// What making a sweep told beside the sheet.
#[derive(Clone, Debug, Default)]
pub struct SweepTold {
    /// Where the profile folds over itself.
    pub folds: Vec<Fold>,
    /// What having fewer control points did.
    pub light: Option<Lightened>,
}

/// The sheet a Sweep makes, named for `feature`.
pub fn sweep(
    doc: &Document,
    built: &Build,
    def: &GsdSweep,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    sweep_sheet(doc, built, def, feature, body_of).map(|x| named(feature, x.0))
}

/// [`sweep`] with what the dialog tells of it.
pub fn sweep_told(
    doc: &Document,
    built: &Build,
    def: &GsdSweep,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, SweepTold), Failure> {
    let made = sweep_sheet(doc, built, def, feature, body_of);
    let x = Inputs {
        doc,
        built,
        body_of,
        def,
        feature,
    };
    let read = || match (def.kind, &def.spine) {
        (SweepType::Explicit, None) => x.carried(None, ks::sweep_folds),
        (SweepType::Explicit, Some(_)) => x.carried(Some(&x.chain(&def.spine)?), ks::sweep_folds),
        _ => Ok(Vec::new()),
    };
    let (solid, light) = match made {
        Ok(made) => made,
        // A fold is the likely reason; else what the sweep says itself.
        Err(why) => {
            return Err(match read().ok().and_then(|f| f.into_iter().next()) {
                Some(f) if !def.carry.leave_folds => crate::body::Failure {
                    key: "err_gsd_sweep_folded",
                    detail: Some(crate::body::Detail::raw(format!(
                        "{:.3} mm < {:.3} mm",
                        f.has, f.needs
                    ))),
                },
                _ => why,
            })
        }
    };
    let folds = read()?;
    Ok((named(feature, solid), SweepTold { folds, light }))
}

fn sweep_sheet(
    doc: &Document,
    built: &Build,
    def: &GsdSweep,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Solid, Option<Lightened>), Failure> {
    let x = Inputs {
        doc,
        built,
        body_of,
        def,
        feature,
    };
    let spine = match &def.spine {
        None => None,
        Some(_) => Some(x.chain(&def.spine)?),
    };
    // An explicit profile is carried from the start of the whole path; the
    // others are made anew in every plane of the part that is kept.
    let limits = x.limits()?;
    let limited = limits.iter().any(Option::is_some);
    let spine = if limited && def.kind != SweepType::Explicit {
        let path = spine.map_or_else(|| x.chain(&def.guide), Ok)?;
        Some(ks::relimited(&path, &limits).map_err(failure)?)
    } else {
        spine
    };
    let lengths_by_law = def.length1_by.is_some() || def.length2_by.is_some();
    let leaning = def.wall
        || def.draft_by.is_some()
        || def.draft_law != SweepLaw::Constant
        || def.has_places();
    let solid = match def.kind {
        SweepType::Explicit if limited || !def.carry.is_plain() => {
            x.carried(spine.as_ref(), ks::sweep_explicit_carried)?
        }
        SweepType::Explicit if def.angle_by.is_some() || def.has_places() => {
            ks::sweep_explicit_law(
                &x.profile(&x.chain(&def.guide)?, spine.as_ref())?,
                &x.chain(&def.guide)?,
                spine.as_ref(),
                &x.angle()?,
            )
            .map_err(failure)?
        }
        SweepType::Explicit => {
            let guide = x.chain(&def.guide)?;
            let profile = x.profile(&guide, spine.as_ref())?;
            let opts = ks::ExplicitOptions {
                spine,
                angle: def.angle,
                angle_end: def.angle_end,
                law: def.law.kernel(),
                by_curve: def.by_curve,
            };
            ks::sweep_explicit_with(&profile, &guide, &opts).map_err(failure)?
        }
        // Without a spine or a law the sheets are ruled by length ratio, exact
        // along both guides.
        SweepType::Line if spine.is_none() && !lengths_by_law => ks::sweep_line_with(
            &x.chain(&def.guide)?,
            &x.chain(&def.guide2)?,
            def.length1,
            def.length2,
        )
        .map_err(failure)?,
        SweepType::LineDraft if spine.is_none() && !lengths_by_law && !leaning => {
            let d = def.direction.as_ref().ok_or("err_gsd_missing")?;
            let d = direction(doc, built, body_of, feature, d)?;
            ks::sweep_draft(
                &x.chain(&def.guide)?,
                d,
                def.draft,
                def.length1,
                def.length2,
            )
            .map_err(failure)?
        }
        SweepType::CircleThreeGuides => ks::sweep_three_guides(
            &x.chain(&def.guide)?,
            &x.chain(&def.guide2)?,
            &x.chain(&def.guide3)?,
        )
        .map_err(failure)?,
        SweepType::CircleCenterRadius
            if spine.is_none() && def.radius_by.is_none() && !def.has_places() =>
        {
            ks::sweep_circle(&x.chain(&def.guide)?, def.radius).map_err(failure)?
        }
        kind => match kind.profile() {
            1 => x.line(spine.as_ref())?,
            2 => x.circle(spine.as_ref())?,
            _ => x.conic(spine.as_ref())?,
        },
    };
    Ok(thinned(solid, def.lighter))
}

/// `sheet` with fewer control points within `within` mm (0: as it is).
pub(super) fn thinned(sheet: Solid, within: f64) -> (Solid, Option<Lightened>) {
    if !(within > 0.0) {
        return (sheet, None);
    }
    let (sheet, told) = ks::lighter_sheet(&sheet, within);
    (sheet, Some(told))
}
