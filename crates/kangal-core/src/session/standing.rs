// SPDX-License-Identifier: AGPL-3.0-or-later
//! What features draw over the model all the time, not only while their dialog
//! is open (docs/design/judge-skins.md): kept checks of surfaces. A drawing is
//! made anew when something it was read from changed, and never changes the
//! model. One that is not of the shape shown is grey.

use super::Session;
use crate::build::Shape;
use crate::command::{Cx, Overlay};
use crate::doc::{FeatureId, FeatureKind};
use crate::registry::registry;
use std::sync::Arc;

/// Makes the drawing of a feature from the model as it is; `None` when there is
/// nothing to look at any more.
pub type Standing = fn(&Cx, FeatureId) -> Option<Overlay>;

/// Which kind of feature draws, whether one is shown, and how it is made.
#[derive(Clone, Copy)]
pub struct StandingHooks {
    /// `FeatureKind::tag`.
    pub kind: &'static str,
    pub shown: fn(&FeatureKind) -> bool,
    pub draw: Standing,
}

/// All drawings together may take so long within an event where previews may
/// come later, ms.
const BUDGET: f64 = 30.0;

const GREY: [u8; 3] = [170, 170, 170];

/// What a drawing was read from: the feature itself, and the shape of what it
/// refers to; a plane or a point has none and is told by its definition.
#[derive(Clone)]
struct Key {
    kind: FeatureKind,
    read: Vec<Read>,
}

#[derive(Clone)]
enum Read {
    Shape(Shape),
    Kind(FeatureKind),
    Gone,
}

impl Key {
    fn of(cx: &Cx, kind: &FeatureKind) -> Key {
        let read = |f: FeatureId| match (cx.build.shape(f), cx.doc.feature(f)) {
            (Some(shape), _) => Read::Shape(shape.clone()),
            (None, Some(f)) => Read::Kind(f.kind.clone()),
            (None, None) => Read::Gone,
        };
        Key {
            kind: kind.clone(),
            read: kind.depends_on().into_iter().map(read).collect(),
        }
    }

    fn same(&self, other: &Key) -> bool {
        self.kind == other.kind
            && self.read.len() == other.read.len()
            && (self.read.iter().zip(&other.read)).all(|p| match p {
                (Read::Shape(a), Read::Shape(b)) => Shape::ptr_eq(a, b),
                (Read::Kind(a), Read::Kind(b)) => a == b,
                (Read::Gone, Read::Gone) => true,
                _ => false,
            })
    }
}

struct Drawing {
    id: FeatureId,
    key: Key,
    overlay: Overlay,
    /// It is of the state before.
    old: bool,
    /// Its feature is hidden: kept for when it is shown again.
    hidden: bool,
    /// ms.
    took: f64,
}

/// The drawings of a session.
#[derive(Default)]
pub(super) struct Drawings {
    all: Vec<Drawing>,
    /// All of them, as the view shows them.
    together: Overlay,
}

fn greyed(o: &Overlay) -> Overlay {
    Overlay {
        shaded: Arc::new(o.shaded.iter().map(|(p, _)| (*p, [GREY; 3])).collect()),
        coloured: o.coloured.iter().map(|(p, _)| (*p, GREY)).collect(),
        // Numbers of another shape would be wrong ones.
        ..Overlay::default()
    }
}

impl Drawings {
    fn put_together(&mut self) {
        let mut out = Overlay::default();
        let mut shaded = Vec::new();
        for d in self.all.iter().filter(|d| !d.hidden) {
            let o = if d.old {
                greyed(&d.overlay)
            } else {
                d.overlay.clone()
            };
            // One map of colours: two over each other say nothing.
            if shaded.is_empty() {
                shaded.extend(o.shaded.iter().copied());
            }
            out.points.extend(o.points);
            out.lines.extend(o.lines);
            out.labels.extend(o.labels);
            out.curves.extend(o.curves);
            out.coloured.extend(o.coloured);
        }
        out.shaded = Arc::new(shaded);
        self.together = out;
    }
}

impl Session {
    /// Brings the standing drawings up to the model. `later`: what would take
    /// long is left grey until the preview that is due follows.
    pub(super) fn follow_standing(&mut self, later: bool) {
        let hooks = registry().standing();
        if hooks.is_empty() {
            return;
        }
        let editing = self.editing();
        let mut wanted = Vec::new();
        for f in &self.cx.doc.state.features {
            let Some(hook) = hooks.iter().find(|h| h.kind == f.kind.tag()) else {
                continue;
            };
            if (hook.shown)(&f.kind) && editing != Some(f.id) {
                wanted.push((f.id, f.hidden, hook.draw, Key::of(&self.cx, &f.kind)));
            }
        }
        if wanted.is_empty() && self.standing.all.is_empty() {
            return;
        }
        let mut before = std::mem::take(&mut self.standing.all);
        let mut all = Vec::new();
        let mut left = BUDGET;
        for (id, hidden, draw, key) in wanted {
            let known = before.iter().position(|d| d.id == id);
            let was = known.map(|k| before.swap_remove(k));
            // A hidden one costs nothing; it is brought up when shown again.
            if hidden {
                all.extend(was.map(|d| Drawing { hidden, ..d }));
                continue;
            }
            if let Some(d) = was {
                if !d.old && d.key.same(&key) {
                    all.push(Drawing { hidden, ..d });
                } else if later && d.took > left {
                    all.push(Drawing {
                        hidden,
                        old: true,
                        ..d
                    });
                } else if let Some(next) = self.drawn(id, draw, key) {
                    left -= next.took;
                    all.push(next);
                } else {
                    // Its element is gone: the last picture stays, grey.
                    all.push(Drawing {
                        hidden,
                        old: true,
                        ..d
                    });
                }
            } else if let Some(next) = self.drawn(id, draw, key) {
                left -= next.took;
                all.push(next);
            }
        }
        self.standing.all = all;
        self.standing.put_together();
    }

    fn drawn(&self, id: FeatureId, draw: Standing, key: Key) -> Option<Drawing> {
        // Without a clock every one counts as quick.
        let now = || crate::platform::now_ms().unwrap_or(0.0);
        let start = now();
        let overlay = draw(&self.cx, id)?;
        // A stopped one is no answer.
        if kangal_kernel::interrupt::stopped() {
            return None;
        }
        Some(Drawing {
            id,
            key,
            overlay,
            old: false,
            hidden: false,
            took: now() - start,
        })
    }

    /// `own`, what the running command draws, over the kept checks.
    pub(super) fn over_standing(&self, own: Overlay) -> Overlay {
        let all = &self.standing.together;
        if all.is_empty() {
            return own;
        }
        let mut out = all.clone();
        // The map of the running command is the one asked for now.
        if !own.shaded.is_empty() {
            out.shaded = own.shaded;
        }
        out.points.extend(own.points);
        out.lines.extend(own.lines);
        out.labels.extend(own.labels);
        out.curves.extend(own.curves);
        out.coloured.extend(own.coloured);
        // Handles keep their index: only commands have them.
        out.handles = own.handles;
        out.symbols = own.symbols;
        out.legend = own.legend;
        out
    }
}
