// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a dragged component catches on (docs/design/assembly.md "Steps and
//! snaps"): a planar face comes flush with a parallel one, an axis in line
//! with a parallel one, and a turn stops where two faces are parallel. The
//! elements are read once at the press; each step of the drag looks for the
//! nearest catch within reach.

use crate::compass::{angle_about, Motion};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::surface::Surface;
use kangal_kernel::transform::Transform;
use std::f64::consts::PI;

/// Directions count as parallel, or square, within this (sine).
const PARALLEL: f64 = 1e-9;
/// The furthest a turn is caught from, radians.
const REACH_ANGLE: f64 = 0.06;

/// An element another one catches on.
#[derive(Clone, Copy, Debug)]
struct Element {
    at: DVec3,
    /// The normal of a plane, the direction of an axis.
    dir: DVec3,
    /// The name the caller gave it.
    tag: usize,
}

/// The planes and axes of some bodies, in the frame of the product.
#[derive(Clone, Debug, Default)]
pub struct Elements {
    planes: Vec<Element>,
    axes: Vec<Element>,
}

impl Elements {
    /// Adds those of `solid` moved by `place`; `tag` names its first face,
    /// the others count on from there.
    pub fn add(&mut self, solid: &Solid, place: &Transform, tag: usize) {
        for (i, f) in solid.faces.iter().enumerate() {
            let (list, at, dir) = match &f.surface {
                Surface::Plane(p) => (&mut self.planes, p.origin, p.normal()),
                Surface::Cylinder(c) => (&mut self.axes, c.frame.origin, c.frame.z),
                Surface::Cone(c) => (&mut self.axes, c.frame.origin, c.frame.z),
                Surface::Torus(t) => (&mut self.axes, t.frame.origin, t.frame.z),
                _ => continue,
            };
            let Some(dir) = (place.rot * dir).try_normalize() else {
                continue;
            };
            list.push(Element {
                at: place.point(at),
                dir,
                tag: tag + i,
            });
        }
    }
}

/// Parallel elements of the moved bodies and of the others, each by its
/// offset from the origin (square to an axis, along a normal).
#[derive(Clone, Debug)]
struct Group {
    dir: DVec3,
    mine: Vec<DVec3>,
    others: Vec<(DVec3, usize)>,
}

impl Group {
    /// From each of the moved elements to each of the others.
    fn gaps(&self) -> impl Iterator<Item = (DVec3, usize)> + '_ {
        self.mine
            .iter()
            .flat_map(|m| self.others.iter().map(move |(o, tag)| (*o - *m, *tag)))
    }
}

/// The groups of parallel elements both sides have; `offset` is what
/// matters of a point to an element of a direction. Elements that catch
/// alike count once.
fn groups(
    mine: &[Element],
    others: &[Element],
    offset: impl Fn(DVec3, DVec3) -> DVec3,
) -> Vec<Group> {
    let mut out: Vec<Group> = Vec::new();
    let near = |a: DVec3, b: DVec3| a.distance(b) < 1e-9;
    for e in mine {
        let i = out.iter().position(|g| parallel(g.dir, e.dir));
        let i = i.unwrap_or_else(|| {
            out.push(Group {
                dir: e.dir,
                mine: Vec::new(),
                others: Vec::new(),
            });
            out.len() - 1
        });
        let at = offset(out[i].dir, e.at);
        if !out[i].mine.iter().any(|m| near(*m, at)) {
            out[i].mine.push(at);
        }
    }
    for e in others {
        if let Some(g) = out.iter_mut().find(|g| parallel(g.dir, e.dir)) {
            let at = offset(g.dir, e.at);
            if !g.others.iter().any(|(o, _)| near(*o, at)) {
                g.others.push((at, e.tag));
            }
        }
    }
    out.retain(|g| !g.others.is_empty());
    out
}

fn parallel(a: DVec3, b: DVec3) -> bool {
    a.cross(b).length() < PARALLEL
}

/// What the bodies of a drag can catch on.
#[derive(Clone, Debug)]
pub struct Catches {
    motion: Motion,
    planes: Vec<Group>,
    axes: Vec<Group>,
    /// The turns that make two faces along the axis parallel.
    turns: Vec<(f64, usize)>,
}

/// A translation that brings elements together, or in a plane a whole line
/// of them: every `t` with `t . dir = value`.
#[derive(Clone, Copy, Debug)]
struct Line {
    /// Unit, in the plane.
    dir: DVec3,
    value: f64,
    tag: usize,
}

impl Line {
    /// How far `t` is from it.
    fn away(&self, t: DVec3) -> f64 {
        (self.value - t.dot(self.dir)).abs()
    }

    /// The point of the line nearest `t`.
    fn foot(&self, t: DVec3) -> DVec3 {
        t + self.dir * (self.value - t.dot(self.dir))
    }

    /// Where the lines of the plane of normal `n` cross, if they do.
    fn meets(&self, other: &Line, n: DVec3) -> Option<DVec3> {
        let along = n.cross(self.dir);
        let slope = along.dot(other.dir);
        let on = self.dir * self.value;
        (slope.abs() > 1e-6).then(|| on + along * ((other.value - on.dot(other.dir)) / slope))
    }
}

impl Catches {
    /// What the bodies of `mine` catch on among `others` in `motion`, from
    /// where both are at the press.
    pub fn new(motion: Motion, mine: &Elements, others: &Elements) -> Catches {
        if let Motion::About { dir, .. } = motion {
            return Catches {
                motion,
                planes: Vec::new(),
                axes: Vec::new(),
                turns: turns(dir, &mine.planes, &others.planes),
            };
        }
        Catches {
            motion,
            planes: groups(&mine.planes, &others.planes, |n, p| n * p.dot(n)),
            axes: groups(&mine.axes, &others.axes, |u, p| p - u * p.dot(u)),
            turns: Vec::new(),
        }
    }

    /// `t`, a motion of the drag, moved onto the nearest catch no further
    /// than `reach` millimetres off, and the tag of what it catches on;
    /// `None`: nothing is near. `arm` is how far from the axis a turn is
    /// held.
    pub fn nearest(&self, t: &Transform, reach: f64, arm: f64) -> Option<(Transform, usize)> {
        match self.motion {
            Motion::About { origin, dir } => {
                let now = angle_about(t, dir);
                let most = (reach / arm.max(1e-9)).min(REACH_ANGLE);
                let (by, tag) = self
                    .turns
                    .iter()
                    .map(|(a, tag)| ((a - now + PI / 2.0).rem_euclid(PI) - PI / 2.0, *tag))
                    .filter(|(by, _)| by.abs() <= most)
                    .min_by(|a, b| a.0.abs().total_cmp(&b.0.abs()))?;
                Some((Transform::rotation(origin, dir, now + by)?, tag))
            }
            Motion::Along(dir) => {
                let d = dir.try_normalize()?;
                self.nearest_point(self.along(d), t.translation, reach)
            }
            Motion::InPlane(normal) => {
                let n = normal.try_normalize()?;
                let t = t.translation;
                if let Some(hit) = self.nearest_point(self.points(n), t, reach) {
                    return Some(hit);
                }
                let mut near: Vec<Line> = self.lines(n);
                near.retain(|l| l.away(t) <= reach);
                near.sort_by(|a, b| a.away(t).total_cmp(&b.away(t)));
                let first = near.first()?;
                // A second face or axis as near holds the corner.
                let on = near[1..]
                    .iter()
                    .find_map(|l| first.meets(l, n).filter(|p| p.distance(t) <= 2.0 * reach))
                    .unwrap_or_else(|| first.foot(t));
                Some((Transform::translation(on), first.tag))
            }
        }
    }

    fn nearest_point(
        &self,
        points: Vec<(DVec3, usize)>,
        t: DVec3,
        reach: f64,
    ) -> Option<(Transform, usize)> {
        points
            .into_iter()
            .filter(|(p, _)| p.distance(t) <= reach)
            .min_by(|a, b| a.0.distance(t).total_cmp(&b.0.distance(t)))
            .map(|(p, tag)| (Transform::translation(p), tag))
    }

    /// The translations along `d` that bring elements together.
    fn along(&self, d: DVec3) -> Vec<(DVec3, usize)> {
        let planes = self.planes.iter().flat_map(|g| {
            let slope = g.dir.dot(d);
            // Moving along the faces brings them no closer.
            let there = move |(by, tag): (DVec3, usize)| {
                (slope.abs() > 1e-6).then(|| (d * (by.dot(g.dir) / slope), tag))
            };
            g.gaps().filter_map(there)
        });
        let axes = self.axes.iter().flat_map(|g| {
            let side = d - g.dir * d.dot(g.dir);
            let there = move |(by, tag): (DVec3, usize)| {
                let s = by.dot(side) / side.length_squared().max(1e-300);
                // Only an offset this direction can take away.
                let met = (side * s).distance(by) < 1e-6 && side.length() > 1e-6;
                met.then(|| (d * s, tag))
            };
            g.gaps().filter_map(there)
        });
        planes.chain(axes).collect()
    }

    /// The translations in the plane of normal `n` that bring two axes in
    /// line.
    fn points(&self, n: DVec3) -> Vec<(DVec3, usize)> {
        let standing = self.axes.iter().filter(|g| g.dir.dot(n).abs() > 1e-6);
        standing
            .flat_map(|g| {
                g.gaps()
                    .map(|(by, tag)| (by - g.dir * (by.dot(n) / g.dir.dot(n)), tag))
            })
            .collect()
    }

    /// The lines of translations in that plane that bring two planes flush,
    /// or two axes that lie in it in line.
    fn lines(&self, n: DVec3) -> Vec<Line> {
        let planes = self.planes.iter().flat_map(|g| {
            let dir = g.dir - n * g.dir.dot(n);
            let slope = dir.length();
            let line = move |(by, tag): (DVec3, usize)| {
                (slope > 1e-6).then(|| Line {
                    dir: dir / slope,
                    value: by.dot(g.dir) / slope,
                    tag,
                })
            };
            g.gaps().filter_map(line)
        });
        let lying = self.axes.iter().filter(|g| g.dir.dot(n).abs() < PARALLEL);
        let axes = lying.flat_map(|g| {
            let dir = n.cross(g.dir);
            let line = move |(by, tag): (DVec3, usize)| {
                (by.dot(n).abs() < 1e-6).then(|| Line {
                    dir,
                    value: by.dot(dir),
                    tag,
                })
            };
            g.gaps().filter_map(line)
        });
        planes.chain(axes).collect()
    }
}

/// The turns about `axis` that make a face of `mine` parallel to one of
/// `others`, both along the axis: within half a turn, which leaves them as
/// parallel.
fn turns(axis: DVec3, mine: &[Element], others: &[Element]) -> Vec<(f64, usize)> {
    let Some(k) = axis.try_normalize() else {
        return Vec::new();
    };
    let x = k.any_orthonormal_vector();
    let y = k.cross(x);
    let angles = |list: &[Element]| -> Vec<(f64, usize)> {
        let mut out: Vec<(f64, usize)> = Vec::new();
        for e in list.iter().filter(|e| e.dir.dot(k).abs() < PARALLEL) {
            let a = e.dir.dot(y).atan2(e.dir.dot(x)).rem_euclid(PI);
            if !out.iter().any(|(b, _)| (a - b).abs() < 1e-9) {
                out.push((a, e.tag));
            }
        }
        out
    };
    let (from, to) = (angles(mine), angles(others));
    from.iter()
        .flat_map(|(a, _)| to.iter().map(move |(b, tag)| (b - a, *tag)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::geom::Frame;
    use kangal_kernel::primitive::{make_box, make_cylinder};
    use std::f64::consts::FRAC_PI_2;

    fn elements(solid: &Solid, at: DVec3) -> Elements {
        let mut e = Elements::default();
        e.add(solid, &Transform::translation(at), 0);
        e
    }

    fn block(size: DVec3, at: DVec3) -> Elements {
        elements(
            &make_box(&Frame::WORLD, size.x, size.y, size.z).unwrap(),
            at,
        )
    }

    fn moved(x: f64, y: f64, z: f64) -> Transform {
        Transform::translation(DVec3::new(x, y, z))
    }

    #[test]
    fn a_block_catches_on_the_face_it_comes_to() {
        let mine = block(DVec3::splat(10.0), DVec3::ZERO);
        let others = block(DVec3::splat(20.0), DVec3::new(50.0, 0.0, 0.0));
        let c = Catches::new(Motion::Along(DVec3::X), &mine, &others);
        // Touching at 40, flush at 50 and 60, against the far side at 70.
        for (from, to) in [(39.2, 40.0), (50.9, 50.0), (60.4, 60.0), (69.5, 70.0)] {
            let (t, _) = c.nearest(&moved(from, 0.0, 0.0), 1.0, 0.0).unwrap();
            assert!((t.translation - DVec3::X * to).length() < 1e-9, "{from}");
        }
        assert!(c.nearest(&moved(45.0, 0.0, 0.0), 1.0, 0.0).is_none());
    }

    #[test]
    fn a_block_in_a_plane_catches_on_a_corner_or_slides_along_a_face() {
        let mine = block(DVec3::splat(10.0), DVec3::ZERO);
        let others = block(DVec3::splat(20.0), DVec3::new(50.0, 30.0, 0.0));
        let c = Catches::new(Motion::InPlane(DVec3::Z), &mine, &others);
        let (t, _) = c.nearest(&moved(39.5, 30.4, 0.0), 1.0, 0.0).unwrap();
        assert!((t.translation - DVec3::new(40.0, 30.0, 0.0)).length() < 1e-9);
        let (t, _) = c.nearest(&moved(39.5, 34.0, 0.0), 1.0, 0.0).unwrap();
        assert!((t.translation - DVec3::new(40.0, 34.0, 0.0)).length() < 1e-9);
    }

    #[test]
    fn a_pin_catches_on_the_axis_of_a_hole() {
        let pin = make_cylinder(&Frame::WORLD, 5.0, 30.0).unwrap();
        let hole = make_cylinder(&Frame::WORLD, 6.0, 10.0).unwrap();
        let (pin, hole) = (
            elements(&pin, DVec3::ZERO),
            elements(&hole, DVec3::new(45.0, 20.0, 3.0)),
        );
        let c = Catches::new(Motion::InPlane(DVec3::Z), &pin, &hole);
        let (t, _) = c.nearest(&moved(44.3, 20.5, 0.0), 1.0, 0.0).unwrap();
        assert!((t.translation - DVec3::new(45.0, 20.0, 0.0)).length() < 1e-9);
        // Along X it never comes in line: 20 are left across.
        let c = Catches::new(Motion::Along(DVec3::X), &pin, &hole);
        assert!(c.nearest(&moved(45.0, 0.0, 0.0), 1.0, 0.0).is_none());
    }

    #[test]
    fn a_turn_catches_where_faces_are_parallel() {
        let mine = block(DVec3::new(30.0, 10.0, 5.0), DVec3::ZERO);
        let others = block(DVec3::splat(20.0), DVec3::new(50.0, 0.0, 0.0));
        let about = Motion::About {
            origin: DVec3::ZERO,
            dir: DVec3::Z,
        };
        let c = Catches::new(about, &mine, &others);
        let turned = |a| Transform::rotation(DVec3::ZERO, DVec3::Z, a).unwrap();
        let (t, _) = c.nearest(&turned(FRAC_PI_2 + 0.02), 1.0, 30.0).unwrap();
        assert!((angle_about(&t, DVec3::Z) - FRAC_PI_2).abs() < 1e-9);
        assert!(c.nearest(&turned(0.7), 1.0, 30.0).is_none());
    }
}
