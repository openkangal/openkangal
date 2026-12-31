// SPDX-License-Identifier: AGPL-3.0-or-later
use crate::auto_constraint::{self, tangent_line};
use crate::command::{
    Aim, AimKind, Carried, Command, Cx, Field, FieldValue, Flow, Hint, LiveField, Request,
    ToolMemory, ToolSettings,
};
use crate::sketch::{ConstraintKind, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Line,
    Rectangle,
    Circle,
}

/// Sketcher tools defined by two indicated points: Line (start, end),
/// Rectangle (two opposite corners) and Circle (centre, point on circle).
///
/// While it waits for a point it shows live fields (`live_fields`) and honours
/// the values the user locked by typing them (`set_live`): the rubber band and
/// the created element follow the cursor only as far as the locks allow. A
/// locked dimension (length, angle, width, height, radius) also becomes a
/// dimension constraint of the new element.
pub struct TwoPoint {
    shape: Shape,
    /// The Axis tool: a line that always gets the Axis role.
    axis: bool,
    first: Option<DVec2>,
    /// The sketch point the first point coincides with.
    first_snap: Option<Ref>,
    cursor: DVec2,
    /// Values typed for the point being defined: (field key, value).
    locks: Vec<(&'static str, f64)>,
    /// The lines at the first point (SmartPick's parallel and perpendicular).
    guides: Vec<Guide>,
    /// The snapping distance where the cursor was last.
    tol: f64,
    /// The circles and arcs a line may touch, as the sketch was at its first
    /// point: for the symbol beside the cursor.
    round: Option<Box<crate::sketch::Sketch>>,
    /// Rectangle: the radius of its corners; 0: sharp.
    rounded: f64,
    /// Line: it goes as far to the other side of its first point.
    symmetric: bool,
    /// What the point about to be placed was aimed at in the menu.
    aim: Option<Aim>,
}

/// SmartPick never turns a line further than this to make it level or
/// tangent, however close its end is on the screen (a short line seen from
/// far away).
pub(super) const SMART_ANGLE: f64 = 2.0 * std::f64::consts::PI / 180.0;

/// Typed (or computed and rounded) coordinates that line up within this
/// distance (mm) line up: a level or tangent typed line is constrained so
/// even with no snapping distance. Far below anything drawn on purpose.
pub(super) const TYPED_TOL: f64 = 1.0e-4;

/// Typed values and the geometry they produced agree within this.
pub(super) const EPS: f64 = 1.0e-7;

pub(super) const H: &str = "lf_h";
pub(super) const V: &str = "lf_v";
pub(super) const LENGTH: &str = "lf_length";
pub(super) const ANGLE: &str = "lf_angle";
pub(super) const WIDTH: &str = "lf_width";
pub(super) const HEIGHT: &str = "lf_height";
pub(super) const RADIUS: &str = "lf_radius";
/// Circle: typed instead of the radius; the dimension is a diameter then.
const DIAMETER: &str = "lf_diameter";
/// Line: the first point is its middle.
const SYMMETRIC: &str = "sk_line_symmetric";

/// SmartPick for a line from `from` to `to`, the same for clicked and typed
/// ends : returns the end it ends at and whether the line became
/// horizontal (`Some(true)`) or vertical (`Some(false)`), to be constrained so.
///
/// A line that is already exactly level (typed coordinates that line up) is
/// level. Otherwise a line whose end lies within `tol` of level, the snapping
/// distance on the screen at the current zoom (SmartPick is a
/// screen-space snap around the cursor), and within `SMART_ANGLE`, is
/// straightened by moving the end along a coordinate the user did not type
/// (`typed_x`, `typed_y`); a typed angle turns SmartPick off. With `tol` 0 (an
/// agent's typed point, a typed coordinate) only a line level within
/// `TYPED_TOL` is.
pub(super) fn smart_pick(
    from: DVec2,
    to: DVec2,
    typed_x: bool,
    typed_y: bool,
    tol: f64,
) -> (DVec2, Option<bool>) {
    let d = to - from;
    let exact = 1.0e-9 * (1.0 + from.abs().max_element().max(to.abs().max_element()));
    if d.length() <= exact {
        return (to, None);
    }
    if d.y.abs() <= exact {
        return (DVec2::new(to.x, from.y), Some(true));
    }
    if d.x.abs() <= exact {
        return (DVec2::new(from.x, to.y), Some(false));
    }
    let angle = d.y.atan2(d.x).abs();
    let reach = tol.max(TYPED_TOL);
    let near = |target: f64, off: f64| (angle - target).abs() <= SMART_ANGLE && off <= reach;
    if (near(0.0, d.y.abs()) || near(std::f64::consts::PI, d.y.abs())) && !typed_y {
        (DVec2::new(to.x, from.y), Some(true))
    } else if near(std::f64::consts::FRAC_PI_2, d.x.abs()) && !typed_x {
        (DVec2::new(from.x, to.y), Some(false))
    } else {
        (to, None)
    }
}

/// A line of the sketch a new line may be inferred parallel or perpendicular
/// to (SmartPick): `dir` is its direction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Guide {
    pub line: Ref,
    pub dir: DVec2,
}

/// What SmartPick made of a new line: level (`true` horizontal), or
/// parallel or perpendicular to a guide line.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Inferred {
    Level(bool),
    Parallel(Ref),
    Perpendicular(Ref),
}

impl Inferred {
    /// The constraint it stands for on the new `line` (the branch is put
    /// right when it is added).
    pub(super) fn constraint(self, line: Ref) -> ConstraintKind {
        match self {
            Inferred::Level(true) => ConstraintKind::Horizontal { line },
            Inferred::Level(false) => ConstraintKind::Vertical { line },
            Inferred::Parallel(other) => ConstraintKind::Parallel {
                a: other,
                b: line,
                reversed: false,
            },
            Inferred::Perpendicular(other) => ConstraintKind::Perpendicular {
                a: other,
                b: line,
                ccw: true,
            },
        }
    }

    /// What a segment aimed from the contextual menu is; `None` for one
    /// aimed to touch a curve.
    pub(super) fn aimed(aim: Aim) -> Option<Inferred> {
        match aim.kind {
            AimKind::Parallel => Some(Inferred::Parallel(aim.to)),
            AimKind::Perpendicular => Some(Inferred::Perpendicular(aim.to)),
            AimKind::Tangent => None,
        }
    }

    /// The symbol shown beside the cursor for it.
    pub(super) fn hint(self) -> Hint {
        match self {
            Inferred::Level(true) => Hint::Horizontal,
            Inferred::Level(false) => Hint::Vertical,
            Inferred::Parallel(_) => Hint::Parallel,
            Inferred::Perpendicular(_) => Hint::Perpendicular,
        }
    }
}

/// The lines a new line that starts or ends at `p` may be inferred parallel
/// or perpendicular to: the line the click snapped to (a point of it or its
/// curve) and every line with an end at `p` (SmartPick works with
/// the lines at the point the line is attached to). The axes are left to
/// Horizontal / Vertical.
pub(super) fn guides_at(sketch: &Sketch, p: DVec2, snap: Option<Ref>) -> Vec<Guide> {
    let mut out: Vec<Guide> = Vec::new();
    for e in &sketch.elements {
        let SketchEntity::Line { a, b } = e.curve else {
            continue;
        };
        let attached = snap.and_then(|r| r.element()) == Some(e.id)
            || (!e.infinite && (a.distance(p) <= 1.0e-9 || b.distance(p) <= 1.0e-9));
        let Some(dir) = (b - a).try_normalize() else {
            continue;
        };
        let line = Ref::curve(e.id);
        if attached && !out.iter().any(|g| g.line == line) {
            out.push(Guide { line, dir });
        }
    }
    out
}

/// SmartPick for a line from `from` to `to` with the guide lines it may
/// line up with: Horizontal / Vertical first ([`smart_pick`]), then parallel
/// or perpendicular to a guide, under the same rule (within `SMART_ANGLE`
/// and the end within the snapping distance `tol` of the exact direction).
/// The end moves onto the exact direction unless a coordinate was typed
/// (then only a line that is exact within `TYPED_TOL` counts).
pub(super) fn infer_line(
    from: DVec2,
    to: DVec2,
    typed_x: bool,
    typed_y: bool,
    tol: f64,
    guides: &[Guide],
) -> (DVec2, Option<Inferred>) {
    let (q, level) = smart_pick(from, to, typed_x, typed_y, tol);
    if let Some(h) = level {
        return (q, Some(Inferred::Level(h)));
    }
    let d = to - from;
    if d.length() <= 1.0e-12 {
        return (to, None);
    }
    let typed = typed_x || typed_y;
    let reach = if typed { TYPED_TOL } else { tol.max(TYPED_TOL) };
    let mut best: Option<(f64, DVec2, f64, Inferred)> = None;
    for g in guides {
        let options = [
            (g.dir, Inferred::Parallel(g.line)),
            (-g.dir, Inferred::Parallel(g.line)),
            (g.dir.perp(), Inferred::Perpendicular(g.line)),
            (-g.dir.perp(), Inferred::Perpendicular(g.line)),
        ];
        for (u, kind) in options {
            let along = d.dot(u);
            if along <= 0.0 {
                continue;
            }
            let off = d.perp_dot(u).abs();
            if off.atan2(along) <= SMART_ANGLE && off <= reach && best.is_none_or(|b| off < b.0) {
                best = Some((off, u, along, kind));
            }
        }
    }
    match best {
        Some((_, u, along, kind)) => (if typed { to } else { from + u * along }, Some(kind)),
        None => (to, None),
    }
}

/// Does `actual` meet the typed value `want` (so the typed dimension becomes a
/// constraint)? Returns the value to constrain.
pub(super) fn met(actual: f64, want: Option<f64>) -> Option<f64> {
    want.filter(|t| (actual - t).abs() <= EPS * (1.0 + t.abs()))
}

/// The sketch point that lies exactly at `p`, or else, when `typed` (both
/// coordinates of the point were typed), the line, circle, arc or axis `p`
/// lies exactly on (a typed point gets the coincidence a click there would
/// get). A point placed by the cursor with only a coordinate, a length or an
/// angle typed lands on a curve by chance only: it gets no coincidence with
/// it, as a click whose point a lock moved gets none.
pub(super) fn point_at(cx: &Cx, p: DVec2, typed: bool) -> Option<Ref> {
    let sketch = cx.doc.sketch(cx.active_sketch?)?;
    sketch
        .snap_targets()
        .into_iter()
        .find(|(_, q)| q.distance(p) < 1.0e-9)
        .map(|(r, _)| r)
        .or_else(|| curve_at(sketch, p).filter(|_| typed))
}

/// The curve of the sketch (a line, circle or arc), or else the H or V
/// axis, that `p` lies on within the agreement of typed values (`EPS`,
/// relative to the size of the coordinates).
pub(crate) fn curve_at(sketch: &Sketch, p: DVec2) -> Option<Ref> {
    let tol = EPS * (1.0 + p.abs().max_element());
    let on = sketch
        .elements
        .iter()
        .filter(|e| {
            matches!(
                e.curve,
                SketchEntity::Line { .. } | SketchEntity::Circle { .. } | SketchEntity::Arc { .. }
            )
        })
        .find(|e| crate::geom2::nearest_point(&e.curve, p).distance(p) <= tol)
        .map(|e| Ref::curve(e.id));
    on.or_else(|| {
        if p.y.abs() <= tol {
            Some(Ref::H_AXIS)
        } else if p.x.abs() <= tol {
            Some(Ref::V_AXIS)
        } else {
            None
        }
    })
}

/// Accepts a typed live value: finite, and positive unless `signed`.
pub(super) fn typed_value(value: Option<FieldValue>, signed: bool) -> Option<f64> {
    match value {
        Some(FieldValue::Length(v) | FieldValue::Angle(v)) if v.is_finite() => {
            Some(v).filter(|v| signed || *v > 0.0)
        }
        _ => None,
    }
}

/// The newest typed value wins: while a locked field would not show the value
/// typed into it, because the locked values contradict each other (H and V
/// locked, then a length typed), the oldest lock goes, until every locked
/// field shows its own value. So the fields always agree with the point the
/// tool will make. `locks` are in the order they were typed, the newest last;
/// it is never dropped.
pub(super) fn drop_contradicted<T: Command>(
    tool: &mut T,
    locks: fn(&mut T) -> &mut Vec<(&'static str, f64)>,
) {
    let meets = |shown: FieldValue, typed: f64| match shown {
        FieldValue::Length(v) => (v - typed).abs() <= 1.0e-9 * typed.abs().max(1.0),
        FieldValue::Angle(a) => {
            let d = (a - typed).rem_euclid(std::f64::consts::TAU);
            d.min(std::f64::consts::TAU - d) <= 1.0e-9
        }
        _ => true,
    };
    while locks(tool).len() > 1 {
        let fields = tool.live_fields();
        let held = locks(tool);
        let met = fields.iter().all(|f| {
            held.iter()
                .find(|l| l.0 == f.key)
                .is_none_or(|l| meets(f.value, l.1))
        });
        if met {
            return;
        }
        held.remove(0);
    }
}

/// The point at `x` / `y` / distance `len` / direction `ang` from `from`, as far
/// as they are given, closest to `cursor` where several points fit. When the
/// values contradict each other the first group that can be met wins:
/// (x, y), (len, ang), (ang, x), (ang, y), (len, x), (len, y), then single values.
pub(super) fn polar(
    from: DVec2,
    cursor: DVec2,
    (x, y): (Option<f64>, Option<f64>),
    (len, ang): (Option<f64>, Option<f64>),
) -> DVec2 {
    let d = cursor - from;
    let toward = if d.length() > 1.0e-12 {
        d.normalize()
    } else {
        DVec2::X
    };
    // On the circle of radius `l` around `from`, the point with the given
    // coordinate on the cursor's side.
    let on_circle = |l: f64, fixed: f64, vertical: bool| {
        let (along, across) = if vertical {
            (fixed - from.y, cursor.x - from.x)
        } else {
            (fixed - from.x, cursor.y - from.y)
        };
        if along.abs() > l {
            return from + l * toward;
        }
        let other = (l * l - along * along).sqrt() * if across >= 0.0 { 1.0 } else { -1.0 };
        if vertical {
            DVec2::new(from.x + other, fixed)
        } else {
            DVec2::new(fixed, from.y + other)
        }
    };
    // On the ray from `from` at `a`, where it meets the line coordinate `fixed`.
    let on_ray = |a: f64, fixed: f64, vertical: bool| {
        let u = DVec2::new(a.cos(), a.sin());
        let (rate, start) = if vertical {
            (u.y, from.y)
        } else {
            (u.x, from.x)
        };
        if rate.abs() < 1.0e-9 {
            from + u * d.dot(u)
        } else {
            from + u * ((fixed - start) / rate)
        }
    };
    match (x, y, len, ang) {
        (Some(x), Some(y), _, _) => DVec2::new(x, y),
        (_, _, Some(l), Some(a)) => from + l * DVec2::new(a.cos(), a.sin()),
        (Some(x), None, None, Some(a)) => on_ray(a, x, false),
        (None, Some(y), None, Some(a)) => on_ray(a, y, true),
        (None, None, None, Some(a)) => {
            let u = DVec2::new(a.cos(), a.sin());
            from + u * d.dot(u)
        }
        (Some(x), None, Some(l), None) => on_circle(l, x, false),
        (None, Some(y), Some(l), None) => on_circle(l, y, true),
        (None, None, Some(l), None) => from + l * toward,
        (Some(x), None, None, None) => DVec2::new(x, cursor.y),
        (None, Some(y), None, None) => DVec2::new(cursor.x, y),
        _ => cursor,
    }
}

impl TwoPoint {
    pub fn new(shape: Shape) -> Self {
        TwoPoint {
            shape,
            axis: false,
            first: None,
            first_snap: None,
            cursor: DVec2::ZERO,
            locks: Vec::new(),
            guides: Vec::new(),
            tol: 0.0,
            round: None,
            rounded: 0.0,
            symmetric: false,
            aim: None,
        }
    }

    /// Line, from its middle if that was used last.
    pub fn line(memory: &ToolMemory) -> Self {
        TwoPoint {
            symmetric: memory.line_symmetric,
            ..Self::new(Shape::Line)
        }
    }

    /// Is a line drawn from its middle?
    fn from_middle(&self) -> bool {
        self.symmetric && self.shape == Shape::Line
    }

    /// The typed length as the distance of the clicked points.
    fn reach(&self) -> Option<f64> {
        let length = self.lock(LENGTH)?;
        Some(if self.from_middle() {
            0.5 * length
        } else {
            length
        })
    }

    /// The typed size of a circle, as its radius.
    fn round_size(&self) -> Option<f64> {
        self.lock(RADIUS)
            .or_else(|| self.lock(DIAMETER).map(|d| 0.5 * d))
    }

    /// Rectangle with the corners used last.
    pub fn rectangle(memory: &ToolMemory) -> Self {
        TwoPoint {
            rounded: memory.rectangle_radius,
            ..Self::new(Shape::Rectangle)
        }
    }

    /// The Axis tool (Axis, among the profile tools).
    pub fn axis() -> Self {
        TwoPoint {
            axis: true,
            ..Self::new(Shape::Line)
        }
    }

    fn entities(&self, a: DVec2, b: DVec2) -> Vec<SketchEntity> {
        match self.shape {
            Shape::Line if a != b => vec![SketchEntity::Line {
                a: if self.symmetric { 2.0 * a - b } else { a },
                b,
            }],
            Shape::Rectangle if a.x != b.x && a.y != b.y => {
                let p = [a, DVec2::new(b.x, a.y), b, DVec2::new(a.x, b.y)];
                (0..4)
                    .map(|i| SketchEntity::Line {
                        a: p[i],
                        b: p[(i + 1) % 4],
                    })
                    .collect()
            }
            Shape::Circle if a != b => vec![SketchEntity::Circle {
                center: a,
                radius: a.distance(b),
            }],
            _ => Vec::new(),
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    /// The keys of the live fields of the current state, in display order: H
    /// and V first, the order of the value fields.
    fn keys(&self) -> &'static [&'static str] {
        match (self.shape, self.first.is_some()) {
            (_, false) => &[H, V],
            (Shape::Line, true) => &[H, V, LENGTH, ANGLE],
            (Shape::Rectangle, true) => &[H, V, WIDTH, HEIGHT],
            (Shape::Circle, true) => &[H, V, RADIUS, DIAMETER],
        }
    }

    /// Where a click at `cursor` would put the point, with the typed values
    /// applied.
    fn resolve(&self, cursor: DVec2) -> DVec2 {
        let (x, y) = (self.lock(H), self.lock(V));
        let Some(f) = self.first else {
            return DVec2::new(x.unwrap_or(cursor.x), y.unwrap_or(cursor.y));
        };
        match self.shape {
            Shape::Line => polar(f, cursor, (x, y), (self.reach(), self.lock(ANGLE))),
            Shape::Circle => polar(f, cursor, (x, y), (self.round_size(), None)),
            Shape::Rectangle => {
                let side = |c: f64, f: f64| if c >= f { 1.0 } else { -1.0 };
                DVec2::new(
                    x.or_else(|| self.lock(WIDTH).map(|w| f.x + side(cursor.x, f.x) * w))
                        .unwrap_or(cursor.x),
                    y.or_else(|| self.lock(HEIGHT).map(|h| f.y + side(cursor.y, f.y) * h))
                        .unwrap_or(cursor.y),
                )
            }
        }
    }

    /// Do the typed values fix the point completely?
    fn determined(&self) -> bool {
        let has = |k| self.lock(k).is_some();
        if has(H) && has(V) {
            return true;
        }
        if self.first.is_none() {
            return false;
        }
        match self.shape {
            Shape::Line => has(LENGTH) && has(ANGLE),
            Shape::Rectangle => has(WIDTH) && has(HEIGHT),
            Shape::Circle => has(RADIUS) || has(DIAMETER),
        }
    }

    fn value_of(&self, key: &str, p: DVec2) -> FieldValue {
        let from = self.first.unwrap_or(p);
        let d = p - from;
        match key {
            H => FieldValue::Length(p.x),
            V => FieldValue::Length(p.y),
            LENGTH if self.from_middle() => FieldValue::Length(2.0 * d.length()),
            LENGTH | RADIUS => FieldValue::Length(d.length()),
            DIAMETER => FieldValue::Length(2.0 * d.length()),
            ANGLE => FieldValue::Angle(d.y.atan2(d.x)),
            WIDTH => FieldValue::Length(d.x.abs()),
            _ => FieldValue::Length(d.y.abs()),
        }
    }

    /// The point `p` (typed values already applied) is final: it starts the
    /// tool, or creates the element.
    fn commit(&mut self, cx: &mut Cx, p: DVec2, clicked: Option<Ref>) -> Flow {
        let typed = self.lock(H).is_some() && self.lock(V).is_some();
        let snap = clicked.or_else(|| point_at(cx, p, typed));
        let Some(first) = self.first else {
            self.first = Some(p);
            self.first_snap = snap;
            self.cursor = p;
            self.locks.clear();
            self.guides = cx
                .active_sketch
                .and_then(|id| cx.doc.sketch(id))
                .map_or_else(Vec::new, |s| guides_at(s, p, snap));
            if self.shape == Shape::Line && !self.axis {
                self.round = cx
                    .active_sketch
                    .and_then(|id| cx.doc.sketch(id))
                    .map(|s| Box::new(s.clone()));
            }
            return Flow::Continue;
        };
        let (start_snap, end_snap) = (self.first_snap, snap);
        let typed = |k| self.lock(k);
        // SmartPick: a line drawn nearly horizontal or vertical becomes so,
        // moving the end that did not snap to anything; typed coordinates
        // that line up make it so as well. Not when the user typed the angle,
        // and never along a coordinate the user typed.
        let mut level = None;
        let (mut first, mut p) = (first, p);
        let (tx, ty) = (typed(H).is_some(), typed(V).is_some());
        let coordinate = tx || ty;
        // A line whose end lies on a circle or an arc and nearly touches it
        // there is made tangent to it (auto-constraints.md). Not when a
        // typed value fixes the end.
        let mut touches = (None, None);
        if self.shape == Shape::Line
            && !self.axis
            && !self.symmetric
            && typed(ANGLE).is_none()
            && typed(LENGTH).is_none()
            && !coordinate
            && self.aim.is_none()
        {
            if let Some(sketch) = cx.active_sketch.and_then(|id| cx.doc.sketch(id)) {
                let reach = cx.pick_tol.max(crate::session_projection::ON_CURVE);
                let (a, b, ta, tb) =
                    tangent_line(sketch, (first, start_snap), (p, end_snap), reach);
                (first, p, touches) = (a, b, (ta, tb));
            }
        }
        // Aimed from the contextual menu: the end is where that puts it.
        match self.aim {
            Some(Aim { kind, to }) if kind == AimKind::Tangent => touches.1 = Some(to),
            Some(aim) => level = Inferred::aimed(aim),
            None => {}
        }
        let tangent = touches.0.is_some() || touches.1.is_some() || level.is_some();
        if self.shape == Shape::Line
            && !tangent
            && typed(ANGLE).is_none()
            && !(start_snap.is_some() && end_snap.is_some())
        {
            // The lines at both ends may give a parallel or a perpendicular
            // where no Horizontal / Vertical fits.
            let mut guides = self.guides.clone();
            if let Some(sketch) = cx.active_sketch.and_then(|id| cx.doc.sketch(id)) {
                for g in guides_at(sketch, p, end_snap) {
                    if !guides.iter().any(|h| h.line == g.line) {
                        guides.push(g);
                    }
                }
            }
            if end_snap.is_none() {
                // A typed length with a typed coordinate: only an exact line-up.
                let both = coordinate && typed(LENGTH).is_some();
                (p, level) = infer_line(first, p, tx || both, ty || both, cx.pick_tol, &guides);
            } else {
                (first, level) = infer_line(p, first, false, false, cx.pick_tol, &guides);
            }
            // A typed length survives the straightening.
            if let (Some(l), Some(_), None, false) = (self.reach(), level, end_snap, coordinate) {
                let d = p - first;
                if d.length() > 0.0 {
                    p = first + d.normalize() * l;
                }
            }
        }
        let new = self.entities(first, p);
        let Some(sketch) = cx.active_sketch else {
            return Flow::Finish;
        };
        if new.is_empty() {
            return Flow::Continue;
        }
        // A typed dimension becomes a constraint if the element really has it.
        let (length, radius, width, height) = (
            met(first.distance(p), self.reach())
                .map(|l| if self.from_middle() { 2.0 * l } else { l }),
            met(first.distance(p), self.round_size()),
            met((p.x - first.x).abs(), typed(WIDTH)),
            met((p.y - first.y).abs(), typed(HEIGHT)),
        );
        let angle = {
            let actual = (p - first).to_angle();
            typed(ANGLE).map(|t| {
                let turn = (actual - t).rem_euclid(std::f64::consts::TAU);
                (turn.min(std::f64::consts::TAU - turn) <= EPS).then_some(actual)
            })
        }
        .flatten();
        cx.doc.checkpoint();
        let mut sides = Vec::new();
        if let Some(s) = cx.doc.sketch_mut(sketch) {
            let ids: Vec<_> = new.into_iter().map(|curve| s.add(curve)).collect();
            if self.shape == Shape::Rectangle && self.rounded > 0.0 {
                sides.clone_from(&ids);
            }
            // The palette's type (standard or construction); the axis only from
            // the Axis command.
            let role = match (cx.element_mode, self.shape) {
                _ if self.axis => ElementRole::Axis,
                (ElementRole::Axis, _) => ElementRole::Standard,
                (role, _) => role,
            };
            for id in &ids {
                s.set_role(*id, role);
            }
            // What the clicks snapped to, the tangency and SmartPick: checked
            // by the solver once the typed dimensions are in, and taken out
            // when they make the sketch redundant or conflicting, so they
            // yield to what the user typed (auto-constraints.md).
            let (start_ref, end_ref) = match self.shape {
                Shape::Line => (Ref::start(ids[0]), Ref::end(ids[0])),
                Shape::Rectangle => (Ref::start(ids[0]), Ref::end(ids[1])),
                // The rim point lies on the circle.
                Shape::Circle => (Ref::center(ids[0]), Ref::curve(ids[0])),
            };
            let mut auto = Vec::new();
            let mut wish = |s: &mut crate::sketch::Sketch, kind| {
                if let Some(kind) = auto_constraint::admit(s, kind) {
                    auto.push(s.constrain(kind));
                }
            };
            // The point a line is drawn both ways from is its middle.
            let start_snap = match start_snap.filter(|_| self.from_middle()) {
                Some(point) if !auto_constraint::is_curve(s, &point) => {
                    wish(
                        s,
                        ConstraintKind::Midpoint {
                            point,
                            line: Ref::curve(ids[0]),
                        },
                    );
                    None
                }
                Some(_) => None,
                None => start_snap,
            };
            for (own, target) in [(start_ref, start_snap), (end_ref, end_snap)] {
                if let Some(target) = target {
                    wish(s, ConstraintKind::Coincident { a: own, b: target });
                }
            }
            for circle in [touches.0, touches.1].into_iter().flatten() {
                wish(
                    s,
                    ConstraintKind::Tangent {
                        a: Ref::curve(ids[0]),
                        b: circle,
                        side: 1,
                    },
                );
            }
            if let Some(inferred) = level {
                wish(s, inferred.constraint(Ref::curve(ids[0])));
            }
            if self.shape == Shape::Rectangle {
                // Closed by coincidences, sides horizontal and
                // vertical, so the rectangle stays one when edited.
                for i in 0..4 {
                    s.constrain(ConstraintKind::Coincident {
                        a: Ref::end(ids[i]),
                        b: Ref::start(ids[(i + 1) % 4]),
                    });
                }
                for (i, id) in ids.iter().enumerate() {
                    let line = Ref::curve(*id);
                    s.constrain(if i % 2 == 0 {
                        ConstraintKind::Horizontal { line }
                    } else {
                        ConstraintKind::Vertical { line }
                    });
                }
            }
            // Dimensions the user typed.
            let curve = Ref::curve(ids[0]);
            match self.shape {
                Shape::Line => {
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
                }
                Shape::Rectangle => {
                    if let Some(value) = width {
                        s.constrain(ConstraintKind::Length { line: curve, value });
                    }
                    if let Some(value) = height {
                        s.constrain(ConstraintKind::Length {
                            line: Ref::curve(ids[1]),
                            value,
                        });
                    }
                }
                Shape::Circle => {
                    if let Some(value) = radius {
                        s.constrain(if typed(RADIUS).is_some() {
                            ConstraintKind::Radius {
                                circle: curve,
                                value,
                            }
                        } else {
                            ConstraintKind::Diameter {
                                circle: curve,
                                value: 2.0 * value,
                            }
                        });
                    }
                }
            }
            auto_constraint::prune(s, &auto);
        }
        super::corner::Corner::round(cx, &sides, self.rounded);
        Flow::Finish
    }
}

impl TwoPoint {
    /// Would the line from `first` to `p` be made tangent to a circle or an
    /// arc it starts on or ends on?
    fn touches(&self, first: DVec2, p: DVec2) -> bool {
        let Some(sketch) = &self.round else {
            return false;
        };
        let reach = self.tol.max(crate::session_projection::ON_CURVE);
        let under = sketch
            .elements
            .iter()
            .filter(|e| crate::geom2::circle_of(&e.curve).is_some())
            .map(|e| (Ref::curve(e.id), crate::geom2::distance(&e.curve, p)))
            .filter(|(_, d)| *d <= reach)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(r, _)| r);
        let (_, _, start, end) = tangent_line(sketch, (first, self.first_snap), (p, under), reach);
        start.is_some() || end.is_some()
    }
}

impl Command for TwoPoint {
    fn id(&self) -> &'static str {
        match self.shape {
            Shape::Line if self.axis => "axis",
            Shape::Line => "line",
            Shape::Rectangle => "rectangle",
            Shape::Circle => "circle",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.shape, self.first.is_some()) {
            (Shape::Line, false) if self.axis => "prompt_axis_start",
            (Shape::Line, true) if self.axis => "prompt_axis_end",
            (Shape::Line, false) => "prompt_line_start",
            (Shape::Line, true) => "prompt_line_end",
            (Shape::Rectangle, false) => "prompt_rect_first",
            (Shape::Rectangle, true) => "prompt_rect_second",
            (Shape::Circle, false) => "prompt_circle_center",
            (Shape::Circle, true) => "prompt_circle_radius",
        }
    }

    fn settings(&self) -> ToolSettings {
        let mut settings = ToolSettings::default();
        if self.shape == Shape::Rectangle {
            settings.rows.push(super::corner::rounded_row(self.rounded));
        }
        if self.shape == Shape::Line {
            settings.rows.push(Field {
                key: SYMMETRIC,
                value: FieldValue::Bool(self.symmetric),
            });
        }
        settings
    }

    fn row_help(&self, key: &str, lang: crate::i18n::Lang) -> String {
        match key {
            SYMMETRIC => crate::i18n::tr(lang, "sk_line_symmetric_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        if let (Shape::Line, SYMMETRIC, FieldValue::Bool(on)) = (self.shape, key, &value) {
            self.symmetric = *on;
            return true;
        }
        match super::corner::rounded_value(&value) {
            Some(r) if key == super::corner::ROUNDED && self.shape == Shape::Rectangle => {
                self.rounded = r;
                true
            }
            _ => false,
        }
    }

    fn remember(&self, memory: &mut ToolMemory) {
        if self.shape == Shape::Rectangle {
            memory.rectangle_radius = self.rounded;
        }
        if self.shape == Shape::Line && !self.axis {
            memory.line_symmetric = self.symmetric;
        }
    }

    fn first_point(&self) -> Option<Carried> {
        let role = match self.shape {
            Shape::Rectangle => "rect",
            Shape::Circle => "circle",
            Shape::Line => return None,
        };
        Some(Carried {
            role,
            p: self.first?,
            snap: self.first_snap,
        })
    }

    fn adopt_first(&mut self, carried: Carried) -> bool {
        let role = match self.shape {
            Shape::Rectangle => "rect",
            Shape::Circle => "circle",
            Shape::Line => return false,
        };
        if self.first.is_some() || carried.role != role {
            return false;
        }
        self.first = Some(carried.p);
        self.first_snap = carried.snap;
        self.cursor = carried.p;
        true
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.cursor = p;
        let q = self.resolve(p);
        // The click's snap applies only where the point was not moved by a lock.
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

    fn rubber(&self) -> Vec<SketchEntity> {
        self.first.map_or_else(Vec::new, |first| {
            self.entities(first, self.resolve(self.cursor))
        })
    }

    /// What SmartPick would make of the line ending at the cursor: the
    /// lines at its first point are known; those at the end only once it
    /// is clicked.
    fn hints(&self) -> Vec<Hint> {
        let Some(first) = self.first else {
            return Vec::new();
        };
        if self.shape != Shape::Line || self.lock(ANGLE).is_some() {
            return Vec::new();
        }
        let (tx, ty) = (self.lock(H).is_some(), self.lock(V).is_some());
        let both = (tx || ty) && self.lock(LENGTH).is_some();
        let p = self.resolve(self.cursor);
        if !(tx || ty) && !self.symmetric && self.lock(LENGTH).is_none() && self.touches(first, p) {
            return vec![Hint::Tangent];
        }
        infer_line(first, p, tx || both, ty || both, self.tol, &self.guides)
            .1
            .map(|i| vec![i.hint()])
            .unwrap_or_default()
    }

    fn run_from(&self) -> Option<DVec2> {
        let free = self.locks.is_empty() && self.shape == Shape::Line;
        self.first.filter(|_| free)
    }

    fn run_along(&self) -> Option<(DVec2, DVec2)> {
        let first = self.first.filter(|_| self.shape == Shape::Line)?;
        let p = self.resolve(self.cursor);
        let (q, found) = infer_line(first, p, false, false, self.tol, &self.guides);
        found?;
        Some((first, (q - first).try_normalize()?))
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let p = self.resolve(self.cursor);
        self.keys()
            .iter()
            .map(|&key| LiveField {
                key,
                value: self.value_of(key, p),
                locked: self.lock(key).is_some(),
            })
            .collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        let Some(&key) = self.keys().iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        self.locks.retain(|l| l.0 != key);
        // Sizes are positive; a coordinate or an angle may be anything.
        if let Some(v) = typed_value(value, matches!(key, H | V | ANGLE)) {
            self.locks.push((key, v));
        }
        // The radius and the diameter are one size: the last typed holds.
        if matches!(key, RADIUS | DIAMETER) {
            self.locks
                .retain(|l| l.0 == key || !matches!(l.0, RADIUS | DIAMETER));
        }
        drop_contradicted(self, |t| &mut t.locks);
        if self.determined() && !cx.live_hold {
            let p = self.resolve(self.cursor);
            return self.commit(cx, p, None);
        }
        Flow::Continue
    }
}
