// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many parts on as few plates as they need, side by side: never one over the
//! shadow of another. The height of a plate costs its time once, so parts of
//! like height stand together where that needs no plate more.

use crate::nest::{nest, nest_in_order, Ask, Laid, Shape};

/// A part, or a part with its supports, to be printed so many times.
#[derive(Clone, Debug)]
pub struct Item {
    pub shadow: Shape,
    pub height: f64,
    /// Of the material in it, mm³.
    pub volume: f64,
    pub count: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Laying {
    pub laid: Vec<Laid>,
    pub plates: usize,
    /// Items larger than the plate, one number for each piece.
    pub left: Vec<usize>,
    /// Items higher than the room of the printer: none of them is laid.
    pub high: Vec<usize>,
}

impl Laying {
    /// The height of the highest part on each plate.
    pub fn heights(&self, items: &[Item]) -> Vec<f64> {
        let mut out = vec![0.0; self.plates];
        for l in &self.laid {
            out[l.sheet] = f64::max(out[l.sheet], items[l.part].height);
        }
        out
    }

    /// Hours for all plates: what is laid down at `speed` cm³ an hour, and
    /// every plate its height at `rise` mm an hour.
    pub fn hours(&self, items: &[Item], speed: f64, rise: f64) -> f64 {
        let volume: f64 = self.laid.iter().map(|l| items[l.part].volume).sum();
        volume / 1000.0 / speed + self.heights(items).iter().sum::<f64>() / rise
    }
}

/// Lays all `items` on plates as `ask` says, whose room is `high`.
pub fn lay(ask: &Ask, high: f64, items: &[Item]) -> Laying {
    let too_high: Vec<usize> = (0..items.len())
        .filter(|i| items[*i].count > 0 && items[*i].height > high + 1e-6)
        .collect();
    let count = |i: usize| match too_high.contains(&i) {
        true => 0,
        false => items[i].count,
    };
    let counts: Vec<usize> = (0..items.len()).map(count).collect();
    let shapes: Vec<Shape> = items.iter().map(|i| i.shadow.clone()).collect();
    let first = nest(ask, &shapes, &counts);
    let of = |laid, plates, left| Laying {
        laid,
        plates,
        left,
        high: too_high.clone(),
    };
    let own = of(first.laid, first.sheets, first.left);
    if own.plates < 2 {
        return own;
    }
    // The highest ones first; those as high in the order of their size.
    let mut kinds: Vec<usize> = (0..items.len()).collect();
    kinds.sort_by(|a, b| {
        let (a, b) = (&items[*a], &items[*b]);
        (b.height.total_cmp(&a.height)).then(b.shadow.area.total_cmp(&a.shadow.area))
    });
    let order: Vec<usize> = (kinds.into_iter())
        .flat_map(|k| std::iter::repeat_n(k, counts[k]))
        .collect();
    let sorted = nest_in_order(ask, &shapes, &order);
    let sorted = of(sorted.laid, sorted.sheets, sorted.left);
    let sum = |l: &Laying| l.heights(items).iter().sum::<f64>();
    let is_better = sorted.plates < own.plates
        || sorted.plates == own.plates && sum(&sorted) < sum(&own) - 1e-9;
    match sorted.left.len() <= own.left.len() && is_better {
        true => sorted,
        false => own,
    }
}
