// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tolerances given in the part, as a drawing writes them
//! (docs/design/drafting.md, section 12).

use super::DesignKind;
use crate::doc::{Hole, HoleTolerance};
use crate::sketch;
use kangal_drafting::drawing_dim::StoredTolerance;

/// Of a sketch dimension that became `kind`: degrees for an angle, twice as
/// wide where the drawing says the diameter of a turned radius.
pub(super) fn of_constraint(t: &sketch::Tolerance, kind: &DesignKind) -> StoredTolerance {
    let shown = |v: f64| match kind {
        DesignKind::Angle { .. } => v.to_degrees(),
        DesignKind::Turned { .. } => 2.0 * v,
        _ => v,
    };
    deviations(shown(t.upper), shown(t.lower))
}

/// Of a hole's diameter.
pub(super) fn of_hole(hole: &Hole) -> StoredTolerance {
    match &hole.tolerance {
        None => StoredTolerance::None,
        Some(HoleTolerance::Deviations { upper, lower }) => deviations(*upper, *lower),
        Some(HoleTolerance::Class(class)) => StoredTolerance::Class {
            class: class.clone(),
            values: false,
        },
    }
}

fn deviations(upper: f64, lower: f64) -> StoredTolerance {
    if upper == -lower {
        StoredTolerance::Symmetric(upper)
    } else {
        StoredTolerance::Deviations { upper, lower }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use glam::DVec3;

    #[test]
    fn a_turned_radius_is_as_wide_as_its_diameter() {
        let t = sketch::Tolerance {
            upper: 0.05,
            lower: -0.05,
        };
        let turned = DesignKind::Turned {
            axis: DVec3::Z,
            radius: 10.0,
            at: [DVec3::ZERO; 2],
        };
        assert_eq!(of_constraint(&t, &turned), StoredTolerance::Symmetric(0.1));
        let length = DesignKind::Length {
            a: DVec3::ZERO,
            b: DVec3::X,
        };
        assert_eq!(of_constraint(&t, &length), StoredTolerance::Symmetric(0.05));
    }

    #[test]
    fn a_hole_says_its_class() {
        let mut hole = Hole::new(FeatureId(1));
        assert_eq!(of_hole(&hole), StoredTolerance::None);
        hole.tolerance = Some(HoleTolerance::Class("H7".into()));
        let class = StoredTolerance::Class {
            class: "H7".into(),
            values: false,
        };
        assert_eq!(of_hole(&hole), class);
    }
}
