// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chains of analyses (docs/design/design-loop.md, "Chains"): every kind of
//! study as a block made from its description, conditions and sizings that
//! go into them, and how the documents compute them.

pub(crate) mod condition;
pub(crate) mod outcome;
pub(crate) mod perform;
pub(crate) mod ports;
pub(crate) mod quantities;
pub(crate) mod sizing;
pub(crate) mod states;
pub(crate) mod study_block;
pub(crate) mod whole;

use kangal_loop::Blocks;

pub(crate) fn add(blocks: &mut Blocks) {
    study_block::add(blocks);
    condition::add(blocks);
    sizing::add(blocks);
}
