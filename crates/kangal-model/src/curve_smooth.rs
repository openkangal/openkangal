// SPDX-License-Identifier: AGPL-3.0-or-later
//! Curve Smooth of Surface Design (docs/design/curve-smooth.md): a
//! curve without its corners and jumps of curvature, or one with an even bend
//! all along, within a deviation.

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{is_default, Document, FeatureId, Reference};
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
use kangal_kernel::bspline::EndPin;
use kangal_kernel::gsd_wire::one_curve::one_curve;
use kangal_kernel::gsd_wire::smooth::{smooth, SmoothError, SmoothOptions};
use kangal_kernel::gsd_wire::smooth_even::even;
use kangal_kernel::gsd_wire::GsdWireError;
use kangal_kernel::wireframe::Piece;
use serde::{Deserialize, Serialize};

/// What a Curve Smooth does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmoothWay {
    /// Corners and jumps of curvature are taken out; the rest stays.
    #[default]
    Corners,
    /// The whole curve gets an even bend.
    Even,
    /// The run becomes one curve with few control points; its corners stay.
    One,
}

impl SmoothWay {
    pub const ALL: [SmoothWay; 3] = [SmoothWay::Corners, SmoothWay::Even, SmoothWay::One];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] =
        &["opt_smooth_corners", "opt_smooth_even", "opt_smooth_one"];
}

/// What the ends of an open curve keep when it is evened out.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SmoothEnds {
    Point,
    /// The point and the direction.
    #[default]
    Direction,
    /// The point, the direction and the curvature.
    Bend,
}

impl SmoothEnds {
    pub const ALL: [SmoothEnds; 3] = [SmoothEnds::Point, SmoothEnds::Direction, SmoothEnds::Bend];
    /// The dialog's list.
    pub const LABELS: &'static [&'static str] = &[
        "opt_smooth_end_point",
        "opt_smooth_end_direction",
        "opt_smooth_end_bend",
    ];

    fn kernel(self) -> EndPin {
        match self {
            SmoothEnds::Point => EndPin::Position,
            SmoothEnds::Direction => EndPin::Tangent,
            SmoothEnds::Bend => EndPin::Curvature,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GsdSmooth {
    #[serde(default, skip_serializing_if = "is_default")]
    pub way: SmoothWay,
    pub curve: Option<Reference>,
    /// mm; how far the new curve may leave the old one; parameter
    /// `Deviation`.
    pub deviation: f64,
    /// `Corners`: only corners are taken out, not places where the curvature
    /// jumps.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub corners_only: bool,
    /// `Even`: what the ends of an open curve keep.
    #[serde(default, skip_serializing_if = "is_default")]
    pub ends: SmoothEnds,
}

impl Default for GsdSmooth {
    fn default() -> GsdSmooth {
        GsdSmooth {
            way: SmoothWay::Corners,
            curve: None,
            deviation: 0.1,
            corners_only: false,
            ends: SmoothEnds::Direction,
        }
    }
}

impl GsdSmooth {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        self.curve.iter().flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.curve.iter_mut()
    }
}

/// What a Curve Smooth did, for its dialog.
#[derive(Clone, Debug, Default)]
pub struct SmoothReading {
    /// The places changed, and how far the new curve leaves the old one there.
    pub places: Vec<(DVec3, f64)>,
    pub before: Vec<Piece>,
    pub after: Vec<Piece>,
    /// `One`: the control points before and after.
    pub points: Option<[usize; 2]>,
    /// `One`: how far the new curve leaves the old one, mm.
    pub moved: f64,
}

/// The wire a Curve Smooth makes.
pub fn curve_smooth(
    doc: &Document,
    built: &Build,
    def: &GsdSmooth,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    curve_smooth_read(doc, built, def, feature, body_of).map(|made| made.0)
}

/// [`curve_smooth`], and what it did.
pub fn curve_smooth_read(
    doc: &Document,
    built: &Build,
    def: &GsdSmooth,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, SmoothReading), Failure> {
    let r = def.curve.as_ref().ok_or("err_gsd_missing")?;
    let geo = wf::gather_all(doc, built, body_of, [r])?;
    if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
        return Err("err_gsd_curve_input".into());
    }
    if def.way == SmoothWay::One {
        return as_one(geo.curves, def.deviation, feature);
    }
    let made = match def.way {
        SmoothWay::Corners => {
            let options = SmoothOptions {
                deviation: def.deviation,
                curvature: !def.corners_only,
                sharpest: None,
            };
            smooth(&geo.curves, &options)
        }
        SmoothWay::Even | SmoothWay::One => even(&geo.curves, def.deviation, def.ends.kernel()),
    };
    let made = made.map_err(|e| {
        Failure::from(match e {
            SmoothError::Empty => "err_gsd_curve_input",
            SmoothError::Deviation => "err_smooth_deviation",
            SmoothError::Apart => "err_gsd_parallel_chain",
            SmoothError::Fine => "err_smooth_fine",
        })
    })?;
    if made.places.is_empty() {
        return Err(Failure::from(match def.way {
            SmoothWay::Corners => "err_smooth_nothing",
            SmoothWay::Even | SmoothWay::One => "err_smooth_even_nothing",
        }));
    }
    let body = wf::wire_body(feature, &made.pieces)?;
    let reading = SmoothReading {
        places: made.places,
        before: geo.curves,
        after: made.pieces,
        points: None,
        moved: 0.0,
    };
    Ok((body, reading))
}

/// The run as one curve.
fn as_one(
    before: Vec<Piece>,
    deviation: f64,
    feature: FeatureId,
) -> Result<(Body, SmoothReading), Failure> {
    let made = one_curve(&before, deviation).map_err(|e| {
        Failure::from(match e {
            GsdWireError::BadValue(_) => "err_smooth_deviation",
            GsdWireError::NotChained => "err_gsd_parallel_chain",
            GsdWireError::NoResult => "err_smooth_one_nothing",
            _ => "err_smooth_fine",
        })
    })?;
    let after = vec![made.piece];
    let body = wf::wire_body(feature, &after)?;
    let reading = SmoothReading {
        places: made.joints.into_iter().map(|p| (p, made.off)).collect(),
        before,
        after,
        points: Some(made.points),
        moved: made.off,
    };
    Ok((body, reading))
}
