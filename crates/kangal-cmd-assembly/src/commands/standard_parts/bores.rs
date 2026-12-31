// SPDX-License-Identifier: AGPL-3.0-or-later
//! The holes and shafts of a solid, and where they open: a chamfer or a
//! countersink at the mouth belongs to the hole (docs/design/standard-parts.md
//! section 6).

use glam::DVec3;
use kangal_kernel::brep::{Edge, Solid};
use kangal_kernel::surface::Surface;
use std::f64::consts::TAU;

/// Two directions this close (sine of the angle) are one.
const SAME_DIRECTION: f64 = 1e-3;
/// Round faces that leave a wider gap around the axis are fillets.
const WIDEST_GAP: f64 = 0.4 * TAU;
/// The points looked at on an edge.
const SAMPLES: usize = 8;

/// The round faces of one hole or shaft.
#[derive(Clone, Debug)]
pub struct Bore {
    pub origin: DVec3,
    /// Unit.
    pub dir: DVec3,
    pub radius: f64,
    /// The material is around it, not inside.
    pub hole: bool,
    pub faces: Vec<usize>,
    /// From where to where it runs along `dir`, from `origin`.
    pub span: [f64; 2],
}

/// An end of a bore.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mouth {
    /// On the axis.
    pub at: DVec3,
    /// The flat face around it that looks away from the bore; none: the
    /// bore is closed there, or ends on a round face.
    pub face: Option<usize>,
}

fn samples(edge: &Edge) -> impl Iterator<Item = DVec3> + '_ {
    let step = (edge.t1 - edge.t0) / SAMPLES as f64;
    (0..=SAMPLES).map(move |k| edge.eval(edge.t0 + step * k as f64))
}

fn edges_of(solid: &Solid, face: usize) -> impl Iterator<Item = usize> + '_ {
    solid.faces[face].loops.iter().flatten().map(|c| c.edge)
}

fn points(solid: &Solid, faces: &[usize]) -> Vec<DVec3> {
    let edges = faces.iter().flat_map(|&f| edges_of(solid, f));
    edges.flat_map(|e| samples(&solid.edges[e])).collect()
}

/// How far `p` is from the axis.
fn off_axis(p: DVec3, origin: DVec3, dir: DVec3) -> f64 {
    (p - origin).reject_from_normalized(dir).length()
}

impl Bore {
    /// Does it lie on the axis through `origin` along `dir`?
    pub fn is_on(&self, origin: DVec3, dir: DVec3) -> bool {
        let near = 1e-3 * (1.0 + self.radius);
        self.dir.cross(dir).length() <= SAME_DIRECTION
            && off_axis(self.middle(), origin, dir) <= near
    }

    fn middle(&self) -> DVec3 {
        self.origin + self.dir * (self.span[0] + self.span[1]) / 2.0
    }

    /// From where to where it runs along `dir`, which is its own or the
    /// opposite, from `origin`.
    pub fn span_along(&self, origin: DVec3, dir: DVec3) -> [f64; 2] {
        let [a, b] = self
            .span
            .map(|t| (self.origin + self.dir * t - origin).dot(dir));
        [a.min(b), a.max(b)]
    }

    /// The end that lies towards `out`.
    pub fn mouth(&self, solid: &Solid, out: DVec3) -> Mouth {
        let height = |p: &DVec3| (*p - self.origin).dot(out);
        let highest = |faces: &[usize]| {
            let all = points(solid, faces);
            all.iter().map(height).fold(f64::NEG_INFINITY, f64::max)
        };
        let near = 1e-6 * (1.0 + self.radius);
        let mut faces = self.faces.clone();
        let mut top = highest(&faces);
        // The bore, then at most a chamfer and a countersink on it.
        for _ in 0..3 {
            let beside = neighbours(solid, &faces, top - near, &height);
            let flat = beside.iter().copied().find(|&f| {
                let plane = solid.faces[f].plane();
                plane.is_some_and(|p| p.normal().dot(out) > 0.999)
            });
            if flat.is_some() {
                return self.mouth_at(out, top, flat);
            }
            let cone = beside.into_iter().find(|&f| {
                matches!(solid.faces[f].surface, Surface::Cone(_)) && highest(&[f]) > top + near
            });
            let Some(cone) = cone else { break };
            faces = vec![cone];
            top = highest(&faces);
        }
        self.mouth_at(out, top, None)
    }

    fn mouth_at(&self, out: DVec3, height: f64, face: Option<usize>) -> Mouth {
        Mouth {
            at: self.origin + out * height,
            face,
        }
    }
}

/// The faces that meet `faces` in an edge lying wholly at `least` or
/// higher.
fn neighbours(
    solid: &Solid,
    faces: &[usize],
    least: f64,
    height: &impl Fn(&DVec3) -> f64,
) -> Vec<usize> {
    let own = faces.iter().flat_map(|&f| edges_of(solid, f));
    let rim: Vec<usize> = own
        .filter(|&e| samples(&solid.edges[e]).all(|p| height(&p) >= least))
        .collect();
    let others = (0..solid.faces.len()).filter(|f| !faces.contains(f));
    others
        .filter(|&f| edges_of(solid, f).any(|e| rim.contains(&e)))
        .collect()
}

/// The holes and shafts of `solid`: faces of one cylinder that follow each
/// other are one, faces that do not go around are none.
pub fn bores(solid: &Solid) -> Vec<Bore> {
    let mut found: Vec<Bore> = Vec::new();
    for (f, face) in solid.faces.iter().enumerate() {
        let Surface::Cylinder(c) = &face.surface else {
            continue;
        };
        let mut bore = Bore {
            origin: c.frame.origin,
            dir: c.frame.z,
            radius: c.radius,
            hole: face.reversed,
            faces: vec![f],
            span: [0.0; 2],
        };
        let along = |p: DVec3| (p - bore.origin).dot(bore.dir);
        let ends = points(solid, &[f]).into_iter().map(along);
        bore.span = ends.fold([f64::INFINITY, f64::NEG_INFINITY], |s, t| {
            [s[0].min(t), s[1].max(t)]
        });
        let near = 1e-6 * (1.0 + c.radius);
        let same = found.iter_mut().find(|b| {
            let span = bore.span_along(b.origin, b.dir);
            b.hole == bore.hole
                && (b.radius - bore.radius).abs() <= near
                && b.is_on(bore.origin, bore.dir)
                && span[0] <= b.span[1] + near
                && span[1] >= b.span[0] - near
        });
        match same {
            Some(b) => {
                let span = bore.span_along(b.origin, b.dir);
                b.span = [b.span[0].min(span[0]), b.span[1].max(span[1])];
                b.faces.push(f);
            }
            None => found.push(bore),
        }
    }
    found.retain(|b| goes_around(b, &points(solid, &b.faces)));
    found
}

/// Do the points lie on all sides of the axis?
fn goes_around(bore: &Bore, points: &[DVec3]) -> bool {
    let x = bore.dir.any_orthonormal_vector();
    let y = bore.dir.cross(x);
    let angle = |p: &DVec3| {
        let v = *p - bore.origin;
        v.dot(y).atan2(v.dot(x)).rem_euclid(TAU)
    };
    let mut angles: Vec<f64> = points.iter().map(angle).collect();
    angles.sort_by(f64::total_cmp);
    let Some((first, last)) = angles.first().zip(angles.last()) else {
        return false;
    };
    let over_the_start = first + TAU - last;
    let widest = angles.windows(2).map(|w| w[1] - w[0]);
    widest.fold(over_the_start, f64::max) <= WIDEST_GAP
}
