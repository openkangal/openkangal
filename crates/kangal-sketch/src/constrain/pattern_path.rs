// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of copies kept at even steps along a curve of the sketch
//! (`PatternLayout::Curve`, docs/design/sketch-options.md): each point of a
//! copy is where the curve as it stands now puts it.

use super::free_curve;
use super::model::Model;
use crate::curve_steps::Run;
use crate::sketch::{CurveStep, Ref, SketchEntity};
use glam::DVec2;
use kangal_solve::{Kind, Numeric, ParamId, Point};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

/// Value sets kept: enough for the central differences of one step.
const KEPT: usize = 1024;

/// How the copies stand on the curve.
#[derive(Clone, Copy)]
pub(super) struct Layout {
    pub curve: Ref,
    pub step: CurveStep,
    pub reversed: bool,
    pub turned: bool,
    /// The original stands one step from where the curve starts.
    pub inset: bool,
}

/// The curve with some values, and where the original stands on it.
struct Stand {
    run: Run,
    at: f64,
}

impl Stand {
    /// The step from one copy to the next, along the curve's own way.
    fn step(&self, l: &Layout) -> f64 {
        let length = self.run.length();
        let step = match l.step {
            CurveStep::Length(v) => v,
            CurveStep::Share(parts) => {
                let parts = f64::from(parts.max(1));
                if self.run.closed() || l.inset {
                    length / parts
                } else if l.reversed {
                    self.at / parts
                } else {
                    (length - self.at) / parts
                }
            }
        };
        if l.reversed {
            -step
        } else {
            step
        }
    }

    /// The point and the direction at length `s`; past an end the curve
    /// goes straight on, so that a copy there still has a place.
    fn place(&self, s: f64) -> (DVec2, DVec2) {
        let length = self.run.length();
        let on = if self.run.closed() {
            s
        } else {
            s.clamp(0.0, length)
        };
        let dir = self.run.direction(on);
        let at = self.run.at(on).unwrap_or_default();
        (at + dir * (s - on), dir)
    }

    /// Where `p` goes at `k` steps, and how far it turns.
    fn image(&self, l: &Layout, k: f64, p: DVec2) -> (DVec2, DVec2) {
        let (foot, u) = self.place(self.at);
        let (to, v) = self.place(self.at + k * self.step(l));
        if !l.turned {
            return (p + (to - foot), DVec2::X);
        }
        let turn = DVec2::new(u.dot(v), u.perp_dot(v));
        (to + turn.rotate(p - foot), turn)
    }

    /// How far the original is from one step past the curve's start.
    fn off_start(&self, l: &Layout) -> f64 {
        let step = self.step(l).abs();
        let wanted = if l.reversed {
            self.run.length() - step
        } else {
            step
        };
        self.at - wanted
    }
}

/// The stands of one curve, by the values of the curve and the original's
/// first point.
struct Stands {
    template: SketchEntity,
    known: Mutex<HashMap<Vec<u64>, Option<Arc<Stand>>>>,
}

impl Stands {
    fn get(&self, curve: &[f64], anchor: DVec2) -> Option<Arc<Stand>> {
        let key: Vec<u64> = (curve.iter())
            .chain(&anchor.to_array())
            .map(|v| v.to_bits())
            .collect();
        let mut known = self.known.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(stand) = known.get(&key) {
            return stand.clone();
        }
        let stand = entity(&self.template, curve)
            .and_then(|c| Run::of(&c))
            .map(|run| {
                let at = run.nearest(anchor);
                Arc::new(Stand { run, at })
            });
        if known.len() >= KEPT {
            known.clear();
        }
        known.insert(key, stand.clone());
        stand
    }
}

/// A curve like `template` from the values of its unknowns.
fn entity(template: &SketchEntity, v: &[f64]) -> Option<SketchEntity> {
    let at = |i: usize| DVec2::new(v[i], v[i + 1]);
    Some(match template {
        SketchEntity::Line { .. } => SketchEntity::Line { a: at(0), b: at(2) },
        SketchEntity::Circle { .. } => SketchEntity::Circle {
            center: at(0),
            radius: v[2].abs(),
        },
        SketchEntity::Arc { .. } => SketchEntity::Arc {
            center: at(0),
            start: at(3),
            end: at(5),
        },
        other => return free_curve::entity_from_values(other, v),
    })
}

/// The kind of curve element `r` is, for [`entity`].
fn template(m: &Model, r: &Ref) -> Option<SketchEntity> {
    let id = r.element()?;
    if let Some(free) = m.free.iter().find(|f| f.0 == id) {
        return Some(free.1.clone());
    }
    let zero = DVec2::ZERO;
    match m.unknowns(id)?.len() {
        4 if !m.infinite.contains(&id) => Some(SketchEntity::Line { a: zero, b: zero }),
        3 => Some(SketchEntity::Circle {
            center: zero,
            radius: 1.0,
        }),
        7 => Some(SketchEntity::Arc {
            center: zero,
            start: zero,
            end: zero,
        }),
        _ => None,
    }
}

/// The unknowns of one numeric equation, each once.
#[derive(Default, Clone)]
struct Slots(Vec<ParamId>);

impl Slots {
    fn slot(&mut self, p: ParamId) -> usize {
        match self.0.iter().position(|q| *q == p) {
            Some(i) => i,
            None => {
                self.0.push(p);
                self.0.len() - 1
            }
        }
    }

    fn point(&mut self, p: Point) -> [usize; 2] {
        [self.slot(p.0), self.slot(p.1)]
    }
}

/// The copies along one curve.
pub(super) struct Path {
    layout: Layout,
    stands: Arc<Stands>,
    /// The curve's unknowns first, then the original's first point.
    slots: Slots,
    curve: Vec<usize>,
    anchor: [usize; 2],
}

impl Path {
    pub(super) fn new(m: &Model, layout: Layout, anchor: Point) -> Option<Path> {
        let mut slots = Slots::default();
        let unknowns = m.unknowns(layout.curve.element()?)?;
        let curve = unknowns.iter().map(|&p| slots.slot(p)).collect();
        let anchor = slots.point(anchor);
        Some(Path {
            stands: Arc::new(Stands {
                template: template(m, &layout.curve)?,
                known: Mutex::default(),
            }),
            layout,
            slots,
            curve,
            anchor,
        })
    }

    /// An equation over the stand of the curve, the original's first point
    /// and `slots`' other values.
    fn equation(
        &self,
        slots: Slots,
        f: impl Fn(&Stand, DVec2, &[f64]) -> f64 + Send + Sync + 'static,
    ) -> Kind {
        let (curve, anchor) = (self.curve.clone(), self.anchor);
        let stands = self.stands.clone();
        Kind::Numeric {
            params: slots.0,
            f: Numeric(Arc::new(move |v: &[f64]| {
                let c: Vec<f64> = curve.iter().map(|&i| v[i]).collect();
                let a = DVec2::new(v[anchor[0]], v[anchor[1]]);
                stands.get(&c, a).map_or(0.0, |s| f(&s, a, v))
            })),
        }
    }

    /// The copy `q` of point `p` at `k` steps is where it belongs.
    pub(super) fn pair(&self, k: i32, p: Point, q: Point) -> Vec<Kind> {
        let layout = self.layout;
        (0..2)
            .map(|axis| {
                let mut slots = self.slots.clone();
                let from = slots.point(p);
                let to = slots.slot(if axis == 0 { q.0 } else { q.1 });
                self.equation(slots, move |s, _, v| {
                    let p = DVec2::new(v[from[0]], v[from[1]]);
                    let (at, _) = s.image(&layout, f64::from(k), p);
                    v[to] - at[axis]
                })
            })
            .collect()
    }

    /// The end `q` of a copied arc around `d` lies in the direction the end
    /// `p` around `c` has, turned with the copy.
    pub(super) fn ray(&self, k: i32, (c, p): (Point, Point), (d, q): (Point, Point)) -> Kind {
        let layout = self.layout;
        let mut slots = self.slots.clone();
        let own = [slots.point(c), slots.point(p)];
        let copy = [slots.point(d), slots.point(q)];
        self.equation(slots, move |s, a, v| {
            let way = |[c, p]: [[usize; 2]; 2]| {
                DVec2::new(v[p[0]], v[p[1]]) - DVec2::new(v[c[0]], v[c[1]])
            };
            let (_, turn) = s.image(&layout, f64::from(k), a);
            let wanted = turn.rotate(way(own)).normalize_or_zero();
            wanted.perp_dot(way(copy))
        })
    }

    /// The original stands one step from where the curve starts.
    pub(super) fn inset(&self) -> Option<Kind> {
        let layout = self.layout;
        layout
            .inset
            .then(|| self.equation(self.slots.clone(), move |s, _, _| s.off_start(&layout)))
    }
}
