// SPDX-License-Identifier: AGPL-3.0-or-later
//! A body with many small holes in it, such as a scan shows
//! (docs/design/scan-flaws.md): each element is as soft as the share of holes in
//! it makes it at the least.

use super::check::refuse;
use crate::AnalysisError;
use glam::DVec3;
use kangal_field::{element_volumes, ElementSearch, Mesh};

/// The holes as places that each stand for the same volume.
#[derive(Clone, Debug, PartialEq)]
pub struct Holes {
    pub places: Vec<DVec3>,
    /// mm³.
    pub each: f64,
    /// The width of the largest, as a ball, mm.
    pub widest: f64,
}

/// What the holes make of a mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct Shares {
    /// Of each element, 0 to 1.
    pub of: Vec<f64>,
    /// The part of the holes that lies outside the body.
    pub missed: f64,
    /// Elements with holes less than two of the widest across.
    pub narrow: usize,
}

impl Holes {
    pub fn volume(&self) -> f64 {
        self.places.len() as f64 * self.each
    }

    pub fn shares(&self, mesh: &Mesh) -> Result<Shares, AnalysisError> {
        let volumes = element_volumes(mesh);
        let search = ElementSearch::new(mesh).map_err(|_| AnalysisError::BadInput("the mesh"))?;
        let mut of = vec![0.0; volumes.len()];
        let mut missed = 0usize;
        for p in &self.places {
            match search.containing(p.to_array()).first() {
                Some(at) => of[at.element] += self.each / volumes[at.element],
                None => missed += 1,
            }
        }
        let missed = missed as f64 / self.places.len().max(1) as f64;
        if missed > 0.5 {
            return Err(refuse(
                "more than half of the holes of the scan lie outside the body: lay the scan onto \
                 the body first"
                    .to_owned(),
            ));
        }
        if let Some(e) = of.iter().position(|f| *f >= 1.0) {
            return Err(refuse(format!(
                "a hole of the scan fills a whole element of {:.3} mm: cut holes as large as that \
                 out of the body, or take a coarser mesh",
                volumes[e].cbrt()
            )));
        }
        let narrow = |(f, v): (&f64, &f64)| *f > 0.0 && v.cbrt() < 2.0 * self.widest;
        let narrow = of.iter().zip(&volumes).filter(|x| narrow(*x)).count();
        Ok(Shares { of, missed, narrow })
    }

    /// What came out on `mesh`, in words.
    pub fn told(&self, mesh: &Mesh) -> Result<String, AnalysisError> {
        let own = self.shares(mesh)?;
        let (at, most) = (own.of.iter().enumerate())
            .max_by(|a, b| a.1.total_cmp(b.1))
            .map_or((0, 0.0), |(e, f)| (e, *f));
        let mut out = format!(
            "holes of {:.4} mm\u{b3} in all make it softer; at the most {:.2} % of an element",
            self.volume(),
            100.0 * most
        );
        if let Some((_, ty, conn)) = mesh.elements().nth(at) {
            let nodes = &conn[..ty.corner_count()];
            let sum: DVec3 = (nodes.iter())
                .map(|n| DVec3::from(mesh.nodes[*n as usize]))
                .sum();
            let p = sum / nodes.len() as f64;
            out += &format!(", at ({:.2}, {:.2}, {:.2}) mm", p.x, p.y, p.z);
        }
        out += ". The stiffness is the largest that such holes leave. The stress beside a hole is well \
                above the one shown, which is that of the material without it: look at places with \
                holes and a high stress in a model of their own";
        if own.missed > 0.0 {
            out += &format!(
                ". {:.2} % of the holes lie outside the body and do not count",
                100.0 * own.missed
            );
        }
        if own.narrow > 0 {
            out += &format!(
                ". {} elements with holes are less than two of the widest hole across ({:.3} mm), \
                 where a share says little: take a coarser mesh there",
                own.narrow, self.widest
            );
        }
        Ok(out)
    }
}

/// The largest stiffness against a change of volume and of shape that a material
/// with `bulk` and `shear` can keep when the share `f` of it is empty (Hashin
/// and Shtrikman).
fn left_of([bulk, shear]: [f64; 2], f: f64) -> [f64; 2] {
    if f <= 0.0 {
        return [bulk, shear];
    }
    let (k, g) = (bulk, shear);
    let sum = 3.0 * k + 4.0 * g;
    [
        k + f / (-1.0 / k + 3.0 * (1.0 - f) / sum),
        g + f / (-1.0 / g + 6.0 * (1.0 - f) * (k + 2.0 * g) / (5.0 * g * sum)),
    ]
}

/// `stiffness` of a material alike in every direction with the share `f` of
/// holes; `None`: it is not alike.
pub(super) fn holed(stiffness: &[[f64; 6]; 6], f: f64) -> Option<[[f64; 6]; 6]> {
    let of = |[bulk, shear]: [f64; 2]| {
        let beside = bulk - 2.0 / 3.0 * shear;
        let mut out = [[0.0; 6]; 6];
        for i in 0..3 {
            out[i][..3].fill(beside);
            out[i][i] = bulk + 4.0 / 3.0 * shear;
            out[i + 3][i + 3] = shear;
        }
        out
    };
    let shear = stiffness[3][3];
    let bulk = stiffness[0][1] + 2.0 / 3.0 * shear;
    let alike = of([bulk, shear]);
    let close = 1e-6 * stiffness[0][0].abs();
    let mut pairs = stiffness.iter().flatten().zip(alike.iter().flatten());
    let same = pairs.all(|(a, b)| (a - b).abs() <= close);
    same.then(|| of(left_of([bulk, shear], f)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) {
        assert!((a / b - 1.0).abs() < 1e-6, "{a} {b}");
    }

    /// A ball of 5 in a cube of 20.
    #[test]
    fn a_ball_in_a_cube() {
        let f = 4.0 / 3.0 * std::f64::consts::PI * 125.0 / 8000.0;
        let own = kangal_fe::Material {
            e: 70_000.0,
            nu: 0.33,
        }
        .d_matrix();
        let d = holed(&own, f).unwrap();
        let shear = d[3][3];
        let bulk = d[0][1] + 2.0 / 3.0 * shear;
        near(bulk, 56_857.359_149);
        near(shear, 23_256.237_992);
        near(9.0 * bulk * shear / (3.0 * bulk + shear), 61_397.605_695);
        let same = holed(&own, 0.0).unwrap();
        near(same[0][0], own[0][0]);
    }

    #[test]
    fn a_material_with_a_grain_is_not_known() {
        let own = kangal_fe::Material { e: 1e4, nu: 0.2 };
        let mut d = own.d_matrix();
        d[0][0] *= 3.0;
        assert_eq!(holed(&d, 0.1), None);
    }
}
