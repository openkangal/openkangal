// SPDX-License-Identifier: AGPL-3.0-or-later
//! Find a Way Out of Exploded View in Steps (docs/design/way-out.md): the parts
//! of a step and all that is beside them where the step begins, handed to the
//! search.

use crate::asm_flexible::AsBuilt;
use crate::command::Cx;
use crate::product::Product;
use crate::taking_apart::standing::Standing;
use crate::taking_apart::way::{way_out, Answer, Asked, Still, TIME};
use crate::taking_apart::{units, Explosion};

/// The way out for the parts of step `at` of `e`, with what goes along with
/// them, from where the steps before it leave everything. `contact` and `gap`:
/// 0 is by itself.
pub(super) fn find(
    cx: &Cx,
    start: &Product,
    e: &Explosion,
    at: usize,
    [contact, gap]: [f64; 2],
) -> Result<Answer, &'static str> {
    let step = e.steps.get(at).filter(|s| !s.parts.is_empty());
    let step = step.ok_or("err_apart_way_parts")?;
    let built = AsBuilt::of(cx).ok_or("err_asm_not_product")?;
    let begins: f64 = e.steps[..at].iter().map(|s| s.seconds).sum();
    let mut p = start.clone();
    for (c, to) in e.places(start, begins) {
        p.set_world(c, &to);
    }
    let mut bodies = Standing::of(&built, &p).bodies();
    let (mut part, mut rest) = (Vec::new(), Vec::new());
    for c in units(&p.components) {
        let Some(tris) = bodies.remove(&c.id) else {
            continue;
        };
        match e.goes(c.id, step) {
            true => part.extend(tris),
            false => rest.push(Still { id: c.id, tris }),
        }
    }
    let above = |v: f64| (v > 0.0).then_some(v);
    let asked = Asked {
        contact: above(contact),
        gap: above(gap),
        time: TIME,
    };
    way_out(&step.parts, &part, rest, &asked).map_err(|r| r.key())
}
