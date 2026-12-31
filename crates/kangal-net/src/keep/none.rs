// SPDX-License-Identifier: AGPL-3.0-or-later
//! A browser has no store that is safe from other code of the page, so
//! nothing is kept.

use kangal_core::site::{Kept, Order, Outcome, Store};
use std::collections::VecDeque;

#[derive(Default)]
pub struct Nowhere(VecDeque<Kept>);

impl Store for Nowhere {
    fn start(&mut self, order: Order) {
        let (base, outcome) = match order {
            Order::Look { base } => (base, Outcome::NotFound),
            Order::Keep { base, .. } => (base, Outcome::NotStored),
            Order::Forget { base } => (base, Outcome::Forgotten),
        };
        self.0.push_back(Kept { base, outcome });
    }

    fn poll(&mut self) -> Option<Kept> {
        self.0.pop_front()
    }
}
