// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two bodies on one axis, told by radius and height (docs/design/clash.md,
//! "Parts round one axis"): rings of blades, their casing, the discs that
//! carry them.

use super::by_triangles::Limits;
use super::pair::{Body, Met};
use kangal_kernel::interrupt;
use kangal_kernel::measure::Closest;
use kangal_kernel::turned::{gap, Gap, Profile};
use std::sync::Arc;
use std::time::Duration;

/// Two bodies with fewer faces than this together are measured face by face as
/// fast.
const MANY: usize = 64;

/// What is not told by then the other ways tell.
// It takes a second at most, on a machine with nothing else to do. With 5 s a
// rotor in its casing ran out of them beside a large build, and the other ways
// took minutes and did not decide it.
const TIME: Duration = Duration::from_secs(30);

/// What `a` and `b` do, and how far off its length may be. `None`: it is not
/// told by radius and height, and nothing is known.
pub(super) fn by_rounds(a: &Body, b: &Body, limits: &Limits) -> Option<(Met, Option<f64>)> {
    if a.solid.faces.len() + b.solid.faces.len() < MANY {
        return None;
    }
    let found = interrupt::run(super::run::within(TIME), || {
        let (pa, pb) = (a.profile()?, b.profile()?);
        gap(
            (a.solid.as_ref(), &*pa),
            (b.solid.as_ref(), &*pb),
            limits.reach,
            limits.band,
        )
    });
    let told = |c: Closest| Met::Apart(Some((c.distance, c.a, c.b)));
    match found.ok()?? {
        Gap::Beyond => Some((Met::Apart(None), None)),
        // Within the band: a contact, whatever it is exactly.
        Gap::Exact(c) | Gap::Near(c) => Some((told(c), None)),
        // At the band it may be either.
        Gap::Within(c, off) if c.distance - off <= limits.band => None,
        Gap::Within(c, off) => Some((told(c), Some(off))),
    }
}

impl Body<'_> {
    /// Itself by radius and height, made for the first pair that asks.
    fn profile(&self) -> Option<Arc<Profile>> {
        if let Some(known) = self.profile.get() {
            return known.clone();
        }
        let made = Profile::new(&self.solid, &self.mesh).map(Arc::new);
        // One cut short is not kept.
        if !interrupt::stopped() {
            let _ = self.profile.set(made.clone());
        }
        made
    }
}

#[cfg(test)]
#[path = "one_axis_tests.rs"]
mod tests;
