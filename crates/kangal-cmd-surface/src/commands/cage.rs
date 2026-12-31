// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Cage Skin dialog (docs/design/cage.md §7): a cage to begin with, its
//! points, edges and faces as handles in the view, and what is done to those
//! picked. All of it can be said by rows and buttons too, so a script shapes a
//! cage as a hand does.

mod edits;
mod rows;
mod start;

use super::feature::{self, Outcome};
use super::profile_box::{after, gives_curves, whole_curve};
use crate::body::Failure;
use crate::cage_round;
use crate::cage_skin::Off;
use crate::cage_skin::{self as model, Cage, CageSkin};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::i18n::Lang;
use crate::implicit::MeshInput;
use crate::reference::final_body;
use edits::{Act, Taken, What};
use glam::DVec3;
use kangal_kernel::brep::BodyKind;
use kangal_kernel::geom::{Mesh, Plane};
use kangal_kernel::tess::preview_mesh;
use start::Start;

const NOTE: &str = "f_gsd_state";
/// The colours of a sharp edge, of what is picked and of an odd corner.
const SHARP: [u8; 3] = [200, 60, 40];
const PICKED: [u8; 3] = [255, 140, 0];
const ODD: [u8; 3] = [170, 40, 190];

/// The boxes of the dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slot {
    /// A closed run of lines to begin with.
    Outline,
    Mirror,
    /// A scan or a closed body to begin with.
    Shape,
}

/// What is told of a cage laid round a shape.
#[derive(Clone, Copy, Debug)]
struct Laid {
    faces: usize,
    size: f64,
    wall: f64,
    off: Off,
}

pub struct CageCommand {
    data: CageSkin,
    editing: Option<FeatureId>,
    start: Start,
    /// The cage was shaped: what it began with is no longer asked for.
    is_shaped: bool,
    outline: Option<Reference>,
    shape: Option<FeatureId>,
    laid: Option<Laid>,
    slot: Slot,
    what: What,
    taken: Taken,
    act: Act,
    values: edits::Values,
    /// The handles are where the skin is, not where the cage is.
    at_skin: bool,
    shows_odd: bool,
    /// The cages before the last steps.
    back: Vec<CageSkin>,
    /// Told by the last look at the document.
    plane: Option<Plane>,
    places: Vec<DVec3>,
    /// The cage with its other half, while the handles are on the skin.
    whole: Option<Cage>,
    result: Outcome<Mesh>,
    angle: f64,
    odd: Vec<DVec3>,
    /// What is in the boxes, by their order.
    picks: [Option<Pick>; 3],
    refusal: Option<&'static str>,
    /// Why the start gives no cage.
    no_start: Option<Failure>,
}

impl Default for CageCommand {
    fn default() -> CageCommand {
        CageCommand::of(CageSkin::default(), None)
    }
}

impl CageCommand {
    fn of(data: CageSkin, editing: Option<FeatureId>) -> CageCommand {
        CageCommand {
            data,
            editing,
            start: Start::default(),
            is_shaped: editing.is_some(),
            outline: None,
            shape: None,
            laid: None,
            slot: Slot::Mirror,
            what: What::Faces,
            taken: Taken::default(),
            act: Act::Move,
            values: edits::Values::default(),
            at_skin: false,
            shows_odd: false,
            back: Vec::new(),
            plane: None,
            places: Vec::new(),
            whole: None,
            result: Outcome::Missing("err_cage_outline"),
            angle: 0.0,
            odd: Vec::new(),
            picks: [None, None, None],
            refusal: None,
            no_start: None,
        }
    }

    pub fn edit(id: FeatureId, data: &CageSkin) -> CageCommand {
        CageCommand::of(data.clone(), Some(id))
    }

    /// The curve or plane in a box; the shape is a feature of its own.
    fn held(&mut self, slot: Slot) -> &mut Option<Reference> {
        match slot {
            Slot::Outline => &mut self.outline,
            _ => &mut self.data.mirror,
        }
    }

    /// Where the points of the cage are taken hold of.
    fn grips(&self) -> &[DVec3] {
        if self.places.len() == self.data.cage.points.len() {
            &self.places
        } else {
            &self.data.cage.points
        }
    }

    /// Does the cage name only points it has? A file may say otherwise.
    fn is_sound(&self) -> bool {
        let cage = &self.data.cage;
        let of_edges = cage.creases.iter().flat_map(|c| &c.edge);
        let mut named = cage.faces.iter().flatten().chain(of_edges);
        named.all(|p| (*p as usize) < cage.points.len())
    }

    /// The cage has another shape than it began with.
    fn shaped(&mut self) {
        self.is_shaped = true;
        self.slot = Slot::Mirror;
    }

    /// Where the handles stand: one for each point, edge or face.
    fn handles(&self) -> Vec<DVec3> {
        if !self.is_sound() {
            return Vec::new();
        }
        let p = self.grips();
        let middle =
            |of: &[u32]| of.iter().map(|k| p[*k as usize]).sum::<DVec3>() / of.len().max(1) as f64;
        let cage = &self.data.cage;
        match self.what {
            What::Points => p.to_vec(),
            What::Edges => cage.edges().iter().map(|e| middle(e)).collect(),
            What::Faces => cage.faces.iter().map(|f| middle(f)).collect(),
        }
    }

    /// Begins with another cage as the rows say.
    fn begin_anew(&mut self, cx: &Cx) {
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let corners = self
            .outline
            .as_ref()
            .map(|r| model::outline_corners(&cx.doc, &cx.build, r, &body).map_err(|e| e.key));
        match self.start.cage(corners) {
            Ok(cage) => {
                self.data.cage = cage;
                self.no_start = None;
            }
            Err(why) => {
                self.data.cage = Cage::default();
                self.no_start = Some(why.into());
            }
        }
        self.laid = None;
        self.taken.clear();
    }

    /// Lays the cage round the shape picked.
    fn lay(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let id = self.shape.ok_or("err_cage_round_pick")?;
        self.taken.clear();
        let shape = cage_round::shape_of(&cx.doc, &cx.build, id);
        let made = match &shape {
            Some(shape) => cage_round::round(shape, self.start.wish),
            None => Err("err_cage_round_pick".into()),
        };
        match made {
            Ok(made) => {
                self.laid = Some(Laid {
                    faces: made.cage.faces.len(),
                    size: made.size,
                    wall: made.wall,
                    off: made.off,
                });
                self.data.cage = made.cage;
                self.no_start = None;
                Ok(())
            }
            Err(why) => {
                self.laid = None;
                self.data.cage = Cage::default();
                let key = why.key;
                self.no_start = Some(why);
                Err(key)
            }
        }
    }
}

/// The scan or the closed body `item` belongs to.
fn shape_at(cx: &Cx, item: &SelItem) -> Option<FeatureId> {
    let (SelItem::Feature(id) | SelItem::Sub { feature: id, .. }) = item else {
        return None;
    };
    let shape = cx.build.shape(*id)?;
    let is_body = shape.solid.kind() == Some(BodyKind::Solid);
    let own = shape.feature;
    (is_body || MeshInput::of(&cx.doc, &cx.build, own).is_some()).then_some(own)
}

impl Command for CageCommand {
    fn id(&self) -> &'static str {
        "gsd_cage"
    }

    fn prompt(&self) -> &'static str {
        match self.slot {
            Slot::Outline if !self.is_shaped && self.start.is_outline() => "prompt_cage_outline",
            Slot::Shape if !self.is_shaped => "prompt_cage_shape",
            _ => "prompt_cage",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn request(&self) -> Request {
        let filter = match self.slot {
            Slot::Outline => SelFilter::Wireframe,
            Slot::Shape => SelFilter::Body,
            Slot::Mirror => SelFilter::Plane,
        };
        Request {
            pick: Some(filter),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = rows::rows(self);
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == rows::PICKED {
            return self.taken.text();
        }
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == rows::PICKED {
            self.taken = Taken::read(text, self.handles().len())?;
        }
        Ok(())
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if rows::set(self, key, value) && !self.is_shaped {
            self.begin_anew(cx);
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        match key {
            rows::APPLY => self.apply()?,
            rows::BACK => {
                let before = self.back.pop().ok_or("err_cage_no_step")?;
                self.data = before;
                self.shaped();
                self.taken.clear();
            }
            rows::ALL => {
                let all = self.handles().len();
                self.taken.all(all);
            }
            rows::NONE => self.taken.clear(),
            rows::LAY => self.lay(cx)?,
            rows::ANEW => {
                self.keep();
                self.is_shaped = false;
                self.begin_anew(cx);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let cx: &Cx = cx;
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let (doc, build) = (&cx.doc, &cx.build);
        self.plane = model::mirror_plane(doc, build, &self.data, &body)
            .ok()
            .flatten();
        let feature = self.editing.unwrap_or(FeatureId(0));
        let late = |r: &Reference| after(cx, self.editing, r);
        let made = if self.data.references().any(late) {
            Err("err_ref_later".into())
        } else {
            model::cage_skin_told(doc, build, &self.data, feature, &body)
        };
        (self.angle, self.odd) = match &made {
            Ok((_, told)) => (told.angle, told.odd.clone()),
            Err(_) => (0.0, Vec::new()),
        };
        self.result = match self.no_start.clone().filter(|_| !self.is_shaped) {
            Some(why) if self.start.is_outline() && self.outline.is_none() => {
                Outcome::Missing(why.key)
            }
            Some(_) if self.start.is_shape() && self.shape.is_none() => {
                Outcome::Missing("err_cage_round_pick")
            }
            Some(why) if why.key == "err_cage_round_press" => Outcome::Missing(why.key),
            Some(why) => Outcome::Failed(why),
            None => Outcome::of(made.map(|m| preview_mesh(&m.0.solid))),
        };
        self.whole = if self.at_skin && !self.data.through {
            model::whole_cage(doc, build, &self.data, &body).ok()
        } else {
            None
        };
        // The points of the picture follow those of the cage itself.
        let count = self.data.cage.points.len();
        let places = self.whole.as_ref().and_then(|w| model::on_skin(w).ok());
        self.places = places.unwrap_or_default();
        self.places.truncate(count);
        let [outline, mirror] = [&self.outline, &self.data.mirror]
            .map(|r| r.as_ref().map(|r| crate::transformation::pick_of(cx, r)));
        self.picks = [outline, mirror, self.shape.map(Pick::Feature)];
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refusal = None;
        if self.slot == Slot::Shape {
            match shape_at(cx, item) {
                Some(id) => {
                    self.shape = Some(id);
                    self.begin_anew(cx);
                }
                None => self.refusal = Some("err_cage_round_pick"),
            }
            return Flow::Continue;
        }
        let why = match self.slot {
            Slot::Outline => "err_cage_outline",
            _ => "err_ref_not_plane",
        };
        let Some(r) = crate::transformation::reference_of(item) else {
            self.refusal = Some(why);
            return Flow::Continue;
        };
        let r = match self.slot {
            Slot::Outline => whole_curve(cx, r),
            _ => r,
        };
        if after(cx, self.editing, &r) {
            self.refusal = Some("err_ref_later");
            return Flow::Continue;
        }
        let fits = match self.slot {
            Slot::Outline => gives_curves(cx, &r),
            _ => {
                let body = final_body(&cx.build);
                crate::wireframe::plane(&cx.doc, &cx.build, &body, &r).is_ok()
            }
        };
        if !fits {
            self.refusal = Some(why);
            return Flow::Continue;
        }
        if self.slot == Slot::Mirror {
            self.keep();
        }
        *self.held(self.slot) = Some(r);
        if self.slot == Slot::Outline && !self.is_shaped {
            self.begin_anew(cx);
        }
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refusal.take()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    /// The cage, its sharp edges, what is picked with its numbers, and a
    /// handle at everything that can be.
    fn overlay(&self) -> Overlay {
        if !self.is_sound() {
            return Overlay::default();
        }
        let p = self.grips();
        let line = |a: u32, b: u32| [p[a as usize], p[b as usize]];
        let cage = &self.data.cage;
        let edges = cage.edges();
        let handles = self.handles();
        let mut out = Overlay {
            curves: edges.iter().map(|e| line(e[0], e[1])).collect(),
            coloured: (cage.creases.iter())
                .map(|c| (line(c.edge[0], c.edge[1]), SHARP))
                .collect(),
            ..Overlay::default()
        };
        for k in self.taken.iter().filter(|k| *k < handles.len()) {
            out.labels.push((handles[k], (k + 1).to_string()));
            match self.what {
                What::Points => out.points.push(handles[k]),
                What::Edges => {
                    out.coloured.push((line(edges[k][0], edges[k][1]), PICKED));
                }
                What::Faces => {
                    let f = &cage.faces[k];
                    let round = (0..f.len()).map(|i| line(f[i], f[(i + 1) % f.len()]));
                    out.coloured.extend(round.map(|l| (l, PICKED)));
                }
            }
        }
        out.points.extend(self.cut_at());
        if self.shows_odd {
            let far = p.iter().map(|q| q.distance(p[0])).fold(0.0, f64::max);
            for at in &self.odd {
                let arms = [DVec3::X, DVec3::Y, DVec3::Z].map(|d| d * (0.02 * far));
                (out.coloured).extend(arms.map(|d| ([*at - d, *at + d], ODD)));
            }
        }
        out.handles = handles;
        out
    }

    fn drags_handles(&self) -> bool {
        true
    }

    /// Moves what is picked when the handle is of it, else the one dragged.
    fn drag_handle(&mut self, _cx: &mut Cx, index: usize, by: DVec3) -> bool {
        if index >= self.handles().len() {
            return false;
        }
        if !self.taken.has(index) {
            self.taken.only(index);
        }
        self.shift(by);
        true
    }

    fn click_handle(&mut self, _cx: &mut Cx, index: usize) -> bool {
        let is_there = index < self.handles().len();
        if is_there {
            self.taken.toggle(index);
        }
        is_there
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.result.ready()?;
        let kind = FeatureKind::CageSkin(Box::new(self.data.clone()));
        feature::commit(cx, self.editing, "Cage Skin", kind);
        Ok(Flow::Finish)
    }
}
