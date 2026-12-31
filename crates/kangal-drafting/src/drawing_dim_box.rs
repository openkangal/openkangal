// SPDX-License-Identifier: AGPL-3.0-or-later
//! The room what is drawn takes on the sheet, texts by their own box
//! (docs/design/drawing-views.md): what the names of views and the rows of
//! generated dimensions keep clear of.

use crate::drawing_view_room::{around, Rect};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_box;
use kangal_kernel::draw2d::{prim_points, Prim, Stroke};
use std::f64::consts::TAU;

/// The box around points.
fn over(points: impl IntoIterator<Item = DVec2>) -> Option<Rect> {
    let mut points = points.into_iter();
    let first = points.next()?;
    Some(points.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p))))
}

/// The box of one stroke: an arc as far as it goes, not its whole circle; a
/// text by its width and height.
pub fn stroke_box(prim: &Prim) -> Option<Rect> {
    match prim {
        Prim::Text {
            at,
            height,
            angle,
            anchor,
            text,
        } => over(text_box(*at, *height, *angle, *anchor, text)),
        Prim::Circle { center, radius } => Some((
            *center - DVec2::splat(*radius),
            *center + DVec2::splat(*radius),
        )),
        Prim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            // Its ends, and where it is farthest out.
            let span = (end - start).rem_euclid(TAU);
            let quarters = (0..4).map(|k| f64::from(k) * TAU / 4.0);
            let far = quarters.filter(|q| (q - start).rem_euclid(TAU) <= span);
            let angles = [*start, *end].into_iter().chain(far);
            over(angles.map(|t| *center + DVec2::from_angle(t) * *radius))
        }
        other => over(prim_points(other)),
    }
}

/// The box around `prims`.
pub fn prims_box<'a>(prims: impl IntoIterator<Item = &'a Prim>) -> Option<Rect> {
    let boxes: Vec<Rect> = prims.into_iter().filter_map(stroke_box).collect();
    around(&boxes)
}

/// The box around `strokes`.
pub fn strokes_box(strokes: &[Stroke]) -> Option<Rect> {
    prims_box(strokes.iter().map(|s| &s.prim))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A quarter of a neck counts by itself: its circle reaches above the
    /// part, and what stands beside the view would keep clear of air.
    #[test]
    fn an_arc_counts_as_far_as_it_goes() {
        let arc = |start: f64, end: f64| Prim::Arc {
            center: DVec2::new(24.0, 6.0),
            radius: 4.0,
            start: start.to_radians(),
            end: end.to_radians(),
        };
        let near = |arc: Prim, lo: (f64, f64), hi: (f64, f64)| {
            let r = stroke_box(&arc).unwrap();
            assert!(r.0.distance(lo.into()) < 1e-9, "{r:?}");
            assert!(r.1.distance(hi.into()) < 1e-9, "{r:?}");
        };
        near(arc(180.0, 270.0), (20.0, 2.0), (24.0, 6.0));
        // Over the top, and through the angle 0.
        near(arc(0.0, 180.0), (20.0, 6.0), (28.0, 10.0));
        near(arc(270.0, 90.0), (24.0, 2.0), (28.0, 10.0));
    }
}
