// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Picture in a Size...: a picture of the model as large as wanted,
//! with a clear ground if wanted (docs/design/small-helps.md, "Pictures of
//! any size"). The window draws it; here is what it is asked for.

use super::row;
use crate::command::{Command, Cx, Field, FieldValue, FileRequest, Flow, Request};

const WIDTH: &str = "ps_width";
const HEIGHT: &str = "ps_height";
const CLEAR: &str = "ps_clear";

/// The longest side, and the most pixels, of one picture.
const LONGEST: i64 = 16_000;
const MOST: i64 = 128_000_000;

pub struct PictureSize {
    size: [i64; 2],
    clear: bool,
}

impl Default for PictureSize {
    fn default() -> Self {
        PictureSize {
            size: [3840, 2160],
            clear: false,
        }
    }
}

impl Command for PictureSize {
    fn id(&self) -> &'static str {
        "picture_size"
    }

    fn prompt(&self) -> &'static str {
        "prompt_picture_size"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if cx.doc.is_drawing() {
            return Err("err_picture_of_drawing");
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let side = |value| FieldValue::Integer {
            value,
            min: 16,
            max: LONGEST,
        };
        vec![
            row(WIDTH, side(self.size[0])),
            row(HEIGHT, side(self.size[1])),
            row(CLEAR, FieldValue::Bool(self.clear)),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (WIDTH, FieldValue::Integer { value, .. }) => self.size[0] = value.clamp(16, LONGEST),
            (HEIGHT, FieldValue::Integer { value, .. }) => self.size[1] = value.clamp(16, LONGEST),
            (CLEAR, FieldValue::Bool(on)) => self.clear = on,
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.size[0] * self.size[1] > MOST {
            return Err("err_picture_too_large");
        }
        cx.file_request = Some(FileRequest::PictureOf {
            name: cx.doc.state.name.clone(),
            size: self.size.map(|v| v as u32),
            clear: self.clear,
        });
        Ok(Flow::Finish)
    }
}
