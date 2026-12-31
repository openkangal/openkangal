// SPDX-License-Identifier: AGPL-3.0-or-later
//! Profile: a chain of lines and arcs in one command (Profile).
//!
//! Every click adds a segment from the end of the chain: a line, a tangent
//! arc, or a three point arc (the segment row of the tool's settings window,
//! also the commands `profile_line`, `profile_tangent_arc`, `profile_arc_3pt`,
//! switches between them while the command runs). Each joint gets a
//! coincidence. Every joint where an arc meets the segment before or after it
//! smoothly gets a tangency: a tangent arc always; a line or three
//! point arc after an arc when it leaves in the arc's direction; and the
//! closing joint, when the last segment arrives in the direction the first one
//! leaves. A clicked line end within the snapping distance of the arc's
//! tangent is moved onto it (SmartPick, as for horizontal and vertical); typed
//! coordinates are taken as they are and made tangent only when they are
//! (within `TYPED_TOL`). So a later dimension edit keeps the chain smooth, as
//! Rib and Slot need. Clicking the first point closes the profile and ends the
//! command; a double-click or Esc ends it open. The whole chain is one undo
//! step.
//!
//! Pressing the button on the end of the chain and dragging
//! draws a tangent arc whose end follows the cursor until the button is
//! released (`Command::drag_start` / `drag_end`), and after any arc the next
//! segment is a line again.

mod chain;

use super::sketch_shapes::arc_through_points;
use super::sketch_tools::{
    drop_contradicted, guides_at, infer_line, met, point_at, polar, smart_pick, typed_value, Guide,
    Inferred, ANGLE, EPS, H, LENGTH, SMART_ANGLE, TYPED_TOL, V,
};
use crate::auto_constraint;
use crate::command::{
    Aim, Command, Cx, Field, FieldValue, Flow, Hint, LiveField, Request, ToolSettings,
};
use crate::constrain::on_current_branch;
use crate::sketch::{ConstraintKind, ElementId, ElementRole, Ref, SketchEntity};
use glam::DVec2;
use std::f64::consts::TAU;

/// What the next click adds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    #[default]
    Line,
    /// An arc tangent to the end of the chain.
    TangentArc,
    /// An arc through a point clicked first, then its end.
    Arc3,
}

impl Mode {
    const OPTIONS: [(&'static str, Mode); 3] = [
        ("profile_line", Mode::Line),
        ("profile_tangent_arc", Mode::TangentArc),
        ("profile_arc_3pt", Mode::Arc3),
    ];
}

/// The settings row of the segment type (the type row of Profile's window).
const SEGMENT: &str = "profile_segment";
/// A chain typed as text, and the button that draws it.
const CHAIN: &str = "profile_chain";
const CHAIN_DRAW: &str = "profile_chain_draw";
/// Its options: the `workbench::tool_options` commands, in `Mode::OPTIONS` order.
const SEGMENTS: [&str; 3] = [Mode::OPTIONS[0].0, Mode::OPTIONS[1].0, Mode::OPTIONS[2].0];

/// The end of the chain.
#[derive(Clone, Copy, Debug)]
struct End {
    at: DVec2,
    /// The point of the last segment that lies there.
    point: Ref,
    element: ElementId,
    /// The direction the chain runs in at its end.
    dir: DVec2,
    /// The last segment is an arc (a joint after it may be made tangent).
    arc: bool,
}

/// The first segment of the chain, for the closing joint.
#[derive(Clone, Copy, Debug)]
struct First {
    element: ElementId,
    /// The direction the chain leaves its first point in.
    dir: DVec2,
    arc: bool,
}

/// Picks a point of an element (`Ref::start`, `Ref::end`).
type PartOf = fn(ElementId) -> Ref;

/// A segment about to be added: its curve, the references at its start and
/// end (in the chain's direction), and its direction at the end.
struct Segment {
    curve: SketchEntity,
    start: PartOf,
    end: PartOf,
    /// Its direction at its start and at its end, in the chain's direction.
    start_dir: DVec2,
    dir: DVec2,
    tangent: bool,
    /// Made horizontal, vertical, parallel or perpendicular by SmartPick.
    level: Option<Inferred>,
}

#[derive(Default)]
pub struct Profile {
    mode: Mode,
    /// The first point and what it snapped to.
    first: Option<(DVec2, Option<Ref>)>,
    /// The start of the first segment (closing the chain joins it).
    first_point: Option<Ref>,
    last: Option<End>,
    /// Three point arc: the point on the arc, once clicked.
    through: Option<DVec2>,
    cursor: DVec2,
    locks: Vec<(&'static str, f64)>,
    /// The checkpoint (one undo step) is taken with the first segment.
    started: bool,
    /// A drag from the end of the chain is drawing a tangent arc.
    dragging: bool,
    /// The snapping distance on the sketch plane where the cursor was last
    /// (SmartPick snaps within it).
    tol: f64,
    first_segment: Option<First>,
    /// The lines at the first point (SmartPick's parallel and
    /// perpendicular for the first segment).
    guides: Vec<Guide>,
    typed_chain: String,
    /// What the segment about to be made was aimed at in the menu.
    aim: Option<Aim>,
}

/// Does a joint turn so little that it is meant smooth: the direction the
/// chain arrives in (`t_in`) and the one it leaves in (`t_out`) agree
/// within `SMART_ANGLE`, and the turn moves the far end of a segment
/// `reach` long by no more than the snapping distance `tol` (or than
/// `TYPED_TOL` for typed values).
pub(super) fn smooth(t_in: DVec2, t_out: DVec2, reach: f64, tol: f64) -> bool {
    let (cross, dot) = (t_in.perp_dot(t_out), t_in.dot(t_out));
    if dot <= 0.0 {
        return false;
    }
    let turn = cross.atan2(dot).abs();
    turn <= SMART_ANGLE && turn * reach <= tol.max(TYPED_TOL)
}

/// The arc leaving `p` in direction `t` that ends at `q`; `None` when `q`
/// lies on the tangent (the arc would be a line).
fn tangent_arc(p: DVec2, t: DVec2, q: DVec2) -> Option<(SketchEntity, bool)> {
    let n = t.perp();
    let w = q - p;
    let denom = 2.0 * w.dot(n);
    if denom.abs() <= 1.0e-9 * w.length().max(1.0e-300) {
        return None;
    }
    let center = p + n * (w.length_squared() / denom);
    // Centre on the left of the direction: the arc turns counter-clockwise.
    Some(if denom > 0.0 {
        (
            SketchEntity::Arc {
                center,
                start: p,
                end: q,
            },
            true,
        )
    } else {
        (
            SketchEntity::Arc {
                center,
                start: q,
                end: p,
            },
            false,
        )
    })
}

/// An arc segment travelled from its `start` when `ccw`, from its end
/// otherwise.
fn arc_segment(curve: SketchEntity, ccw: bool, q: DVec2, tangent: bool) -> Segment {
    let SketchEntity::Arc { center, .. } = curve else {
        unreachable!("an arc")
    };
    let SketchEntity::Arc {
        start: a, end: b, ..
    } = curve
    else {
        unreachable!("an arc")
    };
    // The point the chain leaves the arc from.
    let p = if ccw { a } else { b };
    let radial = (q - center).normalize_or(DVec2::X);
    let radial0 = (p - center).normalize_or(DVec2::X);
    let (start, end): (PartOf, PartOf) = if ccw {
        (Ref::start, Ref::end)
    } else {
        (Ref::end, Ref::start)
    };
    let turn = |r: DVec2| if ccw { r.perp() } else { -r.perp() };
    Segment {
        curve,
        start,
        end,
        start_dir: turn(radial0),
        dir: turn(radial),
        tangent,
        level: None,
    }
}

impl Profile {
    /// What the next segment is: a drag from the end makes a tangent arc
    /// whatever the option says.
    fn mode(&self) -> Mode {
        if self.dragging {
            Mode::TangentArc
        } else {
            self.mode
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    /// The end of the chain, or the first point before any segment.
    fn from(&self) -> Option<DVec2> {
        self.last.map(|e| e.at).or(self.first.map(|f| f.0))
    }

    fn keys(&self) -> &'static [&'static str] {
        match (self.from(), self.mode()) {
            (Some(_), Mode::Line) => &[H, V, LENGTH, ANGLE],
            _ => &[H, V],
        }
    }

    fn resolve(&self, cursor: DVec2) -> DVec2 {
        let (x, y) = (self.lock(H), self.lock(V));
        match (self.from(), self.mode()) {
            (Some(f), Mode::Line) => {
                polar(f, cursor, (x, y), (self.lock(LENGTH), self.lock(ANGLE)))
            }
            _ => DVec2::new(x.unwrap_or(cursor.x), y.unwrap_or(cursor.y)),
        }
    }

    fn determined(&self) -> bool {
        let has = |k| self.lock(k).is_some();
        (has(H) && has(V))
            || (self.from().is_some() && self.mode() == Mode::Line && has(LENGTH) && has(ANGLE))
    }

    /// The segment from the end of the chain to `q`, as the mode makes it.
    /// `snapped`: the end point snapped to something (no SmartPick then).
    fn segment(&self, q: DVec2, snapped: bool) -> Option<Segment> {
        let from = self.from()?;
        if from.distance(q) <= 1.0e-9 {
            return None;
        }
        let tangent = self.last.map(|e| e.dir);
        match (self.mode(), tangent, self.through) {
            (Mode::TangentArc, Some(t), _) => {
                if let Some((curve, ccw)) = tangent_arc(from, t, q) {
                    return Some(arc_segment(curve, ccw, q, true));
                }
            }
            (Mode::Arc3, _, Some(m)) => {
                let (curve, reversed) = arc_through_points(from, m, q)?;
                let mut seg = arc_segment(curve, !reversed, q, false);
                // A three point arc leaving in the direction the chain
                // arrives in is tangent to the segment before.
                seg.tangent = self
                    .last
                    .is_some_and(|e| smooth(e.dir, seg.start_dir, from.distance(q), self.tol));
                return Some(seg);
            }
            _ => {}
        }
        if let Some(aim) = self.aim {
            let dir = (q - from).normalize_or(DVec2::X);
            return Some(Segment {
                curve: SketchEntity::Line { a: from, b: q },
                start: Ref::start,
                end: Ref::end,
                start_dir: dir,
                dir,
                tangent: false,
                level: Inferred::aimed(aim),
            });
        }
        // A line after an arc: SmartPick puts a clicked end within the
        // snapping distance of the arc's tangent onto it, and a line that
        // leaves along it (typed values within `TYPED_TOL`) is tangent.
        if let (Some(last), true) = (self.last, self.lock(ANGLE).is_none()) {
            let ahead = (q - from).dot(last.dir);
            let off = (q - from).perp_dot(last.dir).abs();
            let typed = self.lock(H).is_some() || self.lock(V).is_some();
            let tol = if snapped || typed { 0.0 } else { self.tol };
            if last.arc
                && ahead > 0.0
                && smooth(last.dir, (q - from) / ahead.hypot(off), ahead, tol)
            {
                let mut q = q;
                if !snapped && !typed {
                    let length = self.lock(LENGTH).unwrap_or(ahead);
                    q = from + last.dir * length;
                }
                return Some(Segment {
                    curve: SketchEntity::Line { a: from, b: q },
                    start: Ref::start,
                    end: Ref::end,
                    start_dir: last.dir,
                    dir: last.dir,
                    tangent: true,
                    level: None,
                });
            }
        }
        // A line; SmartPick makes a nearly level one exactly so, and typed
        // coordinates that line up make it level too, the same as clicks
        // . Not when the end snapped or the angle was typed, and never
        // along a typed coordinate.
        let mut q = q;
        let mut level = None;
        if !snapped && self.lock(ANGLE).is_none() {
            let (tx, ty) = (self.lock(H).is_some(), self.lock(V).is_some());
            let coordinate = tx || ty;
            // A typed length with a typed coordinate: only an exact line-up.
            let both = coordinate && self.lock(LENGTH).is_some();
            // Parallel or perpendicular to the segment before (a line), or for
            // the first segment to the lines at the first point.
            let guides = match self.last {
                Some(last) if !last.arc => vec![Guide {
                    line: Ref::curve(last.element),
                    dir: last.dir,
                }],
                Some(_) => Vec::new(),
                None => self.guides.clone(),
            };
            (q, level) = infer_line(from, q, tx || both, ty || both, self.tol, &guides);
            if let (Some(l), Some(_), false) = (self.lock(LENGTH), level, coordinate) {
                q = from + (q - from).normalize_or(DVec2::X) * l;
            }
        }
        let dir = (q - from).normalize_or(DVec2::X);
        Some(Segment {
            curve: SketchEntity::Line { a: from, b: q },
            start: Ref::start,
            end: Ref::end,
            start_dir: dir,
            dir,
            tangent: false,
            level,
        })
    }

    fn commit(&mut self, cx: &mut Cx, q: DVec2, clicked: Option<Ref>) -> Flow {
        let typed = self.lock(H).is_some() && self.lock(V).is_some();
        let snap = clicked.or_else(|| point_at(cx, q, typed));
        let Some(sketch_id) = cx.active_sketch else {
            return Flow::Finish;
        };
        let Some(from) = self.from() else {
            self.first = Some((q, snap));
            self.cursor = q;
            self.locks.clear();
            self.guides = cx
                .doc
                .sketch(sketch_id)
                .map_or_else(Vec::new, |s| guides_at(s, q, snap));
            return Flow::Continue;
        };
        // A click on the end of the chain (the first click of a double-click)
        // adds nothing.
        if from.distance(q) <= 1.0e-9 {
            return Flow::Continue;
        }
        if self.mode() == Mode::Arc3 && self.through.is_none() {
            self.through = Some(q);
            self.locks.clear();
            return Flow::Continue;
        }
        let first = self.first.map(|f| f.0);
        let closing = self.last.is_some() && first.is_some_and(|f| f.distance(q) <= 1.0e-9);
        let Some(seg) = self.segment(q, snap.is_some() || closing) else {
            return Flow::Continue;
        };
        let typed = |k| self.lock(k);
        let (length, angle) = match seg.curve {
            SketchEntity::Line { a, b } => {
                let actual = (b - a).to_angle();
                let angle = typed(ANGLE).and_then(|t| {
                    let turn = (actual - t).rem_euclid(TAU);
                    (turn.min(TAU - turn) <= EPS).then_some(actual)
                });
                (met(a.distance(b), typed(LENGTH)), angle)
            }
            _ => (None, None),
        };
        if !self.started {
            cx.doc.checkpoint();
            self.started = true;
        }
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        let Some(s) = cx.doc.sketch_mut(sketch_id) else {
            return Flow::Finish;
        };
        let id = s.add(seg.curve.clone());
        s.set_role(id, role);
        let (start, end) = ((seg.start)(id), (seg.end)(id));
        match self.last {
            Some(last) => {
                s.constrain(ConstraintKind::Coincident {
                    a: last.point,
                    b: start,
                });
                if seg.tangent {
                    let kind = on_current_branch(
                        s,
                        ConstraintKind::Tangent {
                            a: Ref::curve(last.element),
                            b: Ref::curve(id),
                            side: 1,
                        },
                    );
                    s.constrain(kind);
                }
            }
            None => {
                self.first_point = Some(start);
                self.first_segment = Some(First {
                    element: id,
                    dir: seg.start_dir,
                    arc: matches!(seg.curve, SketchEntity::Arc { .. }),
                });
                if let Some(target) = self.first.and_then(|f| f.1) {
                    auto_constraint::add(
                        s,
                        ConstraintKind::Coincident {
                            a: start,
                            b: target,
                        },
                    );
                }
            }
        }
        let curve = Ref::curve(id);
        let mut touch = None;
        match seg.level {
            Some(level @ Inferred::Level(_)) => {
                s.constrain(level.constraint(curve));
            }
            // Parallel / perpendicular: checked by the solver (the line
            // before may be held another way already).
            Some(other) => {
                auto_constraint::add(s, other.constraint(curve));
            }
            None => {}
        }
        if let (Some(aim), None) = (self.aim, seg.level) {
            // Aimed to touch a curve.
            touch = Some(ConstraintKind::Tangent {
                a: curve,
                b: aim.to,
                side: 1,
            });
        }
        if let Some(value) = length {
            s.constrain(ConstraintKind::Length { line: curve, value });
        }
        if let Some(value) = angle {
            s.constrain(ConstraintKind::Angle {
                a: Ref::H_AXIS,
                b: curve,
                value,
            });
        }
        // A line whose end snapped (to a point, a curve, an axis, or the first
        // point when it closes the profile) is not straightened, but one that
        // runs exactly level is constrained so like every other segment,
        // unless the other constraints hold it level already: checked once the
        // end's coincidence is in.
        let exact_level = match (seg.level, &seg.curve, self.lock(ANGLE)) {
            (None, SketchEntity::Line { a, b }, None) => {
                match smart_pick(*a, *b, true, true, 0.0).1 {
                    Some(true) => Some(ConstraintKind::Horizontal { line: curve }),
                    Some(false) => Some(ConstraintKind::Vertical { line: curve }),
                    None => None,
                }
            }
            _ => None,
        };
        if closing {
            if let Some(first) = self.first_point {
                s.constrain(ConstraintKind::Coincident { a: end, b: first });
            }
            // The closing joint: smooth where an arc arrives in the
            // direction the first segment leaves, or leaves in the one the
            // last arrives in (the closing point is fixed, so typed and
            // clicked alike are taken within the snapping distance).
            if let Some(f) = self.first_segment {
                let arc = f.arc || matches!(seg.curve, SketchEntity::Arc { .. });
                let reach = from.distance(q);
                if arc && f.element != id && smooth(seg.dir, f.dir, reach, self.tol) {
                    auto_constraint::add(
                        s,
                        ConstraintKind::Tangent {
                            a: Ref::curve(id),
                            b: Ref::curve(f.element),
                            side: 1,
                        },
                    );
                }
            }
            if let Some(kind) = exact_level {
                auto_constraint::add(s, kind);
            }
            return Flow::Finish;
        }
        if let Some(target) = snap {
            auto_constraint::add(s, ConstraintKind::Coincident { a: end, b: target });
        }
        if let Some(kind) = touch {
            auto_constraint::add(s, kind);
        }
        if let Some(kind) = exact_level {
            auto_constraint::add(s, kind);
        }
        let at = match seg.curve {
            SketchEntity::Line { b, .. } => b,
            _ => q,
        };
        self.last = Some(End {
            at,
            point: end,
            element: id,
            dir: seg.dir,
            arc: matches!(seg.curve, SketchEntity::Arc { .. }),
        });
        self.through = None;
        self.cursor = at;
        self.locks.clear();
        // After an arc the profile goes on with a line.
        if matches!(seg.curve, SketchEntity::Arc { .. }) {
            self.mode = Mode::Line;
        }
        Flow::Continue
    }
}

impl Command for Profile {
    fn id(&self) -> &'static str {
        "profile"
    }

    fn prompt(&self) -> &'static str {
        if self.dragging {
            return "prompt_profile_drag_arc";
        }
        match (self.from(), self.mode, self.through) {
            (None, _, _) => "prompt_profile_start",
            // A segment exists: dragging from its end gives a tangent arc.
            (Some(_), Mode::Line, _) if self.last.is_some() => "prompt_profile_line_drag",
            (Some(_), Mode::Line, _) => "prompt_profile_next",
            (Some(_), Mode::TangentArc, _) if self.last.is_some() => "prompt_profile_tangent",
            (Some(_), Mode::TangentArc, _) => "prompt_profile_next",
            (Some(_), Mode::Arc3, None) => "prompt_arc3_through",
            (Some(_), Mode::Arc3, Some(_)) => "prompt_arc3_end",
        }
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.cursor = p;
        self.tol = cx.pick_tol;
        let q = self.resolve(p);
        let clicked = if q == p { cx.snapped } else { None };
        self.aim = cx.aim.filter(|_| q == p && self.run_from().is_some());
        let flow = self.commit(cx, q, clicked);
        self.aim = None;
        flow
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    fn hover_within(&mut self, p: DVec2, tol: f64) {
        self.cursor = p;
        self.tol = tol;
    }

    /// A double-click ends the profile where it is.
    fn finish(&mut self, _cx: &mut Cx) -> Flow {
        Flow::Finish
    }

    /// Pressing on the end of the chain (within `tol`) and dragging draws a
    /// tangent arc. Not before the first segment: there is no
    /// direction to be tangent to.
    fn drag_start(&mut self, _cx: &Cx, p: DVec2, tol: f64) -> bool {
        let Some(last) = self.last else {
            return false;
        };
        if self.through.is_some() || p.distance(last.at) > tol.max(1.0e-9) {
            return false;
        }
        self.dragging = true;
        self.locks.clear();
        true
    }

    fn drag_end(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if !self.dragging {
            return Flow::Continue;
        }
        self.cursor = p;
        self.tol = cx.pick_tol;
        let clicked = cx.snapped;
        let flow = self.commit(cx, p, clicked);
        // Released on the end itself (nothing drawn): back to the option.
        self.dragging = false;
        flow
    }

    fn settings(&self) -> ToolSettings {
        let selected = Mode::OPTIONS
            .iter()
            .position(|(_, mode)| *mode == self.mode())
            .unwrap_or(0);
        ToolSettings {
            rows: vec![Field {
                key: SEGMENT,
                value: FieldValue::Choice {
                    options: &SEGMENTS,
                    selected,
                },
            }],
            more: vec![
                Field {
                    key: CHAIN,
                    value: FieldValue::Edit,
                },
                Field {
                    key: CHAIN_DRAW,
                    value: FieldValue::Button {
                        enabled: !self.typed_chain.is_empty(),
                    },
                },
            ],
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            CHAIN => self.typed_chain.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            CHAIN => self.type_chain(cx, text),
            _ => Ok(()),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            CHAIN_DRAW => self.draw_chain(cx),
            _ => Ok(Flow::Continue),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        let (SEGMENT, FieldValue::Choice { selected, .. }) = (key, value) else {
            return false;
        };
        let Some((_, mode)) = Mode::OPTIONS.get(selected) else {
            return false;
        };
        self.mode = *mode;
        self.dragging = false;
        self.through = None;
        self.locks.clear();
        true
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let q = self.resolve(self.cursor);
        let mut out = Vec::new();
        if let (Mode::Arc3, None, Some(from)) = (self.mode(), self.through, self.from()) {
            if from != q {
                out.push(SketchEntity::Line { a: from, b: q });
            }
            return out;
        }
        if let Some(seg) = self.segment(q, false) {
            out.push(seg.curve);
        }
        out
    }

    /// What the segment ending at the cursor would get from SmartPick: a
    /// tangency with the segment before, Horizontal / Vertical, or a parallel
    /// or perpendicular.
    fn hints(&self) -> Vec<Hint> {
        if self.mode() == Mode::Arc3 && self.through.is_none() {
            return Vec::new();
        }
        let q = self.resolve(self.cursor);
        let Some(seg) = self.segment(q, false) else {
            return Vec::new();
        };
        let mut out = Vec::new();
        if seg.tangent && self.last.is_some() {
            out.push(Hint::Tangent);
        }
        out.extend(seg.level.map(Inferred::hint));
        out
    }

    fn run_from(&self) -> Option<DVec2> {
        let free = self.locks.is_empty() && self.mode() == Mode::Line;
        self.from().filter(|_| free)
    }

    fn run_along(&self) -> Option<(DVec2, DVec2)> {
        let seg = self.segment(self.resolve(self.cursor), false)?;
        let straight = matches!(seg.curve, SketchEntity::Line { .. });
        (straight && (seg.tangent || seg.level.is_some())).then_some((self.from()?, seg.dir))
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let p = self.resolve(self.cursor);
        let from = self.from().unwrap_or(p);
        let d = p - from;
        self.keys()
            .iter()
            .map(|&key| LiveField {
                key,
                value: match key {
                    H => FieldValue::Length(p.x),
                    V => FieldValue::Length(p.y),
                    LENGTH => FieldValue::Length(d.length()),
                    _ => FieldValue::Angle(d.y.atan2(d.x)),
                },
                locked: self.lock(key).is_some(),
            })
            .collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        let Some(&key) = self.keys().iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        self.locks.retain(|l| l.0 != key);
        if let Some(v) = typed_value(value, matches!(key, H | V | ANGLE)) {
            self.locks.push((key, v));
        }
        drop_contradicted(self, |t| &mut t.locks);
        if self.determined() && !cx.live_hold {
            let p = self.resolve(self.cursor);
            return self.commit(cx, p, None);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tangent_arc_leaves_in_the_given_direction() {
        let p = DVec2::new(10.0, 0.0);
        // Leaving rightwards, ending up and to the right: turns left.
        let (arc, ccw) = tangent_arc(p, DVec2::X, DVec2::new(15.0, 5.0)).unwrap();
        assert!(ccw);
        let SketchEntity::Arc { center, .. } = arc else {
            unreachable!()
        };
        assert!(center.abs_diff_eq(DVec2::new(10.0, 5.0), 1e-12));
        // Ending below: turns right, the arc runs from the far end.
        let (arc, ccw) = tangent_arc(p, DVec2::X, DVec2::new(15.0, -5.0)).unwrap();
        assert!(!ccw);
        assert!(matches!(arc, SketchEntity::Arc { start, .. } if start == DVec2::new(15.0, -5.0)));
        assert!(tangent_arc(p, DVec2::X, DVec2::new(20.0, 0.0)).is_none());
    }
}
