// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ellipse in a Box (two opposite corners of the rectangle it fills) and
//! Ellipse by Foci (its two foci and a point it passes through)
//! (docs/design/sketch-options.md).

use super::sketch_tools::{met, point_at, typed_value, H, HEIGHT, V, WIDTH};
use crate::auto_constraint;
use crate::command::{Command, Cx, Field, FieldValue, Flow, LiveField, Request, ToolSettings};
use crate::sketch::{ConstraintKind, ElementRole, Ref, SketchEntity};
use glam::DVec2;

/// By foci: they stay in the sketch as construction points.
const FOCI_POINTS: &str = "ellipse_keep_foci";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Box,
    Foci,
}

pub struct EllipseWays {
    kind: Kind,
    points: Vec<DVec2>,
    /// The sketch point each of them was clicked on.
    on: Vec<Option<Ref>>,
    foci_points: bool,
    cursor: DVec2,
    locks: Vec<(&'static str, f64)>,
}

/// The ellipse that fills the rectangle between two corners, its major axis
/// along the longer side.
fn in_box(p: DVec2, q: DVec2) -> Option<SketchEntity> {
    let half = (q - p).abs() / 2.0;
    if half.min_element() <= 1.0e-9 {
        return None;
    }
    let (major, minor) = if half.x >= half.y {
        (DVec2::new(half.x, 0.0), half.y)
    } else {
        (DVec2::new(0.0, half.y), half.x)
    };
    Some(SketchEntity::Ellipse {
        center: (p + q) / 2.0,
        major,
        minor,
        arc: None,
    })
}

/// The ellipse with the foci `f` and `g` through `p`.
fn by_foci(f: DVec2, g: DVec2, p: DVec2) -> Option<SketchEntity> {
    let half = (g - f) / 2.0;
    let a = (p.distance(f) + p.distance(g)) / 2.0;
    let minor = (a * a - half.length_squared()).max(0.0).sqrt();
    // A point between the foci leaves nothing across.
    if minor <= 1.0e-6 * a {
        return None;
    }
    Some(SketchEntity::Ellipse {
        center: (f + g) / 2.0,
        major: half.try_normalize()? * a,
        minor,
        arc: None,
    })
}

impl EllipseWays {
    pub fn new(kind: Kind) -> Self {
        EllipseWays {
            kind,
            points: Vec::new(),
            on: Vec::new(),
            foci_points: false,
            cursor: DVec2::ZERO,
            locks: Vec::new(),
        }
    }

    fn lock(&self, key: &str) -> Option<f64> {
        self.locks.iter().find(|l| l.0 == key).map(|l| l.1)
    }

    /// The corner opposite the first is awaited: it can be typed as a size.
    fn sizing(&self) -> bool {
        self.kind == Kind::Box && self.points.len() == 1
    }

    fn keys(&self) -> &'static [&'static str] {
        if self.sizing() {
            &[H, V, WIDTH, HEIGHT]
        } else {
            &[H, V]
        }
    }

    fn resolve(&self, cursor: DVec2) -> DVec2 {
        let along = |place, size, cursor: f64, from: f64| {
            let sized = self.lock(size).filter(|_| self.sizing());
            let away = if cursor >= from { 1.0 } else { -1.0 };
            (self.lock(place).or(sized.map(|v| from + away * v))).unwrap_or(cursor)
        };
        let from = self.points.first().copied().unwrap_or(cursor);
        DVec2::new(
            along(H, WIDTH, cursor.x, from.x),
            along(V, HEIGHT, cursor.y, from.y),
        )
    }

    fn determined(&self) -> bool {
        let has = |k| self.lock(k).is_some();
        (has(H) || has(WIDTH)) && (has(V) || has(HEIGHT))
    }

    fn ellipse(&self, q: DVec2) -> Option<SketchEntity> {
        match (self.kind, self.points.as_slice()) {
            (Kind::Box, &[p]) => in_box(p, q),
            (Kind::Foci, &[f, g]) => by_foci(f, g, q),
            _ => None,
        }
    }

    fn commit(&mut self, cx: &mut Cx, q: DVec2, snap: Option<Ref>) -> Flow {
        self.cursor = q;
        let last = self.points.len() + 1 == if self.kind == Kind::Box { 2 } else { 3 };
        if !last {
            if self.points.last().is_none_or(|p| p.distance(q) > 1.0e-9) {
                self.points.push(q);
                self.on.push(snap);
                self.locks.clear();
            }
            return Flow::Continue;
        }
        let (Some(curve), Some(sketch)) = (self.ellipse(q), cx.active_sketch) else {
            return Flow::Continue;
        };
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(sketch) else {
            return Flow::Finish;
        };
        let id = s.add(curve);
        s.set_role(
            id,
            match cx.element_mode {
                ElementRole::Axis => ElementRole::Standard,
                role => role,
            },
        );
        let own = Ref::curve(id);
        match self.kind {
            Kind::Box => {
                let size = (q - self.points[0]).abs();
                let level = size.x >= size.y;
                // Its axes stay along H and V, as the box had them.
                let line = own;
                auto_constraint::add(
                    s,
                    if level {
                        ConstraintKind::Horizontal { line }
                    } else {
                        ConstraintKind::Vertical { line }
                    },
                );
                for (key, value, major) in [(WIDTH, size.x, level), (HEIGHT, size.y, !level)] {
                    let Some(value) = met(value, self.lock(key)).map(|v| v / 2.0) else {
                        continue;
                    };
                    let ellipse = own;
                    s.constrain(if major {
                        ConstraintKind::SemiMajor { ellipse, value }
                    } else {
                        ConstraintKind::SemiMinor { ellipse, value }
                    });
                }
            }
            Kind::Foci => {
                // A focus on a point of the sketch stays there; the others
                // get a point when asked for.
                for (p, on) in self.points.iter().zip(&self.on) {
                    let on = on.filter(|t| !auto_constraint::is_curve(s, t));
                    let point = match on {
                        Some(point) => point,
                        None if self.foci_points => {
                            let made = s.add(SketchEntity::Point { p: *p });
                            s.set_role(made, ElementRole::Construction);
                            Ref::start(made)
                        }
                        None => continue,
                    };
                    let kind = ConstraintKind::Focus {
                        point,
                        ellipse: own,
                        second: false,
                    };
                    auto_constraint::add(s, kind);
                }
                if let Some(target) = snap.filter(|t| !auto_constraint::is_curve(s, t)) {
                    let (a, b) = (target, own);
                    auto_constraint::add(s, ConstraintKind::Coincident { a, b });
                }
            }
        }
        cx.selection.clear();
        Flow::Finish
    }
}

impl Command for EllipseWays {
    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Box => "ellipse_box",
            Kind::Foci => "ellipse_foci",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.kind, self.points.len()) {
            (Kind::Box, 0) => "prompt_ellipse_corner",
            (Kind::Box, _) => "prompt_ellipse_opposite",
            (Kind::Foci, 0) => "prompt_ellipse_focus",
            (Kind::Foci, 1) => "prompt_ellipse_focus_2",
            (Kind::Foci, _) => "prompt_ellipse_through",
        }
    }

    fn settings(&self) -> ToolSettings {
        let mut settings = ToolSettings::default();
        if self.kind == Kind::Foci {
            settings.rows.push(Field {
                key: FOCI_POINTS,
                value: FieldValue::Bool(self.foci_points),
            });
        }
        settings
    }

    fn row_help(&self, key: &str, lang: crate::i18n::Lang) -> String {
        match key {
            FOCI_POINTS => crate::i18n::tr(lang, "ellipse_keep_foci_help").to_owned(),
            _ => String::new(),
        }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        let (FOCI_POINTS, FieldValue::Bool(on)) = (key, value) else {
            return false;
        };
        self.foci_points = on;
        true
    }

    fn request(&self) -> Request {
        Request {
            point: true,
            ..Default::default()
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let q = self.resolve(p);
        let typed = self.lock(H).is_some() && self.lock(V).is_some();
        let clicked = cx.snapped.filter(|_| q == p);
        let snap = clicked.or_else(|| point_at(cx, q, typed));
        self.commit(cx, q, snap)
    }

    fn hover(&mut self, p: DVec2) {
        self.cursor = p;
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let q = self.resolve(self.cursor);
        match (self.ellipse(q), self.points.last()) {
            (Some(curve), _) => vec![curve],
            (None, Some(&p)) if p != q => vec![SketchEntity::Line { a: p, b: q }],
            _ => Vec::new(),
        }
    }

    fn live_fields(&self) -> Vec<LiveField> {
        let q = self.resolve(self.cursor);
        let size = (q - self.points.first().copied().unwrap_or(q)).abs();
        let value = |key| match key {
            H => q.x,
            V => q.y,
            WIDTH => size.x,
            _ => size.y,
        };
        let field = |&key: &&'static str| LiveField {
            key,
            value: FieldValue::Length(value(key)),
            locked: self.lock(key).is_some(),
        };
        self.keys().iter().map(field).collect()
    }

    fn set_live(&mut self, cx: &mut Cx, key: &str, value: Option<FieldValue>) -> Flow {
        let Some(&key) = self.keys().iter().find(|k| **k == key) else {
            return Flow::Continue;
        };
        // A place and a size along the same direction say the same thing.
        let other = match key {
            H => WIDTH,
            WIDTH => H,
            V => HEIGHT,
            _ => V,
        };
        self.locks.retain(|l| l.0 != key);
        if let Some(v) = typed_value(value, matches!(key, H | V)) {
            self.locks.retain(|l| l.0 != other);
            self.locks.push((key, v));
        }
        if self.determined() && !cx.live_hold {
            let p = self.resolve(self.cursor);
            let snap = point_at(cx, p, true);
            return self.commit(cx, p, snap);
        }
        Flow::Continue
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ellipse_keeps_the_sum_of_its_focal_distances() {
        let (f, g) = (DVec2::new(-10.0, 5.0), DVec2::new(20.0, 15.0));
        let p = DVec2::new(12.0, 40.0);
        let Some(SketchEntity::Ellipse {
            center,
            major,
            minor,
            ..
        }) = by_foci(f, g, p)
        else {
            unreachable!("an ellipse")
        };
        let sum = p.distance(f) + p.distance(g);
        let across = major.normalize().perp() * minor;
        for k in 0..36 {
            let (s, c) = (f64::from(k) * 0.17).sin_cos();
            let q = center + major * c + across * s;
            assert!((q.distance(f) + q.distance(g) - sum).abs() < 1e-9);
        }
        assert!(by_foci(f, g, (f + g) / 2.0).is_none());
    }
}
