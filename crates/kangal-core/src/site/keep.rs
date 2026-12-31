// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where a sign-in stays from one run to the next (docs/design/site.md, "The
//! account"): the store of the system for passwords. The window has a
//! [`Store`] (`kangal-net`); tests have one of their own. A sign-in is kept
//! under the address of the site that gave it and goes to no other.

use super::SignIn;

/// What is asked of the store.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    Look { base: String },
    Keep { base: String, sign_in: SignIn },
    Forget { base: String },
}

/// What came of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Kept {
    pub base: String,
    pub outcome: Outcome,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// There was one.
    Found(SignIn),
    /// There was none, or there is no store.
    NotFound,
    Stored,
    /// It lives until the program ends.
    NotStored,
    Forgotten,
    NotForgotten,
}

/// Carries orders out beside the window, one after the other, and gives an
/// outcome for each. It may have to wait for the person.
pub trait Store {
    fn start(&mut self, order: Order);
    fn poll(&mut self) -> Option<Kept>;
}
