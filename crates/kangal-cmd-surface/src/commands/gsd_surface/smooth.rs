// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Curve Smooth Definition dialog's box and rows
//! (docs/design/curve-smooth.md).

use super::form::{choice, one, place, row, toggle_one, BoxDef, Form, Want};
use crate::command::{Field, FieldValue, Overlay, Unit};
use crate::curve_smooth::{GsdSmooth, SmoothEnds, SmoothReading, SmoothWay};
use crate::doc::{FeatureKind, Reference};
use kangal_kernel::bspline::{comb_lines, comb_sample, comb_scale, CombLine, CombSample};
use kangal_kernel::wireframe::Piece;

const CURVE: &str = "f_smooth_curve";
const DEVIATION: &str = "f_smooth_deviation";
const CORNERS: &str = "f_smooth_corners_only";
const WAY: &str = "f_smooth_way";
const ENDS: &str = "f_smooth_ends";
const COMBS: &str = "f_smooth_combs";
const PLACES: &str = "f_smooth_places";
const LARGEST: &str = "f_smooth_largest";

/// The combs of the curve before and after.
const OLD: [u8; 3] = [150, 150, 150];
const NEW: [u8; 3] = [40, 90, 220];
/// Teeth of all pieces of a curve together, about.
const TEETH: usize = 240;

#[derive(Clone, Debug)]
pub(super) struct SmoothForm {
    pub data: GsdSmooth,
    /// What the curve shown was made by.
    pub reading: Option<SmoothReading>,
    /// Both combs are drawn.
    combs: bool,
}

impl Default for SmoothForm {
    fn default() -> SmoothForm {
        SmoothForm {
            data: GsdSmooth::default(),
            reading: None,
            combs: true,
        }
    }
}

/// The comb of a run, to the scale `scale` or to its own.
fn comb(run: &[Piece], scale: Option<f64>) -> (Vec<CombLine>, f64) {
    let each = TEETH.div_ceil(run.len().max(1)).max(8);
    let read = |(curve, [a, b]): &Piece| -> Vec<CombSample> {
        let at = |k: usize| a + (b - a) * k as f64 / each as f64;
        let sample = |t| comb_sample(t, [curve.eval(t), curve.d1(t), curve.d2(t)]);
        (0..=each).filter_map(|k| sample(at(k))).collect()
    };
    let samples: Vec<Vec<CombSample>> = run.iter().map(read).collect();
    let all = samples.concat();
    let own = comb_scale(&all, 100.0);
    let scale = scale.unwrap_or(own);
    // `comb_lines` measures the scale off the samples it gets: each piece is
    // drawn as part of a comb as long as the whole.
    let lines = samples.iter().flat_map(|s| {
        let its = comb_scale(s, 100.0);
        let percent = if its > 0.0 { 100.0 * scale / its } else { 0.0 };
        comb_lines(s, percent)
    });
    (lines.collect(), scale)
}

impl Form for SmoothForm {
    fn boxes(&self) -> Vec<BoxDef> {
        vec![(CURVE, false)]
    }

    fn want(&self, _key: &str) -> Want {
        Want::Curve
    }

    fn optional(&self, _key: &str) -> bool {
        false
    }

    fn prompt(&self, _key: &str) -> &'static str {
        "prompt_smooth_curve"
    }

    fn holds(&self, _key: &str) -> Vec<Reference> {
        one(&self.data.curve)
    }

    fn clear(&mut self, _key: &str) {
        self.data.curve = None;
    }

    fn put(&mut self, _key: &str, r: Reference) {
        toggle_one(&mut self.data.curve, r);
    }

    fn rows(&self) -> Vec<Field> {
        let x = &self.data;
        let way = place(&SmoothWay::ALL, &x.way);
        let mut rows = vec![
            choice(WAY, SmoothWay::LABELS, way),
            row(DEVIATION, FieldValue::Length(x.deviation)),
        ];
        rows.extend(match x.way {
            SmoothWay::Corners => Some(row(CORNERS, FieldValue::Bool(x.corners_only))),
            SmoothWay::Even => Some(choice(
                ENDS,
                SmoothEnds::LABELS,
                place(&SmoothEnds::ALL, &x.ends),
            )),
            SmoothWay::One => None,
        });
        rows.push(row(COMBS, FieldValue::Bool(self.combs)));
        if let Some(r) = &self.reading {
            let mut largest = r.places.iter().map(|p| p.1).fold(0.0, f64::max);
            rows.push(row(PLACES, FieldValue::Count(r.places.len())));
            if let Some([before, after]) = r.points {
                rows.push(row("f_gsd_lighter_before", FieldValue::Count(before)));
                rows.push(row("f_gsd_lighter_after", FieldValue::Count(after)));
                // A single curve has no joints: what it moved by is told all the same.
                largest = largest.max(r.moved);
            }
            rows.push(row(
                LARGEST,
                FieldValue::Reading {
                    value: largest,
                    unit: Unit::Length,
                    approx: false,
                },
            ));
        }
        rows
    }

    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        let Some(r) = &self.reading else {
            return out;
        };
        out.points.extend(r.places.iter().map(|p| p.0));
        if self.combs {
            let (new, scale) = comb(&r.after, None);
            let (old, _) = comb(&r.before, Some(scale));
            for (lines, colour) in [(old, OLD), (new, NEW)] {
                out.coloured
                    .extend(lines.iter().map(|l| ([l.from, l.to], colour)));
            }
        }
        out
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        match (key, value) {
            (DEVIATION, FieldValue::Length(v)) => self.data.deviation = v,
            (CORNERS, FieldValue::Bool(b)) => self.data.corners_only = b,
            (COMBS, FieldValue::Bool(b)) => self.combs = b,
            (WAY, FieldValue::Choice { selected, .. }) => {
                self.data.way = SmoothWay::ALL.get(selected).copied().unwrap_or_default();
            }
            (ENDS, FieldValue::Choice { selected, .. }) => {
                self.data.ends = SmoothEnds::ALL.get(selected).copied().unwrap_or_default();
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::CurveSmooth(self.data.clone())
    }
}
