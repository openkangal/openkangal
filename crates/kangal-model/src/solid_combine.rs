// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solid Combine (Part Design sketch-based): the solid common to the extrusions
//! of two profiles, each along its own direction (the normal of its plane
//! unless another is given) through everything (docs/design/solid-combine.md).
//! The tool adds material like a Pad.
//!
//! Names: a face swept by an element of the first profile is `Side` of
//! that element, one swept by the second profile `OtherSide`; a cap (a
//! profile meeting the other's extrusion end-on, never with the long
//! prisms used here) `StartCap` / `EndCap` of its region.

use crate::body::{self, Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, ProfileSource, Reference, SolidCombine};
use crate::extrude::{closed_profile, Profile};
use crate::naming::{FaceName, Role};
use crate::operations::BodyOf;
use glam::DVec3;
use kangal_kernel::boolean::{self, BooleanResult, Operand};
use kangal_kernel::prism::FaceTag;

/// The sine of the smallest angle between the two directions, and between a
/// direction and the plane of its profile: about a twentieth of a degree.
const SLIGHTEST: f64 = 1e-3;

/// A profile with the unit direction it is extruded along.
struct Component {
    profile: Profile,
    along: DVec3,
}

/// What a component is found in: the part, the body before the feature and
/// the results of the others.
struct Around<'a> {
    doc: &'a Document,
    built: &'a Build,
    editing: Option<FeatureId>,
    input: Option<&'a Body>,
    body_of: BodyOf<'a>,
}

impl Around<'_> {
    /// The profile `source` of `of`, extruded along `direction`.
    fn component(
        &self,
        of: FeatureId,
        source: &Option<ProfileSource>,
        direction: &Option<Reference>,
    ) -> Result<Component, Failure> {
        let (doc, built) = (self.doc, self.built);
        let found = crate::profile_source::find(doc, built, of, source, self.input, self.body_of)?;
        let profile = closed_profile(&found)?;
        let normal = profile.plane.normal();
        let Some(r) = direction else {
            return Ok(Component {
                profile,
                along: normal,
            });
        };
        let along = crate::transformation::resolve(doc, built, self.input, self.editing, r)?
            .direction()
            .ok_or("err_ref_not_direction")?
            .normalize_or_zero();
        let up = along.dot(normal);
        if up.abs() < SLIGHTEST {
            return Err("err_direction_in_plane".into());
        }
        Ok(Component {
            profile,
            along: along * up.signum(),
        })
    }
}

/// The extrusion of `c` reaching `reach` to both sides of its plane, with
/// the names of its faces; `side` names the faces its curves sweep.
fn long_prism(c: &Component, reach: f64, feature: FeatureId, side: Role) -> Body {
    let p = &c.profile;
    let (solid, tags) = p.prism_along(-reach, reach, c.along);
    let faces = tags
        .iter()
        .map(|tag| {
            let (role, element) = match tag {
                FaceTag::Side { curve } => (side, p.elements[*curve]),
                FaceTag::StartCap { outer } => (Role::StartCap, p.cap_of_tag(outer)),
                FaceTag::EndCap { outer } => (Role::EndCap, p.cap_of_tag(outer)),
            };
            FaceName::new(feature, role, element, 0)
        })
        .collect();
    Body::new(solid, faces)
}

/// The solid a Solid Combine adds to the body `input`. `editing`: the
/// feature itself, when it is in the part already.
pub fn tool(
    doc: &Document,
    built: &Build,
    x: &SolidCombine,
    editing: Option<FeatureId>,
    input: Option<&Body>,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let feature = editing.unwrap_or(FeatureId(0));
    let first = x.first.ok_or("err_solid_combine_no_first")?;
    let second = x.second.ok_or("err_solid_combine_no_second")?;
    let same = first == second
        && x.first_profile == x.second_profile
        && x.first_direction == x.second_direction;
    if same {
        return Err("err_solid_combine_same".into());
    }
    let around = Around {
        doc,
        built,
        editing,
        input,
        body_of,
    };
    let a = around.component(first, &x.first_profile, &x.first_direction)?;
    let b = around.component(second, &x.second_profile, &x.second_direction)?;
    // Parallel prisms: their common part has no end along them.
    let turn = a.along.cross(b.along).length();
    if turn < SLIGHTEST {
        return Err("err_solid_combine_parallel".into());
    }
    let samples = [a.profile.samples(), b.profile.samples()];
    let points = samples.concat();
    let mut span: f64 = 0.0;
    for p in &points {
        for q in &points {
            span = span.max((*p - *q).length());
        }
    }
    // A point of both prisms lies no farther along either than this: the
    // two ways to it and the line between the profiles are a triangle with
    // the angle between the directions.
    let reach = span / turn + 10.0;
    let pa = long_prism(&a, reach, feature, Role::Side);
    let pb = long_prism(&b, reach, feature, Role::OtherSide);
    let made =
        boolean::intersect(&pa.solid, &pb.solid).map_err(|e| body::failure(doc, &e, &pa, &pb))?;
    let BooleanResult::Solid { solid, history } = made else {
        return Err("err_solid_combine_empty".into());
    };
    let mut faces: Vec<FaceName> = history
        .faces
        .iter()
        .map(|o| match o.source.operand {
            Operand::A => pa.faces[o.source.face],
            Operand::B => pb.faces[o.source.face],
        })
        .collect();
    body::number_pieces(&solid, &mut faces);
    Ok(Body::new(solid, faces))
}
