// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sketch being edited: its points, its constraint symbols, and picking
//! them. Symbols are drawn as small glyphs next to the geometry they
//! constrain, coloured by the last solve: green normally, purple when
//! redundant, red when conflicting, orange when selected.

use super::{curves, selected_ink, vertex_radius, Viewport};
use eframe::egui::{self, vec2, Align2, Color32, FontId, Pos2, Rect, Stroke};
use kangal_core::command::SelItem;
use kangal_core::kernel::geom::Plane;
use kangal_core::session::Session;
use kangal_core::sketch::{
    ConstraintId, ConstraintKind, ElementId, Geom, Measure, Part, PatternLayout, Ref, Sketch,
    SketchEntity,
};
use kangal_core::units::{NumberFormat, Quantity};
use kangal_core::DVec2;

/// The colours of the constraint symbols by the diagnosis, as the user has
/// them (Options > Sketcher).
#[derive(Clone, Copy)]
struct DiagnosisInk {
    defined: Color32,
    over: Color32,
    conflict: Color32,
}

impl DiagnosisInk {
    fn of(session: &Session) -> Self {
        use kangal_core::options::sketcher::{rgb, CONFLICT, DEFINED, OVER};
        let ink = |row| {
            let [r, g, b] = rgb(session.options(), row);
            Color32::from_rgb(r, g, b)
        };
        DiagnosisInk {
            defined: ink(&DEFINED),
            over: ink(&OVER),
            conflict: ink(&CONFLICT),
        }
    }
}

/// A deactivated constraint: kept, not solved, drawn dimmed.
pub(super) const DEACTIVATED: Color32 = Color32::from_rgb(120, 130, 125);
/// Elements that follow 3D geometry (projected, intersected): yellow.
pub(super) const PROJECTED: Color32 = Color32::from_rgb(240, 210, 40);
/// A projected element whose 3D element is lost (kept where it was).
pub(super) const BROKEN: Color32 = Color32::from_rgb(240, 140, 40);
/// A dimension being placed (follows the cursor).
const PREVIEW: Color32 = Color32::from_rgb(120, 230, 255);
/// Pick radius of a constraint symbol, in screen points.
const SYMBOL_RADIUS: f32 = 8.0;

/// What the cursor points at in the sketch being edited.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SketchPick {
    Constraint(ConstraintId),
    /// A point, or the sketch's origin or one of its axes.
    Point(Ref),
    Element(ElementId),
}

/// How a dimension is drawn: lines (extension and dimension lines), arrow
/// heads (tip and direction), and where its value goes.
#[derive(Clone, Debug, Default)]
struct DimensionLayout {
    lines: Vec<[Pos2; 2]>,
    arc: Vec<Pos2>,
    arrows: Vec<(Pos2, egui::Vec2)>,
    text: Pos2,
}

/// Distance from geometry to its dimension line, in screen points.
const DIMENSION_OFFSET: f32 = 26.0;
/// How far the arc of a dimension may stand off the round one, points.
const ARC_SAG: f64 = 0.25;

/// An offset narrower than this on screen puts its value beyond the copy on a
/// leader this long, in screen points.
const NARROW_GAP: f32 = 40.0;
const OFFSET_LEADER: f32 = 14.0;

/// The glyph drawn for a constraint.
#[derive(Clone, Debug, PartialEq)]
enum Glyph {
    Text(String),
    Parallel,
    Perpendicular,
    Tangent,
    Concentric,
    Coincident,
    Fix,
}

/// The 2D position of a point reference, if it is one.
fn point_of(sketch: &Sketch, r: &Ref) -> Option<DVec2> {
    sketch.point(r)
}

/// Where a reference sits, for placing a symbol: a point itself, the middle
/// of a line, the rim of a circle.
fn anchor_of(sketch: &Sketch, r: &Ref) -> Option<DVec2> {
    if let Some(p) = point_of(sketch, r) {
        return Some(p);
    }
    match r.geom {
        Geom::HAxis => Some(DVec2::new(20.0, 0.0)),
        Geom::VAxis => Some(DVec2::new(0.0, 20.0)),
        Geom::Element(id) => match &sketch.element(id)?.curve {
            SketchEntity::Line { a, b } => Some((*a + *b) / 2.0),
            SketchEntity::Circle { center, radius } => {
                Some(*center + DVec2::new(1.0, 1.0).normalize() * *radius)
            }
            SketchEntity::Arc { center, start, end } => {
                Some(kangal_kernel_arc_mid(*center, *start, *end))
            }
            SketchEntity::Point { p } => Some(*p),
            // An ellipse: the end of its minor semi-axis; an elliptic arc:
            // its middle.
            curve @ SketchEntity::Ellipse {
                center,
                major,
                minor,
                arc,
            } => match arc {
                None => Some(*center + major.perp().normalize_or_zero() * *minor),
                Some(_) => {
                    let samples = curve.polyline();
                    samples.get(samples.len() / 2).copied()
                }
            },
            // The curve's middle sample.
            curve @ SketchEntity::Spline { .. } => {
                let samples = curve.polyline();
                samples.get(samples.len() / 2).copied()
            }
        },
        Geom::Origin => Some(DVec2::ZERO),
    }
}

/// Step (screen points) a glyph moves when its place is taken, and how often
/// it may try.
const SHIFT_STEP: f32 = 13.0;
const SHIFT_TRIES: usize = 4;

/// The box a glyph covers on screen, for the overlap test.
fn glyph_size(glyph: &Glyph) -> egui::Vec2 {
    match glyph {
        Glyph::Text(t) => vec2(t.chars().count() as f32 * 6.4 + 3.0, 13.0),
        _ => vec2(12.0, 12.0),
    }
}

/// The first of `base`, `base + dir * STEP`, ... (at most `SHIFT_TRIES` steps)
/// where a glyph of `size` overlaps none of `taken`; `base` when none is free.
/// Deterministic: no search beyond the fixed steps.
fn free_spot(taken: &[Rect], base: Pos2, dir: egui::Vec2, size: egui::Vec2) -> Pos2 {
    let dir = if dir.length() > 1e-3 {
        dir.normalized()
    } else {
        vec2(1.0, -1.0).normalized()
    };
    (0..=SHIFT_TRIES)
        .map(|k| base + dir * SHIFT_STEP * k as f32)
        .find(|p| {
            let r = Rect::from_center_size(*p, size);
            !taken.iter().any(|t| t.intersects(r))
        })
        .unwrap_or(base)
}

/// Where a dimension's text sits relative to its drawing: its first line's
/// start (or the arc's), so "outward" points away from the measured thing.
fn layout_anchor(layout: &DimensionLayout) -> Pos2 {
    layout
        .arrows
        .first()
        .map(|(p, _)| *p)
        .or_else(|| layout.lines.first().map(|l| l[0]))
        .unwrap_or(layout.text)
}

/// The label of a dimension: its value in the display units of the one
/// number formatter (units.rs).
fn glyph(kind: &ConstraintKind, f: &NumberFormat) -> Glyph {
    use ConstraintKind::*;
    let num = |v: f64| f.number(Quantity::Length, v);
    match kind {
        Coincident { .. } => Glyph::Coincident,
        Horizontal { .. } => Glyph::Text("H".into()),
        Vertical { .. } => Glyph::Text("V".into()),
        Parallel { .. } => Glyph::Parallel,
        Perpendicular { .. } => Glyph::Perpendicular,
        Tangent { .. } => Glyph::Tangent,
        Concentric { .. } => Glyph::Concentric,
        Equal { .. } => Glyph::Text("=".into()),
        Midpoint { .. } => Glyph::Text("M".into()),
        Symmetric { .. } => Glyph::Text("S".into()),
        Equidistant { .. } => Glyph::Text("Eq".into()),
        Focus { .. } => Glyph::Text("F".into()),
        SameCurvature { .. } => Glyph::Text("G2".into()),
        Fix { .. } | FixTogether { .. } => Glyph::Fix,
        Distance { value, .. }
        | DirectedDistance { value, .. }
        | Length { value, .. }
        | ChainLength { value, .. }
        | Offset { value, .. } => Glyph::Text(num(*value)),
        Angle { value, .. } => Glyph::Text(f.angle_label(value.abs())),
        Radius { value, .. } => Glyph::Text(format!("R{}", num(*value))),
        Diameter { value, .. } => Glyph::Text(format!("D{}", num(*value))),
        SemiMajor { value, .. } | SemiMinor { value, .. } => Glyph::Text(num(*value)),
        Pattern {
            layout: PatternLayout::Rows { .. } | PatternLayout::Curve { .. },
            ..
        } => Glyph::Text("Pat".into()),
        ArcAngle { value, .. }
        | Pattern {
            layout: PatternLayout::Circle { value, .. },
            ..
        } => Glyph::Text(f.angle_label(value.abs())),
    }
}

/// A tolerance beside a dimension's value: ` ±0.1`, or both limits.
fn tolerance_text(
    kind: &ConstraintKind,
    t: &kangal_core::sketch::Tolerance,
    f: &NumberFormat,
) -> String {
    let angle = matches!(
        kind,
        ConstraintKind::Angle { .. } | ConstraintKind::ArcAngle { .. }
    );
    let text = |v: f64| {
        if angle {
            f.angle_label(v)
        } else {
            f.number(Quantity::Length, v)
        }
    };
    if t.upper == -t.lower {
        return format!(" ±{}", text(t.upper));
    }
    let sign = |v: f64| if v > 0.0 { "+" } else { "" };
    let limit = |v: f64| format!("{}{}", sign(v), text(v));
    format!(" {} / {}", limit(t.upper), limit(t.lower))
}

/// The centre and ends of a circular arc's curve.
fn arc_of(sketch: &Sketch, r: &Ref) -> Option<(DVec2, DVec2, DVec2)> {
    match sketch.element(r.element()?)?.curve {
        SketchEntity::Arc { center, start, end } if r.part == Part::Curve => {
            Some((center, start, end))
        }
        _ => None,
    }
}

/// The foot of the perpendicular from `p` onto the line `a b`.
fn foot(p: DVec2, a: DVec2, b: DVec2) -> DVec2 {
    let e = b - a;
    let t = if e.length_squared() > 0.0 {
        (p - a).dot(e) / e.length_squared()
    } else {
        0.0
    };
    a + e * t
}

/// The two points of a line or axis reference, in sketch coordinates.
fn line_of(sketch: &Sketch, r: &Ref) -> Option<(DVec2, DVec2)> {
    let whole = match r.geom {
        Geom::HAxis => Some((DVec2::ZERO, DVec2::X)),
        Geom::VAxis => Some((DVec2::ZERO, DVec2::Y)),
        Geom::Element(id) if matches!(r.part, Part::Curve | Part::FarSide) => {
            match sketch.element(id)?.curve {
                SketchEntity::Line { a, b } => Some((a, b)),
                _ => None,
            }
        }
        _ => None,
    };
    // Backwards for the sector beside an angle.
    whole.map(|l| kangal_core::constrain::angle_sector::along(r, l))
}

/// The circle of a circle or an arc (radius from the arc's start).
fn circle_of(sketch: &Sketch, r: &Ref) -> Option<(DVec2, f64)> {
    match sketch.element(r.element()?)?.curve {
        SketchEntity::Circle { center, radius } => Some((center, radius)),
        SketchEntity::Arc { center, start, .. } => Some((center, start.distance(center))),
        _ => None,
    }
}

fn kangal_kernel_arc_mid(center: DVec2, start: DVec2, end: DVec2) -> DVec2 {
    kangal_core::kernel::profile::arc_mid(center, start, end)
}

impl Viewport {
    /// A linear dimension between two screen points, drawn beside them: at
    /// the user's `label` when there is one, else `offset` away on the side
    /// away from `away` (the middle of the sketch).
    fn linear_dimension(
        p: Pos2,
        q: Pos2,
        offset: f32,
        away: Pos2,
        label: Option<Pos2>,
    ) -> DimensionLayout {
        let d = q - p;
        if d.length() < 1e-3 {
            return DimensionLayout {
                text: label.unwrap_or(p + vec2(12.0, -12.0)),
                ..Default::default()
            };
        }
        let mut n = d.normalized().rot90();
        let (offset, along) = match label {
            Some(l) => {
                if (l - p).dot(n) < 0.0 {
                    n = -n;
                }
                (
                    (l - p).dot(n).max(4.0) - 10.0,
                    (l - p).dot(d) / d.length_sq(),
                )
            }
            None => {
                if (p + d * 0.5 - away).dot(n) < 0.0 {
                    n = -n;
                }
                (offset, 0.5)
            }
        };
        let (pa, qa) = (p + n * offset, q + n * offset);
        DimensionLayout {
            lines: vec![
                [p + n * 3.0, p + n * (offset + 4.0)],
                [q + n * 3.0, q + n * (offset + 4.0)],
                [pa, qa],
            ],
            arc: Vec::new(),
            arrows: vec![(pa, -d.normalized()), (qa, d.normalized())],
            text: pa + d * along + n * 10.0,
        }
    }

    /// A dimension of the distance between two points measured along the sketch
    /// H or V direction: the dimension line runs along that direction, the
    /// extension lines along the other, from the points to the dimension line
    /// (beside the points on the side away from `away`, or through `label`).
    fn directed_dimension(
        (p, q): (Pos2, Pos2),
        (u, w): (egui::Vec2, egui::Vec2),
        away: Pos2,
        label: Option<Pos2>,
    ) -> DimensionLayout {
        let (a, b) = (p.to_vec2().dot(u), q.to_vec2().dot(u));
        let (cp, cq) = (p.to_vec2().dot(w), q.to_vec2().dot(w));
        let c0 = match label {
            Some(l) => l.to_vec2().dot(w),
            None => {
                let mid = (cp + cq) / 2.0;
                if mid >= away.to_vec2().dot(w) {
                    cp.max(cq) + DIMENSION_OFFSET
                } else {
                    cp.min(cq) - DIMENSION_OFFSET
                }
            }
        };
        let at = |x: f32, c: f32| Pos2::ZERO + u * x + w * c;
        let (pa, qa) = (at(a, c0), at(b, c0));
        let text_x = match label {
            Some(l) => l.to_vec2().dot(u),
            None => (a + b) / 2.0,
        };
        let side = if c0 >= (cp + cq) / 2.0 { 1.0 } else { -1.0 };
        let text = at(text_x, c0) + w * 10.0 * side;
        if (b - a).abs() < 1e-3 {
            return DimensionLayout {
                text,
                lines: vec![[p, pa], [q, qa]],
                ..Default::default()
            };
        }
        let dir = u * (b - a).signum();
        let ext = |x: f32, c: f32| [at(x, c) + w * 3.0 * (c0 - c).signum(), at(x, c0)];
        DimensionLayout {
            lines: vec![ext(a, cp), ext(b, cq), [pa, qa]],
            arc: Vec::new(),
            arrows: vec![(pa, -dir), (qa, dir)],
            text,
        }
    }

    /// How a dimension constraint is drawn, if it is one.
    fn dimension_layout(
        &self,
        sketch: &Sketch,
        plane: &Plane,
        center: Pos2,
        kind: &ConstraintKind,
        label: Option<DVec2>,
    ) -> Option<DimensionLayout> {
        use ConstraintKind::*;
        let screen = |p: DVec2| self.sketch_screen(plane, center, p);
        let label_at = label.map(screen);
        let label = label_at;
        // The middle of the sketch's points: dimensions go outside it.
        let points: Vec<DVec2> = sketch
            .elements
            .iter()
            .flat_map(|e| e.points().into_iter().map(|(_, p)| p))
            .collect();
        let middle = points.iter().copied().sum::<DVec2>() / points.len().max(1) as f64;
        let away = screen(middle);
        // An arc dimension: along an arc around the arc's centre, `grow`
        // times its radius (its length beside it, its angle inside it).
        let around = |(c, s, e): (DVec2, DVec2, DVec2), grow: f64, rays: bool| {
            let r = s.distance(c);
            let a0 = (s - c).to_angle();
            let sweep = kangal_core::constrain::sweep(c, s, e);
            let radius = label.map_or(r * grow, |l| {
                let to = l - screen(c);
                let scale = (screen(c + DVec2::X * r) - screen(c)).length().max(1e-3) as f64;
                (to.length() as f64 / scale * r).max(r * 0.2)
            });
            let at = |t: f64| screen(c + DVec2::new(t.cos(), t.sin()) * radius);
            let on_screen = at(a0).distance(screen(c));
            let n = curves::arc_pieces(f64::from(on_screen), sweep, ARC_SAG).max(24);
            let arc: Vec<Pos2> = (0..=n)
                .map(|k| at(a0 + sweep * k as f64 / n as f64))
                .collect();
            let (first, last) = (arc[0], *arc.last().expect("arc"));
            let dir = |p: Pos2, q: Pos2| (q - p).normalized();
            let mid = at(a0 + sweep / 2.0);
            let out = (mid - screen(c)).normalized();
            DimensionLayout {
                lines: if rays {
                    vec![[screen(c), screen(s)], [screen(c), screen(e)]]
                } else {
                    Vec::new()
                },
                arrows: vec![(first, dir(arc[1], first)), (last, dir(arc[n - 1], last))],
                arc,
                text: label_at.unwrap_or(mid + out * 12.0),
            }
        };
        Some(match kind {
            Length { line, .. } if arc_of(sketch, line).is_some() => {
                around(arc_of(sketch, line)?, 1.25, false)
            }
            ArcAngle { arc, .. } => around(arc_of(sketch, arc)?, 0.5, true),
            // The value on a leader from the middle of the chain.
            ChainLength { elements, .. } => {
                let (at, _) = kangal_core::constrain::chain_middle(sketch, elements)?;
                let at = screen(at);
                let out = (at - away).normalized();
                let text = label.unwrap_or(at + out * DIMENSION_OFFSET);
                DimensionLayout {
                    lines: vec![[at, text]],
                    text,
                    ..Default::default()
                }
            }
            Length { line, .. } => {
                let (a, b) = line_of(sketch, line)?;
                Self::linear_dimension(screen(a), screen(b), DIMENSION_OFFSET, away, label)
            }
            DirectedDistance { a, b, dir, .. } => {
                let (p, q) = (point_of(sketch, a)?, point_of(sketch, b)?);
                let basis = |d: DVec2| (screen(p + d) - screen(p)).normalized();
                let (h, v) = (basis(DVec2::X), basis(DVec2::Y));
                let axes = match dir {
                    Measure::Horizontal => (h, v),
                    Measure::Vertical => (v, h),
                };
                Self::directed_dimension((screen(p), screen(q)), axes, away, label)
            }
            Distance { a, b, .. } => {
                if let Some((p, q)) = kangal_core::constrain::side_ends(sketch, kind) {
                    Self::linear_dimension(screen(p), screen(q), 0.0, away, label)
                } else if let (Some(p), Some(q)) = (point_of(sketch, a), point_of(sketch, b)) {
                    Self::linear_dimension(screen(p), screen(q), DIMENSION_OFFSET, away, label)
                } else {
                    // Point to line: along the perpendicular.
                    let (p, (s, e), placed) = match (point_of(sketch, a), point_of(sketch, b)) {
                        (Some(p), None) => (p, line_of(sketch, b)?, None),
                        (None, Some(p)) => (p, line_of(sketch, a)?, None),
                        _ => {
                            // Line to line: across from the middle of a drawn
                            // line (an axis has no middle; its start is the
                            // sketch origin, far from the lines), and through
                            // the user's label when there is one.
                            let (la, lb) = (line_of(sketch, a)?, line_of(sketch, b)?);
                            let (from, to) = if b.element().is_some() {
                                (lb, la)
                            } else {
                                (la, lb)
                            };
                            ((from.0 + from.1) / 2.0, to, label)
                        }
                    };
                    let f = foot(p, s, e);
                    Self::linear_dimension(screen(p), screen(f), 0.0, away, placed)
                }
            }
            // Along the semi-axis, from the centre to its end.
            SemiMajor { .. } | SemiMinor { .. } => {
                let (c, end) = sketch.semi_axis(kind)?;
                Self::linear_dimension(screen(c), screen(end), 0.0, away, label)
            }
            Radius { circle, .. } | Diameter { circle, .. } => {
                let (c, r) = circle_of(sketch, circle)?;
                let toward = label_at.map(|l| l - screen(c)).filter(|v| v.length() > 1.0);
                let (sc, rim) = match toward {
                    // Towards the user's label, at the circle's screen radius.
                    Some(v) => {
                        let sc = screen(c);
                        let radius = (screen(c + DVec2::X * r) - sc).length();
                        (sc, sc + v.normalized() * radius)
                    }
                    // At the rim point symbols use (an arc's middle).
                    None => {
                        let rim = anchor_of(sketch, circle)
                            .unwrap_or(c + DVec2::new(1.0, 1.0).normalize() * r);
                        (screen(c), screen(rim))
                    }
                };
                let dir = (rim - sc).normalized();
                let text = label_at.unwrap_or(rim + dir * 16.0);
                if matches!(kind, Radius { .. }) {
                    DimensionLayout {
                        lines: vec![[sc, rim]],
                        arc: Vec::new(),
                        arrows: vec![(rim, dir)],
                        text,
                    }
                } else {
                    let other = sc - (rim - sc);
                    DimensionLayout {
                        lines: vec![[other, rim]],
                        arc: Vec::new(),
                        arrows: vec![(rim, dir), (other, -dir)],
                        text,
                    }
                }
            }
            Angle { a, b, .. } => {
                let ((a1, a2), (b1, b2)) = (line_of(sketch, a)?, line_of(sketch, b)?);
                let (u, v) = (a2 - a1, b2 - b1);
                // Where the lines meet (or between them when parallel).
                let denom = u.perp_dot(v);
                let apex = if denom.abs() > 1e-12 {
                    a1 + u * ((b1 - a1).perp_dot(v) / denom)
                } else {
                    (a1 + b1) / 2.0
                };
                let sa = screen(apex);
                let su = (screen(apex + u.normalize()) - sa).normalized();
                let start = su.y.atan2(su.x);
                // Screen y points down: a counter-clockwise sketch angle turns
                // clockwise on screen when the sketch is seen from its normal.
                let sv = (screen(apex + v.normalize()) - sa).normalized();
                let mut sweep = sv.y.atan2(sv.x) - start;
                while sweep > std::f32::consts::PI {
                    sweep -= std::f32::consts::TAU;
                }
                while sweep < -std::f32::consts::PI {
                    sweep += std::f32::consts::TAU;
                }
                let radius = label_at.map_or(36.0, |l| (l - sa).length().max(12.0));
                let n = curves::arc_pieces(f64::from(radius), f64::from(sweep), ARC_SAG).max(20);
                let arc: Vec<Pos2> = (0..=n)
                    .map(|k| {
                        let t = start + sweep * k as f32 / n as f32;
                        sa + vec2(t.cos(), t.sin()) * radius
                    })
                    .collect();
                let mid = start + sweep / 2.0;
                let end = start + sweep;
                let tangent = vec2(-end.sin(), end.cos()) * sweep.signum();
                DimensionLayout {
                    lines: Vec::new(),
                    arrows: vec![(*arc.last().expect("arc"), tangent)],
                    arc,
                    text: label_at.unwrap_or(sa + vec2(mid.cos(), mid.sin()) * (radius + 14.0)),
                }
            }
            Offset { links, .. } => {
                // Across the gap between the first copy and its source: from
                // the middle of the source to the copy, square to them.
                let link = links.first()?;
                let (p, q) = if let Some((s, e)) = line_of(sketch, &link.source) {
                    let (a, b) = line_of(sketch, &link.copy)?;
                    let mid = (s + e) / 2.0;
                    (mid, foot(mid, a, b))
                } else {
                    let (c, _) = circle_of(sketch, &link.source)?;
                    let (_, r) = circle_of(sketch, &link.copy)?;
                    let rim = anchor_of(sketch, &link.source)?;
                    let dir = (rim - c).try_normalize()?;
                    (rim, c + dir * r)
                };
                let (sp, sq) = (screen(p), screen(q));
                let gap = sq - sp;
                if label.is_some() || gap.length() >= NARROW_GAP || gap.length() < 1e-3 {
                    return Some(Self::linear_dimension(sp, sq, 0.0, away, label));
                }
                // A narrow wall: the value would sit on both lines. It goes
                // beyond the copy on a leader, where it can be clicked.
                let dir = gap.normalized();
                let end = sq + dir * OFFSET_LEADER;
                DimensionLayout {
                    lines: vec![[sp, end]],
                    arc: Vec::new(),
                    arrows: vec![(sp, -dir), (sq, dir)],
                    text: end + dir * 10.0,
                }
            }
            _ => return None,
        })
    }

    pub(super) fn sketch_screen(&self, plane: &Plane, center: Pos2, p: DVec2) -> Pos2 {
        self.cam.project(center, plane.point(p, 0.0)).0
    }

    /// Every constraint symbol of the sketch being edited: id, screen position
    /// and glyph. Symbols sharing an anchor are spread apart.
    fn symbols(&self, session: &Session, center: Pos2) -> Vec<(ConstraintId, Pos2, Glyph)> {
        // One rule: what is not drawn is not picked (Options > Sketcher hides
        // the symbols and the dimension values).
        if !session.options().show_constraints {
            return Vec::new();
        }
        let Some(id) = session.cx.active_sketch else {
            return Vec::new();
        };
        let (Some(sketch), Some(plane)) = (session.cx.doc.sketch(id), session.cx.sketch_plane(id))
        else {
            return Vec::new();
        };
        let mut placed: Vec<(Pos2, usize)> = Vec::new();
        let mut out = Vec::new();
        // Places taken: the element end points first, then every glyph put
        // down so far. A new glyph that would overlap one is moved outward
        // in fixed steps (see `free_spot`).
        let mut taken: Vec<Rect> = sketch
            .elements
            .iter()
            .flat_map(|e| e.points())
            .map(|(_, p)| {
                Rect::from_center_size(self.sketch_screen(&plane, center, p), vec2(9.0, 9.0))
            })
            .collect();
        let format = session.number_format();
        let placing = session.placing_dimension();
        for c in &sketch.constraints {
            if !shown(session, &c.kind) {
                continue;
            }
            let refs = c.kind.refs();
            let mut glyph = glyph(&c.kind, &format);
            // A dimension driven by a formula says so (parameters.md §4).
            let target = kangal_core::params::ParamRef::feature(
                id,
                kangal_core::params::fields::dimension_path(c.id),
            );
            if let Glyph::Text(text) = &mut glyph {
                if session
                    .cx
                    .doc
                    .state
                    .parameters
                    .relation_of(&target)
                    .is_some()
                {
                    text.push_str(" f(x)");
                }
                if let Some(t) = &c.tolerance {
                    text.push_str(&tolerance_text(&c.kind, t, &format));
                }
                // A reference (driven) dimension is shown in brackets.
                if c.is_reference() {
                    *text = format!("({text})");
                }
            }
            // The dimension being placed follows the cursor (its preview).
            if Some(c.id) == placing {
                continue;
            }
            // Dimensions put their value on their dimension line; one the
            // user placed (a label position) stays where it is relative to
            // its geometry.
            let label = c.label_point(sketch);
            if let Some(layout) = self.dimension_layout(sketch, &plane, center, &c.kind, label) {
                let size = glyph_size(&glyph);
                let at = if label.is_some() {
                    layout.text
                } else {
                    let out_dir = layout.text - layout_anchor(&layout);
                    free_spot(&taken, layout.text, out_dir, size)
                };
                taken.push(Rect::from_center_size(at, size));
                out.push((c.id, at, glyph));
                continue;
            }
            // Coincidences sit on their point; others beside their first curve.
            let anchor = match (&c.kind, refs.first()) {
                (ConstraintKind::Coincident { a, b }, _) => {
                    point_of(sketch, a).or_else(|| point_of(sketch, b))
                }
                (ConstraintKind::Distance { a, b, .. }, _)
                | (ConstraintKind::DirectedDistance { a, b, .. }, _) => {
                    match (anchor_of(sketch, a), anchor_of(sketch, b)) {
                        (Some(p), Some(q)) => Some((p + q) / 2.0),
                        _ => None,
                    }
                }
                (_, Some(r)) => anchor_of(sketch, r),
                _ => None,
            };
            let Some(anchor) = anchor else { continue };
            let at = self.sketch_screen(&plane, center, anchor);
            let offset = if glyph == Glyph::Coincident {
                // Just off the point, so both stay clickable.
                vec2(9.0, 9.0)
            } else {
                // Beside the geometry, stacked when several share a place.
                let n = match placed.iter_mut().find(|(p, _)| p.distance(at) < 4.0) {
                    Some((_, n)) => {
                        *n += 1;
                        *n
                    }
                    None => {
                        placed.push((at, 0));
                        0
                    }
                };
                vec2(10.0 + 16.0 * n as f32, -12.0)
            };
            let size = glyph_size(&glyph);
            // A coincidence stays on its point; the others make room.
            let spot = if glyph == Glyph::Coincident {
                at + offset
            } else {
                free_spot(&taken, at + offset, offset, size)
            };
            taken.push(Rect::from_center_size(spot, size));
            out.push((c.id, spot, glyph));
        }
        out
    }

    /// Where the symbol of a constraint is drawn (for tests that click it).
    #[cfg(test)]
    pub fn symbol_position(&self, session: &Session, id: ConstraintId) -> Option<Pos2> {
        let center = self.rect.center();
        self.symbols(session, center)
            .into_iter()
            .find(|(c, _, _)| *c == id)
            .map(|(_, at, _)| at)
    }

    /// The constraint symbol, point or curve of the sketch being edited under
    /// the cursor, in that order of preference.
    pub(super) fn pick_sketch(
        &self,
        session: &Session,
        center: Pos2,
        pos: Pos2,
    ) -> Option<SketchPick> {
        // Coincidence symbols sit next to their point; the point wins over
        // them, other symbols win over points.
        let symbols = self.symbols(session, center);
        let symbol_at = |coincident: bool| {
            symbols
                .iter()
                .filter(|(_, at, g)| {
                    (*g == Glyph::Coincident) == coincident && at.distance(pos) <= SYMBOL_RADIUS
                })
                .min_by(|a, b| a.1.distance(pos).total_cmp(&b.1.distance(pos)))
                .map(|(id, _, _)| SketchPick::Constraint(*id))
        };
        if let Some(pick) = symbol_at(false) {
            return Some(pick);
        }
        let id = session.cx.active_sketch?;
        let sketch = session.cx.doc.sketch(id)?;
        let plane = session.cx.sketch_plane(id)?;
        let point = sketch
            .elements
            .iter()
            .flat_map(|e| e.points())
            .chain([(Ref::ORIGIN, DVec2::ZERO)])
            .map(|(r, p)| (r, self.sketch_screen(&plane, center, p).distance(pos)))
            .filter(|(_, d)| *d <= vertex_radius(session))
            .min_by(|a, b| a.1.total_cmp(&b.1));
        if let Some((r, _)) = point {
            return Some(SketchPick::Point(r));
        }
        if let Some(pick) = symbol_at(true) {
            return Some(pick);
        }
        if let Some(id) = self.pick_element(session, center, pos) {
            return Some(SketchPick::Element(id));
        }
        // Last, the sketch's axes (they run across the whole view).
        let o = self.sketch_screen(&plane, center, DVec2::ZERO);
        [(Ref::H_AXIS, DVec2::X), (Ref::V_AXIS, DVec2::Y)]
            .into_iter()
            .map(|(r, dir)| {
                let along = (self.sketch_screen(&plane, center, dir * 100.0) - o).normalized();
                let off = pos - o;
                (r, (off - along * off.dot(along)).length())
            })
            .filter(|(_, d)| *d <= super::pick_radius(session))
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| SketchPick::Point(r))
    }

    /// Points of the sketch being edited and its constraint symbols, on top of
    /// the scene.
    pub(super) fn paint_sketch_overlay(
        &self,
        painter: &egui::Painter,
        session: &Session,
        center: Pos2,
    ) {
        let Some(id) = session.cx.active_sketch else {
            return;
        };
        let (Some(sketch), Some(plane)) = (session.cx.doc.sketch(id), session.cx.sketch_plane(id))
        else {
            return;
        };
        self.paint_spline_frames(painter, session, center, (id, sketch, &plane));
        let selected = |item: SelItem| session.cx.lit().any(|i| *i == item);
        for e in &sketch.elements {
            for (r, p) in e.points() {
                let at = self.sketch_screen(&plane, center, p);
                let picked = selected(SelItem::Point { sketch: id, at: r })
                    || selected(SelItem::Element {
                        sketch: id,
                        id: e.id,
                    });
                let color = if picked {
                    selected_ink(session)
                } else {
                    super::palette(session).point
                };
                if matches!(e.curve, SketchEntity::Point { .. }) {
                    // A point element is drawn as a small cross.
                    let d = 3.5;
                    let stroke = egui::Stroke::new(1.5, color);
                    painter.line_segment([at + egui::vec2(-d, -d), at + egui::vec2(d, d)], stroke);
                    painter.line_segment([at + egui::vec2(-d, d), at + egui::vec2(d, -d)], stroke);
                }
                painter.circle_filled(at, if picked { 3.5 } else { 2.2 }, color);
            }
        }
        // The origin and axes, when selected or held by a dialog box.
        for (r, dir) in [
            (Ref::H_AXIS, Some(DVec2::X)),
            (Ref::V_AXIS, Some(DVec2::Y)),
            (Ref::ORIGIN, None),
        ] {
            if !selected(SelItem::Point { sketch: id, at: r }) {
                continue;
            }
            match dir {
                Some(d) => {
                    if let Some(seg) = self.cam.segment(
                        center,
                        plane.point(-d * 1.0e5, 0.0),
                        plane.point(d * 1.0e5, 0.0),
                    ) {
                        painter.line_segment(seg, Stroke::new(2.0, selected_ink(session)));
                    }
                }
                None => {
                    painter.circle_filled(
                        self.sketch_screen(&plane, center, DVec2::ZERO),
                        3.5,
                        selected_ink(session),
                    );
                }
            }
        }
        let ink = DiagnosisInk::of(session);
        let solved = session.sketch_solved.as_ref();
        let colour_of = |cid: ConstraintId| {
            if selected(SelItem::Constraint {
                sketch: id,
                id: cid,
            }) {
                selected_ink(session)
            } else if solved.is_some_and(|s| s.conflicting.contains(&cid)) {
                ink.conflict
            } else if solved.is_some_and(|s| s.redundant.contains(&cid)) {
                ink.over
            } else if sketch.constraint(cid).is_some_and(|c| c.deactivated) {
                DEACTIVATED
            } else {
                ink.defined
            }
        };
        // Options > Sketcher: the constraint symbols and dimensions can be
        // hidden (the constraints stay, and the status colours of the
        // elements).
        if !session.options().show_constraints {
            return;
        }
        // Dimension lines first, their values on top with the other symbols.
        let placing = session.placing_dimension();
        let drawn =
            |c: &&kangal_core::sketch::Constraint| Some(c.id) != placing && shown(session, &c.kind);
        for c in sketch.constraints.iter().filter(drawn) {
            let label = c.label_point(sketch);
            if let Some(layout) = self.dimension_layout(sketch, &plane, center, &c.kind, label) {
                paint_dimension_lines(painter, &layout, colour_of(c.id).gamma_multiply(0.85));
            }
        }
        // The dimension the Constraint command is about to place (one
        // element) or is placing (two elements, made at the second pick)
        // follows the cursor; a click puts it there.
        if let Some((kind, at)) = session.dimension_preview() {
            if let Some(layout) = self.dimension_layout(sketch, &plane, center, &kind, Some(at)) {
                paint_dimension_lines(painter, &layout, PREVIEW);
                paint_glyph(
                    painter,
                    layout.text,
                    &glyph(&kind, &session.number_format()),
                    PREVIEW,
                );
            }
        }
        for (cid, at, glyph) in self.symbols(session, center) {
            let color = if selected(SelItem::Constraint {
                sketch: id,
                id: cid,
            }) {
                selected_ink(session)
            } else if solved.is_some_and(|s| s.conflicting.contains(&cid)) {
                ink.conflict
            } else if solved.is_some_and(|s| s.redundant.contains(&cid)) {
                ink.over
            } else if sketch.constraint(cid).is_some_and(|c| c.deactivated) {
                DEACTIVATED
            } else {
                ink.defined
            };
            paint_glyph(painter, at, &glyph, color);
        }
    }
}

/// Do the palette's toggles show constraints of this kind? What is not
/// drawn is not picked either.
fn shown(session: &Session, kind: &ConstraintKind) -> bool {
    let grid = &session.cx.grid;
    if kind.value().is_some() {
        grid.show_dimensional
    } else {
        grid.show_geometric
    }
}

/// Draws the lines, arc and arrow heads of a dimension.
fn paint_dimension_lines(painter: &egui::Painter, layout: &DimensionLayout, color: Color32) {
    let stroke = Stroke::new(1.0, color);
    for line in &layout.lines {
        painter.line_segment(*line, stroke);
    }
    if layout.arc.len() > 1 {
        painter.add(egui::Shape::line(layout.arc.clone(), stroke));
    }
    for (tip, dir) in &layout.arrows {
        for side in [0.45f32, -0.45] {
            let (s, c) = side.sin_cos();
            let back = -*dir * 7.0;
            let wing = vec2(back.x * c - back.y * s, back.x * s + back.y * c);
            painter.line_segment([*tip, *tip + wing], stroke);
        }
    }
}

/// Draws the symbols of the constraints SmartPick would add where the cursor
/// is (`Session::hints`), in a row beside the cursor at `at`, in the colour of
/// a point being snapped to.
pub(super) fn paint_hints(painter: &egui::Painter, session: &Session, at: Pos2, color: Color32) {
    use kangal_core::command::Hint;
    for (i, hint) in session.hints().iter().enumerate() {
        let glyph = match hint {
            Hint::Horizontal => Glyph::Text("H".into()),
            Hint::Vertical => Glyph::Text("V".into()),
            Hint::Parallel => Glyph::Parallel,
            Hint::Perpendicular => Glyph::Perpendicular,
            Hint::Tangent => Glyph::Tangent,
        };
        paint_glyph(
            painter,
            at + vec2(16.0 + 16.0 * i as f32, -16.0),
            &glyph,
            color,
        );
    }
}

/// Draws a constraint glyph centred on `at`.
fn paint_glyph(painter: &egui::Painter, at: Pos2, glyph: &Glyph, color: Color32) {
    let s = Stroke::new(1.4, color);
    let r = 5.0;
    match glyph {
        Glyph::Text(t) => {
            painter.text(
                at,
                Align2::CENTER_CENTER,
                t,
                FontId::proportional(11.0),
                color,
            );
        }
        Glyph::Parallel => {
            for dx in [-2.5, 2.5] {
                painter.line_segment([at + vec2(dx - 2.0, r), at + vec2(dx + 2.0, -r)], s);
            }
        }
        Glyph::Perpendicular => {
            painter.line_segment([at + vec2(-r, r), at + vec2(r, r)], s);
            painter.line_segment([at + vec2(0.0, r), at + vec2(0.0, -r)], s);
        }
        Glyph::Tangent => {
            painter.circle_stroke(at + vec2(0.0, -1.5), 3.5, s);
            painter.line_segment([at + vec2(-r, 2.0 + 0.5), at + vec2(r, 2.0 + 0.5)], s);
        }
        Glyph::Concentric => {
            painter.circle_stroke(at, 2.0, s);
            painter.circle_stroke(at, r, s);
        }
        Glyph::Coincident => {
            painter.circle_stroke(at, 4.0, s);
        }
        Glyph::Fix => {
            painter.line_segment([at + vec2(0.0, -r), at + vec2(0.0, r - 1.0)], s);
            painter.line_segment([at + vec2(-r, r - 1.0), at + vec2(r, r - 1.0)], s);
            for k in 0..3 {
                let x = -r + 1.0 + k as f32 * 4.0;
                painter.line_segment([at + vec2(x, r - 1.0), at + vec2(x - 2.0, r + 2.0)], s);
            }
        }
    }
}

/// The contextual menu of a drawing tool that waits for a point: which point
/// near the cursor the next click takes, however far it is.
pub(super) fn snap_menu(resp: &egui::Response, session: &mut Session) {
    use kangal_core::command::AimKind;
    use kangal_core::session::forced_snap::SnapKind;
    let lang = session.lang;
    resp.context_menu(|ui| {
        // A segment on its way: how it stands to what is under the cursor.
        if session.can_aim() {
            for (key, kind) in AimKind::MENU {
                if ui.button(kangal_core::i18n::tr(lang, key)).clicked() {
                    session.aim_snap(kind);
                    ui.close();
                }
            }
            ui.separator();
        }
        for (key, kind) in SnapKind::MENU {
            if ui.button(kangal_core::i18n::tr(lang, key)).clicked() {
                session.force_snap(kind);
                ui.close();
            }
        }
    });
}
