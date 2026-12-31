// SPDX-License-Identifier: AGPL-3.0-or-later
//! Straight drilled lines: how near two of them come, and which of them hang
//! together.

use glam::DVec3;

/// The middle line of a hole, from end to end.
pub type Way = [DVec3; 2];

/// The nearest places of two lines.
pub fn between(a: Way, b: Way) -> (f64, DVec3, DVec3) {
    let (p, q) = (a[0], b[0]);
    let (d1, d2, w) = (a[1] - p, b[1] - q, p - q);
    let (aa, ab, bb) = (d1.dot(d1), d1.dot(d2), d2.dot(d2));
    let (d, e) = (d1.dot(w), d2.dot(w));
    let part = |over: f64, under: f64| match under > 0.0 {
        true => (over / under).clamp(0.0, 1.0),
        false => 0.0,
    };
    // Side by side: any place of the first will do to begin with.
    let turn = aa * bb - ab * ab;
    let first = match turn > 1e-12 * aa * bb {
        true => part(ab * e - bb * d, turn),
        false => 0.0,
    };
    let v = part(ab * first + e, bb);
    let u = part(ab * v - d, aa);
    let (on_a, on_b) = (p + d1 * u, q + d2 * v);
    (on_a.distance(on_b), on_a, on_b)
}

/// How lines hang together.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Network {
    /// Groups the water cannot get from one to another of.
    pub groups: usize,
    /// Meetings more than are needed to hold them together: ways round, where
    /// the water takes the short one.
    pub rounds: usize,
}

/// Lines meet where they come nearer than `near`. Several through one place
/// are one meeting.
pub fn network(ways: &[Way], near: f64) -> Network {
    let mut group: Vec<usize> = (0..ways.len()).collect();
    fn top(group: &[usize], mut i: usize) -> usize {
        while group[i] != i {
            i = group[i];
        }
        i
    }
    // A meeting place joins the lines through it: k lines are held by k - 1.
    let mut places: Vec<(DVec3, Vec<usize>)> = Vec::new();
    for i in 0..ways.len() {
        for j in 0..i {
            let (apart, at, _) = between(ways[i], ways[j]);
            if apart > near {
                continue;
            }
            let known = places.iter_mut().find(|p| p.0.distance(at) <= 2.0 * near);
            match known {
                Some((_, through)) => {
                    for line in [i, j] {
                        if !through.contains(&line) {
                            through.push(line);
                        }
                    }
                }
                None => places.push((at, vec![i, j])),
            }
            let (a, b) = (top(&group, i), top(&group, j));
            group[a] = b;
        }
    }
    let groups = (0..ways.len()).filter(|&i| group[i] == i).count();
    let held: usize = places.iter().map(|p| p.1.len() - 1).sum();
    Network {
        groups,
        rounds: (held + groups).saturating_sub(ways.len()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way(a: [f64; 3], b: [f64; 3]) -> Way {
        [DVec3::from(a), DVec3::from(b)]
    }

    #[test]
    fn the_wall_between_two_holes() {
        let along = way([0.0; 3], [100.0, 0.0, 0.0]);
        let over = way([50.0, -50.0, 18.0], [50.0, 50.0, 18.0]);
        assert!((between(along, over).0 - 10.0 - 8.0).abs() < 1e-12);
        let pin = way([50.0, 12.0, -20.0], [50.0, 12.0, 50.0]);
        assert!((between(along, pin).0 - 8.0 - 4.0).abs() < 1e-12);
        // Side by side, and one behind the other.
        let beside = way([30.0, 7.0, 0.0], [130.0, 7.0, 0.0]);
        assert!((between(along, beside).0 - 7.0).abs() < 1e-12);
        let behind = way([103.0, 4.0, 0.0], [200.0, 4.0, 0.0]);
        assert!((between(along, behind).0 - 5.0).abs() < 1e-12);
        assert!((between(behind, along).0 - 5.0).abs() < 1e-12);
        // No length at all.
        let point = way([50.0, 3.0, 4.0], [50.0, 3.0, 4.0]);
        assert!((between(point, along).0 - 5.0).abs() < 1e-12);
    }

    #[test]
    fn lines_that_meet_are_one_circuit() {
        let u = [
            way([0.0, 0.0, 0.0], [100.0, 0.0, 0.0]),
            way([90.0, -10.0, 0.0], [90.0, 60.0, 0.0]),
            way([0.0, 50.0, 0.0], [100.0, 50.0, 0.0]),
        ];
        let one = Network {
            groups: 1,
            rounds: 0,
        };
        assert_eq!(network(&u, 0.01), one);
        // A fourth line closes a way round.
        let mut round = u.to_vec();
        round.push(way([10.0, -10.0, 0.0], [10.0, 60.0, 0.0]));
        assert_eq!(network(&round, 0.01).rounds, 1);
        // Three through one place are no way round.
        let star = [
            way([-5.0, 0.0, 0.0], [5.0, 0.0, 0.0]),
            way([0.0, -5.0, 0.0], [0.0, 5.0, 0.0]),
            way([0.0, 0.0, -5.0], [0.0, 0.0, 5.0]),
        ];
        assert_eq!(network(&star, 0.01), one);
        assert_eq!(network(&[u[0], u[2]], 0.01).groups, 2);
        assert_eq!(network(&[], 0.01), Network::default());
    }
}
