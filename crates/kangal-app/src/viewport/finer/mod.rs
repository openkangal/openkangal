// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round shapes as smooth as they are looked at (docs/design/
//! view-display.md §7, "Smooth by itself").
//!
//! Every frame says how many pixels a millimetre of each body has; from it
//! the rule of the core (`ViewSettings::fineness`) says how fine its mesh
//! has to be. A mesh that is missing is made beside the window; until it is
//! there the one that is there is drawn, so nothing flickers. A mesh
//! belongs to the shape and not to its place: the screws of a product share
//! one.
//!
//! These meshes are for drawing, and to find the face under the cursor where
//! it is drawn. Exact edges are picked as they are (curves.rs); measures and
//! files never see any of this.

mod fast;
mod placed;
mod preview;
mod work;

use super::{Built, Camera, Mesh};
use eframe::egui::{Context, Pos2, Rect};
use kangal_core::kernel::brep::Solid;
use kangal_core::session::{Session, Visible};
use kangal_core::view_settings::{drawn, drawn_shape, worth_a_look, Drawn, Fineness, ViewSettings};
use kangal_core::DVec3;
pub(super) use placed::Placement;
use std::borrow::Cow;
use std::collections::HashMap;
use std::sync::Arc;
pub(super) use work::Finer;
use work::{Done, Job, What, Work};

/// The triangles of all finer meshes drawn at once, about. A triangle takes
/// some 120 bytes of the graphics card and twice as many beside it.
const BUDGET: usize = 1_200_000;
/// The triangles of one body at the most.
const ONE: usize = 400_000;
/// What a body keeps in a scene past the budget, if it has so many.
const FEW: usize = 4_000;
/// A scene whose own meshes have more triangles than this is crowded: the
/// heavy bodies in it are drawn as blocks until the meshes for the screen are
/// there.
///
/// Decision: not with their own meshes for that moment. Those of a jet engine
/// are fourteen million triangles; to hand them to the card once took four
/// times the room of everything else.
const CROWD: usize = 3 * BUDGET;
/// The triangles of such a body.
const HEAVY: usize = 50_000;
/// A body of so many is a block at first in any scene: to light them takes
/// longer than a picture may.
const LONG: usize = 5 * HEAVY;
/// A body this many times farther off its shape than asked is worth a word.
const SHORT: f64 = 3.5;
/// Triangles of meshes not drawn now that are kept for later.
const SPARE: usize = 600_000;
/// What came in shorter after the last picture than this (s) waits for
/// more: every change builds the buffers of the whole scene again.
const TOGETHER: f64 = 0.3;
/// And so much more for each triangle drawn (s).
///
/// Decision: to build the buffers takes the longer the more there is, up to
/// half a second for a jet engine. Bodies that came one by one kept the
/// window busy with nothing else; so it has four fifths of the time free.
const FOR_EACH: f64 = 1.5e-6;
/// While the view moves only a mesh that is this many times too coarse is
/// made finer.
const URGENT: f64 = 4.0;

/// What a mesh is made of; it is known by its place in memory, which it
/// keeps as long as it is held here.
#[derive(Clone)]
pub(super) enum Of {
    Shape(Built),
    /// The solid of a preview, and the preview.
    Preview(Arc<Solid>, Arc<Mesh>),
}

impl Of {
    fn solid(&self) -> &Solid {
        match self {
            Of::Shape(s) => &s.solid,
            Of::Preview(s, _) => s,
        }
    }

    fn mesh(&self) -> Cow<'_, Mesh> {
        match self {
            Of::Shape(s) => s.mesh.lent(),
            Of::Preview(_, m) => Cow::Borrowed(m),
        }
    }

    fn triangles(&self) -> usize {
        match self {
            Of::Shape(s) => s.mesh.count(),
            Of::Preview(_, m) => m.tris.len(),
        }
    }

    fn extent(&self) -> (DVec3, DVec3) {
        match self {
            Of::Shape(s) => extent_of(s),
            Of::Preview(_, m) => extent(m),
        }
    }

    /// The mesh to draw it with (`view_settings::drawn`).
    fn drawn(&self, how: Fineness, most: usize) -> Option<Drawn> {
        match self {
            Of::Shape(s) => drawn_shape(s, how, most),
            Of::Preview(s, m) => drawn(s, m, how, most),
        }
    }
}

/// What a solid is known by: its place in memory. An entry holds it, so no
/// other solid can come to the same place.
fn place_of(solid: &Solid) -> usize {
    std::ptr::from_ref(solid) as usize
}

/// One body, whatever places it stands in.
struct Entry {
    of: Of,
    /// The box it was made in.
    own_box: [DVec3; 2],
    /// The length of its box, mm, and the triangles of its own mesh.
    size: f64,
    triangles: usize,
    /// How fine each view needs it, mm; infinite: that view does not show
    /// it.
    needs: Vec<f64>,
    /// The frame it was last shown in, and in how many places.
    seen: u64,
    places: usize,
    /// The meshes made, the one drawn last.
    made: Vec<(Fineness, Option<Arc<Finer>>)>,
    /// How it is drawn: the last asked for that is there.
    now: Option<Fineness>,
}

impl Entry {
    fn there(&self, how: Fineness) -> bool {
        self.made.iter().any(|(h, _)| *h == how)
    }

    fn drawn(&self) -> Option<&Arc<Finer>> {
        let now = self.now?;
        let (_, mesh) = self.made.iter().find(|(h, _)| *h == now)?;
        mesh.as_ref()
    }

    /// The triangles it is drawn with, in all its places; 0: with its own.
    fn shown(&self) -> usize {
        self.places * self.drawn().map_or(0, |m| m.mesh.tris.len())
    }

    fn held(&self) -> usize {
        let meshes = self.made.iter().filter_map(|(_, m)| m.as_ref());
        meshes.map(|m| m.mesh.tris.len()).sum()
    }
}

/// The box of a placed shape.
struct Placed {
    shape: Built,
    lo: DVec3,
    hi: DVec3,
}

/// How a view looks at the scene.
pub(super) struct Eye<'a> {
    pub cam: &'a Camera,
    pub rect: Rect,
    pub pixels_per_point: f64,
    /// Which of the views, and how many there are.
    pub slot: usize,
    pub views: usize,
    pub moving: bool,
    /// s.
    pub now: f64,
    pub ctx: &'a Context,
}

#[derive(Default)]
pub(super) struct Finers {
    entries: HashMap<usize, Entry>,
    /// The boxes of the shapes shown, in their order.
    boxes: Vec<Placed>,
    /// The preview looked at last, and whether its mesh stands where its
    /// solids do.
    fits: Option<(preview::Known, bool)>,
    work: Work,
    /// Jobs that came to nothing: they are not tried again.
    failed: Vec<(usize, Fineness)>,
    /// Counts the changes of what is drawn: part of the key of the scene.
    stamp: u64,
    /// When what is drawn changed last, s.
    changed: f64,
    /// What came in and is not drawn yet.
    waiting: bool,
    /// The own meshes of the scene are past [`CROWD`].
    crowded: bool,
    frame: u64,
    /// Some body in sight stands farther off its shape than asked.
    short: bool,
    /// The word of the last look.
    said: Option<&'static str>,
    /// Tests, and pictures that have to be right at once: everything is
    /// made in the frame that asks for it.
    pub at_once: bool,
    /// The card was full: every body is drawn with its own triangles.
    pub own_only: bool,
}

impl Finers {
    /// The number of the picture: another one, and the scene is built again.
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// What the status line says of the view, a key of the texts: it is made
    /// smoother just now, or it cannot be as smooth as set.
    pub fn word(&self) -> Option<&'static str> {
        if self.own_only {
            None
        } else if self.work.busy() {
            Some("view_smoothing")
        } else {
            self.short.then_some("view_short")
        }
    }

    /// The boxes of `shapes`, those already known taken over.
    fn measure(&mut self, shapes: &[&Built]) {
        let same = self.boxes.len() == shapes.len()
            && (self.boxes.iter().zip(shapes)).all(|(b, s)| Built::ptr_eq(&b.shape, s));
        if same {
            return;
        }
        let place = |s: &Built| place_of(&s.solid);
        let mut before: HashMap<usize, Placed> = (self.boxes.drain(..))
            .map(|b| (place(&b.shape), b))
            .collect();
        self.boxes = (shapes.iter())
            .map(|s| {
                before.remove(&place(s)).unwrap_or_else(|| {
                    let (lo, hi) = extent_of(s);
                    Placed {
                        shape: (*s).clone(),
                        lo,
                        hi,
                    }
                })
            })
            .collect();
    }

    /// Looks at the scene with the eyes of one view: has the meshes made
    /// that are missing, and takes in those that came.
    pub fn follow(&mut self, session: &Session, shown: &Visible, eye: &Eye) {
        self.short = false;
        if self.own_only {
            if !self.entries.is_empty() {
                self.work.stop();
                self.entries.clear();
                self.stamp += 1;
            }
            return;
        }
        let counts = shown.solids.iter().map(|s| s.mesh.count());
        let (settings, own) = fast::rule(&session.cx.view, counts);
        if let Some(most) = own {
            // Those that are drawn with their own again.
            let before = self.entries.len();
            self.entries.retain(|_, e| e.of.triangles() > most);
            self.stamp += u64::from(self.entries.len() != before);
        }
        self.frame += 1;
        self.take_in();
        self.measure(&shown.solids);
        for e in self.entries.values_mut() {
            e.needs.resize(eye.views.max(eye.slot + 1), f64::INFINITY);
            e.needs[eye.slot] = f64::INFINITY;
        }
        // The pixels of a millimetre, where a thing is nearest the eye.
        let boxes = std::mem::take(&mut self.boxes);
        for b in &boxes {
            // An implicit result has no other triangles; a mesh from a file
            // has fewer from far away.
            let implicit = || kangal_core::implicit::made_of(&session.cx.build, b.shape.feature);
            let count = b.shape.mesh.count();
            let few = b.shape.is_mesh() && count <= 2_000;
            if few || own.is_some_and(|most| count <= most) || implicit().is_some() {
                continue;
            }
            let (base, _) = b.shape.base();
            let key = place_of(&base.solid);
            self.see(key, || Of::Shape(base.clone()), eye);
            self.need(key, [b.lo, b.hi], eye);
        }
        self.boxes = boxes;
        if let Some(preview) = shown.preview.filter(|_| own.is_none()) {
            self.follow_preview(session.generation, preview, eye);
        }
        self.want(&settings, eye);
        // Fast asks for nothing that could be missed.
        self.short &= own.is_none();
        self.forget();
        // The status line is drawn before the view: a word that ends here
        // would stand there until somebody moves the mouse.
        if self.word() != self.said {
            self.said = self.word();
            eye.ctx.request_repaint();
        }
    }

    /// The body `key` stands in one place more; `of` says what it is when it
    /// is new.
    fn see(&mut self, key: usize, of: impl FnOnce() -> Of, eye: &Eye) {
        let frame = self.frame;
        let views = eye.views.max(eye.slot + 1);
        let e = self.entries.entry(key).or_insert_with(|| {
            let of = of();
            let (lo, hi) = of.extent();
            Entry {
                own_box: [lo, hi],
                size: (hi - lo).length(),
                triangles: of.triangles(),
                of,
                needs: vec![f64::INFINITY; views],
                seen: 0,
                places: 0,
                made: Vec::new(),
                now: None,
            }
        });
        if e.seen != frame {
            e.seen = frame;
            e.places = 0;
        }
        e.places += 1;
    }

    /// One of the places of the body `key` is the box from `lo` to `hi`.
    fn need(&mut self, key: usize, [lo, hi]: [DVec3; 2], eye: &Eye) {
        let Some(e) = self.entries.get_mut(&key) else {
            return;
        };
        if let Some(px) = eye.cam.pixels_there(eye.rect, lo, hi) {
            let millimetre = 1.0 / (px * eye.pixels_per_point);
            e.needs[eye.slot] = e.needs[eye.slot].min(millimetre);
        }
    }

    /// Chooses the mesh of every body, and has those made that are missing.
    fn want(&mut self, settings: &ViewSettings, eye: &Eye) {
        // A body gets a share of the triangles by its own, in every place it
        // stands in: it does not depend on where one looks, or meshes would
        // never come to rest.
        let share = |e: &Entry| (e.triangles as f64).sqrt();
        let shown: Vec<&Entry> = (self.entries.values())
            .filter(|e| e.seen + eye.views as u64 > self.frame)
            .collect();
        let all: f64 = (shown.iter().map(|e| e.places as f64 * share(e)))
            .sum::<f64>()
            .max(1.0);
        // Decision: each may have twice its own triangles while all in sight
        // together keep to the budget, and past it the part of them that the
        // budget is of their sum. A product of heavy wheels had a finer mesh
        // made for each as if it stood alone. Only what is in sight counts:
        // a wheel looked at closely may have all of it.
        let in_sight = shown
            .iter()
            .filter(|e| e.needs.iter().any(|n| n.is_finite()));
        let own: usize = in_sight.map(|e| e.places * e.triangles).sum();
        let least = (BUDGET as f64 / own.max(1) as f64).min(2.0);
        let all_own: usize = shown.iter().map(|e| e.places * e.triangles).sum();
        self.crowded = all_own > CROWD;
        // What has gone out of sight keeps its mesh: all of them together
        // stay below twice the budget.
        let there: usize = shown.iter().map(|e| e.shown()).sum();
        let mut jobs: Vec<(f64, Job)> = Vec::new();
        let mut changed = false;
        for (key, e) in &mut self.entries {
            let millimetre = e.needs.iter().copied().fold(f64::INFINITY, f64::min);
            // Out of sight: it stays as it is.
            if e.seen + eye.views as u64 <= self.frame || millimetre.is_infinite() {
                continue;
            }
            let was_box = e.now.is_none() && e.triangles > HEAVY;
            let how = settings.fineness(1.0 / millimetre, e.now);
            if let (Fineness::Within(asked), Some(m)) = (how, e.drawn()) {
                self.short |= m.sag > SHORT * asked;
            }
            if e.now == Some(how) {
                continue;
            }
            if !worth_a_look(how, e.size, e.triangles) {
                changed |= e.drawn().is_some() || was_box;
                e.now = Some(how);
                continue;
            }
            if e.there(how) {
                changed |=
                    e.drawn().is_some() || e.made.iter().any(|(h, m)| *h == how && m.is_some());
                e.now = Some(how);
                continue;
            }
            if self.failed.contains(&(*key, how)) {
                continue;
            }
            let own = e.triangles;
            let part = (BUDGET as f64 * share(e) / all) as usize;
            let low = ((least * own as f64) as usize).max(FEW.min(own));
            let left =
                (2 * BUDGET).saturating_sub(there.saturating_sub(e.shown())) / e.places.max(1);
            let most = part
                .clamp(low.min(ONE), ONE.max(own))
                .min(left.max(part).max(FEW));
            // A mesh that was as fine as its share of triangles allows gets
            // no finer, unless its share has grown.
            if let (Fineness::Within(asked), Some(Fineness::Within(was)), Some(m)) =
                (how, e.now, e.drawn())
            {
                if asked < was && m.sag > was * 1.01 && 2 * most < 3 * m.most {
                    continue;
                }
            }
            let urgent = match (how, e.now) {
                (Fineness::Within(asked), Some(Fineness::Within(was))) => was > URGENT * asked,
                _ => true,
            };
            if eye.moving && !urgent {
                continue;
            }
            // The largest on the screen first.
            jobs.push((
                e.size / millimetre,
                Job {
                    key: *key,
                    of: e.of.clone(),
                    how,
                    most,
                },
            ));
        }
        if changed {
            self.waiting = true;
        }
        jobs.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut jobs: Vec<Job> = jobs.into_iter().map(|(_, j)| j).collect();
        if self.at_once || cfg!(target_arch = "wasm32") {
            if !self.at_once {
                // One a frame, and none while the hands are at work.
                jobs.truncate(usize::from(!eye.moving));
            }
            if !jobs.is_empty() {
                let done = Work::at_once(&jobs);
                self.keep(done);
                if !self.at_once {
                    eye.ctx.request_repaint();
                }
            }
        } else if self.work.busy() {
            if !self.work.serves(&jobs) {
                self.work.stop();
            }
        } else if !jobs.is_empty() {
            #[cfg(not(target_arch = "wasm32"))]
            self.work.start(jobs, eye.ctx);
        }
        // Several that come one after the other are one new picture.
        let together = TOGETHER + FOR_EACH * there as f64;
        let rested = eye.now - self.changed >= together || eye.now < self.changed;
        if self.waiting && (self.at_once || rested || !self.work.busy()) {
            self.waiting = false;
            self.changed = eye.now;
            self.stamp += 1;
        } else if self.waiting {
            let rest = (together - (eye.now - self.changed)).max(0.0);
            let rest = std::time::Duration::from_secs_f64(rest);
            eye.ctx.request_repaint_after(rest);
        }
    }

    fn take_in(&mut self) {
        let (done, lost) = self.work.take();
        // What stood as a block for the mesh that failed is drawn with its own.
        self.waiting |= !lost.is_empty();
        self.failed.extend(lost);
        self.keep(done);
    }

    fn keep(&mut self, done: Vec<Done>) {
        for d in done {
            let Some(e) = self.entries.get_mut(&d.key) else {
                continue;
            };
            let was_box = e.now.is_none() && (self.crowded || e.triangles > LONG);
            let mesh = match d.made {
                What::Mesh(m) => Some(m),
                // Its own triangles, now and at every other zoom.
                What::None => {
                    e.triangles = 0;
                    e.size = 0.0;
                    None
                }
                What::Own => None,
            };
            self.waiting |= mesh.is_some() || e.drawn().is_some() || was_box;
            // The one drawn until now, and the new one.
            let now = e.now;
            e.made.retain(|(h, _)| Some(*h) == now && *h != d.how);
            e.made.push((d.how, mesh));
            e.now = Some(d.how);
        }
    }

    /// Lets go of the meshes of bodies that are shown no more, the oldest
    /// first, of what is made of nothing any more, and of the meshes bodies in
    /// sight were drawn with before.
    ///
    /// Decision: of those too only [`SPARE`] are kept. Every body held the
    /// mesh before its present one, and a jet engine all of them twice.
    fn forget(&mut self) {
        let mut before = 0;
        for e in self.entries.values_mut() {
            let now = e.now;
            e.made.retain(|(how, mesh)| {
                if Some(*how) == now {
                    return true;
                }
                before += mesh.as_ref().map_or(0, |m| m.mesh.tris.len());
                before <= SPARE
            });
        }
        let mut idle: Vec<(u64, usize, usize)> = (self.entries.iter())
            .filter(|(_, e)| e.seen + 8 < self.frame)
            .map(|(key, e)| (e.seen, *key, e.held()))
            .collect();
        if idle.is_empty() {
            return;
        }
        idle.sort_unstable_by(|a, b| b.cmp(a));
        let mut held = 0;
        for (count, (_, key, triangles)) in idle.into_iter().enumerate() {
            held += triangles;
            let preview = matches!(self.entries[&key].of, Of::Preview(..));
            if preview || held > SPARE || count > 256 {
                self.entries.remove(&key);
                self.failed.retain(|(k, _)| *k != key);
            }
        }
    }

    /// Lets go of the bodies that were not in the last picture; with `all`,
    /// when another document is shown, of every one.
    ///
    /// Decision: without waiting for frames, as [`Finers::forget`] does. An
    /// entry holds its body, and a window at rest draws no frames: the bodies
    /// of a closed product would stay until somebody turned the view.
    pub fn let_go(&mut self, all: bool) {
        self.work.stop();
        let frame = self.frame;
        self.entries.retain(|_, e| !all && e.seen + 8 >= frame);
        let entries = &self.entries;
        self.failed.retain(|(key, _)| entries.contains_key(key));
        if all {
            self.boxes.clear();
            self.fits = None;
        }
        self.stamp += 1;
    }

    /// How many bodies are held.
    #[cfg(test)]
    pub fn held(&self) -> usize {
        self.entries.len()
    }

    /// The mesh to draw `shape` with and its normals, in the place of the
    /// base; `None`: its own.
    pub(super) fn of_shape(&self, shape: &Built) -> Option<Arc<Finer>> {
        let (base, _) = shape.base();
        self.entries.get(&place_of(&base.solid))?.drawn().cloned()
    }

    /// Whether `shape` stands as a block until its first mesh for the screen is
    /// there ([`CROWD`]).
    pub(super) fn awaits(&self, shape: &Built) -> bool {
        let key = place_of(&shape.base().0.solid);
        let many = if self.crowded { HEAVY } else { LONG };
        let is_first = |e: &Entry| e.now.is_none() && e.triangles > many;
        !self.own_only
            && self.entries.get(&key).is_some_and(is_first)
            && !self.failed.iter().any(|(k, _)| *k == key)
    }

    /// Whether a mesh is still being made (tests and pictures wait for it).
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.work.busy() || self.waiting
    }

    /// The triangles of the finer meshes that are drawn.
    #[cfg(test)]
    pub fn triangles(&self) -> usize {
        let drawn = self.entries.values().filter_map(Entry::drawn);
        drawn.map(|m| m.mesh.tris.len()).sum()
    }
}

/// [`extent`] of the mesh of `shape`, which need not be there as a whole.
fn extent_of(shape: &Built) -> (DVec3, DVec3) {
    let own = shape.mesh.bounds();
    own.unwrap_or_else(|| extent(&shape.mesh))
}

/// The box of a mesh, that of its edges where it has no triangles.
fn extent(mesh: &Mesh) -> (DVec3, DVec3) {
    mesh.bounds().unwrap_or_else(|| {
        let none = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        let points = mesh.edges.iter().flatten();
        points.fold(none, |(lo, hi), p| (lo.min(*p), hi.max(*p)))
    })
}

impl Camera {
    /// The points on the screen of a millimetre of what stands in the box
    /// from `lo` to `hi`, where it is nearest the eye; `None`: the box is
    /// out of sight.
    pub(super) fn pixels_there(&self, rect: Rect, lo: DVec3, hi: DVec3) -> Option<f64> {
        if !(lo.is_finite() && hi.is_finite()) {
            return None;
        }
        let corner = |k: usize| {
            DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            )
        };
        let corners: Vec<(Pos2, f64)> = (0..8)
            .map(|k| self.project(rect.center(), corner(k)))
            .collect();
        let nearest = corners.iter().map(|c| c.1).fold(f64::MIN, f64::max);
        // A box about the eye itself is in sight, wherever its corners are.
        let about = self.perspective && nearest > 0.9 * self.eye_distance();
        let on_screen = Rect::from_points(&corners.iter().map(|c| c.0).collect::<Vec<_>>());
        if !about && !on_screen.intersects(rect) {
            return None;
        }
        Some(self.scale * self.magnification(nearest))
    }
}

#[cfg(test)]
pub(super) mod tests;
