// SPDX-License-Identifier: AGPL-3.0-or-later
//! A note as strokes in its plane: the symbols of the drawings, so that a
//! part and its drawing look alike.

use super::{outlines, sight, Direction, NoteKind, Shown};
use crate::drafting_symbols::annotation::{leader, leader_text};
use crate::drafting_symbols::arrow::ArrowKind;
use crate::drafting_symbols::gdt::{self, ControlFrame};
use crate::drafting_symbols::roughness::{surface_texture, Process, Requirements};
use crate::drafting_symbols::{Style, TextBlock};
use glam::{DVec2, DVec3};
use kangal_kernel::draw2d::Stroke;
use kangal_notes::{Characteristic, DatumRef, Material};

/// The strokes of `shown` with letters `height` tall. The origin is its
/// anchor in the plane; `x` and `y` are the reading direction and the up
/// ([`super::sight::readable`]).
pub fn strokes(shown: &Shown, height: f64, (x, y): (DVec3, DVec3)) -> Vec<Stroke> {
    let usual = Style::default();
    let style = usual.shrunk(height / usual.text_height);
    let plane = &shown.plane;
    let [u, v] = shown.note.offset;
    let off = plane.x() * u + plane.y() * v;
    let flat = |d: DVec3| DVec2::new(d.dot(x), d.dot(y));
    let at = flat(off);
    let foot = DVec2::ZERO;
    match &shown.note.kind {
        NoteKind::Frame {
            characteristic,
            diameter_zone,
            value,
            modifier,
            datums,
        } => {
            let frame = ControlFrame {
                characteristic: Characteristic::of_name(characteristic)
                    .unwrap_or(Characteristic::Position),
                diameter_zone: *diameter_zone,
                ball_zone: false,
                value: value.clone(),
                modifier: modifier.as_deref().and_then(Material::of_letter),
                marks: Vec::new(),
                datums: datums.iter().map(|d| DatumRef::read(d)).collect(),
            };
            gdt::control_frame_with_leader(&frame, at, foot, &style)
        }
        NoteKind::Datum { letter } => gdt::datum_feature(foot, at, letter, true, &style),
        NoteKind::Roughness { value } => {
            let asked = Requirements::ra(&value.to_string());
            let mut out = leader(&[foot, at], ArrowKind::Filled, &style);
            out.extend(surface_texture(
                at,
                DVec2::Y,
                Process::Removal,
                &asked,
                false,
                &style,
            ));
            out
        }
        NoteKind::Size { .. } | NoteKind::Text { .. } => {
            let mut out = Vec::new();
            let mut from = foot;
            if let Some(Direction::Along(d)) = shown.measured.map(|m| m.direction) {
                // The line it measures, arrows at both ends, when it lies in
                // the plane.
                let span = flat(d * shown.measured.map_or(0.0, |m| m.value));
                if d.dot(plane.normal()).abs() < 1e-6 && span.length() > 1e-9 {
                    out.extend(leader(&[foot, span], ArrowKind::Filled, &style));
                    out.extend(leader(&[span, foot], ArrowKind::Filled, &style));
                    from = span / 2.0;
                }
            }
            let mut lines = shown.said.lines().rev();
            let last = TextBlock::single(lines.next().unwrap_or_default(), style.text_height);
            let end = match from == foot {
                true => ArrowKind::Filled,
                false => ArrowKind::None,
            };
            out.extend(leader_text(&[from, at], &last, end, &style));
            for (i, line) in lines.enumerate() {
                let block = TextBlock::single(line, style.text_height);
                let up = (i + 1) as f64 * style.line_spacing * style.text_height;
                let half = block.width() / 2.0 + style.text_gap;
                let side = if at.x >= from.x { half } else { -half };
                let foot = at + DVec2::new(side, up + style.text_offset);
                out.extend(block.place_bottom_center(foot, 0.0, style.thin));
            }
            out
        }
    }
}

/// The height of letters that keep their size on the screen, points.
const ON_SCREEN: f64 = 14.0;

/// Where one looks from.
#[derive(Clone, Copy, Debug)]
pub struct Eye {
    /// Towards the eye.
    pub to: DVec3,
    /// To the right of the picture.
    pub right: DVec3,
    /// How much of the part one point of the screen shows, mm.
    pub point: f64,
}

/// `shown` as chains of points in space, and whether the area inside is
/// filled. It lies in its plane, moved to the point it is about.
pub fn lines(shown: &Shown, eye: Eye) -> Vec<(Vec<DVec3>, bool)> {
    let height = shown.note.height.unwrap_or(ON_SCREEN * eye.point);
    if !(height.is_finite() && height > 0.0) {
        return Vec::new();
    }
    let (x, y) = sight::readable(&shown.plane, eye.to, eye.right);
    let all = outlines(&strokes(shown, height, (x, y)));
    let place = |p: DVec2| shown.anchor + x * p.x + y * p.y;
    let of = |o: super::Outline| (o.points.into_iter().map(place).collect(), o.filled);
    all.into_iter().map(of).collect()
}
