// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillet of Surface Design (docs/design/fillet-options.md §11):
//! the round a ball leaves that rolls between two surfaces.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{section_shape, Document, FeatureId, FilletSection, Reference, Variation};
use crate::naming::{FaceName, Role, SubName, SubRef};
use crate::sketch::ElementId;
use crate::surface_ops::{surface_of, Surface};
use crate::wireframe::{self as wf, BodyOf};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::fillet::{
    self as kf, FaceFillet, FilletLimit, LimitAt, RoundEnds, SectionShape, SheetBall, SheetFace,
    SheetFilletError, SheetRound, SheetSide,
};
use kangal_kernel::gsd_ops::CutAlongError;
use serde::{Deserialize, Serialize};

/// A surface a fillet rolls on.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct FilletSupport {
    /// A face of a surface (the ball touches this face, the whole surface is
    /// trimmed), a surface of one face, or a face of a solid.
    pub surface: Option<Reference>,
    /// The ball lies on the surface's other side.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
}

/// What gives the size of the ball.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RoundSize {
    /// One radius.
    #[default]
    Radius,
    /// A radius at each end of the round.
    TwoRadii,
    /// The straight distance of the lines it touches the surfaces along.
    Width,
    /// The edges of one of the two faces that the round reaches up to.
    HoldCurve,
}

impl RoundSize {
    /// In the order of the dialog's list.
    pub const ALL: [RoundSize; 4] = [
        RoundSize::Radius,
        RoundSize::TwoRadii,
        RoundSize::Width,
        RoundSize::HoldCurve,
    ];
}

/// A fillet between two surfaces.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdFillet {
    pub first: FilletSupport,
    pub second: FilletSupport,
    pub radius: f64,
    #[serde(default)]
    pub section: FilletSection,
    /// `Conic`: 0.05 (flat) to 0.95 (nearly the sharp edge).
    #[serde(default = "half")]
    pub conic: f64,
    /// `Curvature`: 0.05 to 0.95, how long the curve stays by the surfaces.
    #[serde(default = "half")]
    pub tension: f64,
    /// The surfaces stay whole: the result is the round alone.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub untrimmed: bool,
    #[serde(default, skip_serializing_if = "crate::doc::is_default")]
    pub size: RoundSize,
    /// `TwoRadii`: the radius at the other end (mm); `radius` is the one at
    /// the end from which the first surface lies on the left, seen from the
    /// ball.
    #[serde(default = "five", skip_serializing_if = "is_five")]
    pub end_radius: f64,
    /// `TwoRadii`: how the one goes over into the other.
    #[serde(default, skip_serializing_if = "Variation::is_cubic")]
    pub variation: Variation,
    /// `Width`: the width (mm).
    #[serde(default = "five", skip_serializing_if = "is_five")]
    pub width: f64,
    /// `HoldCurve`: edges of one of the two faces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hold: Vec<Reference>,
    /// The round goes on past the end of the shorter surface to that of the
    /// longer one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub long: bool,
    /// Points or planes the round begins and ends at; at most two.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stops: Vec<Reference>,
    /// With one stop: the shorter part stays, not the longer one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub other_part: bool,
    /// This surface alone stays whole, with the other one trimmed.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_first: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub whole_second: bool,
    /// A third surface between the two that the round takes the place of; its
    /// size then follows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub middle: Option<FilletSupport>,
}

fn five() -> f64 {
    5.0
}

fn is_five(v: &f64) -> bool {
    *v == 5.0
}

fn half() -> f64 {
    0.5
}

impl Default for GsdFillet {
    fn default() -> Self {
        GsdFillet {
            first: Default::default(),
            second: Default::default(),
            radius: 5.0,
            section: Default::default(),
            conic: half(),
            tension: half(),
            untrimmed: false,
            size: RoundSize::Radius,
            end_radius: five(),
            variation: Variation::Cubic,
            width: five(),
            hold: Vec::new(),
            long: false,
            stops: Vec::new(),
            other_part: false,
            whole_first: false,
            whole_second: false,
            middle: None,
        }
    }
}

impl GsdFillet {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let both = self.first.surface.iter().chain(&self.second.surface);
        let middle = self.middle.iter().flat_map(|m| &m.surface);
        both.chain(middle)
            .chain(&self.hold)
            .chain(&self.stops)
            .flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.first
            .surface
            .iter_mut()
            .chain(&mut self.second.surface)
            .chain(self.middle.iter_mut().flat_map(|m| &mut m.surface))
            .chain(&mut self.hold)
            .chain(&mut self.stops)
    }

    /// Which of the two are cut at the round and joined to it.
    pub fn trims(&self) -> [bool; 2] {
        [self.whole_first, self.whole_second].map(|whole| !(self.untrimmed || whole))
    }

    /// The surfaces the result takes in: they are hidden while it is there.
    pub fn taken(&self) -> Vec<FeatureId> {
        let [first, second] = self.trims();
        let sides = [(first, &self.first), (second, &self.second)];
        let mut out: Vec<FeatureId> = (sides.iter())
            .filter(|x| x.0)
            .flat_map(|x| &x.1.surface)
            .flat_map(|r| r.features())
            .collect();
        if first || second {
            let middle = self.middle.iter().flat_map(|m| &m.surface);
            out.extend(middle.flat_map(|r| r.features()));
        }
        out
    }
}

/// The surface of a side and the face of it the ball rolls on.
fn side_of(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    r: &Reference,
) -> Result<(Surface, usize), Failure> {
    let Reference::Sub(name) = r else {
        let surface = surface_of(doc, built, body_of, r)?;
        return match surface.sheet.faces.len() {
            1 => Ok((surface, 0)),
            _ => Err("err_sfillet_face".into()),
        };
    };
    let owner = *r.features().last().ok_or("err_ref_missing")?;
    let body = body_of(owner).ok_or("err_upstream")?;
    if body.solid.kind() != Some(BodyKind::Sheet) {
        return Ok((surface_of(doc, built, body_of, r)?, 0));
    }
    let SubRef::Face(face) = body.resolve(name)? else {
        return Err("err_offset_not_surface".into());
    };
    let whole = Reference::Plane(owner);
    Ok((surface_of(doc, built, body_of, &whole)?, face))
}

fn failed(e: SheetFilletError) -> Failure {
    let with = |key, text: String| Failure {
        key,
        detail: Some(Detail::raw(text)),
    };
    match &e {
        SheetFilletError::BadRadius => "err_fillet_radius".into(),
        SheetFilletError::NoFace => "err_sfillet_face".into(),
        SheetFilletError::Ball(why) => with("err_sfillet_ball", why.clone()),
        SheetFilletError::Cut {
            side,
            error: CutAlongError::EndsInside,
        } => with("err_sfillet_ends", format!("{}", side + 1)),
        SheetFilletError::Cut { error, .. } => with("err_sfillet_cut", error.to_string()),
        SheetFilletError::Join(e) => with("err_sfillet_join", e.to_string()),
        SheetFilletError::Folded => "err_sfillet_folded".into(),
        SheetFilletError::Stop(_) => "err_sfillet_stop".into(),
    }
}

/// The size of the ball; edges it is held on lie on one of `owners`.
fn ball_of(def: &GsdFillet, owners: [FeatureId; 2], body_of: BodyOf) -> Result<SheetBall, Failure> {
    let variation = match def.variation {
        Variation::Cubic => kf::LawKind::Cubic,
        Variation::Linear => kf::LawKind::Linear,
    };
    Ok(match def.size {
        RoundSize::Radius => SheetBall::Even,
        RoundSize::TwoRadii => SheetBall::To(def.end_radius, variation),
        RoundSize::Width => SheetBall::Width(def.width),
        RoundSize::HoldCurve => {
            let mut edges = Vec::new();
            let mut side = None;
            for r in &def.hold {
                let Reference::Sub(SubName::Edge(name)) = r else {
                    return Err("err_sfillet_hold".into());
                };
                let owner = *r.features().last().ok_or("err_ref_missing")?;
                let here = owners.iter().position(|&o| o == owner);
                let here = here.ok_or("err_sfillet_hold")?;
                if side.is_some_and(|s| s != here) {
                    return Err("err_sfillet_hold".into());
                }
                side = Some(here);
                let body = body_of(owner).ok_or("err_upstream")?;
                if body.solid.kind() != Some(BodyKind::Sheet) {
                    return Err("err_sfillet_hold".into());
                }
                edges.extend(body.resolve_edge_pieces(name)?);
            }
            let side = side.ok_or("err_fillet_hold")?;
            SheetBall::Hold { side, edges }
        }
    })
}

/// Where the round begins and ends before the surfaces do.
fn stops_of(
    doc: &Document,
    built: &Build,
    def: &GsdFillet,
    body_of: BodyOf,
) -> Result<Vec<FilletLimit>, Failure> {
    if def.stops.len() > 2 {
        return Err("err_sfillet_stops".into());
    }
    let mut out = Vec::new();
    for r in &def.stops {
        let at = match wf::point(doc, built, body_of, r) {
            Ok(p) => LimitAt::Point(p),
            Err(_) => LimitAt::Plane(wf::plane(doc, built, body_of, r)?),
        };
        out.push(FilletLimit {
            at,
            flip: def.other_part,
        });
    }
    Ok(out)
}

/// The sheet a Fillet makes, named for `feature`: the round's faces are its
/// `Fillet`, those of the trimmed surfaces copies of their own.
pub fn surface_fillet(
    doc: &Document,
    built: &Build,
    def: &GsdFillet,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let shape = section_shape(def.section, def.conic, def.tension);
    if let SectionShape::Conic(v) | SectionShape::Curvature(v) = shape {
        let [least, most] = SectionShape::RANGE;
        if !(least..=most).contains(&v) {
            return Err("err_fillet_shape".into());
        }
    }
    let side = |s: &FilletSupport| {
        side_of(
            doc,
            built,
            body_of,
            s.surface.as_ref().ok_or("err_gsd_missing")?,
        )
    };
    let (one, two) = (side(&def.first)?, side(&def.second)?);
    let trim = def.trims();
    if trim != [false; 2] && one.0.owner == two.0.owner {
        return Err("err_sfillet_same".into());
    }
    let sides = [(&one, &def.first), (&two, &def.second)].map(|((surface, face), s)| SheetSide {
        sheet: &surface.sheet,
        face: *face,
        behind: s.reversed,
    });
    let spec = FaceFillet {
        radius: def.radius,
        shape,
    };
    let made = match &def.middle {
        Some(middle) if middle.surface.is_some() => {
            let (surface, face) = side(middle)?;
            let middle = SheetSide {
                sheet: &surface.sheet,
                face,
                behind: middle.reversed,
            };
            kf::fillet_three(sides, middle, trim)
        }
        _ => {
            let round = SheetRound {
                spec,
                ball: ball_of(def, [one.0.owner, two.0.owner], body_of)?,
                ends: if def.long {
                    RoundEnds::Long
                } else {
                    RoundEnds::Short
                },
                stops: stops_of(doc, built, def, body_of)?,
                trim,
            };
            kf::fillet_surfaces_with(sides, &round)
        }
    }
    .map_err(failed)?;
    let own = |i: usize| FaceName::new(feature, Role::Fillet, ElementId(i as u32 + 1), 0);
    let faces = made.faces;
    let Some(joined) = made.joined else {
        let names = (0..made.round.faces.len()).map(own).collect();
        return Ok(Body::new(made.round, names));
    };
    let names = [&one.0.names, &two.0.names];
    let left = faces.iter().filter_map(|f| match *f {
        SheetFace::Sheet { side, face } => Some((names[side][face], side as u32 + 1)),
        SheetFace::Round(_) => None,
    });
    let mut left = crate::operations::copied(left, feature).into_iter();
    let names = faces
        .iter()
        .filter_map(|f| match *f {
            SheetFace::Round(i) => Some(own(i)),
            SheetFace::Sheet { .. } => left.next(),
        })
        .collect();
    Ok(Body::new(joined, names))
}
