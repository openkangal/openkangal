// SPDX-License-Identifier: AGPL-3.0-or-later
//! A convex body with flat faces, cut by planes.

use glam::{DMat3, DVec3};

/// A corner with the value that is to be cut at zero.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Corner {
    pub at: DVec3,
    pub value: f64,
}

/// What lies behind a face of a piece.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Skin {
    /// Side of the cell, 0 to 5, and which of its two triangles.
    Side(u8, u8),
    /// Another tetrahedron of the same cell.
    Inner(u8),
    Wall,
    /// The wall of this face, thinner than the cell.
    Sheet(u32),
    Opening,
}

#[derive(Clone, Debug)]
pub(super) struct Body {
    pub faces: Vec<(Skin, Vec<Corner>)>,
}

/// Area square to a face, and what its centre follows from. Several that do not
/// look the same way have less area together than each for itself, so the sum of
/// their sizes is kept too.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Patch {
    pub area: DVec3,
    /// The centres of the pieces, each times its size, and the sizes.
    moment: DVec3,
    sizes: f64,
}

impl Patch {
    /// Of a flat polygon, its area pointing to where it turns anticlockwise.
    pub fn of(polygon: &[Corner]) -> Patch {
        let mut out = Patch::default();
        let a = polygon.first().map_or(DVec3::ZERO, |c| c.at);
        for pair in polygon.windows(2).skip(1) {
            let part = (pair[0].at - a).cross(pair[1].at - a) * 0.5;
            out.area += part;
            out.moment += (a + pair[0].at + pair[1].at) / 3.0 * part.length();
            out.sizes += part.length();
        }
        out
    }

    /// One flat piece with its centre.
    pub fn flat(area: DVec3, centre: DVec3) -> Patch {
        let sizes = area.length();
        Patch {
            area,
            moment: centre * sizes,
            sizes,
        }
    }

    /// Seen from the other side.
    pub fn turned(self) -> Patch {
        Patch {
            area: -self.area,
            ..self
        }
    }

    /// Turned about a point.
    pub fn moved(self, turn: DMat3, about: DVec3) -> Patch {
        let centre = turn * (self.centre() - about) + about;
        Patch {
            area: turn * self.area,
            moment: centre * self.sizes,
            ..self
        }
    }

    pub fn centre(&self) -> DVec3 {
        self.moment / self.sizes
    }

    /// The sizes of its pieces together.
    pub fn sizes(&self) -> f64 {
        self.sizes
    }

    pub fn size(&self) -> f64 {
        self.area.length()
    }

    /// Without a part of it.
    pub fn less(&mut self, part: &Patch) {
        self.area -= part.area;
        self.moment -= part.moment;
        self.sizes -= part.sizes;
    }

    pub fn add(&mut self, other: &Patch) {
        self.area += other.area;
        self.moment += other.moment;
        self.sizes += other.sizes;
    }
}

impl Body {
    /// The tetrahedron with these corners; `skins`: behind the face opposite
    /// each corner.
    pub fn tetrahedron(c: [Corner; 4], skins: [Skin; 4]) -> Body {
        Body {
            faces: (faces(&c).into_iter().zip(skins))
                .map(|(f, s)| (s, f.map(|i| c[i]).to_vec()))
                .collect(),
        }
    }

    /// Volume, and volume times centre.
    pub fn volume(&self) -> (f64, DVec3) {
        let Some(top) = self.faces.first().map(|f| f.1[0].at) else {
            return (0.0, DVec3::ZERO);
        };
        let (mut volume, mut moment) = (0.0, DVec3::ZERO);
        for (_, polygon) in &self.faces {
            let a = polygon[0].at;
            for pair in polygon.windows(2).skip(1) {
                let (b, c) = (pair[0].at, pair[1].at);
                let part = (a - top).cross(b - top).dot(c - top) / 6.0;
                volume += part;
                moment += (top + a + b + c) * (part / 4.0);
            }
        }
        (volume, moment)
    }

    /// The part where `value` is not negative, with a new face `skin` where it
    /// was cut. `None`: nothing is left.
    pub fn cut(self, skin: Skin) -> Option<Body> {
        let corners = || self.faces.iter().flat_map(|f| f.1.iter());
        if corners().all(|c| c.value <= 0.0) {
            return None;
        }
        if corners().all(|c| c.value >= 0.0) {
            return Some(self);
        }
        let mut faces = Vec::with_capacity(self.faces.len() + 1);
        let mut rim: Vec<Corner> = Vec::new();
        let mut inside = DVec3::ZERO;
        for (behind, polygon) in &self.faces {
            let kept = clip(polygon);
            if kept.len() < 3 {
                continue;
            }
            for c in kept.iter().filter(|c| c.value == 0.0) {
                if !rim.iter().any(|r| (r.at - c.at).length_squared() < 1e-300) {
                    rim.push(*c);
                }
            }
            inside += kept.iter().map(|c| c.at).sum::<DVec3>() / kept.len() as f64;
            faces.push((*behind, kept));
        }
        if faces.is_empty() {
            return None;
        }
        inside /= faces.len() as f64;
        // Between thin walls a body need not be convex.
        if faces.iter().any(|f| matches!(f.0, Skin::Sheet(_))) {
            let open = close_up(&faces);
            faces.extend(open.into_iter().map(|polygon| (skin, polygon)));
        } else if let Some(polygon) = around(rim, inside) {
            faces.push((skin, polygon));
        }
        Some(Body { faces })
    }

    /// Gives every corner a new value to be cut at.
    pub fn valued(mut self, value: impl Fn(&Corner) -> f64) -> Body {
        for c in self.faces.iter_mut().flat_map(|f| f.1.iter_mut()) {
            c.value = value(c);
        }
        self
    }
}

/// The corners of a tetrahedron on the sides opposite each, anticlockwise from outside.
pub(super) fn faces(c: &[Corner; 4]) -> [[usize; 3]; 4] {
    let right = (c[1].at - c[0].at)
        .cross(c[2].at - c[0].at)
        .dot(c[3].at - c[0].at)
        > 0.0;
    [[1, 2, 3], [0, 3, 2], [0, 1, 3], [0, 2, 1]].map(|mut f| {
        if !right {
            f.swap(1, 2);
        }
        f
    })
}

/// The rims of what these faces leave open, each as a face that closes it.
pub(super) fn close_up(faces: &[(Skin, Vec<Corner>)]) -> Vec<Vec<Corner>> {
    let all = || faces.iter().flat_map(|f| f.1.iter());
    let Some(first) = all().next() else {
        return Vec::new();
    };
    let size = all().map(|c| (c.at - first.at).length_squared());
    let same = 1e-24 * size.fold(0.0, kangal_field::larger);
    let mut points: Vec<Corner> = Vec::new();
    let mut open: Vec<(usize, usize)> = Vec::new();
    for (_, polygon) in faces {
        let own: Vec<usize> = (polygon.iter())
            .map(|c| {
                let known = points
                    .iter()
                    .position(|p| (p.at - c.at).length_squared() <= same);
                known.unwrap_or_else(|| {
                    points.push(*c);
                    points.len() - 1
                })
            })
            .collect();
        for (i, a) in own.iter().enumerate() {
            let b = own[(i + 1) % own.len()];
            if *a == b {
                continue;
            }
            // Kept the way round of the face that is missing.
            match open.iter().position(|e| *e == (*a, b)) {
                Some(twin) => drop(open.swap_remove(twin)),
                None => open.push((b, *a)),
            }
        }
    }
    let mut out = Vec::new();
    while let Some((from, mut to)) = open.pop() {
        let mut rim = vec![points[from]];
        while to != from {
            rim.push(points[to]);
            let Some(next) = open.iter().position(|e| e.0 == to) else {
                break;
            };
            to = open.swap_remove(next).1;
        }
        if rim.len() > 2 {
            out.push(rim);
        }
    }
    out
}

fn clip(polygon: &[Corner]) -> Vec<Corner> {
    let mut out = Vec::with_capacity(polygon.len() + 1);
    for (i, a) in polygon.iter().enumerate() {
        let b = &polygon[(i + 1) % polygon.len()];
        if a.value >= 0.0 {
            out.push(*a);
        }
        if (a.value > 0.0 && b.value < 0.0) || (a.value < 0.0 && b.value > 0.0) {
            // The same point whichever way round the edge is run through.
            let (n, p) = if a.value < 0.0 { (a, b) } else { (b, a) };
            let t = n.value / (n.value - p.value);
            out.push(Corner {
                at: n.at + (p.at - n.at) * t,
                value: 0.0,
            });
        }
    }
    out
}

/// The points of a flat convex face in order, seen from outside.
fn around(rim: Vec<Corner>, inside: DVec3) -> Option<Vec<Corner>> {
    if rim.len() < 3 {
        return None;
    }
    let middle = rim.iter().map(|c| c.at).sum::<DVec3>() / rim.len() as f64;
    // The widest pair of directions tells the plane best.
    let first = rim[0].at - middle;
    let normal = (rim.iter())
        .map(|c| first.cross(c.at - middle))
        .max_by(|a, b| a.length_squared().total_cmp(&b.length_squared()))?;
    let normal = normal.try_normalize()?;
    let normal = if normal.dot(middle - inside) < 0.0 {
        -normal
    } else {
        normal
    };
    let x = first.try_normalize()?;
    let y = normal.cross(x);
    let mut out: Vec<(f64, Corner)> = (rim.into_iter())
        .map(|c| ((c.at - middle).dot(y).atan2((c.at - middle).dot(x)), c))
        .collect();
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(out.into_iter().map(|c| c.1).collect())
}
