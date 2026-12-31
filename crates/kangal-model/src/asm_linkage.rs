// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving a component with all that is tied to it (docs/design/
//! quick-joining.md, "A linkage under the hand"), over
//! `kangal_solve::rigid_pull`.

use crate::asm_constraint::{model_of, options, transform_of, v3};
use crate::asm_flexible::{inner_of, AsBuilt};
use crate::command::ModelCx;
use crate::product::ComponentId;
use glam::DVec3;
use kangal_kernel::transform::Transform;

/// Where the components of the active product go when the point `grip` of
/// component `c` (in the product's frame, where it is now) is pulled to
/// `target`, each round by `reach` at the most. Only those that move are
/// named. `None`: `c` is fixed, or the constraints could not be kept.
pub fn pulled(
    cx: &dyn ModelCx,
    c: ComponentId,
    grip: DVec3,
    target: DVec3,
    reach: f64,
) -> Option<Vec<(ComponentId, Transform)>> {
    let (p, built) = (cx.doc().product()?, AsBuilt::of(cx)?);
    let owner = cx.constraints().active;
    let mut m = model_of(p, &built, owner, &|_| true);
    let own = |b: &ComponentId| *b == c || inner_of(*b).is_some_and(|(holder, _)| holder == c);
    let body = m.bodies.iter().position(own)?;
    let before = m.rigid.bodies.clone();
    let local = transform_of(&before[body].pose).inverse().point(grip);
    m.rigid
        .pull(body, v3(local), v3(target), reach, &options())?;
    let at = |b: usize| Some(transform_of(&m.rigid.bodies[b].pose));
    // A value with limits stays between them.
    if m.limited.iter().any(|l| l.past(&at).is_some()) {
        return None;
    }
    let moved = (m.bodies)
        .iter()
        .zip(m.rigid.bodies.iter().zip(&before))
        .filter(|(_, (now, was))| now.pose != was.pose)
        .map(|(c, (now, _))| (*c, transform_of(&now.pose)))
        .collect();
    Some(p.with_copies(moved))
}
