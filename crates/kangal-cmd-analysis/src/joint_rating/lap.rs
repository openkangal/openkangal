// SPDX-License-Identifier: AGPL-3.0-or-later
//! Do the bolts of two parts stand in one row across the force? The hole of
//! such a lap holds less (docs/design/fastening.md, "A shank that carries
//! shear").

use super::plates::Hole;
use super::Rating;
use glam::DVec3;
use kangal_analysis::fastening::bolt::Row;
use kangal_analysis::structure::{Bolt, JointKind};

/// Parts further apart than this have something between them, in diameters.
const BETWEEN: f64 = 0.1;
/// Bolts this near to one line across the force are one row, in diameters.
const ONE_ROW: f64 = 0.5;
/// Two rows are at least this far apart: 2.2 holes, EN 1993-1-8, table 3.3.
const TWO_ROWS: f64 = 2.2 * 1.1;

/// Does `fork` have a wall on both sides of `inner`?
fn is_fork(fork: &Hole, inner: &Hole) -> bool {
    let [low, high] = inner.wall();
    let middle = 0.5 * (low + high);
    let mut walls = fork.walls.windows(2);
    walls.any(|w| w[0][1] <= middle && middle <= w[1][0])
}

/// What the walls about one shank say; `None`: two plates lie on each other.
fn by_walls(holes: &[Option<Hole>; 2], diameter: f64) -> Option<Row> {
    let [Some(a), Some(b)] = holes else {
        return Some(Row::Unknown);
    };
    if is_fork(a, b) || is_fork(b, a) {
        return Some(Row::Several);
    }
    let ([la, ha], [lb, hb]) = (a.wall(), b.wall());
    let apart = la.max(lb) - ha.min(hb) > BETWEEN * diameter;
    let split = a.walls.len() > 1 || b.walls.len() > 1;
    (apart || split).then_some(Row::Unknown)
}

/// The rows of bolts at `places` whose parts push each other by `all`, and one
/// bolt by `own`, both across the bolts.
fn by_places(places: &[DVec3], all: DVec3, own: DVec3, diameter: f64) -> Row {
    if places.len() < 2 {
        return Row::Only;
    }
    // Where the bolts work against each other the parts turn.
    if all.length() <= own.length() {
        return Row::Unknown;
    }
    let way = all.normalize_or_zero();
    let along = places.iter().map(|p| p.dot(way));
    let (low, high) = along.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), s| {
        (l.min(s), h.max(s))
    });
    match (high - low) / diameter {
        spread if spread <= ONE_ROW => Row::Only,
        spread if spread >= TWO_ROWS => Row::Several,
        _ => Row::Unknown,
    }
}

impl Rating<'_> {
    /// How the bolts that join the same two parts as bolt `k` stand.
    pub(super) fn row(&self, k: usize, bolt: &Bolt, holes: &[Option<Hole>; 2]) -> Row {
        if let Some(row) = by_walls(holes, bolt.diameter) {
            return row;
        }
        let bodies = [0, 1].map(|i| bolt.ends[i][0].body);
        let along = (bolt.axis[1] - bolt.axis[0]).normalize_or_zero();
        let mut places = Vec::new();
        let mut all = DVec3::ZERO;
        for (joint, carried) in self.structure.joints.iter().zip(self.joints) {
            let (pair, place) = match &joint.kind {
                JointKind::Bolt(b) => ([0, 1].map(|i| b.ends[i][0].body), Some(b.axis[0])),
                JointKind::Faces { first, second, .. } => ([first[0].body, second[0].body], None),
                _ => continue,
            };
            let sign = match pair {
                p if p == bodies => 1.0,
                p if p == [bodies[1], bodies[0]] => -1.0,
                _ => continue,
            };
            places.extend(place);
            all += sign * carried.force.reject_from(along);
        }
        let own = self.joints[k].force.reject_from(along);
        by_places(&places, all, own, bolt.diameter)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_analysis::fastening::bolt::Plate;

    fn hole(walls: &[[f64; 2]]) -> Option<Hole> {
        let plate = Plate {
            thickness: 10.0,
            hole: 11.0,
            edge: 40.0,
            next: None,
            tensile: 410.0,
        };
        let walls = walls.to_vec();
        Some(Hole { plate, walls })
    }

    #[test]
    fn a_fork_is_no_lap_and_a_gap_leaves_it_open() {
        let of = |a: &[[f64; 2]], b: &[[f64; 2]]| by_walls(&[hole(a), hole(b)], 10.0);
        assert_eq!(of(&[[0.0, 10.0]], &[[10.0, 20.0]]), None);
        let fork = [[0.0, 5.0], [15.0, 20.0]];
        assert_eq!(of(&fork, &[[5.0, 15.0]]), Some(Row::Several));
        assert_eq!(of(&[[5.0, 15.0]], &fork), Some(Row::Several));
        // A third plate between them, and a hole another one crosses.
        assert_eq!(of(&[[0.0, 5.0]], &[[15.0, 20.0]]), Some(Row::Unknown));
        assert_eq!(of(&fork, &[[20.0, 30.0]]), Some(Row::Unknown));
        assert_eq!(by_walls(&[hole(&fork), None], 10.0), Some(Row::Unknown));
    }

    #[test]
    fn the_way_of_the_force_tells_the_rows() {
        let at = [DVec3::ZERO, DVec3::new(0.0, 40.0, 0.0)];
        let of = |all: DVec3| by_places(&at, all, 0.5 * all, 10.0);
        assert_eq!(
            by_places(&at[..1], DVec3::ZERO, DVec3::ZERO, 10.0),
            Row::Only
        );
        assert_eq!(of(DVec3::X), Row::Only);
        assert_eq!(of(DVec3::Y), Row::Several);
        assert_eq!(of(DVec3::new(1.0, 0.3, 0.0)), Row::Unknown);
        // They only turn the parts.
        assert_eq!(by_places(&at, DVec3::ZERO, DVec3::X, 10.0), Row::Unknown);
    }
}
