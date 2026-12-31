// SPDX-License-Identifier: AGPL-3.0-or-later
//! Turn About Axis: the view turns about a line of the model by an angle
//! (docs/design/view-display.md, "Camera"). The buttons turn at once and
//! the dialog stays, so a bolt circle is walked round with clicks.

use super::{middle, row};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::command::{Overlay, ViewRequest};
use crate::transformation::item_geometry;
use glam::DVec3;

const WHICH: &str = "vt_which";
const AXIS: &str = "vt_axis";
const ANGLE: &str = "vt_angle";
const BACK: &str = "vt_back";
const ON: &str = "vt_on";

/// The part's own directions need no pick.
const AXES: &[&str] = &["vt_x", "vt_y", "vt_z", "vt_picked"];
const Z: usize = 2;
const PICKED: usize = 3;

/// A picked axis: what was picked, how the box shows it, origin, direction.
type Picked = (SelItem, Pick, DVec3, DVec3);

pub struct TurnAbout {
    which: usize,
    picked: Option<Picked>,
    angle: f64,
    /// Where the part is: its own directions run through its middle.
    middle: DVec3,
    size: f64,
}

impl TurnAbout {
    pub fn new(cx: &Cx) -> Self {
        let (lo, hi) = super::extent(cx).unwrap_or((DVec3::splat(-50.0), DVec3::splat(50.0)));
        TurnAbout {
            which: Z,
            picked: None,
            angle: 90f64.to_radians(),
            middle: middle((lo, hi)),
            size: (hi - lo).length(),
        }
    }

    fn axis(&self) -> Option<(DVec3, DVec3)> {
        match self.which {
            0 => Some((self.middle, DVec3::X)),
            1 => Some((self.middle, DVec3::Y)),
            Z => Some((self.middle, DVec3::Z)),
            _ => self.picked.as_ref().map(|p| (p.2, p.3)),
        }
    }
}

impl Command for TurnAbout {
    fn id(&self) -> &'static str {
        "view_turn_about"
    }

    fn prompt(&self) -> &'static str {
        "prompt_view_turn_about"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Axis),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.picked.iter().map(|p| p.0.clone()).collect()
    }

    fn holds_pick(&self) -> bool {
        self.picked.is_some()
    }

    fn fields(&self) -> Vec<Field> {
        let enabled = self.axis().is_some();
        vec![
            row(
                WHICH,
                FieldValue::Choice {
                    options: AXES,
                    selected: self.which,
                },
            ),
            row(
                AXIS,
                FieldValue::Slot {
                    filled: self.picked.as_ref().map(|p| p.1),
                    active: true,
                },
            ),
            row(ANGLE, FieldValue::Angle(self.angle)),
            row(BACK, FieldValue::Button { enabled }),
            row(ON, FieldValue::Button { enabled }),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (WHICH, FieldValue::Choice { selected, .. }) if selected < AXES.len() => {
                self.which = selected;
            }
            (AXIS, FieldValue::Slot { filled: None, .. }) => {
                self.picked = None;
                if self.which == PICKED {
                    self.which = Z;
                }
            }
            (ANGLE, FieldValue::Angle(a)) if a.is_finite() => self.angle = a,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let axis = item_geometry(cx, item).and_then(|g| g.axis());
        if let (Some((origin, dir)), Some(shown)) = (axis, crate::measure::pick_of(cx, item)) {
            self.picked = Some((item.clone(), shown, origin, dir));
            self.which = PICKED;
        }
        Flow::Continue
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let sign = match key {
            BACK => -1.0,
            ON => 1.0,
            _ => return Ok(Flow::Continue),
        };
        let (origin, axis) = self.axis().ok_or("err_view_no_axis")?;
        cx.request_view(ViewRequest::TurnAbout {
            origin,
            axis,
            angle: sign * self.angle,
        });
        Ok(Flow::Continue)
    }

    /// The axis, over the model.
    fn overlay(&self) -> Overlay {
        let line = self.axis().map(|(o, d)| {
            let d = d.normalize_or_zero();
            let at = o + d * (self.middle - o).dot(d);
            [at - d * self.size * 0.6, at + d * self.size * 0.6]
        });
        Overlay {
            curves: line.into_iter().collect(),
            ..Default::default()
        }
    }
}
