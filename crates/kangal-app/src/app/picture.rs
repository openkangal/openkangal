// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture of the 3D view to keep or to print (docs/design/
//! view-display.md, "Pictures"): the bars and the tree are left out for a
//! frame, the frame is taken and handed to the files as a PNG or a page.

use super::*;
use std::sync::mpsc::{channel, Receiver};

/// Frames drawn without the bars before the picture is taken: the first one
/// still has the old sizes.
const SETTLE: u8 = 2;

/// What becomes of a picture.
#[derive(Clone, Copy, PartialEq)]
enum For {
    Keeping,
    Printing,
    /// It goes into the problem report being written (site/).
    Report,
}

pub(super) struct PictureJob {
    name: String,
    becomes: For,
    frames: u8,
    taken: Option<Receiver<egui::ColorImage>>,
}

impl App {
    /// Takes a picture of the view under the file name `name`, to print or
    /// to keep.
    pub(super) fn take_picture(&mut self, name: String, print: bool) {
        let becomes = if print { For::Printing } else { For::Keeping };
        self.begin_picture(name, becomes);
    }

    /// Takes one for the problem report being written.
    pub(super) fn take_report_picture(&mut self) {
        self.begin_picture(String::new(), For::Report);
    }

    /// Draws the model as the view shows it in a picture of its own.
    pub(super) fn draw_picture(&mut self, name: &str, size: [u32; 2], clear: bool) {
        match self.drawn_picture(size, clear) {
            Some(png) => self.files.export(name, "png", png),
            None => self.session.file_failed(),
        }
    }

    // A browser cannot wait for the device.
    #[cfg(target_arch = "wasm32")]
    fn drawn_picture(&self, _size: [u32; 2], _clear: bool) -> Option<Vec<u8>> {
        None
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn drawn_picture(&self, size: [u32; 2], clear: bool) -> Option<Vec<u8>> {
        let frame = self.viewport.last_frame()?;
        let ground = (!clear).then(|| self.viewport.ground(&self.session));
        let pixels = crate::gpu::picture(self.render_state.as_ref()?, &frame, size, ground)?;
        crate::remote::encode_clear_png(&pixels, size).ok()
    }

    fn begin_picture(&mut self, name: String, becomes: For) {
        self.picture = Some(PictureJob {
            name,
            becomes,
            frames: 0,
            taken: None,
        });
    }

    /// Goes on with the picture asked for; at the end of every frame.
    pub(super) fn follow_picture(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.picture.take() else {
            return;
        };
        ctx.request_repaint();
        let Some(taken) = &job.taken else {
            self.viewport.end_animation();
            job.frames += 1;
            if job.frames > SETTLE {
                let (send, receive) = channel();
                ctx.request_screenshot(move |image| {
                    let _ = send.send((*image).clone());
                });
                job.taken = Some(receive);
            }
            self.picture = Some(job);
            return;
        };
        let Ok(image) = taken.try_recv() else {
            self.picture = Some(job);
            return;
        };
        let part = image.region(&self.viewport.rect(), Some(ctx.pixels_per_point()));
        if job.becomes == For::Printing {
            let mut rgb = Vec::with_capacity(part.pixels.len() * 3);
            for p in &part.pixels {
                rgb.extend_from_slice(&[p.r(), p.g(), p.b()]);
            }
            match kangal_core::export::picture_pdf::write(&rgb, part.size) {
                Some(pdf) => self.print_url = self.files.print(&job.name, pdf),
                None => self.session.file_failed(),
            }
        } else {
            match crate::remote::encode_png(&part) {
                Ok(png) if job.becomes == For::Report => {
                    if let Some(draft) = self.session.problem_report_mut() {
                        draft.set_picture(png);
                    }
                }
                Ok(png) => self.files.export(&job.name, "png", png),
                Err(_) => {
                    // Without its tick it is not asked for again.
                    if let Some(draft) = self.session.problem_report_mut() {
                        draft.with_picture = false;
                    }
                    self.session.file_failed();
                }
            }
        }
    }
}
