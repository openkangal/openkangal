// SPDX-License-Identifier: AGPL-3.0-or-later
//! How thick the wall is at each place, from the two sides of the body: the
//! largest ball inside it that holds the place (docs/design/moulding.md, "The
//! walls"). Where a rib meets a wall the ball is larger than in either.

use crate::cavity::Piece;
use crate::MouldError;
use glam::DVec3;
use kangal_field::{ElementSearch, Mesh};
use std::collections::HashMap;
use std::sync::Mutex;

/// The wall a place lies in.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wall {
    /// mm.
    pub thick: f64,
    /// From one side to the other, of length 1.
    pub across: DVec3,
}

/// A ball holds what lies this much further out too: the corners at the rim
/// of a plate.
const HOLDS: f64 = 1.2;
/// Relative; two triangles of one round face touch a ball at about the same
/// distance.
const TOUCHES: f64 = 1e-3;
/// The two sides of a wall lie across from each other on the ball, but for this
/// part of its radius.
const ACROSS: f64 = 0.1;
/// How many pieces one thread takes at a time.
const SHARE: usize = 2000;

/// A corner of three faces that stand square lies this many radii from the
/// middle of the ball in it, and a little more.
const CORNER: f64 = 1.75;
/// Below this the places a ball touches lie across from each other: a wall, also
/// one with a draft. Above it they are the sides of a rim (the length of the sum
/// of the two ways inward; 1.41 for a square rim).
const RIM: f64 = 0.5;
/// How often a ball goes on from a rim: from a corner over an edge into the
/// wall takes three or four.
const GOES_ON: usize = 8;

struct Ball {
    middle: DVec3,
    radius: f64,
    across: DVec3,
    /// Where there is more room, when it is held in a rim.
    wider: Option<DVec3>,
}

/// The largest ball that touches the skin where it is nearest to `from`, a
/// place inside.
fn ball(search: &ElementSearch, mesh: &Mesh, from: DVec3, most: f64) -> Option<Ball> {
    let nearest = |p: DVec3| {
        let place = search.nearest_on_skin(p.to_array())?;
        let nodes = search.weights(&place);
        let at = nodes.map(|(n, w)| w * DVec3::from(mesh.nodes[n as usize]));
        Some(at.sum::<DVec3>())
    };
    let foot = nearest(from)?;
    let inward = (from - foot).try_normalize()?;
    // From too large a ball down to the first that nothing reaches into.
    let mut radius = most;
    let mut second = None;
    for _ in 0..60 {
        let middle = foot + radius * inward;
        let near = nearest(middle)?;
        if middle.distance(near) >= radius * (1.0 - TOUCHES) {
            break;
        }
        let way = near - foot;
        let deep = way.dot(inward);
        if !(deep > 0.0) {
            break;
        }
        // Never smaller than the ball that reaches the place itself.
        let smaller = (way.length_squared() / (2.0 * deep)).max(0.5 * from.distance(foot));
        if smaller >= radius {
            break;
        }
        radius = smaller;
        second = Some(near);
    }
    let middle = foot + radius * inward;
    // At the rim of a plate the foot can lie on the rim, and the way from there
    // runs along the wall; the ball touches both its sides all the same.
    let off = |way: DVec3| {
        let there = middle + radius * way;
        nearest(there).map_or(f64::INFINITY, |p| p.distance(there))
    };
    let mut across = inward;
    if let Some(way) = second.and_then(|p| (p - middle).try_normalize()) {
        let own = off(inward);
        if own > ACROSS * radius && off(-way) < own {
            across = way;
        }
    }
    let ways = second.and_then(|p| (middle - p).try_normalize());
    let open = ways.map(|way| inward + way).filter(|o| o.length() > RIM);
    Some(Ball {
        middle,
        radius,
        across,
        wider: open.and_then(DVec3::try_normalize),
    })
}

/// The same, and from a rim on into the wall. Balls of other places would do it
/// too, but where the elements are as large as the wall none may lie near enough:
/// the corners of a plate of 2 mm were told as 1.5.
fn widest(search: &ElementSearch, mesh: &Mesh, from: DVec3, most: f64) -> Option<Ball> {
    let mut own = ball(search, mesh, from, most)?;
    for _ in 0..GOES_ON {
        let Some(way) = own.wider else { break };
        // Still in the ball, so in the body.
        let to = own.middle + 0.9 * own.radius * way;
        let Some(next) = ball(search, mesh, to, most) else {
            break;
        };
        let holds = from.distance(next.middle) <= CORNER * next.radius;
        if !holds || next.radius < own.radius * (1.0 - TOUCHES) {
            break;
        }
        own = next;
    }
    Some(own)
}

/// The wall of each piece.
pub(crate) fn walls(mesh: &Mesh, at: &[DVec3], pieces: &[Piece]) -> Result<Vec<Wall>, MouldError> {
    let search = ElementSearch::new(mesh).map_err(|_| MouldError::Mesh)?;
    let middle = |p: &Piece| p.nodes.iter().map(|n| at[*n as usize]).sum::<DVec3>() / 4.0;
    let middles: Vec<DVec3> = pieces.iter().map(middle).collect();
    let lo = at.iter().copied().fold(DVec3::INFINITY, DVec3::min);
    let hi = at.iter().copied().fold(DVec3::NEG_INFINITY, DVec3::max);
    let most = 0.5 * lo.distance(hi);
    let found = Mutex::new(Vec::with_capacity(pieces.len()));
    let shares: Vec<(usize, &[DVec3])> = middles.chunks(SHARE).enumerate().collect();
    kangal_linsolve::in_parallel(shares, |(k, share)| {
        let own: Vec<_> = share
            .iter()
            .map(|p| widest(&search, mesh, *p, most))
            .collect();
        found.lock().expect("no share panics").push((k, own));
    });
    let mut found = found.into_inner().expect("no share panics");
    found.sort_by_key(|f| f.0);
    let balls: Vec<Option<Ball>> = found.into_iter().flat_map(|f| f.1).collect();
    let balls: Vec<Ball> = balls
        .into_iter()
        .collect::<Option<_>>()
        .ok_or(MouldError::Mesh)?;
    Ok(largest(&middles, &balls))
}

/// Of each place the largest of the balls that hold it.
fn largest(middles: &[DVec3], balls: &[Ball]) -> Vec<Wall> {
    let mut out: Vec<Wall> = balls
        .iter()
        .map(|b| Wall {
            thick: 2.0 * b.radius,
            across: b.across,
        })
        .collect();
    let mut radii: Vec<f64> = balls.iter().map(|b| b.radius).collect();
    radii.sort_by(f64::total_cmp);
    let cell = 2.0 * radii[radii.len() / 2];
    let key = |p: DVec3| (p / cell).floor().as_i64vec3();
    let mut bins: HashMap<[i64; 3], Vec<u32>> = HashMap::new();
    for (n, p) in (0u32..).zip(middles) {
        bins.entry(key(*p).to_array()).or_default().push(n);
    }
    let mut order: Vec<usize> = (0..balls.len()).collect();
    order.sort_by(|a, b| balls[*b].radius.total_cmp(&balls[*a].radius).then(a.cmp(b)));
    for i in order {
        let b = &balls[i];
        // Another one as large holds this place: it did the work.
        if out[i].thick > 2.02 * b.radius {
            continue;
        }
        let reach = HOLDS * b.radius;
        let (lo, hi) = (key(b.middle - reach), key(b.middle + reach));
        for x in lo.x..=hi.x {
            for y in lo.y..=hi.y {
                for z in lo.z..=hi.z {
                    for n in bins.get(&[x, y, z]).into_iter().flatten() {
                        let own = &mut out[*n as usize];
                        let holds = middles[*n as usize].distance(b.middle) <= reach;
                        if holds && own.thick < 2.0 * b.radius {
                            *own = Wall {
                                thick: 2.0 * b.radius,
                                across: b.across,
                            };
                        }
                    }
                }
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use crate::Cavity;
    use glam::DVec3;
    use kangal_field::generate::{box_tet4, linspace};
    use kangal_field::Mesh;

    /// The pieces of `mesh` whose middle `stays`.
    fn cut(mut mesh: Mesh, stays: impl Fn(DVec3) -> bool) -> Mesh {
        let nodes = mesh.nodes.clone();
        let block = &mut mesh.blocks[0];
        let whole = block.conn.chunks(4);
        let kept = whole.filter(|c| {
            let sum: DVec3 = c.iter().map(|n| DVec3::from(nodes[*n as usize])).sum();
            stays(sum / 4.0)
        });
        block.conn = kept.flatten().copied().collect();
        mesh
    }

    #[test]
    fn a_plate_is_as_thick_as_it_was_drawn_up_to_its_rim() {
        for across in [1, 4] {
            let zs = linspace(0.0, 2.0, across);
            let mesh = box_tet4(&linspace(0.0, 30.0, 30), &linspace(0.0, 20.0, 20), &zs);
            let c = Cavity::new(&mesh).unwrap();
            let whole = c.volume();
            let own = c.pieces.iter().zip(&c.walls);
            let right: f64 = own
                .filter(|(_, w)| (w.thick - 2.0).abs() < 0.02)
                .map(|(p, _)| p.volume)
                .sum();
            assert!(right > 0.97 * whole, "{across}: {}", right / whole);
            // Up to the rim it knows which way is across.
            let own = c.pieces.iter().zip(&c.walls);
            let right: f64 = own
                .filter(|(_, w)| w.across.z.abs() > 0.99)
                .map(|(p, _)| p.volume)
                .sum();
            assert!(right > 0.97 * whole, "{across}: {}", right / whole);
        }
    }

    /// Elements larger than the wall: the corners too are as thick as it is.
    #[test]
    fn a_coarse_plate_is_nowhere_thinner() {
        for across in [1, 2, 4] {
            let zs = linspace(0.0, 2.0, across);
            let mesh = box_tet4(&linspace(0.0, 60.0, 20), &linspace(0.0, 39.0, 13), &zs);
            let c = Cavity::new(&mesh).unwrap();
            let thick = c.walls.iter().map(|w| w.thick);
            let [least, most] = [
                thick.clone().fold(f64::INFINITY, f64::min),
                kangal_field::largest(thick),
            ];
            assert!(least > 1.98 && most < 2.02, "{across}: {least} to {most}");
        }
    }

    /// A step from 3 to 1.5 mm, and a rib of 1 mm on a wall of 2 mm.
    #[test]
    fn steps_and_ribs_have_their_own_thickness() {
        let xs = linspace(0.0, 40.0, 40);
        let step = box_tet4(&xs, &linspace(0.0, 10.0, 10), &[0.0, 1.5, 3.0]);
        let step = cut(step, |p| p.x < 20.0 || p.z < 1.5);
        let c = Cavity::new(&step).unwrap();
        let near = |x: f64, z: f64| {
            let to = DVec3::new(x, 5.0, z);
            let all = (0..c.nodes()).filter(|n| c.room[*n] > 0.0);
            let n = all.min_by(|a, b| c.at[*a].distance(to).total_cmp(&c.at[*b].distance(to)));
            c.node_walls[n.unwrap()].thick
        };
        assert!((near(10.0, 1.5) - 3.0).abs() < 0.03, "{}", near(10.0, 1.5));
        assert!((near(30.0, 0.0) - 1.5).abs() < 0.02, "{}", near(30.0, 0.0));

        let zs = [0.0, 1.0, 2.0, 4.0, 6.0, 8.0, 10.0];
        let rib = box_tet4(&linspace(0.0, 21.0, 42), &linspace(0.0, 10.0, 10), &zs);
        let rib = cut(rib, |p| p.z < 2.0 || (10.0..11.0).contains(&p.x));
        let c = Cavity::new(&rib).unwrap();
        let of = |x: f64, z: f64| {
            let to = DVec3::new(x, 5.0, z);
            let all = c.pieces.iter().zip(&c.walls);
            let far = |p: &crate::cavity::Piece| {
                let own: DVec3 = p.nodes.iter().map(|n| c.at[*n as usize]).sum();
                (own / 4.0).distance(to)
            };
            all.min_by(|a, b| far(a.0).total_cmp(&far(b.0)))
                .unwrap()
                .1
                .thick
        };
        assert!((of(3.0, 1.0) - 2.0).abs() < 0.03, "{}", of(3.0, 1.0));
        assert!((of(10.5, 7.0) - 1.0).abs() < 0.02, "{}", of(10.5, 7.0));
        // Where they meet: the ball that touches the floor and both corners,
        // r² = 0.5² + (2 - r)².
        let meets = of(10.5, 1.0);
        assert!((meets - 2.125).abs() < 0.03, "{meets}");
    }
}
