// SPDX-License-Identifier: AGPL-3.0-or-later
//! The store of the system on a thread of its own: it may ask the person to
//! unlock it, and that takes as long as it takes.

use super::system;
use kangal_core::site::{Kept, Order, Outcome, SignIn, Store};
use std::sync::mpsc::{channel, Receiver, Sender};

/// The thread starts with the first order.
#[derive(Default)]
pub struct Beside(Option<Ways>);

struct Ways {
    orders: Sender<Order>,
    kept: Receiver<Kept>,
    /// For an order that found no thread.
    back: Sender<Kept>,
}

fn started() -> Ways {
    let (orders, asked) = channel::<Order>();
    let (tell, kept) = channel();
    let back = tell.clone();
    let work = move || {
        for order in asked {
            if tell.send(carried_out(order)).is_err() {
                return;
            }
        }
    };
    // Without a thread the orders have no taker, which `start` sees.
    let _ = std::thread::Builder::new().name("store".into()).spawn(work);
    Ways { orders, kept, back }
}

/// Only what went wrong is told in the log, never what is kept.
fn told<T>(result: Result<T, String>) -> Option<T> {
    result
        .map_err(|why| log::info!(target: "kangal_net", "the store of the system: {why}"))
        .ok()
}

fn carried_out(order: Order) -> Kept {
    let (base, outcome) = match order {
        Order::Look { base } => {
            let found = told(system::look(&base)).flatten();
            let found = found.map(|text| Outcome::Found(SignIn(text)));
            (base, found.unwrap_or(Outcome::NotFound))
        }
        Order::Keep { base, sign_in } => match told(system::keep(&base, &sign_in.0)) {
            Some(()) => (base, Outcome::Stored),
            None => (base, Outcome::NotStored),
        },
        Order::Forget { base } => match told(system::forget(&base)) {
            Some(()) => (base, Outcome::Forgotten),
            None => (base, Outcome::NotForgotten),
        },
    };
    Kept { base, outcome }
}

fn not_carried_out(order: Order) -> Kept {
    let (base, outcome) = match order {
        Order::Look { base } => (base, Outcome::NotFound),
        Order::Keep { base, .. } => (base, Outcome::NotStored),
        Order::Forget { base } => (base, Outcome::NotForgotten),
    };
    Kept { base, outcome }
}

impl Store for Beside {
    fn start(&mut self, order: Order) {
        let ways = self.0.get_or_insert_with(started);
        if let Err(back) = ways.orders.send(order) {
            let _ = ways.back.send(not_carried_out(back.0));
        }
    }

    fn poll(&mut self) -> Option<Kept> {
        self.0.as_ref()?.kept.try_recv().ok()
    }
}
