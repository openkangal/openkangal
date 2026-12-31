// SPDX-License-Identifier: AGPL-3.0-or-later
//! The surface texture rows of the Generative Texture dialog: the faces,
//! mapping and image rows of Surface Texture and Image Texture, and the
//! reading of an image typed or loaded into it
//! (docs/design/surface-texture.md).

use super::{
    GenTextureCommand, GtTool, BOX_DIRECTION, BOX_FACES, DIRECTION, FACES, IMAGE_LOAD, MAPPING,
    MAPPINGS,
};
use crate::body::{Detail, Failure};
use crate::command::{Field, FieldValue};
use crate::implicit::TextureMap;
use crate::surface_texture::IMAGE_ROW;

impl GenTextureCommand {
    /// The faces, mapping and image rows of a surface texture.
    pub(super) fn texture_rows(&self) -> Vec<Field> {
        if !self.tool.textures() {
            return Vec::new();
        }
        let mut rows = vec![
            self.box_row(FACES, BOX_FACES),
            Field {
                key: MAPPING,
                value: FieldValue::Choice {
                    options: MAPPINGS,
                    selected: TextureMap::ALL
                        .iter()
                        .position(|m| *m == self.data.surface.map)
                        .unwrap_or(0),
                },
            },
        ];
        if self.data.surface.map != TextureMap::FaceUv {
            rows.push(self.box_row(DIRECTION, BOX_DIRECTION));
        }
        if self.tool == GtTool::ImageTexture {
            rows.push(Field {
                key: IMAGE_ROW,
                value: FieldValue::Edit,
            });
            rows.push(Field {
                key: IMAGE_LOAD,
                value: FieldValue::Button { enabled: true },
            });
        }
        rows.extend(self.stand_rows());
        rows
    }

    /// Reads an image typed or loaded into the Image row: `name|base64`
    /// or a `data:image/png;base64,` URL; checked by decoding it.
    pub(super) fn set_image(&mut self, text: &str) -> Result<(), Failure> {
        let (name, data) = match text.split_once('|') {
            Some((n, d)) => (n.trim(), d.trim()),
            None => ("image.png", text.trim()),
        };
        let data = data.strip_prefix("data:image/png;base64,").unwrap_or(data);
        let bytes = crate::surface_texture::base64_decode(data).ok_or_else(|| Failure {
            key: "err_gt_image",
            detail: Some(Detail::raw("not base64 text")),
        })?;
        crate::surface_texture::decode_png(&bytes).map_err(|e| Failure {
            key: "err_gt_image",
            detail: Some(Detail::raw(e)),
        })?;
        let file = name.rsplit(['/', '\\']).next().unwrap_or(name);
        self.data.surface.image = Some(crate::implicit::StoredImage::new(file, &bytes));
        Ok(())
    }
}
