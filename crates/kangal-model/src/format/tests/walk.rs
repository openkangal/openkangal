// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walks a written document along the description: every key described, every
//! described key written.

use super::*;
use crate::test_support::described::{described, Walk};

/// Choice variants that are the default of a field written only when
/// not the default: no saved file holds them, though a reader accepts
/// them.
const DEFAULT_ONLY: &[&str] = &[
    "HealContinuity::Point",
    "Variation::Cubic",
    "FaceFilletSize::Radius",
    "RotationMode::AxisAngle",
    "LineLength::Length",
    "ConstraintMode::Driving",
    "ExtrapolateLimit::Length",
    "ExtrapolateBend::Even",
    "SurfaceContinuity::Tangent",
    "SmCornerRelief::None",
    "SmHeightType::OuterMould",
    "SmBendRelief::Part",
    "SmBendLine::Middle",
    "SmLimitWay::Distances",
    "SmBendPlace::Mould",
    "SmHemForm::Radius",
    "SmCloseForm::Edges",
    "MeasureReach::Least",
    "CornerKind::Automatic",
    "SplineForm::Through",
    "BendLegs::Sharp",
    "BendsBetween::Evenly",
    "SmOutside::Refuse",
    "SmGoodSide::None",
    "SmCornerShape::Round",
    "SmRollSize::Outer",
    "CpAxis::Normal",
    "FrameOnLine::Middle",
    "HeldAt::Top",
    "Hold::Curvature",
    "Hollow::Closed",
    "LightKind::Isophotes",
    "OnMiss::Count",
    "RoundSize::Radius",
    "SmoothEnds::Direction",
    "SmoothWay::Corners",
    "SplineEnd::Direction",
    "SplineWay::Through",
    "WallCorners::Open",
    "WheelMiddle::Angles",
    "WheelSection::Typed",
    "ZeroBy::direction",
];

/// Choice variants of an item a part holds once (the sheet metal
/// parameters): the all-features document shows one of them.
const ONE_ITEM_ONLY: &[&str] = &[
    "SmCornerRelief::Round",
    "SmCornerRelief::Square",
    "SmExtremity::Minimum",
    "SmExtremity::Square",
    "BendsBetween::Refuse",
    // Written only when it is not this one.
    "StandardThread::cosmetic",
    // A part has one source.
    "SourceKind::Unknown",
    "SourceKind::Bought",
];

#[test]
fn the_description_matches_what_the_program_writes() {
    let file = all_features_json();
    let walk = Walk::over(TYPES, &file);
    assert!(
        walk.problems.is_empty(),
        "the file and the description disagree: {:#?}",
        walk.problems
    );
    let described = described(TYPES);
    let never: Vec<&String> = described
        .difference(&walk.seen)
        .filter(|d| !DEFAULT_ONLY.contains(&d.as_str()))
        .filter(|d| !ONE_ITEM_ONLY.contains(&d.as_str()))
        .collect();
    assert!(never.is_empty(), "described but not in the all-features document (add it there, or drop it from the description): {never:?}");
    let unlisted: Vec<&String> = walk.seen.difference(&described).collect();
    assert!(unlisted.is_empty(), "{unlisted:?}");
}

/// Two features of the same name in Rust would share one description, and
/// the later one would be read as the first.
#[test]
fn every_described_type_has_a_name_of_its_own() {
    let mut seen = BTreeSet::new();
    let twice: Vec<&str> = super::super::types::TYPES
        .iter()
        .map(|t| t.name)
        .filter(|n| !seen.insert(*n))
        .collect();
    assert!(twice.is_empty(), "{twice:?}");
}
