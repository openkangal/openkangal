// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mass properties (docs/design/materials.md): the second moments of a
//! volume, the inertia tensor of a homogeneous body, sums of bodies of
//! different densities, and principal moments and axes.
//!
//! Units are the caller's: the kernel integrates in mm (volumes mm³, second
//! moments mm⁵); a density multiplies them into a mass and an inertia.

use glam::{DMat3, DVec3};

/// The volume properties of a homogeneous body: volume, outer surface
/// area, centre of gravity and `second = ∫ r rᵀ dV`, `r` measured from the
/// centre of gravity. Multiplied by a density they give the mass and the
/// inertia ([`MassProperties::inertia`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassProperties {
    pub volume: f64,
    pub area: f64,
    pub centroid: DVec3,
    /// `∫ r rᵀ dV` about the centre of gravity (symmetric).
    pub second: DMat3,
    /// Computed to rounding error (see the module notes of `measure`).
    pub exact: bool,
}

impl MassProperties {
    /// The inertia tensor about the centre of gravity for `density` (mass
    /// per unit volume): `I = ρ (tr(S) 1 − S)`. The products of inertia
    /// off the diagonal are `−ρ ∫ x y dV`, the tensor's sign.
    pub fn inertia(&self, density: f64) -> DMat3 {
        tensor(&self.second) * density
    }

    /// The same body moved by the rigid motion `rotation` (columns: where
    /// the axes go) and then `translation`.
    pub fn moved(&self, rotation: DMat3, translation: DVec3) -> MassProperties {
        MassProperties {
            centroid: rotation * self.centroid + translation,
            second: rotation * self.second * rotation.transpose(),
            ..*self
        }
    }
}

/// `tr(S) 1 − S`: the inertia tensor of the second moments `S`.
fn tensor(s: &DMat3) -> DMat3 {
    let tr = s.x_axis.x + s.y_axis.y + s.z_axis.z;
    DMat3::from_diagonal(DVec3::splat(tr)) - *s
}

/// Bodies of several densities added up: total mass, centre of gravity
/// and the second moments of the mass about it (parallel axis theorem).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MassSum {
    pub volume: f64,
    pub area: f64,
    pub mass: f64,
    /// The centre of gravity of the first body: the moments are taken about
    /// it, so a part far from the origin loses no digits.
    base: DVec3,
    /// `Σ ρ V (g - base)`: the first moment of the mass.
    first: DVec3,
    /// `Σ ρ ∫ p pᵀ dV`, `p` measured from the base.
    second: DMat3,
    pub exact: bool,
}

impl Default for MassSum {
    fn default() -> Self {
        MassSum {
            volume: 0.0,
            area: 0.0,
            mass: 0.0,
            base: DVec3::ZERO,
            first: DVec3::ZERO,
            second: DMat3::ZERO,
            exact: true,
        }
    }
}

impl MassSum {
    /// Adds a body of `density`.
    pub fn add(&mut self, p: &MassProperties, density: f64) {
        let m = p.volume * density;
        if self.mass == 0.0 && self.first == DVec3::ZERO && self.second == DMat3::ZERO {
            self.base = p.centroid;
        }
        let g = p.centroid - self.base;
        self.volume += p.volume;
        self.area += p.area;
        self.mass += m;
        self.first += g * m;
        self.second += p.second * density + outer(g, g) * m;
        self.exact &= p.exact;
    }

    /// The centre of gravity; `None` without mass.
    pub fn centroid(&self) -> Option<DVec3> {
        self.from_base().map(|g| self.base + g)
    }

    /// The centre of gravity, measured from the base.
    fn from_base(&self) -> Option<DVec3> {
        (self.mass != 0.0).then(|| self.first / self.mass)
    }

    /// The inertia tensor about the centre of gravity (zero without mass).
    pub fn inertia(&self) -> DMat3 {
        match self.from_base() {
            Some(g) => tensor(&(self.second - outer(g, g) * self.mass)),
            None => DMat3::ZERO,
        }
    }
}

fn outer(a: DVec3, b: DVec3) -> DMat3 {
    DMat3::from_cols(a * b.x, a * b.y, a * b.z)
}

/// The principal moments of a symmetric tensor, smallest first, and their
/// axes (unit vectors, a right-handed set), by Jacobi rotations. Equal
/// moments keep the world axes where they can (a cylinder's two equal
/// moments get the axes the tensor already had).
pub fn principal_axes(m: &DMat3) -> ([f64; 3], [DVec3; 3]) {
    let mut a = m.to_cols_array_2d();
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let scale = a
        .iter()
        .flatten()
        .fold(0.0f64, |s, x| s.max(x.abs()))
        .max(f64::MIN_POSITIVE);
    for _ in 0..64 {
        let off = (a[0][1].powi(2) + a[0][2].powi(2) + a[1][2].powi(2)).sqrt();
        if off <= 1e-15 * scale {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            if a[p][q].abs() <= 1e-300 {
                continue;
            }
            let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
            let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
            let t = if theta == 0.0 { 1.0 } else { t };
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            // A ← Jᵀ A J with J the rotation in the (p, q) plane.
            for k in 0..3 {
                let (akp, akq) = (a[k][p], a[k][q]);
                a[k][p] = c * akp - s * akq;
                a[k][q] = s * akp + c * akq;
            }
            for k in 0..3 {
                let (apk, aqk) = (a[p][k], a[q][k]);
                a[p][k] = c * apk - s * aqk;
                a[q][k] = s * apk + c * aqk;
            }
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    // Columns of `v` are the eigenvectors (stored by rows of the column
    // index above: v[row][col]).
    let mut pairs: Vec<(f64, DVec3)> = (0..3)
        .map(|k| (a[k][k], DVec3::new(v[0][k], v[1][k], v[2][k])))
        .collect();
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut axes = [pairs[0].1, pairs[1].1, pairs[2].1].map(|a| {
        // Point the largest component of each axis the positive way.
        let big =
            [a.x, a.y, a.z]
                .into_iter()
                .fold(0.0f64, |b, x| if x.abs() > b.abs() + 1e-12 { x } else { b });
        if big < 0.0 {
            -a
        } else {
            a
        }
    });
    if axes[0].cross(axes[1]).dot(axes[2]) < 0.0 {
        axes[2] = -axes[2];
    }
    ([pairs[0].0, pairs[1].0, pairs[2].0], axes)
}

/// The volume properties of a closed triangle mesh (outward,
/// counter-clockwise triangles), from the signed tetrahedra to a point near
/// it: exact for the mesh itself. `None` for an empty mesh or no volume.
/// Not exact as a measure of the surface it stands for (`exact` false).
pub fn mesh_mass_properties(
    triangles: impl Iterator<Item = [DVec3; 3]> + Clone,
) -> Option<MassProperties> {
    let (lo, hi) = triangles.clone().flatten().fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), p| (lo.min(p), hi.max(p)),
    );
    if !lo.is_finite() {
        return None;
    }
    let o = 0.5 * (lo + hi);
    let (mut volume, mut area) = (0.0, 0.0);
    let mut first = DVec3::ZERO;
    let mut second = DMat3::ZERO;
    for t in triangles {
        let [a, b, c] = t.map(|p| p - o);
        area += 0.5 * (b - a).cross(c - a).length();
        let d = a.dot(b.cross(c));
        volume += d / 6.0;
        let s = a + b + c;
        first += s * (d / 24.0);
        second += (outer(a, a) + outer(b, b) + outer(c, c) + outer(s, s)) * (d / 120.0);
    }
    if volume.abs() <= f64::MIN_POSITIVE {
        return None;
    }
    let g = first / volume;
    Some(MassProperties {
        volume,
        area,
        centroid: o + g,
        second: second - outer(g, g) * volume,
        exact: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn principal_axes_of_a_rotated_diagonal_tensor_come_back() {
        let r = DMat3::from_axis_angle(DVec3::new(1.0, 2.0, 0.5).normalize(), 0.7);
        let d = DMat3::from_diagonal(DVec3::new(3.0, 1.0, 2.0));
        let m = r * d * r.transpose();
        let (moments, axes) = principal_axes(&m);
        for (got, want) in moments.iter().zip([1.0, 2.0, 3.0]) {
            assert!((got - want).abs() < 1e-12, "{moments:?}");
        }
        for (k, axis) in axes.iter().enumerate() {
            let back = m * *axis;
            assert!((back - *axis * moments[k]).length() < 1e-12);
        }
        assert!((axes[0].cross(axes[1]).dot(axes[2]) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn a_tetrahedron_mesh_has_the_closed_form_moments() {
        // The unit corner tetrahedron: V = 1/6, centroid (1/4)^3,
        // ∫x² = 1/60, ∫xy = 1/120 about the origin.
        let p = [DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z];
        let tris = [[0, 2, 1], [0, 1, 3], [0, 3, 2], [1, 2, 3]].map(|t| t.map(|i| p[i]));
        let m = mesh_mass_properties(tris.iter().copied()).unwrap();
        assert!((m.volume - 1.0 / 6.0).abs() < 1e-15);
        assert!((m.centroid - DVec3::splat(0.25)).length() < 1e-15);
        let g = m.centroid;
        let xx = m.second.x_axis.x + m.volume * g.x * g.x;
        let xy = m.second.y_axis.x + m.volume * g.x * g.y;
        assert!((xx - 1.0 / 60.0).abs() < 1e-15, "{xx}");
        assert!((xy - 1.0 / 120.0).abs() < 1e-15, "{xy}");
    }

    #[test]
    fn two_bodies_of_different_densities_sum_by_the_parallel_axis_rule() {
        // Two unit cubes side by side along x, densities 1 and 3, as
        // point-symmetric bodies with S = V/12 · 1.
        let cube = |x: f64| MassProperties {
            volume: 1.0,
            area: 6.0,
            centroid: DVec3::new(x, 0.0, 0.0),
            second: DMat3::from_diagonal(DVec3::splat(1.0 / 12.0)),
            exact: true,
        };
        let mut sum = MassSum::default();
        sum.add(&cube(0.5), 1.0);
        sum.add(&cube(1.5), 3.0);
        assert_eq!(sum.mass, 4.0);
        let g = sum.centroid().unwrap();
        assert!((g.x - 1.25).abs() < 1e-15);
        // Iyy about the CoG: each cube (m/12)(1+1) + m d².
        let i = sum.inertia();
        let want = (1.0 / 6.0) * 4.0 + 1.0 * 0.75f64.powi(2) + 3.0 * 0.25f64.powi(2);
        assert!((i.y_axis.y - want).abs() < 1e-14, "{} {want}", i.y_axis.y);
        assert!((i.x_axis.x - 4.0 / 6.0).abs() < 1e-14);
    }

    #[test]
    fn a_small_body_far_from_the_origin_keeps_its_inertia() {
        // A pair of 2 mm balls 1 km out: about the origin their own moments
        // are 1e-12 of the sum, less than its last digits.
        let ball = |x: f64| MassProperties {
            volume: 4.0,
            area: 12.0,
            centroid: DVec3::new(1e6 + x, -1e6, 1e6),
            second: DMat3::from_diagonal(DVec3::splat(0.8)),
            exact: true,
        };
        let mut sum = MassSum::default();
        sum.add(&ball(0.0), 2.0);
        assert_eq!(sum.centroid(), Some(ball(0.0).centroid));
        assert_eq!(sum.inertia(), ball(0.0).inertia(2.0));
        sum.add(&ball(4.0), 2.0);
        let i = sum.inertia();
        // Each ball (0.8 + 0.8) ρ, and 8 kg two units either side in x.
        assert!((i.x_axis.x - 6.4).abs() < 1e-12, "{i}");
        assert!((i.y_axis.y - (6.4 + 64.0)).abs() < 1e-12, "{i}");
    }
}
