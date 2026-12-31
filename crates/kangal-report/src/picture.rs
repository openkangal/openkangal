// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures in a report: the bytes of an image file, its caption and its colour scale.
//! Design note: docs/design/analysis-report.md.

use serde::{Deserialize, Serialize};

use crate::chart::ColourScale;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PictureFormat {
    Png,
    Jpeg,
}

impl PictureFormat {
    /// The format by the first bytes of the file, never by a name.
    pub fn of(bytes: &[u8]) -> Option<PictureFormat> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(PictureFormat::Png)
        } else if bytes.starts_with(b"\xff\xd8\xff") {
            Some(PictureFormat::Jpeg)
        } else {
            None
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            PictureFormat::Png => "image/png",
            PictureFormat::Jpeg => "image/jpeg",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            PictureFormat::Png => "png",
            PictureFormat::Jpeg => "jpg",
        }
    }
}

/// How much of the page width a picture may take.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum PictureWidth {
    #[default]
    Full,
    /// Two half pictures in a row stand side by side, to be compared.
    Half,
}

/// A PNG or JPEG file with a caption.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Picture {
    pub caption: String,
    /// What the picture shows, for readers who cannot see it; the caption when empty.
    #[serde(default)]
    pub description: String,
    #[serde(with = "crate::base64")]
    pub bytes: Vec<u8>,
    #[serde(default)]
    pub width: PictureWidth,
    #[serde(default)]
    pub scale: Option<ColourScale>,
    #[serde(default)]
    pub labels: Vec<PictureLabel>,
}

/// A text beside a place on a picture.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PictureLabel {
    /// Parts of the width and the height, from the upper left corner.
    pub at: [f64; 2],
    pub text: String,
}

impl Picture {
    pub fn new(caption: impl Into<String>, bytes: Vec<u8>) -> Picture {
        Picture {
            caption: caption.into(),
            description: String::new(),
            bytes,
            width: PictureWidth::Full,
            scale: None,
            labels: Vec::new(),
        }
    }

    pub fn half(mut self) -> Picture {
        self.width = PictureWidth::Half;
        self
    }

    pub fn with_scale(mut self, scale: ColourScale) -> Picture {
        self.scale = Some(scale);
        self
    }

    pub(crate) fn alt(&self) -> &str {
        if self.description.is_empty() {
            &self.caption
        } else {
            &self.description
        }
    }
}
