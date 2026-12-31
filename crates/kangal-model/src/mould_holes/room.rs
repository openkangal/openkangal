// SPDX-License-Identifier: AGPL-3.0-or-later
//! The walls that are left beside the holes: from the middle line of each to
//! the exact faces of the body, and from line to line.

use super::ways::{of_a_hole, Bore, MEET};
use super::{HolesFor, MouldHoles};
use crate::body::Body;
use crate::doc::Document;
use crate::naming::FaceName;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::solid_distance::SolidDistance;
use kangal_mould::tool::{between, network, Network, Way};
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// The least distance along a line is found to this, mm.
const EXACT: f64 = 1e-3;
/// More places than this are not looked at.
const MOST: usize = 20_000;

/// A wall thinner than asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct Close {
    /// The hole, counted from 0.
    pub hole: usize,
    /// Another hole of the feature.
    pub other: Option<usize>,
    /// Or a face of the body.
    pub face: Option<FaceName>,
    /// The thinnest place; below 0 they run into each other. mm.
    pub wall: f64,
    pub asked: f64,
    pub at: DVec3,
}

/// What is left beside all holes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Room {
    pub close: Vec<Close>,
    /// The thinnest wall to a face and between two holes, mm.
    pub to_face: Option<f64>,
    pub to_hole: Option<f64>,
    pub network: Network,
}

/// A stretch of the line, by the least distance that may lie in it.
struct Part {
    least: f64,
    middle: f64,
    half: f64,
}

impl PartialEq for Part {
    fn eq(&self, other: &Part) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Part {}
impl PartialOrd for Part {
    fn partial_cmp(&self, other: &Part) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Part {
    /// The least first.
    fn cmp(&self, other: &Part) -> Ordering {
        other.least.total_cmp(&self.least)
    }
}

/// The least distance of the line `way` from the marked faces, and where on
/// the line. A distance changes no faster than the way along the line: parts
/// that cannot hold a smaller one are not looked into.
pub(super) fn least_along(skin: &SolidDistance, marked: &[bool], way: Way) -> Option<(f64, DVec3)> {
    let length = way[0].distance(way[1]);
    let at = |t: f64| match length > 0.0 {
        true => way[0].lerp(way[1], t / length),
        false => way[0],
    };
    let far = |t: f64| skin.nearest_on_faces(at(t), marked).map(|n| n.distance);
    let half = 0.5 * length;
    let mut best = (far(half)?, half);
    let mut open = BinaryHeap::from([Part {
        least: best.0 - half,
        middle: half,
        half,
    }]);
    for _ in 0..MOST {
        let Some(part) = open.pop().filter(|p| p.least < best.0 - EXACT) else {
            break;
        };
        let half = 0.5 * part.half;
        for middle in [part.middle - half, part.middle + half] {
            let d = far(middle)?;
            if d < best.0 {
                best = (d, middle);
            }
            let least = d - half;
            open.push(Part {
                least,
                middle,
                half,
            });
        }
    }
    Some((best.0, at(best.1)))
}

/// The name of the marked face nearest to `p`.
fn face_at(skin: &SolidDistance, marked: &[bool], p: DVec3, body: &Body) -> Option<FaceName> {
    let n = skin.nearest_on_faces(p, marked)?;
    let only = |f: FaceId| {
        let mut one = vec![false; marked.len()];
        one[f] = true;
        skin.on_marked(&n, &one)
    };
    let f = (0..marked.len()).find(|&f| marked[f] && only(f))?;
    body.faces.get(f).copied()
}

/// `diameter`: of the holes as they are cut.
pub(super) fn room(
    doc: &Document,
    x: &MouldHoles,
    body: &Body,
    skin: &SolidDistance,
    bores: &[Bore],
    diameter: f64,
) -> Room {
    let radius = 0.5 * diameter;
    let mut out = Room::default();
    let less = |now: &mut Option<f64>, v: f64| *now = Some(now.map_or(v, |n| n.min(v)));
    let faces = body.solid.faces.len();
    let hole: Vec<bool> = (0..faces).map(|f| of_a_hole(doc, body, f)).collect();
    let to_part = match x.makes {
        HolesFor::Water => x.wall,
        _ => x.apart,
    };
    for (i, bore) in bores.iter().enumerate() {
        for (holes, asked) in [(false, to_part), (true, x.apart)] {
            let mut marked: Vec<bool> = hole.iter().map(|h| *h == holes).collect();
            for &f in &bore.through {
                marked[f] = false;
            }
            let Some((d, at)) = least_along(skin, &marked, bore.within) else {
                continue;
            };
            let wall = d - radius;
            less(
                if holes {
                    &mut out.to_hole
                } else {
                    &mut out.to_face
                },
                wall,
            );
            if wall < asked - EXACT {
                out.close.push(Close {
                    hole: i,
                    other: None,
                    face: face_at(skin, &marked, at, body),
                    wall,
                    asked,
                    at,
                });
            }
        }
        for (j, other) in bores.iter().enumerate().take(i) {
            let (d, at, _) = between(bore.within, other.within);
            // Water runs from one into the other there.
            if x.makes == HolesFor::Water && d <= MEET {
                continue;
            }
            let wall = d - diameter;
            less(&mut out.to_hole, wall);
            if wall < x.apart - EXACT {
                out.close.push(Close {
                    hole: j,
                    other: Some(i),
                    face: None,
                    wall,
                    asked: x.apart,
                    at,
                });
            }
        }
    }
    if x.makes == HolesFor::Water {
        let ways: Vec<Way> = bores.iter().map(|b| b.within).collect();
        out.network = network(&ways, MEET);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::make_box;

    /// A line that leans over the floor of a block: the least distance lies at
    /// its lower end, that to a wall somewhere on the way.
    #[test]
    fn the_least_distance_along_a_line() {
        let frame = Frame {
            origin: DVec3::ZERO,
            x: DVec3::X,
            y: DVec3::Y,
            z: DVec3::Z,
        };
        let block = make_box(&frame, 100.0, 60.0, 40.0).unwrap();
        let skin = SolidDistance::new(&block).unwrap();
        let all = vec![true; block.faces.len()];
        let way = [DVec3::new(30.0, 30.0, 12.0), DVec3::new(70.0, 30.0, 20.0)];
        let (d, at) = least_along(&skin, &all, way).unwrap();
        assert!((d - 12.0).abs() < 2e-3, "{d}");
        assert!(at.distance(way[0]) < 0.1);
        let level = [DVec3::new(5.0, 30.0, 20.0), DVec3::new(70.0, 30.0, 20.0)];
        assert!((least_along(&skin, &all, level).unwrap().0 - 5.0).abs() < 2e-3);
        assert!(least_along(&skin, &vec![false; all.len()], level).is_none());
    }
}
