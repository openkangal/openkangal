// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two parts, each somewhere else than the view has it: how deep they go into
//! each other, by the rules of a clash.

use super::pair::{bodies, Body};
use super::{run, thread, Kind, Options, Threads, PAIR_LIMIT};
use crate::build::Shape;
use kangal_kernel::transform::Transform;

/// The least move that takes parts `a` and `b` apart (mm; 0: not known) when
/// each is moved from where `shapes` has it; `None`: they do not clash, or are
/// a screw in its thread. `sag`: [`Options::sag`].
pub fn depth_moved(
    shapes: &[Shape],
    threads: &Threads,
    (a, to_a): (u64, &Transform),
    (b, to_b): (u64, &Transform),
    sag: f64,
) -> Option<f64> {
    let options = Options {
        clearance: None,
        sag,
        pair_limit: None,
    };
    // Only `b` is moved, as `a` sees it.
    let seen = to_b.then(&to_a.inverse());
    let fixed = bodies(shapes, a);
    let moved: Vec<Body> = bodies(shapes, b).iter().map(|x| x.moved(&seen)).collect();
    let own = thread::on_part(threads, a);
    let other = thread::on_part(threads, b);
    let other: Vec<_> = other.iter().map(|t| t.transformed(&seen)).collect();
    let late = run::within(PAIR_LIMIT);
    let sides = ((&fixed[..], &own[..]), (&moved[..], &other[..]));
    let (row, _) = thread::pair_in_threads(sides.0, sides.1, &options, late.as_ref());
    row.filter(|c| c.kind == Kind::Clash).map(|c| c.value.abs())
}
