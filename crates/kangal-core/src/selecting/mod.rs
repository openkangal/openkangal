// SPDX-License-Identifier: AGPL-3.0-or-later
//! Selecting: how the selection trap catches, what part of the document may
//! be picked, what is isolated (docs/design/selection.md); what a user may
//! set for it is in settings.rs. It is state of the session, never of the
//! document; the selection sets and groups, which are, are in
//! `crate::organisation`.

pub mod going_on;
pub mod query;
mod scope;
pub mod settings;

use serde::{Deserialize, Serialize};

pub use scope::Scope;

/// What a caught or listed set of objects does to the selection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SelectOp {
    /// They become the selection.
    #[default]
    Replace,
    /// They join it.
    Add,
    /// They leave it.
    Remove,
    /// Each joins it, or leaves it when it was in it.
    Toggle,
}

impl SelectOp {
    /// What the keys held at the end of a trap mean: Ctrl adds (as it always
    /// did), Shift takes out, both together change each object over.
    pub fn of_keys(ctrl: bool, shift: bool) -> SelectOp {
        match (ctrl, shift) {
            (false, false) => SelectOp::Replace,
            (true, false) => SelectOp::Add,
            (false, true) => SelectOp::Remove,
            (true, true) => SelectOp::Toggle,
        }
    }
}

/// The outline of the selection trap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TrapShape {
    /// A rectangle dragged from corner to corner.
    #[default]
    Rectangle,
    /// Corners clicked one after the other; used once, then the rectangle
    /// comes back (while it is on, clicks do not select).
    Polygon,
    /// An outline drawn with the button held.
    FreeHand,
}

/// The selecting state of a session.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selecting {
    pub shape: TrapShape,
    pub scope: Scope,
    /// Only these objects are shown, until Isolate is run again: a state of
    /// the view, the document's Hide/Show stays as it is.
    pub isolated: Option<crate::session::Isolated>,
    /// The front end is asked to list what lies under the cursor
    /// (Select Other). Taken by the front end.
    pub chooser_asked: bool,
    /// The last condition searched for: the Search dialog starts with it.
    pub last_search: String,
}

impl Selecting {
    /// Carries out command `id` when it is a state of selecting; false
    /// when it is not one.
    pub fn apply(&mut self, id: &str) -> bool {
        let flip = |on: bool, shape: TrapShape| {
            if on {
                TrapShape::Rectangle
            } else {
                shape
            }
        };
        match id {
            "trap_polygon" => {
                self.shape = flip(self.shape == TrapShape::Polygon, TrapShape::Polygon)
            }
            "trap_free_hand" => {
                self.shape = flip(self.shape == TrapShape::FreeHand, TrapShape::FreeHand)
            }
            "scope_all" => self.scope = Scope::All,
            "scope_part" => self.scope = Scope::Part,
            "scope_body" => self.scope = Scope::Body,
            "select_other" => self.chooser_asked = true,
            _ => return false,
        }
        true
    }

    /// Whether the state command `id` is on; `None` when it is not one.
    pub fn checked(&self, id: &str) -> Option<bool> {
        Some(match id {
            "trap_polygon" => self.shape == TrapShape::Polygon,
            "trap_free_hand" => self.shape == TrapShape::FreeHand,
            "scope_all" => self.scope == Scope::All,
            "scope_part" => self.scope == Scope::Part,
            "scope_body" => self.scope == Scope::Body,
            "isolate" => self.isolated.is_some(),
            _ => return None,
        })
    }
}
