// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface texture symbols (ISO 1302, with ISO 21920-1 indications): the
//! basic symbol, material removal required or not allowed, all around, and
//! the positions of the written requirements.
//!
//! Proportions follow ISO 1302 for a text height h: the short leg rises
//! H1 = 1.4 h, the long leg H2 = 3 h (more when two requirement lines are
//! written), both legs at 60° to the surface.

use super::{circle, line, perp, polyline, unit, Style};
use glam::DVec2;
use kangal_exchange::export::sheet2d::text_width;
use kangal_kernel::draw2d::{Anchor, Stroke};

/// Whether removing material is required, not allowed, or left open.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Process {
    /// The basic symbol: any process.
    #[default]
    Any,
    /// A bar closes the short leg: material shall be removed (machined).
    Removal,
    /// A circle in the vee: material shall not be removed.
    NoRemoval,
}

/// The texts around the symbol, in ISO 1302 positions.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Requirements {
    /// a: the (first) surface texture requirement, e.g. "Ra 1.6".
    pub a: String,
    /// b: a second requirement, written under a.
    pub b: String,
    /// c: the manufacturing method, e.g. "ground", above the bar.
    pub c: String,
    /// d: the lay, e.g. "=", "X", "M", "C", "R", "P", right of the vee.
    pub d: String,
    /// e: the machining allowance in millimetres, left of the vee.
    pub e: String,
}

impl Requirements {
    pub fn ra(value: &str) -> Requirements {
        Requirements {
            a: format!("Ra {value}"),
            ..Requirements::default()
        }
    }
}

/// The symbol standing on the surface at `at`, its legs on the side `up`
/// points to (the surface's outward normal), with `process` and the texts.
/// `all_around` adds the circle for "all surfaces around the outline".
pub fn surface_texture(
    at: DVec2,
    up: DVec2,
    process: Process,
    req: &Requirements,
    all_around: bool,
    style: &Style,
) -> Vec<Stroke> {
    let h = style.text_height;
    let pen = style.thin;
    let n = unit(up);
    // The surface direction, so that local x runs along the surface with
    // local y away from it.
    let t = -perp(n);
    let p = |x: f64, y: f64| at + t * x + n * y;
    let cot = 1.0 / 60f64.to_radians().tan();
    let h1 = 1.4 * h;
    let lines = if req.b.is_empty() { 1.0 } else { 2.0 };
    let h2 = if lines > 1.0 {
        3.0 * h + 1.5 * h
    } else {
        3.0 * h
    };
    let short = p(-h1 * cot, h1);
    let long = p(h2 * cot, h2);
    let mut out = vec![polyline(vec![short, at, long], false, pen)];
    match process {
        Process::Any => {}
        Process::Removal => out.push(line(short, p(h1 * cot, h1), pen)),
        Process::NoRemoval => {
            // The circle inscribed in the triangle of the legs and the bar.
            let side = 2.0 * h1 * cot;
            let r = side * 3f64.sqrt() / 6.0;
            out.push(circle(p(0.0, h1 - r), r, pen));
        }
    }
    let writes = |s: &str| !s.is_empty();
    let has_bar = writes(&req.a) || writes(&req.b) || writes(&req.c) || all_around;
    if has_bar {
        let width = [&req.a, &req.b, &req.c]
            .iter()
            .map(|s| text_width(s, h))
            .fold(0.0, f64::max)
            + 2.0 * style.text_gap;
        let bar_end = p(h2 * cot + width.max(h), h2);
        out.push(line(long, bar_end, pen));
        if all_around {
            out.push(circle(long, 0.35 * h, pen));
        }
        let angle = t.y.atan2(t.x);
        let x0 = h2 * cot + style.text_gap;
        let text =
            |x: f64, y: f64, s: &str| super::text(p(x, y), h, angle, Anchor::BottomLeft, s, pen);
        if writes(&req.c) {
            out.push(text(x0, h2 + style.text_gap, &req.c));
        }
        if writes(&req.a) {
            out.push(text(x0 + 0.3 * h, h2 - style.text_gap - h, &req.a));
        }
        if writes(&req.b) {
            out.push(text(x0 + 0.3 * h, h2 - style.text_gap - 2.5 * h, &req.b));
        }
    }
    let angle = t.y.atan2(t.x);
    if writes(&req.d) {
        out.push(super::text(
            p(h1 * cot + style.text_gap, 0.0),
            h,
            angle,
            Anchor::BottomLeft,
            &req.d,
            pen,
        ));
    }
    if writes(&req.e) {
        let w = text_width(&req.e, h);
        out.push(super::text(
            p(-h1 * cot - style.text_gap - w, h1 - h),
            h,
            angle,
            Anchor::BottomLeft,
            &req.e,
            pen,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_kernel::draw2d::Prim;

    #[test]
    fn basic_symbol_has_two_legs_at_sixty_degrees() {
        let s = Style::default();
        let out = surface_texture(
            DVec2::ZERO,
            DVec2::Y,
            Process::Any,
            &Requirements::default(),
            false,
            &s,
        );
        assert_eq!(out.len(), 1);
        let Prim::Polyline { points, .. } = &out[0].prim else {
            panic!()
        };
        assert_eq!(points[1], DVec2::ZERO);
        let left = points[0];
        let right = points[2];
        assert!((left.y - 1.4 * 3.5).abs() < 1e-9 && left.x < 0.0);
        assert!((right.y - 3.0 * 3.5).abs() < 1e-9 && right.x > 0.0);
        assert!((left.y.atan2(-left.x).to_degrees() - 60.0).abs() < 1e-9);
    }

    #[test]
    fn removal_bar_and_no_removal_circle() {
        let s = Style::default();
        let r = surface_texture(
            DVec2::ZERO,
            DVec2::Y,
            Process::Removal,
            &Requirements::default(),
            false,
            &s,
        );
        assert!(matches!(r[1].prim, Prim::Line { .. }));
        let n = surface_texture(
            DVec2::ZERO,
            DVec2::Y,
            Process::NoRemoval,
            &Requirements::default(),
            false,
            &s,
        );
        assert!(matches!(n[1].prim, Prim::Circle { .. }));
    }

    #[test]
    fn requirement_texts_and_bar() {
        let s = Style::default();
        let req = Requirements {
            c: "ground".into(),
            d: "=".into(),
            ..Requirements::ra("1.6")
        };
        let out = surface_texture(DVec2::ZERO, DVec2::Y, Process::Removal, &req, true, &s);
        let texts: Vec<&str> = out
            .iter()
            .filter_map(|s| match &s.prim {
                Prim::Text { text, .. } => Some(text.as_str()),
                _ => None,
            })
            .collect();
        assert_eq!(texts, ["ground", "Ra 1.6", "="]);
        // The bar and the all-around circle.
        assert!(
            out.iter()
                .filter(|s| matches!(s.prim, Prim::Circle { .. }))
                .count()
                == 1
        );
    }

    #[test]
    fn symbol_turns_with_the_surface() {
        let s = Style::default();
        let out = surface_texture(
            DVec2::ZERO,
            DVec2::X,
            Process::Any,
            &Requirements::default(),
            false,
            &s,
        );
        let Prim::Polyline { points, .. } = &out[0].prim else {
            panic!()
        };
        assert!(points[0].x > 0.0 && points[2].x > 0.0);
    }
}
