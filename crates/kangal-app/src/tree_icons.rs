// SPDX-License-Identifier: AGPL-3.0-or-later
//! Icons of the specification tree: one small icon before each row's name.
//!
//! A kind that has a command shows that command's ribbon icon, drawn by the
//! same code at the tree size (`icons::paint`), so tree and ribbon agree. The
//! part, the body and the plane have no command and get their own drawings
//! here. An id nobody draws gets a neutral dot: never a gap, never a panic.
//! State marks (failed, warned, to update, deactivated) are drawn on the icon; not
//! applied and hidden dim it.

use crate::icons;
use eframe::egui::{vec2, Color32, Painter, Pos2, Rect, Shape, Stroke};
use kangal_core::doc::FeatureKind;

/// The id of the part node's icon.
pub const PART: &str = "tree_part";
/// Used for a kind that has no icon.
pub const FALLBACK: &str = "tree_unknown";

const FAILED: Color32 = Color32::from_rgb(235, 80, 70);
/// A warning: yellow, apart from the amber of "to update". The fill of
/// the tree mark; text takes [`warned_text`].
pub const WARNED: Color32 = Color32::from_rgb(230, 200, 40);

/// The colour of a warning's text (a tree row, Update Diagnosis, the Artisan
/// inspector): the mark's yellow on the dark theme, a dark ochre on the light
/// one, where that yellow reads at 1.6 : 1 on white. Both keep a contrast of
/// at least 4.5 : 1 with their theme's panels.
pub fn warned_text(dark_mode: bool) -> Color32 {
    if dark_mode {
        WARNED
    } else {
        Color32::from_rgb(130, 92, 0)
    }
}

/// The colour of a text that says something was done: green, light on the dark
/// theme and dark on the light one.
pub fn done_text(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgb(110, 190, 110)
    } else {
        Color32::from_rgb(24, 110, 40)
    }
}

/// The colour of a failure's text (tree rows, dialog errors, formulas):
/// a light red on the dark theme, a deep red on the light one (the light
/// red reads at 3.3 : 1 on white).
pub fn failed_text(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgb(240, 90, 90)
    } else {
        Color32::from_rgb(185, 28, 28)
    }
}
/// The colour of text that says all is well (requirements that hold): a
/// light green on the dark theme, a deep green on the light one.
pub fn good_text(dark_mode: bool) -> Color32 {
    if dark_mode {
        Color32::from_rgb(110, 205, 110)
    } else {
        Color32::from_rgb(20, 105, 40)
    }
}
const DEACTIVATED: Color32 = Color32::from_rgb(120, 126, 140);
const TO_UPDATE: Color32 = Color32::from_rgb(240, 170, 40);

/// How a row looks besides its kind.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// The feature did not build: a red mark on the icon.
    pub failed: bool,
    /// Built with a warning (`Session::tree_warning`): the result is kept;
    /// a yellow mark with an exclamation sign.
    pub warned: bool,
    /// Deactivated: a grey mark on the icon, the icon dimmed.
    pub deactivated: bool,
    /// After a mid-body In Work Object, not applied: the icon dimmed.
    pub not_applied: bool,
    /// Hidden (no-show): the icon dimmed.
    pub hidden: bool,
    /// Manual update: the feature is to be updated (a circular arrow on an
    /// amber mark).
    pub to_update: bool,
}

impl Marks {
    fn dimmed(self) -> bool {
        self.deactivated || self.not_applied || self.hidden
    }
}

/// The icon id of a feature kind: the one its module registered beside the
/// command that makes it (`registry::FeatureHooks::tree_icon`), mostly that
/// command's id, else a tree-only id; a kept measure shows the icon of its
/// mode; a kind nobody registered gets [`FALLBACK`].
pub fn icon_id(kind: &FeatureKind) -> &'static str {
    if let FeatureKind::Measure(m) = kind {
        return match m.mode {
            kangal_core::measure::MeasureMode::Item => "measure_item",
            kangal_core::measure::MeasureMode::Between => "measure_between",
        };
    }
    if let FeatureKind::SurfaceCheck(x) = kind {
        use kangal_core::surface_check::CheckKind;
        return match x.kind {
            CheckKind::Draft => "gsd_draft_analysis",
            CheckKind::Curvature => "gsd_curvature_analysis",
            CheckKind::Connect => "gsd_connect_checker",
            CheckKind::Distance => "gsd_distance_analysis",
            CheckKind::Light => "gsd_light_lines",
            CheckKind::Cuts => "gsd_section_combs",
            CheckKind::List => "gsd_skin_checklist",
            CheckKind::Heights => "gsd_height_lines",
        };
    }
    if let FeatureKind::Moved(m) = kind {
        use kangal_core::operations::Motion;
        return match m.motion {
            Motion::Translation(_) => "gsd_translate",
            Motion::Rotation(_) => "gsd_rotate",
            Motion::Symmetry(_) => "gsd_symmetry",
            Motion::Scaling(_) => "gsd_scaling",
        };
    }
    kangal_core::registry::registry()
        .feature(kind.tag())
        .map_or(FALLBACK, |h| h.tree_icon)
}

/// The icon of a part of an axis system in the tree: an axis or a plane
/// (its origin has the point's).
pub fn frame_icon(part: kangal_core::reference::FramePart) -> &'static str {
    match part {
        p if p.is_plane() => "tree_plane",
        p if p.is_axis() => "tree_axis",
        _ => "ref_point",
    }
}

/// The Parameters node of the tree.
pub const PARAMETERS: &str = "tree_parameters";
/// A user parameter in the tree.
pub const PARAMETER: &str = "tree_parameter";
/// The Relations node and a relation: the Formula command's f(x).
pub const RELATION: &str = "formula";

/// The drawings this file makes itself.
const OWN: &[&str] = &[
    PART,
    "tree_body",
    "tree_plane",
    "tree_axis",
    "tree_extract",
    PARAMETERS,
    PARAMETER,
];

/// Whether `id` is drawn as itself (not by the fallback dot).
#[cfg(test)]
fn has(id: &str) -> bool {
    OWN.contains(&id) || icons::has(id)
}

/// Paints the icon `id` into `rect` (the tree's icon square) in colour `fg`,
/// with the state `marks`. An id without an icon is drawn as a dot.
pub fn paint(painter: &Painter, rect: Rect, id: &str, fg: Color32, marks: Marks) {
    let dim = marks.dimmed();
    if !paint_tree_only(painter, rect, id, fg, dim) && !icons::paint(id, painter, rect, fg, !dim) {
        painter.circle_filled(
            rect.center(),
            rect.width() * 0.16,
            if dim {
                fg.gamma_multiply(crate::ink::faded(fg))
            } else {
                fg
            },
        );
    }
    // The mark sits in the lower right corner, over the drawing.
    let mark = if marks.failed {
        Some(FAILED)
    } else if marks.warned {
        Some(WARNED)
    } else if marks.to_update {
        Some(TO_UPDATE)
    } else if marks.deactivated {
        Some(DEACTIVATED)
    } else {
        None
    };
    if let Some(color) = mark {
        let c = rect.min + vec2(0.74, 0.74) * rect.width();
        let r = rect.width() * 0.27;
        painter.circle_filled(c, r + 0.8, Color32::from_rgb(24, 26, 32));
        painter.circle_filled(c, r, color);
        let stroke = Stroke::new((rect.width() / 14.0).max(1.0), Color32::WHITE);
        let k = r * 0.5;
        if marks.failed {
            painter.line_segment([c + vec2(-k, -k), c + vec2(k, k)], stroke);
            painter.line_segment([c + vec2(-k, k), c + vec2(k, -k)], stroke);
        } else if marks.warned {
            // An exclamation sign, dark on the yellow.
            let dark = Stroke::new(stroke.width, Color32::from_rgb(24, 26, 32));
            painter.line_segment([c + vec2(0.0, -r * 0.62), c + vec2(0.0, r * 0.12)], dark);
            painter.circle_filled(c + vec2(0.0, r * 0.5), stroke.width * 0.6, dark.color);
        } else if marks.to_update {
            // Three quarters of a circle and the head of its arrow.
            let a = r * 0.55;
            let arc: Vec<Pos2> = (0..=12)
                .map(|i| {
                    let t = std::f32::consts::FRAC_PI_2 * 3.0 * i as f32 / 12.0
                        - std::f32::consts::FRAC_PI_4;
                    c + vec2(t.cos(), t.sin()) * a
                })
                .collect();
            let end = *arc.last().unwrap_or(&c);
            painter.add(Shape::line(arc, stroke));
            let h = a * 0.7;
            painter.line_segment([end, end + vec2(h, 0.0)], stroke);
            painter.line_segment([end, end + vec2(0.0, h)], stroke);
        } else {
            painter.line_segment([c + vec2(-k, 0.0), c + vec2(k, 0.0)], stroke);
        }
    }
}

/// The drawings of the part, the body and the plane.
fn paint_tree_only(painter: &Painter, rect: Rect, id: &str, fg: Color32, dim: bool) -> bool {
    if !OWN.contains(&id) {
        return false;
    }
    let fade = crate::ink::faded(fg);
    let dimmed = |c: Color32| if dim { c.gamma_multiply(fade) } else { c };
    let (fg, accent) = (dimmed(fg), dimmed(icons::accent(!crate::ink::is_dark(fg))));
    let stroke = Stroke::new((rect.width() / 13.0).max(1.0), fg);
    let at = |(x, y): (f32, f32)| -> Pos2 { rect.min + vec2(x * rect.width(), y * rect.height()) };
    let closed = |pts: &[(f32, f32)], stroke: Stroke| {
        painter.add(Shape::closed_line(
            pts.iter().map(|&p| at(p)).collect(),
            stroke,
        ));
    };
    let fill = |pts: &[(f32, f32)], color: Color32| {
        painter.add(Shape::convex_polygon(
            pts.iter().map(|&p| at(p)).collect(),
            color,
            Stroke::NONE,
        ));
    };
    let line = |pts: &[(f32, f32)]| {
        painter.add(Shape::line(pts.iter().map(|&p| at(p)).collect(), stroke));
    };
    match id {
        "tree_plane" => {
            let quad = [(0.08, 0.72), (0.34, 0.28), (0.92, 0.28), (0.66, 0.72)];
            fill(&quad, accent.gamma_multiply(0.45));
            closed(&quad, stroke);
        }
        // An axis of an axis system: a line with an arrow head.
        "tree_axis" => {
            line(&[(0.12, 0.88), (0.84, 0.16)]);
            fill(&[(0.9, 0.1), (0.56, 0.22), (0.78, 0.44)], accent);
        }
        // An Extract (no command yet): a face lifted off a block, the copy in
        // the accent colour.
        "tree_extract" => {
            closed(
                &[(0.1, 0.56), (0.62, 0.56), (0.62, 0.92), (0.1, 0.92)],
                stroke,
            );
            line(&[(0.62, 0.56), (0.9, 0.4), (0.9, 0.76), (0.62, 0.92)]);
            let face = [(0.28, 0.08), (0.9, 0.08), (0.72, 0.36), (0.1, 0.36)];
            fill(&face, accent.gamma_multiply(0.35));
            closed(&face, Stroke::new(stroke.width, accent));
            line(&[(0.36, 0.56), (0.36, 0.44)]);
            fill(&[(0.36, 0.38), (0.28, 0.48), (0.44, 0.48)], accent);
        }
        // A user parameter: a tag (a named value) with its hole.
        PARAMETER => {
            let tag = [(0.1, 0.3), (0.62, 0.3), (0.9, 0.5), (0.62, 0.7), (0.1, 0.7)];
            fill(&tag, accent.gamma_multiply(0.45));
            closed(&tag, stroke);
            painter.circle_filled(at((0.62, 0.5)), rect.width() * 0.06, fg);
        }
        // The Parameters node: two tags, one behind the other.
        PARAMETERS => {
            let back = [
                (0.24, 0.14),
                (0.68, 0.14),
                (0.92, 0.32),
                (0.68, 0.5),
                (0.24, 0.5),
            ];
            closed(&back, stroke);
            let tag = [
                (0.06, 0.46),
                (0.52, 0.46),
                (0.78, 0.66),
                (0.52, 0.86),
                (0.06, 0.86),
            ];
            fill(&tag, accent.gamma_multiply(0.55));
            closed(&tag, stroke);
        }
        _ => {
            // A cube. The body's top face is filled; the part is the plain
            // wire cube.
            let top = [(0.5, 0.08), (0.88, 0.3), (0.5, 0.52), (0.12, 0.3)];
            if id == "tree_body" {
                fill(&top, accent.gamma_multiply(0.55));
            }
            closed(
                &[
                    (0.5, 0.08),
                    (0.88, 0.3),
                    (0.88, 0.72),
                    (0.5, 0.94),
                    (0.12, 0.72),
                    (0.12, 0.3),
                ],
                stroke,
            );
            line(&[(0.12, 0.3), (0.5, 0.52), (0.88, 0.3)]);
            line(&[(0.5, 0.52), (0.5, 0.94)]);
        }
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use eframe::egui::{self, pos2};
    use kangal_core::doc::FeatureKind;

    fn painter() -> Painter {
        let ctx = egui::Context::default();
        Painter::new(ctx, egui::LayerId::background(), Rect::EVERYTHING)
    }

    #[test]
    fn a_kind_without_an_icon_gets_the_dot_not_a_gap() {
        assert!(!has("no_such_icon"));
        assert!(!has(FALLBACK));
        let painter = painter();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(14.0, 14.0));
        // Never a panic, with any marks.
        paint(
            &painter,
            rect,
            "no_such_icon",
            Color32::WHITE,
            Marks::default(),
        );
        paint(
            &painter,
            rect,
            FALLBACK,
            Color32::WHITE,
            Marks {
                failed: true,
                hidden: true,
                ..Marks::default()
            },
        );
        paint(
            &painter,
            rect,
            FALLBACK,
            Color32::WHITE,
            Marks {
                warned: true,
                to_update: true,
                ..Marks::default()
            },
        );
    }

    #[test]
    fn every_kind_has_an_icon_that_is_drawn() {
        let painter = painter();
        let rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(14.0, 14.0));
        for id in [
            "tree_part",
            "tree_body",
            "tree_plane",
            "sketch",
            "pad",
            "pocket",
            "shaft",
            "groove",
            "edge_chamfer",
            "hole",
            "part_translation",
            "part_rotation",
            "part_symmetry",
            "edge_fillet",
            "boolean_add",
            "boolean_remove",
            "boolean_intersect",
            "boolean_assemble",
            "rect_pattern",
            "circ_pattern",
            "part_mirror",
            "insert_geometrical_set",
            "ref_point",
            "ref_line",
            "ref_plane",
            "axis_system",
            "part_scaling",
            "user_pattern",
            "tree_axis",
            "tree_extract",
        ] {
            assert!(has(id), "{id}");
            paint(&painter, rect, id, Color32::WHITE, Marks::default());
        }
        assert_eq!(icon_id(&FeatureKind::Body), "tree_body");
        // Every registered kind's icon is drawn as itself, not as the dot.
        for h in kangal_core::registry::registry().features() {
            assert!(has(h.tree_icon), "{}: {}", h.kind, h.tree_icon);
        }
    }

    /// WCAG contrast ratio of two opaque colours.
    fn contrast(a: Color32, b: Color32) -> f32 {
        let lum = |c: Color32| {
            let lin = |v: u8| {
                let v = v as f32 / 255.0;
                if v <= 0.03928 {
                    v / 12.92
                } else {
                    ((v + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * lin(c.r()) + 0.7152 * lin(c.g()) + 0.0722 * lin(c.b())
        };
        let (x, y) = (lum(a), lum(b));
        (x.max(y) + 0.05) / (x.min(y) + 0.05)
    }

    /// Warning and failure text reads on both themes' panels, lists and window
    /// backgrounds, at least 4.5 : 1 (WCAG AA for text). The mark's yellow on
    /// white, the old light-theme text, is far below.
    #[test]
    fn warning_and_failure_text_keep_their_contrast_on_both_themes() {
        for visuals in [egui::Visuals::light(), egui::Visuals::dark()] {
            let dark = visuals.dark_mode;
            for bg in [
                visuals.panel_fill,
                visuals.window_fill,
                visuals.extreme_bg_color,
                visuals.faint_bg_color,
            ] {
                // A translucent tint (the light theme's faint stripe) is
                // drawn over the panel, which is checked itself.
                if bg.a() < 255 {
                    continue;
                }
                for (what, c) in [
                    ("warning", warned_text(dark)),
                    ("failure", failed_text(dark)),
                    ("good", good_text(dark)),
                ] {
                    let k = contrast(c, bg);
                    assert!(k >= 4.5, "{what} on {bg:?} (dark {dark}): {k:.2}");
                }
            }
        }
        assert!(contrast(WARNED, Color32::WHITE) < 2.0, "the reason for AR6");
    }
}
