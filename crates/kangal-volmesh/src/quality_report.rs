// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the measures of a mesh say: a histogram per measure, the shares
//! beyond the limits, the worst elements with place and nearest face, and one
//! verdict. The measures are in [`crate::quality`], the limits in
//! [`crate::quality_limits`].
//!
//! Design: `docs/design/mesh-quality.md`.

use crate::predicates::point_triangle_distance;
use crate::quality::{check_mesh, element_quality, elements, ElementQuality, QualityError};
use crate::quality_limits::{BadSide, Grade, Limit, Measure, QualityLimits};
use glam::DVec3;
use kangal_field::{ElementType, Mesh};

/// Counts of values between ascending edges.
#[derive(Clone, Debug, PartialEq)]
pub struct Histogram {
    /// One more than the bins.
    pub edges: Vec<f64>,
    pub counts: Vec<usize>,
    /// Values under the first and over the last edge.
    pub below: usize,
    pub above: usize,
}

impl Histogram {
    fn new(edges: Vec<f64>, values: &[f64]) -> Histogram {
        let bins = edges.len() - 1;
        let mut h = Histogram {
            edges,
            counts: vec![0; bins],
            below: 0,
            above: 0,
        };
        // A straight element's Jacobian of 1 may come out as 1 + 1e-16.
        let slack = 1e-9 * (h.edges[bins] - h.edges[0]);
        for &v in values {
            if v < h.edges[0] - slack {
                h.below += 1;
            } else if v > h.edges[bins] + slack {
                h.above += 1;
            } else {
                let bin = h.bin(v);
                h.counts[bin] += 1;
            }
        }
        h
    }

    /// The bin of a value; the first or last for one outside.
    fn bin(&self, v: f64) -> usize {
        self.edges
            .partition_point(|&e| e <= v)
            .clamp(1, self.counts.len())
            - 1
    }

    /// Where a value stands between the first edge (0) and the last (1), each
    /// bin taking the same width: the place on a colour strip beside the
    /// histogram.
    pub fn fraction(&self, v: f64) -> f64 {
        let b = self.bin(v);
        let (lo, hi) = (self.edges[b], self.edges[b + 1]);
        (b as f64 + ((v - lo) / (hi - lo)).clamp(0.0, 1.0)) / self.counts.len() as f64
    }
}

/// The edges of a measure's histogram: fixed ones, so two meshes can be
/// compared, but for the volume, which has decades from smallest to largest.
fn histogram_edges(m: Measure, values: &[f64]) -> Vec<f64> {
    let even = |lo: f64, step: f64, bins: usize| -> Vec<f64> {
        (0..=bins).map(|i| lo + step * i as f64).collect()
    };
    match m {
        Measure::MinDihedral => even(0.0, 5.0, 15),
        Measure::MaxDihedral => even(70.0, 5.0, 22),
        Measure::AspectRatio | Measure::EdgeRatio | Measure::SizeJump => even(1.0, 1.0, 19),
        Measure::Condition | Measure::EdgeToVolume => even(1.0, 0.5, 18),
        Measure::MiddleOffset => even(0.0, 0.02, 15),
        Measure::Shape | Measure::ScaledJacobian | Measure::CornerJacobian => {
            (0..=20).map(|i| f64::from(i) / 20.0).collect()
        }
        Measure::Volume => {
            let positive = || values.iter().copied().filter(|v| *v > 0.0);
            let mut lo = positive().fold(f64::INFINITY, f64::min);
            let mut hi = positive().fold(0.0, f64::max);
            if hi == 0.0 {
                return vec![0.0, 1.0];
            }
            if hi < lo * 1.01 {
                (lo, hi) = (lo / 2.0, hi * 2.0);
            }
            let bins = 20;
            let mut edges: Vec<f64> = (0..=bins)
                .map(|i| lo * (hi / lo).powf(f64::from(i) / f64::from(bins)))
                .collect();
            // Not left to the rounding of the power.
            edges[0] = lo;
            edges[bins as usize] = hi;
            edges
        }
    }
}

/// A number of elements and their share of the mesh.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Share {
    pub count: usize,
    pub share: f64,
}

impl Share {
    fn of(count: usize, total: usize) -> Share {
        Share {
            count,
            share: count as f64 / total as f64,
        }
    }
}

/// One measure over the whole mesh.
#[derive(Clone, Debug, PartialEq)]
pub struct MeasureReport {
    pub measure: Measure,
    pub limit: Limit,
    /// Extremes and mean; infinite if an element's value is.
    pub min: f64,
    pub max: f64,
    pub mean: f64,
    /// Elements beyond the warning limit, those beyond the error limit
    /// included.
    pub warnings: Share,
    pub errors: Share,
    pub histogram: Histogram,
}

/// The B-rep face nearest to an element.
#[derive(Clone, Debug, PartialEq)]
pub struct NearFace {
    /// Name of its side set.
    pub name: String,
    /// From the centre of the element, mm.
    pub distance: f64,
    /// The element has a side on this face.
    pub touches: bool,
}

/// One of the worst elements.
#[derive(Clone, Debug, PartialEq)]
pub struct WorstElement {
    /// Counted through the blocks.
    pub element: usize,
    /// Mean of its corners, and its longest edge: what to zoom to.
    pub place: [f64; 3],
    pub size: f64,
    /// The measure that is worst against its limits, and its value.
    pub measure: Measure,
    pub value: f64,
    /// Over all measures.
    pub grade: Grade,
    /// `None` if the mesh has no side sets.
    pub near: Option<NearFace>,
}

/// The answer in one word.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rating {
    Good,
    WithCare,
    NotUsable,
}

/// The answer and why.
#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub rating: Rating,
    /// One sentence with the numbers.
    pub reason: String,
    /// The measure that decided, if one did.
    pub measure: Option<Measure>,
}

/// Everything the quality page shows.
#[derive(Clone, Debug, PartialEq)]
pub struct QualityReport {
    pub elements: usize,
    /// One entry per measure that applies to at least one element.
    pub measures: Vec<MeasureReport>,
    /// Elements beyond any warning limit (errors included), any error limit,
    /// of the measures that count.
    pub warnings: Share,
    pub errors: Share,
    /// Worst first.
    pub worst: Vec<WorstElement>,
    pub verdict: Verdict,
}

impl QualityReport {
    pub fn measure(&self, m: Measure) -> Option<&MeasureReport> {
        self.measures.iter().find(|r| r.measure == m)
    }
}

/// Judge a mesh and list its `worst` worst elements.
pub fn quality_report(
    mesh: &Mesh,
    limits: &QualityLimits,
    worst: usize,
) -> Result<QualityReport, QualityError> {
    let quality = element_quality(mesh)?;
    report_of(mesh, &quality, limits, worst)
}

/// [`quality_report`] from measures already worked out by
/// [`element_quality`].
pub fn report_of(
    mesh: &Mesh,
    quality: &[ElementQuality],
    limits: &QualityLimits,
    worst: usize,
) -> Result<QualityReport, QualityError> {
    limits.check_shares()?;
    check_length(mesh, quality.len())?;
    let total = quality.len();
    let measures: Vec<MeasureReport> = Measure::ALL
        .iter()
        .filter_map(|&m| measure_report(m, quality, limits))
        .collect();
    let (mut warnings, mut errors) = (0, 0);
    for q in quality {
        let g = limits.element_grade(q);
        warnings += usize::from(g >= Grade::Warning);
        errors += usize::from(g == Grade::Error);
    }
    let (warnings, errors) = (Share::of(warnings, total), Share::of(errors, total));
    let verdict = verdict(&measures, warnings, errors, total, limits);
    Ok(QualityReport {
        elements: total,
        measures,
        warnings,
        errors,
        worst: worst_elements(mesh, quality, limits, None, worst)?,
        verdict,
    })
}

fn check_length(mesh: &Mesh, got: usize) -> Result<(), QualityError> {
    let expected = mesh.element_count();
    if expected == 0 {
        return Err(QualityError::Empty);
    }
    if got != expected {
        return Err(QualityError::WrongLength { expected, got });
    }
    Ok(())
}

fn measure_report(
    m: Measure,
    quality: &[ElementQuality],
    limits: &QualityLimits,
) -> Option<MeasureReport> {
    let values: Vec<f64> = quality.iter().filter_map(|q| m.of(q)).collect();
    if values.is_empty() {
        return None;
    }
    let count = |at_least: Grade| {
        let n = values
            .iter()
            .filter(|&&v| limits.grade(m, v) >= at_least)
            .count();
        Share::of(n, quality.len())
    };
    Some(MeasureReport {
        measure: m,
        limit: *limits.get(m),
        min: values.iter().copied().fold(f64::INFINITY, f64::min),
        max: values.iter().copied().fold(f64::NEG_INFINITY, f64::max),
        mean: values.iter().sum::<f64>() / values.len() as f64,
        warnings: count(Grade::Warning),
        errors: count(Grade::Error),
        histogram: Histogram::new(histogram_edges(m, &values), &values),
    })
}

fn verdict(
    measures: &[MeasureReport],
    warnings: Share,
    errors: Share,
    total: usize,
    limits: &QualityLimits,
) -> Verdict {
    let percent = |s: f64| format!("{} %", rounded(100.0 * s));
    // "3 of 128 elements (2.3 %) have an aspect ratio of 50 or more"
    let count = |r: &MeasureReport, share: Share, limit: Option<f64>| {
        let side = match r.measure.bad_side() {
            BadSide::Low => "or less",
            BadSide::High => "or more",
        };
        format!(
            "{} of {total} elements ({}) {} {} {} of {}{} {side}",
            share.count,
            percent(share.share),
            if share.count == 1 { "has" } else { "have" },
            match r.measure {
                Measure::AspectRatio | Measure::EdgeRatio => "an",
                _ => "a",
            },
            r.measure.name(),
            limit.unwrap_or_default(),
            match r.measure.unit() {
                "mm³" => " mm³",
                unit => unit,
            },
        )
    };
    let decided = |rating, reason, r: &MeasureReport| Verdict {
        rating,
        reason,
        measure: Some(r.measure),
    };
    // The first of the measures with the most elements beyond a limit.
    let most = |number: fn(&MeasureReport) -> usize| {
        measures
            .iter()
            .rev()
            .filter(|r| r.limit.judges)
            .max_by_key(|r| number(r))
            .filter(|r| number(r) > 0)
    };

    if let Some(r) = measures
        .iter()
        .find(|r| r.limit.fatal && r.errors.count > 0)
    {
        let reason = format!(
            "{}; their equations are wrong, and one is enough to spoil a solution",
            count(r, r.errors, r.limit.error)
        );
        return decided(Rating::NotUsable, reason, r);
    }
    if let Some(r) = most(|r| r.errors.count) {
        let what = count(r, r.errors, r.limit.error);
        return if errors.share > limits.error_share {
            let reason = format!(
                "{what}; {} are beyond an error limit, more than the {} allowed",
                percent(errors.share),
                percent(limits.error_share)
            );
            decided(Rating::NotUsable, reason, r)
        } else {
            let reason = format!("{what}; do not rely on results next to them");
            decided(Rating::WithCare, reason, r)
        };
    }
    if warnings.share > limits.warning_share {
        if let Some(r) = most(|r| r.warnings.count) {
            let reason = format!(
                "{}; {} are beyond a warning limit, more than the {} allowed",
                count(r, r.warnings, r.limit.warning),
                percent(warnings.share),
                percent(limits.warning_share)
            );
            return decided(Rating::WithCare, reason, r);
        }
    }
    let reason = if warnings.count == 0 {
        format!("all {total} elements are within the limits")
    } else {
        format!(
            "no element is beyond an error limit, and {} of {total} ({}) are beyond a warning \
             limit",
            warnings.count,
            percent(warnings.share)
        )
    };
    Verdict {
        rating: Rating::Good,
        reason,
        measure: None,
    }
}

/// Two significant digits for shares under 10 %, whole numbers above.
fn rounded(percent: f64) -> String {
    if percent == 0.0 || percent >= 10.0 {
        return format!("{percent:.0}");
    }
    let digits = (1 - percent.log10().floor() as i32).max(0) as usize;
    let s = format!("{percent:.digits$}");
    if s.contains('.') {
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    } else {
        s
    }
}

/// The `n` worst elements by one measure, or over all measures against their
/// limits. Elements a measure does not apply to are left out.
pub fn worst_elements(
    mesh: &Mesh,
    quality: &[ElementQuality],
    limits: &QualityLimits,
    by: Option<Measure>,
    n: usize,
) -> Result<Vec<WorstElement>, QualityError> {
    check_mesh(mesh)?;
    check_length(mesh, quality.len())?;
    if n == 0 {
        return Ok(Vec::new());
    }
    // Fatal errors before all others, then by the score.
    let compare = |a: (bool, f64), b: (bool, f64)| a.0.cmp(&b.0).then(a.1.total_cmp(&b.1));
    let mut order: Vec<((bool, f64), usize, Measure, f64)> = quality
        .iter()
        .enumerate()
        .filter_map(|(e, q)| match by {
            // By one measure the value itself is the order, limits or not.
            Some(m) => m.of(q).map(|v| match m.bad_side() {
                BadSide::Low => ((false, -v), e, m, v),
                BadSide::High => ((false, v), e, m, v),
            }),
            None => Measure::ALL
                .iter()
                .rev()
                .filter(|&&m| limits.get(m).judges)
                .filter_map(|&m| m.of(q).map(|v| (limits.severity(m, v), e, m, v)))
                .max_by(|a, b| compare(a.0, b.0)),
        })
        .collect();
    order.sort_by(|a, b| compare(b.0, a.0).then(a.1.cmp(&b.1)));
    order.truncate(n);

    let faces = FaceTriangles::new(mesh);
    let list: Vec<(ElementType, &[u32])> = elements(mesh).map(|(_, ty, c)| (ty, c)).collect();
    Ok(order
        .into_iter()
        .map(|(_, element, measure, value)| {
            let (ty, own) = list[element];
            let corners = own[..ty.corner_count()].iter();
            let p: Vec<DVec3> = (corners.map(|n| DVec3::from(mesh.nodes[*n as usize]))).collect();
            let place = p.iter().sum::<DVec3>() / p.len() as f64;
            WorstElement {
                element,
                place: place.to_array(),
                size: (ty.edges().iter())
                    .map(|&(a, b)| p[a].distance(p[b]))
                    .fold(0.0, f64::max),
                measure,
                value,
                grade: limits.element_grade(&quality[element]),
                near: faces.nearest(element, place),
            }
        })
        .collect())
}

/// Marks the elements whose grade is `at_least`, by one measure or by any:
/// the element filter of [`crate::mesh_view`] for "only the bad elements".
pub fn elements_graded(
    quality: &[ElementQuality],
    limits: &QualityLimits,
    by: Option<Measure>,
    at_least: Grade,
) -> Vec<bool> {
    quality
        .iter()
        .map(|q| match by {
            Some(m) => m.of(q).is_some_and(|v| limits.grade(m, v) >= at_least),
            None => limits.element_grade(q) >= at_least,
        })
        .collect()
}

/// The side sets as triangles.
struct FaceTriangles<'a> {
    mesh: &'a Mesh,
    sides: Vec<(&'a str, [DVec3; 3])>,
}

impl<'a> FaceTriangles<'a> {
    fn new(mesh: &'a Mesh) -> FaceTriangles<'a> {
        let at = |n: u32| DVec3::from(mesh.nodes[n as usize]);
        let mut sides = Vec::new();
        for (name, set) in &mesh.side_sets {
            for &(e, k) in set {
                let own = mesh.face_triangles(e as usize, k as usize).into_iter();
                sides.extend(own.map(|t| (name.as_str(), t.map(at))));
            }
        }
        FaceTriangles { mesh, sides }
    }

    fn nearest(&self, element: usize, place: DVec3) -> Option<NearFace> {
        let (mut best, mut name) = (f64::INFINITY, None);
        for (n, t) in &self.sides {
            let d = point_triangle_distance(place, t[0], t[1], t[2]);
            if d < best {
                (best, name) = (d, Some(*n));
            }
        }
        let name = name?;
        Some(NearFace {
            name: name.to_string(),
            distance: best,
            touches: self.mesh.side_sets[name]
                .iter()
                .any(|&(e, _)| e as usize == element),
        })
    }
}

#[cfg(test)]
#[path = "quality_report_tests.rs"]
mod tests;
