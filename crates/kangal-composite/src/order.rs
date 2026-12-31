// SPDX-License-Identifier: AGPL-3.0-or-later
//! A good order of layers from the number of them in each direction: what a
//! zone knows before anybody has thought about the order.

use crate::stack::{direction, same_direction, Layer, Stack};

/// How many layers of a material lie in a direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Count {
    pub material: usize,
    pub angle: f64,
    pub layers: usize,
}

struct Left {
    layer: Layer,
    whole: usize,
    left: usize,
}

/// Symmetric when at most one count is odd, layers at 45 outside, equal ones
/// spread as far apart as they go.
pub fn arrange(counts: &[Count]) -> Stack {
    let mut half: Vec<Left> = Vec::new();
    let mut middle: Vec<Layer> = Vec::new();
    for c in counts {
        let layer = Layer::new(c.material, direction(c.angle));
        middle.extend((c.layers % 2 == 1).then_some(layer));
        half.push(Left {
            layer,
            whole: c.layers / 2,
            left: c.layers / 2,
        });
    }
    let mut lower: Vec<Layer> = Vec::new();
    while let Some(n) = next(&half, lower.last()) {
        half[n].left -= 1;
        lower.push(half[n].layer);
    }
    let upper: Vec<Layer> = lower.iter().rev().copied().collect();
    lower.extend(middle);
    lower.extend(upper);
    Stack::new(lower)
}

/// The direction of which the largest share still waits; not the one just laid
/// when there is a choice. ±45 come first at the outside.
fn next(half: &[Left], last: Option<&Layer>) -> Option<usize> {
    let slanted = |l: &Layer| same_direction(l.angle.abs(), 45.0);
    let rank = |l: &Left| {
        let other = last.is_none_or(|p| !p.same(&l.layer));
        let opposite = last.is_some_and(|p| slanted(p) && same_direction(p.angle, -l.layer.angle));
        let first = last.is_none() && slanted(&l.layer);
        let waits = l.left as f64 / l.whole as f64;
        // A pair of +45 and -45 is not torn apart.
        let laid = |p: &Layer| half.iter().find(|h| h.layer.same(p)).map_or(0, |h| h.left);
        let pair = opposite && last.is_some_and(|p| laid(p) < l.left);
        (other, first || pair, waits)
    };
    let mut best: Option<(usize, (bool, bool, f64))> = None;
    for (n, l) in half.iter().enumerate().filter(|(_, l)| l.left > 0) {
        let own = rank(l);
        if best.is_none_or(|(_, b)| own > b) {
            best = Some((n, own));
        }
    }
    best.map(|(n, _)| n)
}
