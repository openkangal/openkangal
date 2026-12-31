// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the value of an expression promises (docs/design/implicit-core.md §3).

/// How far the value of a node can be trusted as a distance.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum DistanceKind {
    /// The true Euclidean signed distance to the node's surface (sphere,
    /// box, plane).
    Exact,
    /// The magnitude never overestimates the distance: the value is
    /// 1-Lipschitz. Min, max and offsets of bounds stay bounds.
    Bound,
    /// Only the sign is meaningful (a TPMS, a smooth blend, a remap that
    /// stretches).
    Field,
}

impl DistanceKind {
    /// Whether the value is a distance or a bound of one.
    pub fn is_distance(self) -> bool {
        self != DistanceKind::Field
    }

    /// The kind of `min` or `max` of two nodes: a bound unless either side
    /// is only a field.
    pub fn min_max(self, other: DistanceKind) -> DistanceKind {
        if self == DistanceKind::Field || other == DistanceKind::Field {
            DistanceKind::Field
        } else {
            DistanceKind::Bound
        }
    }

    /// The kind after an operation that keeps the value 1-Lipschitz but not
    /// exact (offset, shell, clamp, non-uniform scale).
    pub fn lipschitz(self) -> DistanceKind {
        match self {
            DistanceKind::Exact | DistanceKind::Bound => DistanceKind::Bound,
            DistanceKind::Field => DistanceKind::Field,
        }
    }

    /// The name used in messages.
    pub fn name(self) -> &'static str {
        match self {
            DistanceKind::Exact => "exact",
            DistanceKind::Bound => "bound",
            DistanceKind::Field => "field",
        }
    }
}
