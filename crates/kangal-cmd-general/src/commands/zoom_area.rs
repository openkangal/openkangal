// SPDX-License-Identifier: AGPL-3.0-or-later
//! Zoom Area (VIEW): waits for one rectangle dragged in the view and zooms
//! so that it fills the view. The drag is reported by the front end with
//! `Session::drag_area`, which makes the camera request and ends the tool.
use crate::command::{Command, Request};

pub struct ZoomArea;

impl Command for ZoomArea {
    fn id(&self) -> &'static str {
        "zoom_area"
    }

    fn prompt(&self) -> &'static str {
        "prompt_zoom_area"
    }

    fn request(&self) -> Request {
        Request::default()
    }

    fn wants_area(&self) -> bool {
        true
    }
}
