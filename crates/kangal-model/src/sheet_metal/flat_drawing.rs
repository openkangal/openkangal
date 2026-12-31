// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flat pattern as a 2D sheet for cutting (docs/design/general-options.md,
//! "Flat pattern as DXF"): the outline and its openings as lines, arcs and
//! circles at 1:1, the middle line of every bend, and what to bend there.

use super::{body_sheet, drilled, last_sheet, sheet_at};
use crate::build::Build;
use crate::doc::{Document, FeatureId, FeatureKind, SmGoodSide};
use crate::drawing::BendNote;
use crate::drawing_source::FlatSource;
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, LineType, Pen, Prim, Sheet, Stroke};
use kangal_kernel::profile::{Loop, LoopKind, Seg};
use kangal_kernel::sheet::{BendSide, FlatPattern};
use std::sync::Arc;

/// What the sheet shows besides the outline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlatDrawing {
    /// The middle line of every bend, by its direction: up a chain line
    /// (DXF layer `AXIS`), down a phantom line (`PHANTOM`).
    pub bends: bool,
    /// The angle, radius and direction beside every bend line.
    pub notes: bool,
    /// Stamps: the outline, the middle and what it is, thin (DXF layer
    /// `MARK`). The cuts they need are drawn whatever is chosen here.
    pub stamps: bool,
    /// What is engraved or marked, on the same layer.
    pub marks: bool,
    /// Seen from the other side: mirrored, up and down exchanged.
    pub turned: bool,
}

impl Default for FlatDrawing {
    fn default() -> Self {
        FlatDrawing {
            bends: true,
            notes: true,
            stamps: true,
            marks: true,
            turned: false,
        }
    }
}

/// The largest height of a note, mm; short bends get smaller ones.
const TEXT: f64 = 5.0;

fn pen(line: LineType) -> Pen {
    Pen {
        line,
        width: 0.18,
        ..Pen::default()
    }
}

/// The strokes of one loop: whole circles stay circles, arcs arcs.
pub(super) fn strokes(lp: &Loop, at: &dyn Fn(DVec2) -> DVec2, turned: bool, out: &mut Vec<Prim>) {
    if let LoopKind::Circle { center, radius } = lp.kind {
        out.push(Prim::Circle {
            center: at(center),
            radius,
        });
        return;
    }
    let n = lp.points.len();
    for (i, seg) in lp.segs.iter().enumerate() {
        let (a, b) = (lp.points[i], lp.points[(i + 1) % n]);
        out.push(match seg {
            Seg::Line => Prim::Line { a: at(a), b: at(b) },
            Seg::Arc {
                center,
                radius,
                ccw,
            } => {
                let c = at(*center);
                let angle = |p: DVec2| (at(p) - c).to_angle();
                // Drawn counter-clockwise; a mirrored arc runs the other way.
                let (from, to) = if *ccw != turned { (a, b) } else { (b, a) };
                let (start, mut end) = (angle(from), angle(to));
                if end <= start {
                    end += std::f64::consts::TAU;
                }
                Prim::Arc {
                    center: c,
                    radius: *radius,
                    start,
                    end,
                }
            }
            Seg::Spline { .. } => {
                let mut points = vec![a];
                points.extend(seg.samples(a, b));
                if points.last().is_none_or(|p| p.distance(b) > 1e-9) {
                    points.push(b);
                }
                points.dedup_by(|p, q| p.distance(*q) < 1e-9);
                Prim::Polyline {
                    points: points.into_iter().map(at).collect(),
                    closed: false,
                }
            }
        });
    }
}

/// The drawing of `flat`: 1:1 in mm, its lower left corner at the origin.
pub fn flat_drawing(flat: &FlatPattern, show: FlatDrawing) -> Sheet {
    let outline = flat.region.outer.outline();
    let turn = |p: DVec2| DVec2::new(if show.turned { -p.x } else { p.x }, p.y);
    let lo = outline
        .iter()
        .fold(DVec2::splat(f64::MAX), |m, p| m.min(turn(*p)));
    let hi = outline
        .iter()
        .fold(DVec2::splat(f64::MIN), |m, p| m.max(turn(*p)));
    let at = |p: DVec2| turn(p) - lo;
    let mut prims = Vec::new();
    for lp in std::iter::once(&flat.region.outer).chain(&flat.region.holes) {
        strokes(lp, &at, show.turned, &mut prims);
    }
    let mut out: Vec<Stroke> = prims
        .into_iter()
        .map(|prim| Stroke {
            prim,
            pen: Pen::default(),
        })
        .collect();
    out.extend(stamp_strokes(flat, show, &at));
    for (line, note) in folds(flat) {
        let [mut a, mut b] = line.map(at);
        // Read from below or from the right.
        if b.x < a.x - 1e-9 || ((b.x - a.x).abs() <= 1e-9 && b.y < a.y) {
            std::mem::swap(&mut a, &mut b);
        }
        let up = note.up != show.turned;
        if show.bends {
            out.push(Stroke {
                prim: Prim::Line { a, b },
                pen: pen(if up {
                    LineType::Chain
                } else {
                    LineType::Phantom
                }),
            });
        }
        if show.notes {
            let along = b - a;
            let height = TEXT.min(along.length() / 12.0);
            out.push(Stroke {
                prim: Prim::Text {
                    at: (a + b) / 2.0 + along.normalize_or_zero().perp() * (0.4 * height),
                    height,
                    angle: along.to_angle(),
                    anchor: Anchor::BottomCenter,
                    text: BendNote { up, ..note }.text(),
                },
                pen: pen(LineType::Continuous),
            });
        }
    }
    Sheet {
        size: hi - lo,
        strokes: out,
    }
}

/// What a line of a stamp or a mark is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Sign {
    /// Cut before the stamp is pressed.
    Cut,
    /// The outline of a stamp, its middle, its way and height.
    Stamp,
    /// Engraved or drawn.
    Mark,
}

/// The signs of stamps, the lines cut for them, and the marks, moved by `at`
/// that mirrors when `turned`.
pub(super) fn signs(
    flat: &FlatPattern,
    turned: bool,
    at: &dyn Fn(DVec2) -> DVec2,
) -> Vec<(Sign, Prim)> {
    let mut out = Vec::new();
    for (wall, iso) in flat.part.walls.iter().zip(&flat.walls) {
        let on = |p: DVec2| at(iso.apply(p));
        for stamp in &wall.stamps {
            for [a, b] in stamp.slits() {
                let (a, b) = (on(*a), on(*b));
                out.push((Sign::Cut, Prim::Line { a, b }));
            }
            let outline = stamp.outline();
            let mut prims = Vec::new();
            strokes(&outline, &on, turned, &mut prims);
            let size = outline.exact_area().abs().sqrt();
            let c = on(stamp.centre);
            for d in [DVec2::X, DVec2::Y] {
                prims.push(Prim::Line {
                    a: c - d * (0.05 * size),
                    b: c + d * (0.05 * size),
                });
            }
            let way = match stamp.up != turned {
                true => "UP",
                false => "DOWN",
            };
            let height = TEXT.min(0.12 * size);
            prims.push(Prim::Text {
                at: c + DVec2::new(0.0, 0.4 * height),
                height,
                angle: 0.0,
                anchor: Anchor::BottomCenter,
                text: format!("{way} {}", (stamp.height * 1e3).round() / 1e3),
            });
            out.extend(prims.into_iter().map(|p| (Sign::Stamp, p)));
        }
        for mark in &wall.marks {
            let mut prims = Vec::new();
            for l in &mark.lines {
                // Two points and one piece: an outline that is not closed.
                let line = Loop {
                    points: l.ends.to_vec(),
                    kind: LoopKind::Chain,
                    src: vec![0],
                    segs: vec![l.seg.clone()],
                };
                strokes(&line, &on, turned, &mut prims);
            }
            for r in &mark.areas {
                for l in std::iter::once(&r.outer).chain(&r.holes) {
                    strokes(l, &on, turned, &mut prims);
                }
            }
            for t in &mark.texts {
                let c = on(t.at);
                prims.push(Prim::Text {
                    at: c,
                    height: t.height,
                    angle: (on(t.at + t.along) - c).to_angle(),
                    anchor: Anchor::Center,
                    text: t.text.clone(),
                });
            }
            out.extend(prims.into_iter().map(|p| (Sign::Mark, p)));
        }
    }
    out
}

/// The strokes of [`signs`] that the drawing shows.
fn stamp_strokes(
    flat: &FlatPattern,
    show: FlatDrawing,
    at: &dyn Fn(DVec2) -> DVec2,
) -> Vec<Stroke> {
    let stroke = |(sign, prim)| {
        let (shown, pen) = match sign {
            Sign::Cut => (true, Pen::default()),
            Sign::Stamp => (show.stamps, pen(LineType::Mark)),
            Sign::Mark => (show.marks, pen(LineType::Mark)),
        };
        shown.then_some(Stroke { prim, pen })
    };
    let all = signs(flat, show.turned, at);
    all.into_iter().filter_map(stroke).collect()
}

/// Every line the flat sheet is bent along, seen from its upper side, and what
/// is bent there.
pub(super) fn folds(flat: &FlatPattern) -> Vec<([DVec2; 2], BendNote)> {
    let note = |up: bool, angle: f64, radius: f64| BendNote {
        up,
        angle: angle.to_degrees(),
        radius,
    };
    let bends = flat.fold_lines().into_iter().map(|(bend, line)| {
        let b = &flat.part.bends[bend];
        (line, note(b.side == BendSide::Positive, b.angle, b.radius))
    });
    let mut out: Vec<_> = bends.collect();
    if let Some(formed) = &flat.part.formed {
        let lines = formed.lines.iter();
        out.extend(lines.map(|l| (l.ends, note(l.turn > 0.0, l.turn.abs(), formed.radius))));
    }
    out
}

/// The sheets of the part laid flat, for the unfolded views of a drawing;
/// `None` when it has none, or none that can be laid flat. A sheet whose
/// walls overlap when flat is left out.
pub fn flat_source(doc: &Document, built: &Build) -> Option<FlatSource> {
    let mut out: Option<FlatSource> = None;
    for body in doc.bodies() {
        let flat = body_sheet(doc, built, body).and_then(|s| s.part.flat_pattern().ok());
        let Some(flat) = flat else {
            continue;
        };
        let bends = folds(&flat).into_iter();
        let bends = bends.map(|(line, note)| (line.map(|p| flat.plane.point(p, 0.0)), note));
        let bends: Vec<_> = bends.collect();
        let made = out.get_or_insert_with(|| FlatSource {
            solids: Arc::default(),
            plane: flat.plane.clone(),
            bends: Vec::new(),
        });
        made.bends.extend(bends);
        Arc::make_mut(&mut made.solids).push(flat.solid);
    }
    out
}

/// The good side of `body`'s sheet, as its Wall says.
pub fn good_side(doc: &Document, body: FeatureId) -> SmGoodSide {
    let own = |id: &FeatureId| match &doc.feature(*id)?.kind {
        FeatureKind::SmWall(w) => Some(w.good),
        _ => None,
    };
    doc.members(body).iter().find_map(own).unwrap_or_default()
}

/// Is a flat pattern to be drawn from the other side, so that the good side
/// lies up, or down? The pattern lies on the plane of the first wall, its
/// `EndCap` up.
pub fn turned_for(good: SmGoodSide, up: bool) -> bool {
    match good {
        SmGoodSide::None => false,
        SmGoodSide::Top => !up,
        SmGoodSide::Bottom => up,
    }
}

/// The bodies of the part that have a sheet the update made.
pub fn sheet_bodies(doc: &Document, built: &Build) -> Vec<FeatureId> {
    doc.bodies()
        .into_iter()
        .filter(|b| last_sheet(doc, built, *b).is_some_and(|l| sheet_at(doc, built, l).is_ok()))
        .collect()
}

/// The solid features after the last sheet feature of `body` that are not, or
/// not wholly, in its flat pattern. Openings square through a wall and
/// rounded or cut corners are.
pub fn not_in_flat(doc: &Document, built: &Build, body: FeatureId) -> Vec<FeatureId> {
    let sheet = last_sheet(doc, built, body).and_then(|l| sheet_at(doc, built, l).ok());
    sheet.map_or_else(Vec::new, |s| drilled::left_out(doc, built, body, s))
}
