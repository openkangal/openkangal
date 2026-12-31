// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the open and closed branches of a product's tree are remembered
//! under, from one run to the next. The key of an instance in its set means
//! open; so does that of a fold or a group, and [`closed`] of a key means
//! closed, for a branch that starts open.

use crate::product::ComponentId;
use crate::workspace::assembly::{ProductRow, RowKind};

/// No feature and no view id has it.
const BRANCH: u64 = 1 << 62;
/// The key is made of more than a component.
const MADE: u64 = 1 << 60;
const CLOSED: u64 = 1 << 58;

/// What `key` is remembered under while it is closed by hand.
pub fn closed(key: u64) -> u64 {
    key | CLOSED
}

/// The words that tell the kinds of made keys apart.
#[derive(Clone, Copy)]
pub(super) enum Kind {
    Inner = 1,
    Fold,
    Standard,
    Constraints,
    Mechanism,
}

/// The same in every run (FNV-1a), unlike the standard library's hashes.
pub(super) fn made(kind: Kind, numbers: &[u64]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for n in std::iter::once(&(kind as u64)).chain(numbers) {
        for byte in n.to_le_bytes() {
            h = (h ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    (h & (CLOSED - 1)) | BRANCH | MADE
}

/// Where a row is: its component and the ones below it.
pub(super) fn place(row: &ProductRow) -> Vec<ComponentId> {
    let mut place = vec![row.component.unwrap_or(0)];
    place.extend(&row.path);
    place
}

/// The key of a row that can have rows below it; `None` for one that has
/// no box.
pub fn of_row(row: &ProductRow) -> Option<u64> {
    match row.kind {
        _ if row.depth == 0 => None,
        RowKind::Feature { .. } | RowKind::Constraint { .. } => None,
        RowKind::Constraints => Some(made(Kind::Constraints, &[])),
        RowKind::Kinematic { id, .. } => Some(made(Kind::Mechanism, &[id])),
        RowKind::Product | RowKind::Part | RowKind::Component => match row.component? {
            c if row.path.is_empty() => Some(c | BRANCH),
            _ => Some(made(Kind::Inner, &place(row))),
        },
    }
}
