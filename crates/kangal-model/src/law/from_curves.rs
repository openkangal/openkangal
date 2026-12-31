// SPDX-License-Identifier: AGPL-3.0-or-later
//! A law read from two curves, as the Law of Surface Design
//! (docs/design/curve-laws.md): along a straight reference line the law is
//! how far the definition curve lies from it, square to the line.

use super::*;
use kangal_kernel::geom::Plane;
use kangal_kernel::intersect;
use kangal_kernel::surface::Surface;

/// Places along the line a law is tried at before it is used.
const TRIED: usize = 64;

/// The two curves of a law.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LawCurves {
    /// The straight line the law runs along, from its start to its end.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference: Option<Reference>,
    /// The curve whose distance from the line is the law.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub definition: Option<Reference>,
    /// The distance (mm) times this is the value: mm, degrees or a number.
    /// Parameter `Scaling`.
    pub scale: f64,
}

impl Default for LawCurves {
    fn default() -> LawCurves {
        LawCurves {
            reference: None,
            definition: None,
            scale: 1.0,
        }
    }
}

impl LawCurves {
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let both = self.reference.iter().chain(&self.definition);
        both.flat_map(|r| r.features())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.reference.iter_mut().chain(&mut self.definition)
    }

    /// The law these curves give, as values of `out`.
    pub(super) fn follow(
        &self,
        doc: &Document,
        built: &Build,
        body_of: BodyOf,
        out: ParamKind,
    ) -> Result<FormulaFn, Failure> {
        let pieces = |r: &Option<Reference>| -> Result<Vec<Piece>, Failure> {
            let r = r.as_ref().ok_or("err_gsd_missing")?;
            let mut geo = Geo::default();
            wf::gather(doc, built, body_of, r, &mut geo)?;
            if geo.curves.is_empty() || !geo.points.is_empty() || geo.has_surfaces() {
                return Err("err_gsd_parallel_curve".into());
            }
            Ok(geo.curves)
        };
        let line = pieces(&self.reference)?;
        let [(Curve::Line(l), [t0, t1])] = &line[..] else {
            return Err("err_law_reference".into());
        };
        let (a, b) = (l.eval(*t0), l.eval(*t1));
        let along = (b - a).try_normalize().ok_or("err_law_reference")?;
        let curve = pieces(&self.definition)?;
        if !self.scale.is_finite() {
            return Err("err_bad_value".into());
        }
        let factor = match out {
            ParamKind::Angle => self.scale.to_radians(),
            _ => self.scale,
        };
        let x = along.any_orthonormal_vector();
        let y = along.cross(x);
        // The nearest place of the curve in the plane square to the line.
        let away = move |s: f64| -> Option<f64> {
            let origin = a + (b - a) * s;
            let plane = Surface::Plane(Plane { origin, x, y });
            let mut best: Option<f64> = None;
            for (c, [from, to]) in &curve {
                let met = intersect::curve_surface_in(c, *from, *to, &plane).ok()?;
                for h in met.hits {
                    let d = h.point.distance(origin);
                    best = Some(best.map_or(d, |b| b.min(d)));
                }
            }
            best
        };
        for k in 0..=TRIED {
            let s = k as f64 / TRIED as f64;
            if away(s).is_none() {
                return Err(Failure {
                    key: "err_law_short",
                    detail: Some(Detail::raw(format!("{:.0} %", 100.0 * s))),
                });
            }
        }
        Ok(Box::new(move |s: f64| {
            away(s.clamp(0.0, 1.0))
                .map(|d| d * factor)
                .ok_or(FormulaError::Domain("law"))
        }))
    }
}
