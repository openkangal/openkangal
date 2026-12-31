// SPDX-License-Identifier: AGPL-3.0-or-later
//! The even shaft joint (docs/design/kinematics.md "Even shaft joint"): two
//! shafts that meet in a point and turn alike however they are bent.

use super::Joint;
use glam::{DQuat, DVec3};
use kangal_solve::rigid::Relation;

/// What the joint holds besides the common point, between bodies `ia` and
/// `ib`: `shafts` are the directions of the two shafts, each in its own part.
/// The shafts turn alike from where they stood when the joint was made.
/// `None`: they point against each other, or are no directions.
pub(super) fn relation(
    joint: &Joint,
    shafts: [[f64; 3]; 2],
    (ia, ib): (usize, usize),
) -> Option<Relation> {
    let zero = joint.zero.transform()?;
    let one = DVec3::from_array(shafts[0]).try_normalize()?;
    // The second shaft as the first part sees it.
    let two = zero
        .direction(DVec3::from_array(shafts[1]))
        .try_normalize()?;
    if one.dot(two) < -0.999 {
        return None;
    }
    let across = one.any_orthonormal_vector();
    let own = [across, one.cross(across)];
    // The same two directions bent with the shaft, without a twist.
    let bend = DQuat::from_rotation_arc(one, two);
    let back = zero.inverse();
    let [x, y] = own.map(|d| back.direction(bend * d).to_array());
    Some(Relation::Untwisted {
        a: (ia, own[0].to_array(), own[1].to_array()),
        b: (ib, x, y),
    })
}
