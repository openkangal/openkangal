// SPDX-License-Identifier: AGPL-3.0-or-later
//! Views that do not go on the sheet (docs/design/drawing-views.md, "Where
//! a view goes"): OK makes none of them, and the dialog says what they need
//! and what there is, with a button for the scale that fits, one for the
//! sheet that does, and one that puts them there all the same.

use super::super::view_arrange::{self as arrange, Offer};
use super::super::view_place::{taken, Bounds};
use super::ViewCommand;
use crate::command::{Cx, Field, FieldValue, Flow};
use crate::drawing::{scale_text, ItemId, Paper};
use glam::DVec2;

/// How the views of a dialog go on the sheet after they did not.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) enum Way {
    /// They must go on it.
    #[default]
    Within,
    /// The active sheet gets this paper.
    On(Paper),
    /// Over whatever is there.
    Over,
}

pub(super) const ROOM_KEYS: [&str; 3] = ["f_drw_room_scale", "f_drw_room_sheet", "f_drw_room_over"];

fn size_text(v: DVec2) -> String {
    format!("{:.0} x {:.0} mm", v.x, v.y)
}

impl ViewCommand {
    /// Gives the views `made`, on the active sheet already, their places;
    /// the note to leave. `Err`: they do not go there, and what to offer.
    pub(super) fn settle(
        &self,
        cx: &mut Cx,
        made: &[ItemId],
        bounds: Bounds,
    ) -> Result<Option<(&'static str, String)>, Option<Offer>> {
        let Some(d) = cx.doc.drawing_mut() else {
            return Ok(None);
        };
        let sheet = d.active_mut();
        let mut note = None;
        if let Way::On(paper) = self.way {
            sheet.paper = paper;
            sheet.custom = None;
            note = Some(("note_drw_room_paper", paper.name().to_owned()));
        }
        let there = taken(sheet, &cx.drawing, made);
        let first = !self.has_parent_box() && sheet.views.len() == made.len();
        let own = sheet.views.iter().find(|v| Some(&v.id) == made.first());
        let scale = own.map_or(1.0, |v| v.scale);
        let mut placed = arrange::arrange(sheet, made, None, bounds, &there);
        // The program's own scale is the largest at which they go there.
        let free = self.scale.trim().is_empty() && (first || self.fit);
        if !placed.fits && free && self.way == Way::Within {
            for s in arrange::below(scale) {
                placed = arrange::arrange(sheet, made, Some(s), bounds, &there);
                if placed.fits {
                    break;
                }
            }
            if !placed.fits {
                placed = arrange::arrange(sheet, made, Some(scale), bounds, &there);
            }
        }
        if !placed.fits && self.way != Way::Over {
            return Err(arrange::offer(sheet, made, bounds, &there));
        }
        for (id, by) in &placed.moved {
            arrange::shift(sheet, *id, *by);
        }
        if first && self.scale.trim().is_empty() {
            // The first view says the sheet's scale.
            let own = sheet.views.iter().find(|v| Some(&v.id) == made.first());
            sheet.scale = own.map_or(sheet.scale, |v| v.scale);
        }
        if !placed.moved.is_empty() && note.is_none() {
            note = Some(("note_drw_views_moved", placed.moved.len().to_string()));
        }
        Ok(note)
    }

    /// The rows that say there is no room and offer what does.
    pub(super) fn room_rows(&self, out: &mut Vec<Field>) {
        let Some(offer) = &self.offer else { return };
        let mut row = |key, value| out.push(Field { key, value });
        row("f_drw_room", FieldValue::Heading);
        for key in [
            "f_drw_room_needs",
            "f_drw_room_has",
            "f_drw_room_fit_scale",
            "f_drw_room_fit_sheet",
        ] {
            row(key, FieldValue::Text);
        }
        let enabled = [offer.smaller.is_some(), offer.paper.is_some(), true];
        for (key, enabled) in ROOM_KEYS.into_iter().zip(enabled) {
            row(key, FieldValue::Button { enabled });
        }
    }

    pub(super) fn room_text(&self, key: &str) -> Option<String> {
        let offer = self.offer.as_ref()?;
        let none = || "-".to_owned();
        Some(match key {
            "f_drw_room_needs" => {
                let needs = size_text((offer.needs - DVec2::splat(1e-6)).ceil());
                format!("{needs} ({})", scale_text(offer.scale))
            }
            "f_drw_room_has" => size_text(offer.room.floor()),
            "f_drw_room_fit_scale" => offer.smaller.map_or_else(none, scale_text),
            "f_drw_room_fit_sheet" => {
                let on = |p: Paper| format!("{} ({})", p.name(), scale_text(offer.scale));
                offer.paper.map_or_else(none, on)
            }
            _ => return None,
        })
    }

    /// A button of [`ViewCommand::room_rows`]: makes the views that way.
    pub(super) fn take_offer(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        use crate::command::Command;
        let Some(offer) = self.offer else {
            return Ok(Flow::Continue);
        };
        let typed = self.scale.clone();
        match (key, offer.smaller, offer.paper) {
            ("f_drw_room_scale", Some(s), _) => self.scale = scale_text(s),
            ("f_drw_room_sheet", _, Some(p)) => self.way = Way::On(p),
            ("f_drw_room_over", ..) => self.way = Way::Over,
            _ => return Ok(Flow::Continue),
        }
        let done = self.ok(cx);
        self.way = Way::Within;
        if done.is_err() {
            self.scale = typed;
        }
        done
    }
}
