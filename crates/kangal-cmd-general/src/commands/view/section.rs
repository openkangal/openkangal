// SPDX-License-Identifier: AGPL-3.0-or-later
//! Section: planes that cut the picture of the model while it is worked on
//! (docs/design/view-display.md, "Live section"). The dialog cuts through
//! the middle at once; the plane follows its handle in the view. OK, or
//! starting another command, leaves the section on; Cancel puts back what
//! was before.

use super::{extent, middle, row};
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request};
use crate::command::{SelFilter, SelItem};
use crate::view_settings::{Cut, Keep, Section, MAX_CUTS};
use glam::DVec3;
use std::cell::Cell;

const PLACE: &str = "sec_place";
const PICKED: &str = "sec_picked";
const OFFSET: &str = "sec_offset";
const FLIP: &str = "sec_flip";
const CAPS: &str = "sec_caps";
const EDITED: &str = "sec_edited";
const CUTS: [&str; MAX_CUTS] = ["sec_cut_1", "sec_cut_2", "sec_cut_3"];
const KEEP: &str = "sec_keep";
const COLOUR: &str = "sec_colour";
const HATCH: &str = "sec_hatch";
const OUTLINE: &str = "sec_outline";

const PLACES: &[&str] = &[
    "sec_across_x",
    "sec_across_y",
    "sec_across_z",
    "sec_across_view",
    "sec_across_picked",
];
const ACROSS_VIEW: usize = 3;
const ACROSS_PICKED: usize = 4;
const KEEPS: &[&str] = &["sec_keep_common", "sec_keep_any"];
const AXES: [DVec3; 3] = [DVec3::X, DVec3::Y, DVec3::Z];

pub struct SectionDialog {
    now: Section,
    before: Section,
    /// The plane the first rows and the handle are about.
    edited: usize,
    /// How each plane was placed (`PLACES`).
    placed: [usize; MAX_CUTS],
    picked: [Option<(SelItem, Pick)>; MAX_CUTS],
    /// The box about the model.
    lo: DVec3,
    hi: DVec3,
    keep: Cell<bool>,
}

impl SectionDialog {
    pub fn new(cx: &Cx) -> Self {
        let (lo, hi) = extent(cx).unwrap_or((DVec3::splat(-50.0), DVec3::splat(50.0)));
        let before = cx.view.section;
        let mut now = before;
        now.on = true;
        // The first time the planes stand in the middle of the model.
        let fresh = Section::default();
        if now.cuts == fresh.cuts {
            for cut in &mut now.cuts {
                cut.origin = middle((lo, hi));
            }
        }
        if !now.cuts() {
            now.cuts[0].on = true;
        }
        let along = |n: DVec3| {
            (AXES.iter())
                .position(|a| a.dot(n).abs() > 1.0 - 1e-9)
                .unwrap_or(ACROSS_PICKED)
        };
        SectionDialog {
            edited: now.cuts.iter().position(|c| c.on).unwrap_or(0),
            placed: now.cuts.map(|c| along(c.normal)),
            now,
            before,
            picked: [None, None, None],
            lo,
            hi,
            keep: Cell::new(false),
        }
    }

    fn middle(&self) -> DVec3 {
        middle((self.lo, self.hi))
    }

    /// Puts the edited plane square to `normal` through `at`.
    fn place(&mut self, at: DVec3, normal: DVec3) {
        let slot = &mut self.now.cuts[self.edited];
        if let Some(cut) = Cut::new(at, normal) {
            *slot = Cut {
                flip: slot.flip,
                ..cut
            };
        }
    }

    /// The point of `cut` nearest the middle of the model: the handle.
    fn handle(&self, cut: &Cut) -> DVec3 {
        let m = self.middle();
        m - cut.normal * (m - cut.at()).dot(cut.normal)
    }

    /// A rectangle in the plane of `cut`, a little larger than the model.
    fn frame(&self, cut: &Cut) -> [DVec3; 4] {
        let c = self.handle(cut);
        // Upright where it can be.
        let u = [DVec3::Z, DVec3::X]
            .into_iter()
            .map(|a| a - cut.normal * a.dot(cut.normal))
            .find(|a| a.length() > 0.5)
            .unwrap_or(DVec3::Y)
            .normalize();
        let v = cut.normal.cross(u);
        let half = |d: DVec3| 0.55 * (self.hi - self.lo).dot(d.abs());
        let (a, b) = (u * half(u), v * half(v));
        [c + a + b, c - a + b, c - a - b, c + a - b]
    }
}

impl Command for SectionDialog {
    fn id(&self) -> &'static str {
        "view_section"
    }

    fn prompt(&self) -> &'static str {
        "prompt_view_section"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Plane),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.view.section = self.now;
        Ok(Flow::Continue)
    }

    fn held(&self) -> Vec<SelItem> {
        let by_pick = self.placed[self.edited] == ACROSS_PICKED;
        let picked = self.picked[self.edited].iter().filter(|_| by_pick);
        picked.map(|p| p.0.clone()).collect()
    }

    fn holds_pick(&self) -> bool {
        self.picked.iter().any(Option::is_some)
    }

    fn fields(&self) -> Vec<Field> {
        let (now, cut) = (&self.now, &self.now.cuts[self.edited]);
        let choice = |options, selected| FieldValue::Choice { options, selected };
        let mut out = vec![
            row(PLACE, choice(PLACES, self.placed[self.edited])),
            row(
                PICKED,
                FieldValue::Slot {
                    filled: self.picked[self.edited].as_ref().map(|p| p.1),
                    active: true,
                },
            ),
            row(OFFSET, FieldValue::Length(cut.offset)),
            row(FLIP, FieldValue::Bool(cut.flip)),
            row(CAPS, FieldValue::Bool(now.caps)),
            more_heading(),
        ];
        for (key, cut) in CUTS.iter().zip(&now.cuts) {
            out.push(row(key, FieldValue::Bool(cut.on)));
        }
        out.push(row(EDITED, choice(&CUTS, self.edited)));
        out.push(row(KEEP, choice(KEEPS, (now.keep == Keep::Any) as usize)));
        out.push(row(
            COLOUR,
            FieldValue::Colour {
                rgb: now.cap.unwrap_or([150, 170, 215]),
                default: now.cap.is_none(),
                mixed: false,
                can_default: true,
            },
        ));
        out.push(row(HATCH, FieldValue::Bool(now.hatch)));
        out.push(row(OUTLINE, FieldValue::Bool(now.outline)));
        out
    }

    fn field_enabled(&self, key: &str) -> bool {
        match key {
            COLOUR | HATCH => self.now.caps,
            KEEP | EDITED => self.now.cuts.iter().filter(|c| c.on).count() > 1,
            _ => true,
        }
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        match (key, value) {
            (PLACE, FieldValue::Choice { selected, .. }) if selected < PLACES.len() => {
                self.placed[self.edited] = selected;
                match selected {
                    ACROSS_VIEW => {
                        if let Some(camera) = cx.camera {
                            self.place(self.middle(), camera.in_model(DVec3::Z));
                        }
                    }
                    ACROSS_PICKED => {
                        let picked = self.picked[self.edited].as_ref();
                        if let Some(p) = picked.and_then(|(item, _)| cx.plane_of(item)) {
                            self.place(p.origin, p.normal());
                        }
                    }
                    axis => self.place(self.middle(), AXES[axis]),
                }
            }
            (PICKED, FieldValue::Slot { filled: None, .. }) => self.picked[self.edited] = None,
            (OFFSET, FieldValue::Length(v)) if v.is_finite() => {
                self.now.cuts[self.edited].offset = v;
            }
            (FLIP, FieldValue::Bool(on)) => self.now.cuts[self.edited].flip = on,
            (CAPS, FieldValue::Bool(on)) => self.now.caps = on,
            (HATCH, FieldValue::Bool(on)) => self.now.hatch = on,
            (OUTLINE, FieldValue::Bool(on)) => self.now.outline = on,
            (COLOUR, FieldValue::Colour { rgb, default, .. }) => {
                self.now.cap = (!default).then_some(rgb);
            }
            (KEEP, FieldValue::Choice { selected, .. }) => {
                self.now.keep = match selected {
                    1 => Keep::Any,
                    _ => Keep::Common,
                };
            }
            (EDITED, FieldValue::Choice { selected, .. })
                if self.now.cuts.get(selected).is_some_and(|c| c.on) =>
            {
                self.edited = selected;
            }
            (key, FieldValue::Bool(on)) => {
                if let Some(i) = CUTS.iter().position(|k| *k == key) {
                    self.now.cuts[i].on = on;
                    // The rows are about the plane just switched on, or
                    // one that is still there.
                    self.edited = match on {
                        true => i,
                        false => self.now.cuts.iter().position(|c| c.on).unwrap_or(0),
                    };
                }
            }
            _ => {}
        }
        cx.view.section = self.now;
    }

    /// A plane or planar face: the section lies in it.
    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let shown = crate::measure::pick_of(cx, item);
        if let (Some(p), Some(shown)) = (cx.plane_of(item), shown) {
            self.picked[self.edited] = Some((item.clone(), shown));
            self.placed[self.edited] = ACROSS_PICKED;
            self.place(p.origin, p.normal());
            cx.view.section = self.now;
        }
        Flow::Continue
    }

    /// The planes as frames, with a handle on the edited one.
    fn overlay(&self) -> Overlay {
        let mut out = Overlay::default();
        for cut in self.now.cuts.iter().filter(|c| c.on) {
            let f = self.frame(cut);
            out.curves.extend((0..4).map(|i| [f[i], f[(i + 1) % 4]]));
        }
        let cut = &self.now.cuts[self.edited];
        if cut.on {
            out.handles.push(self.handle(cut));
        }
        out
    }

    fn drags_handles(&self) -> bool {
        true
    }

    fn drags_live(&self) -> bool {
        true
    }

    fn drag_handle(&mut self, cx: &mut Cx, _index: usize, by: DVec3) -> bool {
        let cut = &mut self.now.cuts[self.edited];
        // The cursor moves square to the view: of a plane seen at a slant
        // it shows only a part of the way.
        let seen = cx
            .camera
            .map_or(1.0, |c| 1.0 - (c.rot * cut.normal).z.powi(2));
        cut.offset += by.dot(cut.normal) / seen.max(0.05);
        cx.view.section = self.now;
        true
    }

    fn abandoned(&self) -> Option<&'static str> {
        self.keep.set(true);
        None
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        if !self.keep.get() {
            cx.view.section = self.before;
        }
        false
    }
}
