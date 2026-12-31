// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a product's tree as they are drawn
//! (docs/design/product-tree.md): `Workspace::product_tree` lists every row,
//! this arranges them. Equal neighbours become one row with their number,
//! standard parts stand together in a group, a closed branch keeps the rows
//! below it back. The product and its file know nothing of it: agents and
//! macros read the rows themselves.

mod arrange;
pub mod find;
pub mod keys;
pub mod names;

pub use arrange::{arrange, branches, Ask};
pub use names::{NameStyle, Names};

use crate::interface::Interface;

/// How the user wants the rows (`interface::rows`, page Tree).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub names: NameStyle,
    /// From how many equal neighbours one row stands for them.
    pub fold_from: Option<usize>,
    /// From how many standard parts they are a group.
    pub group_from: Option<usize>,
    /// Are the constraints listed? Those with a fault always are.
    pub constraints: bool,
}

impl Interface {
    pub fn product_look(&self) -> Look {
        let from = self.number("tree_fold_from") as usize;
        Look {
            names: NameStyle::of(self.choice("tree_names")),
            fold_from: self.flag("tree_fold").then_some(from),
            group_from: self.flag("tree_groups").then_some(from),
            constraints: self.flag("tree_constraints"),
        }
    }
}

/// A line that opens and closes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Branch {
    /// What the front end remembers it under (`keys`).
    pub key: u64,
    pub open: bool,
    /// Is it open before anybody touched it?
    pub starts_open: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum What {
    /// This row of the product's tree.
    Row(usize),
    /// Equal neighbours in one.
    Fold,
    /// The standard parts of one product.
    Standard,
}

/// What a line that stands for others keeps back, so that nothing hidden,
/// wrong or being edited is lost in it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Inside {
    pub hidden: usize,
    /// With an error: not found, broken, conflicting.
    pub failed: usize,
    /// Constraints that are not satisfied yet.
    pub waiting: usize,
    pub fixed: usize,
    /// The product being edited is among them.
    pub active: bool,
    pub chosen: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub depth: usize,
    pub what: What,
    pub text: String,
    pub branch: Option<Branch>,
    /// The rows a fold or a group stands for.
    pub rows: Vec<usize>,
    /// Of those rows; of the rows below for a closed branch.
    pub inside: Inside,
    /// The filter found it.
    pub found: bool,
}
