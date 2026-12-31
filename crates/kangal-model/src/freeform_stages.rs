// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows put into the net of a Control Points feature, and its degree raised,
//! while the edits made before stay (docs/design/match-and-fill.md): what was
//! edited so far is kept with the net it was made on, the finer net has the
//! same shape, and new edits go onto that.

use crate::body::Failure;
use crate::build::Build;
use crate::doc::Document;
use crate::freeform::{apply_edits, mirror, shape_failure, ControlPoints, CpEdit, Input};
use crate::wireframe::BodyOf;
use kangal_kernel::bspline::ShapeError;
use serde::{Deserialize, Serialize};

/// Edits on one net and what makes the next net of it.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct CpStage {
    /// The counts the edits were made on.
    pub net: [u32; 2],
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edits: Vec<CpEdit>,
    /// How much the degree is raised in each direction, before the rows.
    #[serde(default, skip_serializing_if = "no_raise")]
    pub raise: [u32; 2],
    /// New knots in each direction, as shares of it: a row of points each.
    #[serde(default, skip_serializing_if = "no_knots")]
    pub knots: [Vec<f64>; 2],
}

fn no_raise(x: &[u32; 2]) -> bool {
    *x == [0; 2]
}

fn no_knots(x: &[Vec<f64>; 2]) -> bool {
    x.iter().all(Vec::is_empty)
}

fn failed(e: impl Into<ShapeError>) -> Failure {
    shape_failure(e.into())
}

/// `input` with the same shape on the finer net of `stage`.
fn finer(input: Input, stage: &CpStage) -> Result<Input, Failure> {
    let place = |[a, b]: [f64; 2], t: f64| a + (b - a) * t;
    let bad = stage.knots.iter().flatten();
    if bad.into_iter().any(|t| !(*t > 0.0 && *t < 1.0)) {
        return Err("err_bad_value".into());
    }
    Ok(match input {
        Input::Curve(mut c) => {
            if stage.raise[0] > 0 {
                c = c.elevate(stage.raise[0] as usize).map_err(failed)?;
            }
            for t in &stage.knots[0] {
                c = c.insert_knot(place(c.domain(), *t), 1).map_err(failed)?;
            }
            Input::Curve(c)
        }
        Input::Surface(mut s, open) => {
            for d in 0..2 {
                if stage.raise[d] > 0 {
                    s = s.elevate(d, stage.raise[d] as usize).map_err(failed)?;
                }
                for t in &stage.knots[d] {
                    let at = place(s.domain()[d], *t);
                    s = s.insert_knot(d, at, 1).map_err(failed)?;
                }
            }
            Input::Surface(s, open)
        }
    })
}

/// The element of `def` as `input` with all its stages: what its edits are made
/// on. `None` when the net of the element is no longer that of the first.
pub fn staged(
    doc: &Document,
    built: &Build,
    body_of: BodyOf,
    def: &ControlPoints,
    input: &Input,
) -> Result<Option<Input>, Failure> {
    let mut now = input.clone();
    for stage in &def.stages {
        if stage.net != now.net() {
            return Ok(None);
        }
        if !stage.edits.is_empty() {
            let about = (def.symmetry.as_ref())
                .map(|r| mirror(doc, built, body_of, r, &now))
                .transpose()?;
            match apply_edits(&now, &stage.edits, about.as_ref()) {
                Some(made) => now = made?,
                None => return Ok(None),
            }
        }
        now = finer(now, stage)?;
    }
    Ok(Some(now))
}

/// The share of direction `dir` in the middle of the field the control point
/// `index` acts most on, or of the widest field without one.
pub fn new_knot(input: &Input, dir: usize, index: Option<u32>) -> Option<f64> {
    let (knots, degree) = match input {
        Input::Curve(c) if dir == 0 => (c.knots().to_vec(), c.degree()),
        Input::Curve(_) => return None,
        Input::Surface(s, _) => (s.knots(dir).to_vec(), s.degree()[dir]),
    };
    let ends = [knots[degree], knots[knots.len() - 1 - degree]];
    let mut marks = knots.clone();
    marks.retain(|k| *k >= ends[0] && *k <= ends[1]);
    marks.dedup();
    let wide = |w: &&[f64]| w[1] - w[0];
    let field = match index {
        Some(i) => {
            let i = i as usize;
            let acts = knots.get(i + 1..=i + degree)?;
            let at = acts.iter().sum::<f64>() / degree as f64;
            marks.windows(2).find(|w| at <= w[1])?
        }
        None => marks
            .windows(2)
            .max_by(|a, b| wide(a).total_cmp(&wide(b)))?,
    };
    let at = 0.5 * (field[0] + field[1]);
    Some((at - ends[0]) / (ends[1] - ends[0]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::{DVec2, DVec3};
    use kangal_kernel::bspline::BsplineSurface;

    fn sheet() -> BsplineSurface {
        let knots = vec![0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 3.0, 3.0, 3.0];
        let points = (0..36)
            .map(|k| {
                let (i, j) = ((k / 6) as f64, (k % 6) as f64);
                DVec3::new(10.0 * i, 10.0 * j, (i * 1.3).sin() * 4.0 + j)
            })
            .collect();
        BsplineSurface::new([3, 3], [knots.clone(), knots], [6, 6], points, None).unwrap()
    }

    /// The edits made before stay to the last digits when a row is put in and
    /// the degree raised.
    #[test]
    fn a_row_put_in_keeps_the_shape_with_its_edits() {
        let input = Input::Surface(sheet(), true);
        let edit = CpEdit {
            index: [2, 3],
            mode: crate::freeform::CpMode::Plane,
            vector: [0.0, 0.0, 5.0],
            ..CpEdit::default()
        };
        let edited = apply_edits(&input, &[edit.clone()], None).unwrap().unwrap();
        let def = ControlPoints {
            stages: vec![CpStage {
                net: [6, 6],
                edits: vec![edit],
                raise: [0, 1],
                knots: [vec![1.4 / 3.0], Vec::new()],
            }],
            ..ControlPoints::default()
        };
        let (doc, built) = (Document::new(), Build::default());
        let none = |_| None;
        let made = staged(&doc, &built, &none, &def, &input).unwrap().unwrap();
        // One row more in u; in v a point for each of the three fields.
        assert_eq!(made.net(), [7, 9]);
        let (Input::Surface(a, _), Input::Surface(b, _)) = (&edited, &made) else {
            panic!("two surfaces");
        };
        for k in 0..=100 {
            let uv = DVec2::new((k / 10) as f64, (k % 10) as f64) * 0.3;
            assert!(a.eval(uv).distance(b.eval(uv)) < 1e-12);
        }
        // Another net: nothing is guessed.
        assert!(staged(&doc, &built, &none, &def, &made).unwrap().is_none());
    }

    #[test]
    fn a_new_row_goes_beside_the_point() {
        let input = Input::Surface(sheet(), true);
        // The points act most at 0, 1/3, 1, 2, 8/3, 3.
        assert_eq!(new_knot(&input, 0, Some(1)), Some(0.5 / 3.0));
        assert_eq!(new_knot(&input, 0, Some(3)), Some(0.5));
        assert_eq!(new_knot(&input, 1, Some(4)), Some(2.5 / 3.0));
    }
}
