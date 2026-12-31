// SPDX-License-Identifier: AGPL-3.0-or-later
//! Measuring on from element to element (docs/design/measure.md, "Chain"):
//! the second element of a distance is the first of the next one; every
//! distance stays in the view, and their sum is shown.

use super::Held;
use crate::command::{Cx, Field, FieldValue, Overlay, SelItem};
use crate::measure::Report;

pub(super) const CHAIN: &str = "f_m_chain";
const TOTAL: &str = "f_m_chain_total";
const DISTANCE: &str = "f_m_distance";

#[derive(Default)]
pub(super) struct Chain {
    pub on: bool,
    /// The distances before the one in the boxes, oldest first.
    links: Vec<([Held; 2], Report)>,
}

fn distance(r: &Report) -> Option<f64> {
    r.rows.iter().find_map(|f| match f.value {
        FieldValue::Reading { value, .. } if f.key == DISTANCE => Some(value),
        _ => None,
    })
}

impl Chain {
    pub fn set(&mut self, on: bool) {
        self.on = on;
        if !on {
            self.links.clear();
        }
    }

    pub fn clear(&mut self) {
        self.links.clear();
    }

    /// Goes on: what `held` measured becomes a link, its second element the
    /// first of the next distance. Nothing while a box is empty.
    pub fn go_on(&mut self, cx: &Cx, held: &mut [Held; 2], report: &Report) {
        if !self.on || held.iter().any(|h| h.element.is_none()) {
            return;
        }
        let mut next = Held::default();
        next.set(cx, held[1].item.clone());
        let old = std::mem::replace(held, [next, Held::default()]);
        self.links.push((old, report.clone()));
    }

    /// The elements follow the model; what is gone leaves the chain.
    pub fn sync(&mut self, cx: &Cx, report: impl Fn(&[Held; 2]) -> Report) {
        for (held, r) in &mut self.links {
            for h in held.iter_mut() {
                h.update(cx);
            }
            *r = report(held);
        }
        (self.links).retain(|(held, _)| held.iter().all(|h| h.element.is_some()));
    }

    pub fn links(&self) -> impl Iterator<Item = &[Held; 2]> {
        self.links.iter().map(|l| &l.0)
    }

    /// The sum of all distances, `last` being the one in the boxes.
    pub fn total(&self, last: &Report) -> Option<Field> {
        if self.links.is_empty() {
            return None;
        }
        let reports = self.links.iter().map(|l| &l.1).chain([last]);
        let sum: f64 = reports.filter_map(distance).sum();
        let like = self.links[0].1.rows.iter().find(|f| f.key == DISTANCE)?;
        let mut total = *like;
        total.key = TOTAL;
        if let FieldValue::Reading { value, .. } = &mut total.value {
            *value = sum;
        }
        Some(total)
    }

    pub fn overlay(&self, mut last: Overlay) -> Overlay {
        for (_, r) in &self.links {
            last.points.extend_from_slice(&r.overlay.points);
            last.lines.extend_from_slice(&r.overlay.lines);
            last.labels.extend_from_slice(&r.overlay.labels);
        }
        last
    }

    pub fn held(&self) -> impl Iterator<Item = SelItem> + '_ {
        let first = self.links.iter().map(|l| &l.0[0]);
        first.filter_map(|h| h.item.clone())
    }
}
