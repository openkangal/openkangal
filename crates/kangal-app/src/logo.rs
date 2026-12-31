// SPDX-License-Identifier: AGPL-3.0-or-later
//! The logo inside the application (`assets/logo/`, README there): the lockup
//! (the dog above the name) in the About window and in the empty workspace,
//! and the icon of the window. All are pictures; `assets/logo/make.py` makes
//! them.

use eframe::egui::{self, Color32, Rect, TextureHandle, Vec2};

const LOCKUP: &[u8] = include_bytes!("../../../assets/logo/openkangal-lockup.png");
const LOCKUP_DARK: &[u8] = include_bytes!("../../../assets/logo/openkangal-lockup-dark.png");
#[cfg(not(target_arch = "wasm32"))]
const ICON: &[u8] = include_bytes!("../../../assets/logo/png/openkangal-icon-256.png");

/// Width and height of the pictures of the lockup, pixels.
const LOCKUP_SIZE: (f32, f32) = (900.0, 826.0);
/// Width over height of the lockup.
pub const LOCKUP_ASPECT: f32 = LOCKUP_SIZE.0 / LOCKUP_SIZE.1;

/// Draws the lockup into `rect`; `dark` is for a dark background.
pub fn draw_lockup(painter: &egui::Painter, rect: Rect, dark: bool) {
    let wanted = rect.height() * painter.ctx().pixels_per_point();
    let by = (LOCKUP_SIZE.1 / wanted.max(1.0)).floor().clamp(1.0, 16.0) as usize;
    if let Some(texture) = lockup_texture(painter.ctx(), dark, by) {
        let whole = Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0));
        painter.image(texture.id(), rect, whole, Color32::WHITE);
    }
}

/// Allocates room for the lockup `height` points high and draws it.
pub fn lockup(ui: &mut egui::Ui, height: f32) -> egui::Response {
    let size = Vec2::new(height * LOCKUP_ASPECT, height);
    let (rect, response) = ui.allocate_exact_size(size, egui::Sense::hover());
    if ui.is_rect_visible(rect) {
        draw_lockup(ui.painter(), rect, ui.visuals().dark_mode);
    }
    response
}

/// The lockup made `by` times smaller, loaded once and kept with the window's
/// own state.
fn lockup_texture(ctx: &egui::Context, dark: bool, by: usize) -> Option<TextureHandle> {
    let id = egui::Id::unique(("logo_lockup", dark, by));
    if let Some(kept) = ctx.data(|d| d.get_temp::<TextureHandle>(id)) {
        return Some(kept);
    }
    let picture = decode(if dark { LOCKUP_DARK } else { LOCKUP })?;
    let image = smaller(&picture, by);
    let texture = ctx.load_texture("logo_lockup", image, egui::TextureOptions::LINEAR);
    ctx.data_mut(|d| d.insert_temp(id, texture.clone()));
    Some(texture)
}

/// `picture` made `by` times smaller, each pixel the mean of those it stands
/// for: the screen's own filter would drop most of them.
fn smaller(picture: &egui::IconData, by: usize) -> egui::ColorImage {
    let (width, height) = (picture.width as usize, picture.height as usize);
    let image = egui::ColorImage::from_rgba_unmultiplied([width, height], &picture.rgba);
    if by <= 1 {
        return image;
    }
    let size = [(width / by).max(1), (height / by).max(1)];
    let mut pixels = Vec::with_capacity(size[0] * size[1]);
    for y in 0..size[1] {
        for x in 0..size[0] {
            let mut sum = [0usize; 4];
            let mut count = 0;
            for row in (y * by)..((y + 1) * by).min(height) {
                for column in (x * by)..((x + 1) * by).min(width) {
                    let pixel = image.pixels[row * width + column].to_array();
                    sum.iter_mut()
                        .zip(pixel)
                        .for_each(|(s, p)| *s += usize::from(p));
                    count += 1;
                }
            }
            let [r, g, b, a] = sum.map(|s| (s / count.max(1)) as u8);
            pixels.push(Color32::from_rgba_premultiplied(r, g, b, a));
        }
    }
    egui::ColorImage::new(size, pixels)
}

/// The window icon.
#[cfg(not(target_arch = "wasm32"))]
pub fn window_icon() -> egui::IconData {
    decode(ICON).unwrap_or_default()
}

/// Decodes a PNG (RGBA, 8 bits).
fn decode(bytes: &[u8]) -> Option<egui::IconData> {
    let mut reader = png::Decoder::new(std::io::Cursor::new(bytes))
        .read_info()
        .ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buffer.truncate(info.buffer_size());
    Some(egui::IconData {
        rgba: buffer,
        width: info.width,
        height: info.height,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_rendered_icon_decodes_as_square_rgba() {
        for size in [16u32, 32, 48, 64, 128, 256, 512] {
            let path = format!(
                "{}/../../assets/logo/png/openkangal-icon-{size}.png",
                env!("CARGO_MANIFEST_DIR")
            );
            let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
            let icon = decode(&bytes).unwrap_or_else(|| panic!("{path} is not 8-bit RGBA"));
            assert_eq!((icon.width, icon.height), (size, size), "{path}");
            assert_eq!(icon.rgba.len(), (size * size * 4) as usize, "{path}");
        }
    }

    #[test]
    fn the_window_icon_is_the_256_one() {
        let icon = window_icon();
        assert_eq!((icon.width, icon.height), (256, 256));
        // The tile's corner is transparent, its middle is not.
        assert_eq!(icon.rgba[3], 0);
        let middle = (128 * 256 + 128) * 4;
        assert!(icon.rgba[middle + 3] > 0);
    }

    #[test]
    fn the_ico_and_the_resource_hold_the_same_icons() {
        let dir = format!("{}/../../assets/logo", env!("CARGO_MANIFEST_DIR"));
        let ico = std::fs::read(format!("{dir}/openkangal.ico")).expect("openkangal.ico");
        // ICONDIR: reserved 0, type 1 (icon), 6 entries from 16 to 256.
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        assert_eq!(u16::from_le_bytes([ico[4], ico[5]]), 6);
        let res = std::fs::read(format!("{dir}/openkangal.res")).expect("openkangal.res");
        // A .res file starts with the empty resource entry (data size 0,
        // header size 32).
        assert_eq!(&res[..8], &[0, 0, 0, 0, 32, 0, 0, 0]);
    }

    #[test]
    fn both_lockups_have_the_size_they_are_drawn_with() {
        for bytes in [LOCKUP, LOCKUP_DARK] {
            let picture = decode(bytes).expect("8-bit RGBA");
            let size = (picture.width as f32, picture.height as f32);
            assert_eq!(size, LOCKUP_SIZE);
            let small = smaller(&picture, 6);
            assert_eq!(small.size, [150, 137]);
            assert_eq!(small.pixels[0].a(), 0, "the corner is transparent");
            assert!(small.pixels.iter().any(|p| p.a() == 255));
        }
    }
}
