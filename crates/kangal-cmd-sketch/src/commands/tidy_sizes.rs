// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tidy Dimensions: the values of all dimensions of the sketch put in rows,
//! none over another (docs/design/sketch-dimensions.md, "Sizes tidied").

use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::sketch::Sketch;
use crate::tidy_sizes::{places, Tidy};
use glam::DVec2;

const SPACING: &str = "td_spacing";
const ALL: &str = "td_all";
/// The first distance as a share of the larger side of the drawing.
const SHARE: f64 = 0.08;

pub struct TidySizes {
    how: Tidy,
}

impl TidySizes {
    pub fn new(cx: &Cx) -> TidySizes {
        let sketch = cx.active_sketch.and_then(|id| cx.doc.sketch(id));
        let spacing = sketch.map_or(10.0, preset);
        TidySizes {
            how: Tidy {
                spacing,
                all: false,
            },
        }
    }
}

/// A round distance that suits the size of the drawing.
fn preset(sketch: &Sketch) -> f64 {
    let points = sketch.elements.iter().flat_map(|e| e.points());
    let (min, max) = points.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(a, b), (_, p)| {
        (a.min(p), b.max(p))
    });
    let share = SHARE * (max - min).max_element();
    if !(share.is_finite() && share > 0.0) {
        return 10.0;
    }
    let ten = 10f64.powf(share.log10().floor());
    [1.0, 2.0, 5.0, 10.0]
        .map(|k| k * ten)
        .into_iter()
        .find(|v| *v >= share * 0.999)
        .unwrap_or(share)
}

impl Command for TidySizes {
    fn id(&self) -> &'static str {
        "tidy_dimensions"
    }

    fn prompt(&self) -> &'static str {
        "prompt_tidy_dimensions"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: SPACING,
                value: FieldValue::Length(self.how.spacing),
            },
            Field {
                key: ALL,
                value: FieldValue::Bool(self.how.all),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (SPACING, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => self.how.spacing = v,
            (ALL, FieldValue::Bool(on)) => self.how.all = on,
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx.active_sketch.ok_or("err_no_sketch")?;
        let found = places(cx.doc.sketch(id).ok_or("err_no_sketch")?, &self.how);
        if found.is_empty() {
            return Err("err_tidy_nothing");
        }
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(id) {
            for (size, at) in found {
                s.place_label(size, at);
            }
        }
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;
    use crate::sketch::{SketchEntity, Support};

    #[test]
    fn the_first_distance_is_round_and_suits_the_drawing() {
        for (length, want) in [(100.0, 10.0), (60.0, 5.0), (2.0, 0.2)] {
            let mut s = Sketch::new(Support::Plane(FeatureId(1)));
            s.add(SketchEntity::Line {
                a: DVec2::ZERO,
                b: DVec2::new(length, 1.0),
            });
            assert!((preset(&s) - want).abs() < 1e-12, "{length}");
        }
        let empty = Sketch::new(Support::Plane(FeatureId(1)));
        assert_eq!(preset(&empty), 10.0);
    }
}
