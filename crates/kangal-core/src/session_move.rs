// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moving components with the mouse (docs/design/assembly.md "Moving
//! components"): a drag of the placed compass, or of a component while
//! Manipulation runs. Front ends report the drag as rays from the eye
//! through the cursor (`move_start`, `move_drag`, `move_end`) and the
//! compass dropped somewhere (`drop_compass`); what moves, how, and
//! whether it may, is decided here. Each drag is one undo step.

use crate::asm_flexible::{inner_of, AsBuilt};
use crate::clash::Watch;
use crate::command::SelItem;
use crate::compass::{DragRules, Handle, Motion, Placed};
use crate::doc::FeatureId;
use crate::drag_snap::{Catches, Elements};
use crate::naming::SubRef;
use crate::product::{component_of, part_of, ComponentId, Product};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::geom::Ray;
use kangal_kernel::transform::Transform;

/// What a drag in the view took hold of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grab {
    /// A handle of the compass placed on components.
    Compass(Handle),
    /// A component under the cursor (while Manipulation runs).
    Model,
}

/// A drag that moves components.
#[derive(Clone, Debug)]
pub(crate) struct Drag {
    motion: Motion,
    /// The point of the motion's geometry the press took.
    grab: DVec3,
    /// The components moved and where each was at the press.
    start: Vec<(ComponentId, Transform)>,
    /// The compass at the press (it goes with what it moves).
    compass: Option<Placed>,
    /// The undo depth before the drag's step.
    depth: usize,
    moved: bool,
    rules: DragRules,
    /// The faces and axes it catches on, with `DragRules::snap`.
    catches: Option<Snaps>,
    /// Where the components were last placed without a clash (Stop on
    /// clash goes back towards there).
    last: Vec<(ComponentId, Transform)>,
    /// A linkage: the component taken hold of, where on it, and how far one
    /// round of the solver may pull.
    pull: Option<Pull>,
}

/// What a drag of a linkage holds (`DragRules::linkage`).
#[derive(Clone, Copy, Debug)]
struct Pull {
    component: ComponentId,
    /// The point in the component's own coordinates, and where it was.
    local: DVec3,
    from: DVec3,
    reach: f64,
}

/// What a drag catches on, and which face of the view each tag is.
#[derive(Clone, Debug)]
struct Snaps {
    catches: Catches,
    /// The first tag of each solid that stays, in order.
    faces: Vec<(usize, FeatureId)>,
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Moves {
    drag: Option<Drag>,
    /// The parts the last drag step found clashing (highlighted).
    pub clashing: Vec<ComponentId>,
    /// The face the last drag step caught on (highlighted).
    pub caught: Option<SelItem>,
    /// How near a catch must be, in millimetres of the model.
    reach: Option<f64>,
}

/// The reach of a catch where the front end does not say one, mm.
const REACH: f64 = 2.0;

/// The components of `on` that no other one of `on` holds (moving the
/// holder moves them already).
fn outermost(p: &Product, on: &[ComponentId]) -> Vec<ComponentId> {
    let held = |c: ComponentId| {
        let mut at = c;
        while let Some(parent) = p.parent_of(at) {
            if on.contains(&parent) {
                return true;
            }
            at = parent;
        }
        false
    };
    let mut out: Vec<ComponentId> = on.iter().copied().filter(|&c| !held(c)).collect();
    out.dedup();
    out
}

impl Session {
    /// The compass placed on components; `None` while it is in the corner
    /// of the view.
    pub fn compass(&self) -> Option<&Placed> {
        self.cx.compass.as_ref()
    }

    /// Whether a primary drag on the model is the running command's move
    /// of a component (Manipulation): front ends report it with
    /// `move_start(Grab::Model, ..)` instead of a selection trap.
    pub fn drags_components(&self) -> bool {
        self.active
            .as_ref()
            .is_some_and(|c| c.drag_motion(&self.cx, DVec3::ZERO).is_some())
    }

    /// The component of the active product that `ray` meets first (inside
    /// a flexible instance the instance's own, `asm_flexible::inner_id`),
    /// where, and the normal of the face there.
    pub fn component_at(&self, ray: &Ray) -> Option<(ComponentId, DVec3, DVec3)> {
        let p = self.cx.doc.product()?;
        let ray = Ray {
            origin: ray.origin,
            dir: ray.dir.try_normalize()?,
        };
        let owner = self.cx.constraints.active;
        let mut best: Option<(f64, ComponentId, DVec3)> = None;
        for s in self.visible().solids {
            let c = component_of(s.feature);
            if p.component(c).is_none() {
                continue;
            }
            if let Some((d, i)) = s.index.raycast(&s.mesh, &ray) {
                if best.is_none_or(|b| d < b.0) {
                    let path = self.cx.constraints.paths.path(part_of(s.feature));
                    let c = p.mover(owner, c, path).filter(|m| inner_of(*m).is_some());
                    let c = c.unwrap_or(component_of(s.feature));
                    best = Some((d, c, s.mesh.tri(i).normal));
                }
            }
        }
        best.map(|(d, c, n)| (c, ray.origin + ray.dir * d, n))
    }

    /// The centre of the box around what the view shows of component `c`
    /// and the components below it.
    pub fn component_centre(&self, c: ComponentId) -> Option<DVec3> {
        let p = self.cx.doc.product()?;
        let parts = AsBuilt::of(&self.cx)?.parts(p, c);
        let mut bounds: Option<(DVec3, DVec3)> = None;
        for s in self.visible().solids {
            if !parts.contains(&part_of(s.feature)) {
                continue;
            }
            if let Some((l, h)) = s.mesh.bounds() {
                bounds = Some(bounds.map_or((l, h), |(lo, hi)| (lo.min(l), hi.max(h))));
            }
        }
        bounds.map(|(lo, hi)| (lo + hi) / 2.0)
    }

    /// A drag begins with `ray` through the cursor at the press. Returns
    /// whether it moves components: a handle of the placed compass that
    /// moves (an arrow, an arc, the plane), or a component under the
    /// cursor while Manipulation runs. A fixed component (or one holding a
    /// fixed one) moves too: a Fix in space puts it back at
    /// the next Update.
    pub fn move_start(&mut self, grab: Grab, ray: &Ray) -> bool {
        self.move_start_with(grab, ray, false)
    }

    /// `move_start` with Shift held or not: a compass drag with Shift
    /// moves within the freedom the constraints leave (a
    /// plain one moves freely until the next Update).
    pub fn move_start_with(&mut self, grab: Grab, ray: &Ray, shift: bool) -> bool {
        self.moves.drag = None;
        if self.cx.doc.is_product() && self.refuses_edit() {
            return false;
        }
        let Some(p) = self.cx.doc.product() else {
            return false;
        };
        let (motion, at, on) = match grab {
            Grab::Compass(handle) => {
                let Some(c) = self.cx.compass.clone() else {
                    return false;
                };
                let Some(m) = c.motion(handle) else {
                    return false;
                };
                (m, c.origin, c.on)
            }
            Grab::Model => {
                let Some((hit, at, _)) = self.component_at(ray) else {
                    return false;
                };
                // What moves is the component just below the active
                // product (a sub-product moves whole); one
                // outside the active product does not move.
                let Some(top) = p.child_in(self.cx.constraints.active, hit) else {
                    return false;
                };
                let centre = self.component_centre(top).unwrap_or(at);
                let Some(command) = self.active.as_ref() else {
                    return false;
                };
                match command.drag_motion(&self.cx, centre) {
                    Some(Ok(m)) => (m, at, vec![top]),
                    Some(Err(key)) => {
                        self.error = Some(key);
                        return false;
                    }
                    None => return false,
                }
            }
        };
        // Manipulation's rows, kept for compass drags; those respect the
        // constraints with Shift alone.
        if let Some(rules) = self.active.as_ref().and_then(|c| c.drag_rules()) {
            self.cx.constraints.drag = rules;
        }
        let mut rules = self.cx.constraints.drag;
        if matches!(grab, Grab::Compass(_)) {
            rules.respect = shift;
        }
        self.moves.clashing.clear();
        self.moves.caught = None;
        let linked = matches!(grab, Grab::Model) && rules.linkage;
        let reach = linked.then(|| self.view_size() / 10.0);
        let p = self.cx.doc.product().expect("a product");
        let pull = reach.and_then(|reach| {
            let component = *on.first()?;
            Some(Pull {
                component,
                local: p.world(component)?.inverse().point(at),
                from: at,
                reach,
            })
        });
        // What a Fix Together holds with a moved component goes along.
        let owner = self.cx.constraints.active;
        let mut grouped = on.clone();
        for &c in &on {
            if let Some(top) = p.child_in(owner, c) {
                for k in crate::asm_constraint::together(p, owner, top) {
                    if !grouped.contains(&k) {
                        grouped.push(k);
                    }
                }
            }
        }
        let on = outermost(p, &grouped);
        if on.is_empty() {
            return false;
        }
        let Some(grab) = motion.grab(at, ray) else {
            return false;
        };
        let start: Vec<(ComponentId, Transform)> =
            on.iter().filter_map(|&c| Some((c, p.world(c)?))).collect();
        let start2 = start.clone();
        let catches = rules.snap.then(|| self.snaps(motion, &start)).flatten();
        let depth = self.cx.doc.undo_depth();
        self.cx.doc.checkpoint();
        self.moves.drag = Some(Drag {
            motion,
            grab,
            start,
            compass: self.cx.compass.clone(),
            depth,
            moved: false,
            rules,
            catches,
            last: start2,
            pull,
        });
        true
    }

    /// The largest side of the box around what the view shows, mm.
    fn view_size(&self) -> f64 {
        let solids = self.visible().solids;
        let boxes = solids.iter().filter_map(|s| s.mesh.bounds());
        let all = boxes.reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)));
        all.map_or(100.0, |(lo, hi)| (hi - lo).max_element())
    }

    /// The cursor of a drag taken by `move_start` is on `ray` now: the
    /// components (and the compass on them) follow.
    pub fn move_drag(&mut self, ray: &Ray) {
        let Some(drag) = &self.moves.drag else {
            return;
        };
        let Some(t) = drag.motion.transform(drag.grab, ray) else {
            return;
        };
        let (t, caught) = self.settled(drag, &t);
        self.moves.caught = caught;
        self.move_by(&t);
    }

    /// How near, in millimetres of the model, a drag must come to a face or
    /// an axis to catch on it: a few pixels, which the view knows.
    pub fn move_reach(&mut self, reach: f64) {
        self.moves.reach = Some(reach);
    }

    /// The face a drag has caught on, for the view to highlight.
    pub fn caught(&self) -> Option<&SelItem> {
        self.moves.caught.as_ref()
    }

    /// The motion `t` of the cursor as the rules of `drag` take it: onto a
    /// face or an axis near by, else in whole steps.
    fn settled(&self, drag: &Drag, t: &Transform) -> (Transform, Option<SelItem>) {
        let arm = match drag.motion {
            Motion::About { origin, .. } => drag.grab.distance(origin),
            _ => 0.0,
        };
        let reach = self.moves.reach.unwrap_or(REACH);
        let hit = drag
            .catches
            .as_ref()
            .and_then(|s| Some((s, s.catches.nearest(t, reach, arm)?)));
        let Some((snaps, (t, tag))) = hit else {
            return (drag.motion.in_steps(t, &drag.rules.steps), None);
        };
        let face = snaps.faces.iter().rev().find(|(first, _)| *first <= tag);
        let item = face.and_then(|(first, feature)| {
            let shape = self.cx.build.shape(*feature)?;
            Some(SelItem::Sub {
                feature: *feature,
                name: shape.name_of(SubRef::Face(tag - first)),
            })
        });
        (t, item)
    }

    /// The faces and axes the components `start` can catch on, in `motion`,
    /// among those of the other components shown.
    fn snaps(&self, motion: Motion, start: &[(ComponentId, Transform)]) -> Option<Snaps> {
        let p = self.cx.doc.product()?;
        let built = AsBuilt::of(&self.cx)?;
        let mut moved: Vec<(u64, Transform)> = Vec::new();
        for (c, at) in start {
            let delta = built.placed.world(*c)?.inverse().then(at);
            moved.extend(built.parts(p, *c).into_iter().map(|part| (part, delta)));
        }
        let (mut mine, mut others) = (Elements::default(), Elements::default());
        let mut faces = Vec::new();
        let mut next = 0;
        for s in self.visible().solids {
            let part = part_of(s.feature);
            if let Some((_, delta)) = moved.iter().find(|(m, _)| *m == part) {
                mine.add(&s.solid, delta, 0);
                continue;
            }
            // The view may stand behind the placements by a move.
            let c = component_of(s.feature);
            let delta = match (built.placed.world(c), p.world(c)) {
                (Some(was), Some(now)) => was.inverse().then(&now),
                _ => Transform::identity(),
            };
            others.add(&s.solid, &delta, next);
            faces.push((next, s.feature));
            next += s.solid.faces.len();
        }
        Some(Snaps {
            catches: Catches::new(motion, &mine, &others),
            faces,
        })
    }

    /// Moves the components of the drag from where they were at the press
    /// by the rigid motion `t` (in the frame of the product).
    fn move_by(&mut self, t: &Transform) {
        let Some(drag) = &mut self.moves.drag else {
            return;
        };
        drag.moved = true;
        let start = drag.start.clone();
        let DragRules { respect, watch, .. } = drag.rules;
        let last = drag.last.clone();
        let mut compass = drag.compass.as_ref().map(|c| c.moved(t));
        let mut placed = Vec::new();
        let pull = drag.pull;
        if let Some(pull) = pull {
            // From where the linkage is now, so that it stays on its way of
            // closing. Where it cannot go it waits.
            placed = self.pulled(&pull, t.point(pull.from)).unwrap_or_default();
            if placed.is_empty() {
                return;
            }
            compass = drag_compass_with(&self.moves.drag, &placed);
            // Where those that came along were, for a stop at a clash.
            if let (Some(d), Some(p)) = (&mut self.moves.drag, self.cx.doc.product()) {
                for (c, _) in &placed {
                    if d.last.iter().all(|l| l.0 != *c) {
                        d.last.extend(p.world(*c).map(|at| (*c, at)));
                    }
                }
            }
        }
        let last = match &self.moves.drag {
            Some(d) => d.last.clone(),
            None => last,
        };
        for (c, at) in start.iter().filter(|_| pull.is_none()) {
            let wanted = at.then(t);
            if !respect {
                placed.push((*c, wanted));
            } else if let Some(near) = crate::asm_constraint::within_freedom(&self.cx, *c, &wanted)
            {
                placed.push((*c, near));
            }
        }
        if watch != Watch::Off {
            let stopped = self.watch_clash(watch, &last, &mut placed);
            if stopped.is_some() {
                // The compass stops with what it moves.
                let kept = start.first().and_then(|(c, at)| {
                    let to = placed.iter().find(|p| p.0 == *c)?;
                    Some(at.inverse().then(&to.1))
                });
                if let Some(kept) = kept {
                    compass = self
                        .moves
                        .drag
                        .as_ref()
                        .and_then(|d| d.compass.as_ref())
                        .map(|c| c.moved(&kept));
                }
            }
        }
        if let Some(d) = &mut self.moves.drag {
            for (c, at) in &placed {
                if let Some(l) = d.last.iter_mut().find(|l| l.0 == *c) {
                    l.1 = *at;
                }
            }
        }
        if let Some(p) = self.cx.doc.product_mut() {
            for (c, at) in &placed {
                p.set_world(*c, at);
            }
        }
        if compass.is_some() {
            self.cx.compass = compass;
        }
    }

    /// Where the components go when the grip of `pull` is drawn to `target`.
    fn pulled(&self, pull: &Pull, target: DVec3) -> Option<Vec<(ComponentId, Transform)>> {
        let now = self.cx.doc.product()?.world(pull.component)?;
        let grip = now.point(pull.local);
        crate::asm_linkage::pulled(&self.cx, pull.component, grip, target, pull.reach)
    }

    /// Clash detection for a drag step that would put the components at
    /// `placed`: notes the parts that clash (Show clash); with Stop on
    /// clash, takes `placed` back towards `last` (the last placements
    /// without a clash) to just before the clash, and returns the fraction
    /// of the step that was kept (from the press, for the compass).
    fn watch_clash(
        &mut self,
        watch: Watch,
        last: &[(ComponentId, Transform)],
        placed: &mut [(ComponentId, Transform)],
    ) -> Option<f64> {
        let p = self.cx.doc.product()?;
        let built = AsBuilt::of(&self.cx)?;
        let hits = |at: &[(ComponentId, Transform)]| {
            crate::clash::clashes_after(p, &built, at, crate::clash::DEFAULT_SAG)
        };
        let found = hits(placed);
        // Pairs that clashed already where the step starts do not stop it
        // (the parts could never be taken apart otherwise).
        let before = if watch == Watch::Stop {
            hits(last)
        } else {
            Vec::new()
        };
        let new = |list: &[(ComponentId, ComponentId)]| list.iter().any(|k| !before.contains(k));
        let mut parts: Vec<ComponentId> = found.iter().flat_map(|(a, b)| [*a, *b]).collect();
        parts.sort_unstable();
        parts.dedup();
        let mut kept = None;
        if watch == Watch::Stop && new(&found) {
            let from = |c: ComponentId, to: &Transform| {
                last.iter().find(|l| l.0 == c).map_or(*to, |l| l.1)
            };
            let at = |s: f64| -> Vec<(ComponentId, Transform)> {
                placed
                    .iter()
                    .map(|(c, to)| (*c, crate::clash::between(&from(*c, to), to, s)))
                    .collect()
            };
            // The furthest fraction of the step that stays clear.
            let (mut lo, mut hi) = (0.0, 1.0);
            for _ in 0..12 {
                let mid = 0.5 * (lo + hi);
                if !new(&hits(&at(mid))) {
                    lo = mid;
                } else {
                    hi = mid;
                }
            }
            let clear = at(lo);
            placed.copy_from_slice(&clear);
            kept = Some(lo);
        }
        self.moves.clashing = parts;
        kept
    }

    /// The parts the drag found clashing (Show clash, Stop on clash):
    /// the view highlights them.
    pub fn clashing(&self) -> &[ComponentId] {
        &self.moves.clashing
    }

    /// The drag ended. A drag that moved nothing leaves no undo step.
    pub fn move_end(&mut self) {
        let Some(drag) = self.moves.drag.take() else {
            return;
        };
        self.moves.clashing.clear();
        self.moves.caught = None;
        let unchanged = !drag.moved
            || drag.start.iter().all(|(c, at)| {
                self.cx
                    .doc
                    .product()
                    .and_then(|p| p.world(*c))
                    .is_some_and(|now| {
                        now.rot.abs_diff_eq(at.rot, 1e-12)
                            && now.translation.abs_diff_eq(at.translation, 1e-12)
                    })
            });
        if unchanged {
            self.cx.doc.roll_back_to(drag.depth);
        } else {
            let mut on: Vec<ComponentId> = drag.start.iter().map(|(c, _)| *c).collect();
            // What came along with a linkage has a new place too.
            let came = drag.last.iter().map(|(c, _)| *c);
            let came: Vec<ComponentId> = came.filter(|c| !on.contains(c)).collect();
            on.extend(came);
            self.record_places(&on);
        }
        if self.cx.compass.is_some() && self.cx.compass != drag.compass {
            self.record_compass();
        }
    }

    /// Whether a drag of components is under way.
    pub fn moving(&self) -> bool {
        self.moves.drag.is_some()
    }

    /// The base of the compass was dropped where `ray` points (`None`:
    /// off the view). On a component of the active product, the compass is
    /// placed on that face and moves the component (the one just below
    /// the active product); elsewhere it goes back to the corner of the view.
    pub fn drop_compass(&mut self, ray: Option<&Ray>) {
        let hit = ray.and_then(|r| self.component_at(r));
        self.cx.compass = hit.and_then(|(c, at, normal)| {
            let top = self
                .cx
                .doc
                .product()?
                .child_in(self.cx.constraints.active, c)?;
            Some(Placed::facing(at, normal, vec![top]))
        });
        self.record_compass();
    }

    /// A double-click on the compass: its dialog (Edit Compass), where
    /// the command is available. Returns whether it opened.
    pub fn edit_compass(&mut self) -> bool {
        self.enabled("compass_edit") && self.run("compass_edit")
    }

    /// The compass goes back to the corner of the view (View > Reset
    /// Compass).
    pub fn reset_compass(&mut self) {
        self.cx.compass = None;
        self.record_compass();
    }
}

/// The compass of a drag, moved as the component it is on is in `placed`.
fn drag_compass_with(drag: &Option<Drag>, placed: &[(ComponentId, Transform)]) -> Option<Placed> {
    let drag = drag.as_ref()?;
    let compass = drag.compass.as_ref()?;
    let on = drag.start.iter().find(|(c, _)| compass.on.contains(c))?;
    let to = placed.iter().find(|(c, _)| *c == on.0)?;
    Some(compass.moved(&on.1.inverse().then(&to.1)))
}

/// Moves the components the compass is on by `t` at once (the compass
/// dialog's buttons), as one undo step, the compass with them. Returns the
/// i18n key of why not, if they cannot move.
#[doc(hidden)]
pub fn move_compass_by(cx: &mut crate::command::Cx, t: &Transform) -> Result<(), &'static str> {
    if let Some(why) = cx.read_only {
        return Err(why);
    }
    let Some(c) = cx.compass.clone() else {
        return Err("err_compass_on_nothing");
    };
    let Some(p) = cx.doc.product() else {
        return Err("err_compass_on_nothing");
    };
    let on = outermost(p, &c.on);
    if on.is_empty() {
        return Err("err_compass_on_nothing");
    }
    let start: Vec<(ComponentId, Transform)> =
        on.iter().filter_map(|&k| Some((k, p.world(k)?))).collect();
    cx.doc.checkpoint();
    if let Some(p) = cx.doc.product_mut() {
        for (k, at) in &start {
            p.set_world(*k, &at.then(t));
        }
    }
    cx.compass = Some(c.moved(t));
    Ok(())
}
