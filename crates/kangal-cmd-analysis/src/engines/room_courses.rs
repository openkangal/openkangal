// SPDX-License-Identifier: AGPL-3.0-or-later
//! The pressure in closed rooms over a run, for the document
//! (docs/design/closed-rooms.md).

use crate::analysis::RoomCourse;
use kangal_analysis::structure::RoomPath;

/// About so many points are kept of each.
const MOST: usize = 400;

/// `at` says how far the run was at each point of the history.
pub(crate) fn courses(rooms: &[RoomPath], at: &[f64]) -> Vec<RoomCourse> {
    let one = |room: &RoomPath| {
        let all = at.iter().zip(&room.over).map(|(x, p)| [*x, *p]);
        RoomCourse {
            name: room.name.clone(),
            points: thinned(all.collect()),
        }
    };
    rooms.iter().map(one).collect()
}

/// The first and the last point, and of each group between them the highest and
/// the lowest.
fn thinned(all: Vec<[f64; 2]>) -> Vec<[f64; 2]> {
    if all.len() <= MOST {
        return all;
    }
    let last = all.len() - 1;
    let group = (last - 1).div_ceil(MOST / 2).max(1);
    let mut out = vec![all[0]];
    for own in all[1..last].chunks(group) {
        let by = |a: &(usize, &[f64; 2]), b: &(usize, &[f64; 2])| a.1[1].total_cmp(&b.1[1]);
        let high = own.iter().enumerate().max_by(by).map_or(0, |p| p.0);
        let low = own.iter().enumerate().min_by(by).map_or(0, |p| p.0);
        out.push(own[high.min(low)]);
        if high != low {
            out.push(own[high.max(low)]);
        }
    }
    out.push(all[last]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_course_keeps_its_ends_and_its_peak() {
        let mut over: Vec<f64> = (0..5000).map(|i| f64::from(i % 7)).collect();
        over[3333] = 90.0;
        over[1234] = -80.0;
        let at: Vec<f64> = (0..5000).map(f64::from).collect();
        let room = RoomPath {
            name: "Room".into(),
            over,
        };
        let points = courses(&[room], &at).remove(0).points;
        assert!(points.len() <= MOST + 2, "{}", points.len());
        assert!(points.contains(&[3333.0, 90.0]) && points.contains(&[1234.0, -80.0]));
        assert_eq!(
            (points[0], points[points.len() - 1][0]),
            ([0.0, 0.0], 4999.0)
        );
        assert!(points.windows(2).all(|p| p[0][0] < p[1][0]));
    }
}
