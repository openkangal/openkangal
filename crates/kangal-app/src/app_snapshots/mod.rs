// SPDX-License-Identifier: AGPL-3.0-or-later
//! Screenshot regression tests: the main states of the window are rendered and
//! compared with the reference images in `tests/snapshots/`.
//!
//! The app is created the way eframe creates it, so the 3D view renders through
//! the GPU path. Run with `cargo test -p kangal-app --features snapshots`. Rendering uses wgpu on
//! a CPU adapter (WARP on Windows), and the reference images are made on
//! Windows, so CI compares them on Windows only. After an intended visual
//! change, regenerate them with `UPDATE_SNAPSHOTS=1` and review the images
//! before committing.
//!
//! The comparison is our own (a few lines on top of the `image` crate) rather
//! than kittest's `snapshot` feature, which pulls in an MPL-2.0 dependency.

use super::tests::{choose_workbench, click_at, menu, on_xy, press, rectangle_sketch};
use super::*;
use crate::files::MemoryFiles;
use egui_kittest::Harness;
use image::{Rgba, RgbaImage};
use kangal_core::session::Session;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard};

mod artisan;
mod backgrounds;
mod bodies;
mod design_graph;
mod documents;
mod engineering;
mod part;
mod product_tree;
mod ribbon;
mod sketcher;
mod smooth;
mod solids;
mod standard_parts;
mod study_map;
mod theme;
mod tree;
mod workspace;
use bodies::{block_with_one_hole, pattern_sketch};
use part::{crossed_pads, rectangle_sketch_by_session};
use solids::plate_face;
use tree::{ref_point_at, tree_feature};

/// Largest per-channel difference that still counts as the same pixel.
const CHANNEL_TOLERANCE: u8 = 8;
/// How many pixels may differ by more than the tolerance.
const MAX_DIFFERENT_PIXELS: usize = 0;

/// The snapshot tests run one at a time: each owns the shared device's
/// scene renderer while it draws and compares (the device itself is shared
/// by every harness, `test_gpu`). Take the lock before the harness so it is
/// released after it.
fn gpu() -> MutexGuard<'static, ()> {
    static GPU: Mutex<()> = Mutex::new(());
    GPU.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn harness() -> Harness<'static, App> {
    harness_sized(egui::vec2(1280.0, 800.0))
}

fn harness_sized(size: egui::Vec2) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_step_dt(1.0 / 60.0)
        .with_theme(egui::Theme::Dark)
        .renderer(super::test_gpu::renderer())
        .build_eframe(|cc| App::with_context(cc, Box::new(MemoryFiles::default())));
    h.state_mut().session.told_of_notices();
    assert!(
        h.state().viewport.gpu_enabled(),
        "the snapshot harness must render through the GPU path"
    );
    h.run_steps(3);
    h
}

fn snapshot_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/snapshots")
}

/// Compares `current` with the reference image `name`, or replaces the
/// reference when `UPDATE_SNAPSHOTS` is set. On a mismatch it writes
/// `name.new.png` and `name.diff.png` next to the reference.
fn compare(current: &RgbaImage, name: &str) -> Result<(), String> {
    let dir = snapshot_dir();
    let reference = dir.join(format!("{name}.png"));
    let new = dir.join(format!("{name}.new.png"));
    let diff_path = dir.join(format!("{name}.diff.png"));
    let _ = std::fs::remove_file(&new);
    let _ = std::fs::remove_file(&diff_path);

    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        return current.save(&reference).map_err(|e| e.to_string());
    }
    let expected = match image::open(&reference) {
        Ok(img) => img.to_rgba8(),
        Err(e) => {
            current.save(&new).map_err(|e| e.to_string())?;
            return Err(format!(
                "no reference image {} ({e}); run with UPDATE_SNAPSHOTS=1",
                reference.display()
            ));
        }
    };
    if expected.dimensions() != current.dimensions() {
        current.save(&new).map_err(|e| e.to_string())?;
        return Err(format!(
            "{name}: size {:?} differs from reference {:?}",
            current.dimensions(),
            expected.dimensions()
        ));
    }
    let mut diff = RgbaImage::new(current.width(), current.height());
    let mut different = 0;
    for (x, y, a) in current.enumerate_pixels() {
        let b = expected.get_pixel(x, y);
        let off =
            a.0.iter()
                .zip(b.0)
                .any(|(p, q)| p.abs_diff(q) > CHANNEL_TOLERANCE);
        if off {
            different += 1;
            diff.put_pixel(x, y, Rgba([255, 0, 255, 255]));
        } else {
            let g = (a.0[0] as u16 + a.0[1] as u16 + a.0[2] as u16) / 6;
            diff.put_pixel(x, y, Rgba([g as u8, g as u8, g as u8, 255]));
        }
    }
    if different > MAX_DIFFERENT_PIXELS {
        current.save(&new).map_err(|e| e.to_string())?;
        diff.save(&diff_path).map_err(|e| e.to_string())?;
        return Err(format!(
            "{name}: {different} pixels differ from the reference (see {})",
            diff_path.display()
        ));
    }
    Ok(())
}

/// Lets view animations finish, moves the cursor away, renders and compares.
fn snap(h: &mut Harness<'static, App>, name: &str) {
    h.remove_cursor();
    h.run_steps(90);
    let image = h.render().expect("rendering with wgpu failed");
    if let Err(message) = compare(&image, name) {
        panic!("{message}");
    }
}

/// Realistic parts instead of a block.
#[path = "../app_complex_snapshots.rs"]
mod complex_parts;
