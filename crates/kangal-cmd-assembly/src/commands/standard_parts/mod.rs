// SPDX-License-Identifier: AGPL-3.0-or-later
//! Standard Parts (`asm_standard_parts`, docs/design/standard-parts.md
//! section 6): screws, bearings, pins and the rest put into the product as
//! parts of their own. Which part it is comes from the shared chooser. Holes
//! and shafts picked give its size and its places; a screw brings washers and
//! nut, and the length that reaches through what lies below its head; a
//! stand-off, a rivet or an insert takes its length from the place
//! (`reach.rs`).
//!
//! The dialog says what goes where; the workspace makes the documents of the
//! parts (`workspace_standard.rs`).

mod bores;
mod reach;
mod set;
mod sites;

use super::asm_multi::add_moved;
use super::asm_pick::{choose, refusal_of, slot, Chosen};
use super::kept_rows;
use super::standard_chooser::{remember_use, StandardChooser, FOLDER, LENGTH, SEARCH};
use crate::asm_constraint::{Element, ElementRef};
use crate::asm_requests::{Piece, StandardPlace, StandardRequest};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Picture, Request, SelFilter,
    SelItem,
};
use crate::i18n::Lang;
use crate::options::{table::OWN_PARTS_FOLDER, RowValue};
use crate::standard_part::library::{self, Choice, Reach};
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use kangal_kernel::transform::Transform;
use reach::Room;
use set::{length_for, matching, place, place_own, Extras, Washers};
use sites::{Ground, Site, Stack};
use std::sync::Arc;

const ON: &str = "f_stdp_on";
const ALIKE: &str = "f_stdp_alike";
const OTHER_END: &str = "f_stdp_other_end";
const WASHER: &str = "f_stdp_washer";
const NUT: &str = "f_stdp_nut";
const NOTE: &str = "f_stdp_note";
const FACE: &str = "f_stdp_face";
const OFFSET: &str = "f_stdp_offset";
const HOLD: &str = "f_stdp_hold";
const DRILL: &str = "f_stdp_drill";
const EMPTY: &str = "f_stdp_empty";
const BELOW_HEAD: &str = "f_stdp_below_head";
const BELOW_NUT: &str = "f_stdp_below_nut";
const SECOND: &str = "f_stdp_second_nut";
const TURNS: &str = "f_stdp_turns";
const CLEARANCE: &str = "f_stdp_clearance";
/// The clearance holes of a screw, in the order of its data.
const CLEARANCES: &[&str] = &["stdp_fine", "stdp_medium", "stdp_coarse"];
/// The rows kept from one run to the next.
const KEPT: &[&str] = &[
    WASHER, NUT, BELOW_HEAD, BELOW_NUT, SECOND, TURNS, HOLD, CLEARANCE,
];

/// The Standard Parts dialog.
pub struct StandardParts {
    chooser: StandardChooser,
    /// The holes and shafts picked.
    sites: Vec<Site>,
    /// Those like them in the same part too.
    alike: bool,
    extras: Extras,
    /// A face the parts stand on instead of the ends of the holes.
    face: Option<Chosen>,
    /// The next pick fills the box of the face.
    picks_face: bool,
    offset: f64,
    /// Constraints hold the parts.
    hold: bool,
    /// The holes become as wide as the part needs.
    drill: bool,
    /// Which of the clearance holes of the thread then.
    clearance: usize,
    /// A length was typed: it is not proposed any more.
    own_length: bool,
    /// The family the picked ends were turned for.
    turned_for: String,
    /// Where the user's own parts are.
    folder: String,
    request: StandardRequest,
    preview: Mesh,
    /// The parts of the preview, each once: they stay when only places
    /// change.
    shapes: Vec<(Piece, Mesh)>,
    note: Option<&'static str>,
    refused: Option<&'static str>,
}

impl StandardParts {
    pub fn new(cx: &Cx) -> Self {
        let first = Choice::new("hexagon_screw", "M8");
        StandardParts {
            chooser: StandardChooser::new(&first, cx.options.reading_format()),
            sites: Vec::new(),
            alike: false,
            extras: Extras::default(),
            face: None,
            picks_face: false,
            offset: 0.0,
            hold: true,
            drill: false,
            clearance: 1,
            own_length: false,
            turned_for: String::new(),
            folder: String::new(),
            request: StandardRequest {
                parts: Vec::new(),
                drill: Vec::new(),
            },
            preview: Mesh::default(),
            shapes: Vec::new(),
            note: None,
            refused: None,
        }
    }

    /// All places: those picked, and with `alike` the ones like them, each
    /// once.
    fn places(&self, ground: &Ground) -> Vec<Site> {
        let mut all = self.sites.clone();
        if self.alike {
            for other in self.sites.iter().flat_map(|s| ground.alike(s)) {
                let near = 1e-3 * (1.0 + other.radius);
                if !all.iter().any(|s| s.at.distance(other.at) <= near) {
                    all.push(other);
                }
            }
        }
        let Some((element, face)) = self.on_face() else {
            return all;
        };
        let moved = |s: &Site| s.onto(&element, &face).unwrap_or_else(|| s.clone());
        all.iter().map(moved).collect()
    }

    fn on_face(&self) -> Option<(Element, ElementRef)> {
        let face = self.face.as_ref()?;
        Some((face.element?, face.reference.clone()))
    }

    /// Works out what goes where.
    fn arrange(&mut self, cx: &Cx) {
        self.note = None;
        let ground = Ground::of(&cx.build.shapes, &cx.constraints.paths);
        self.turn_to_the_gaps(&ground);
        let sites = self.places(&ground);
        let placed_by_room = reach::reach(self.chooser.choice()) != Reach::Free;
        let needs_stack = self.extras.nut || self.drill || placed_by_room;
        let stacks: Vec<Option<Stack>> = sites
            .iter()
            .map(|s| (needs_stack && s.hole).then(|| ground.stack(s)))
            .collect();
        if let Some(own) = self.chooser.own() {
            let at_origin = Transform::translation(DVec3::Z * self.offset);
            let parts = match sites.is_empty() {
                true => vec![unheld(Piece::Own(own.clone()), at_origin)],
                false => (sites.iter())
                    .map(|s| place_own(own, s, self.offset))
                    .collect(),
            };
            self.ask(parts, Vec::new());
            return;
        }
        self.propose_length(&stacks);
        if placed_by_room {
            let below = sites.iter().zip(&stacks);
            let rooms = below.filter_map(|(site, s)| Some(Room::of(&ground, site, s.as_ref()?)));
            self.fit_the_room(&rooms.collect::<Vec<_>>());
        }
        let choice = self.chooser.choice().clone();
        let extras = self.wanted(&choice);
        if extras.nut && stacks.iter().flatten().any(|s| s.far.is_none()) {
            self.note = Some("note_stdp_no_nut");
        }
        let mut parts: Vec<StandardPlace> = Vec::new();
        for (site, stack) in sites.iter().zip(&stacks) {
            parts.extend(place(&choice, extras, site, self.offset, stack.as_ref()));
        }
        if sites.is_empty() {
            let at_origin = Transform::translation(DVec3::Z * self.offset);
            parts.push(unheld(Piece::Standard(choice.clone()), at_origin));
        }
        let drill = self.drilled(&choice, &ground, &sites, &stacks);
        self.ask(parts, drill);
    }

    fn ask(&mut self, mut parts: Vec<StandardPlace>, drill: Vec<HoleSize>) {
        if !self.hold {
            parts.iter_mut().for_each(|p| p.holds.clear());
        }
        self.request = StandardRequest { parts, drill };
        self.preview = drawn(&self.request.parts, &mut self.shapes);
    }

    /// Washer and nut that go with the part; an own part has none.
    fn belonging(&self) -> [Option<Choice>; 2] {
        match self.chooser.own() {
            Some(_) => [None, None],
            None => matching(self.chooser.choice()),
        }
    }

    fn refusal_of_part(&self) -> Option<&'static str> {
        if let Some(own) = self.chooser.own() {
            return own.mesh().tris.is_empty().then_some("err_own_part");
        }
        let refusal = self.chooser.refusal();
        refusal.map(|r| crate::standard_part::failure(r).key)
    }

    /// The extras asked for that the part has.
    fn wanted(&self, choice: &Choice) -> Extras {
        let [washer, nut] = matching(choice);
        Extras {
            washer: self.extras.washer && washer.is_some(),
            nut: self.extras.nut && nut.is_some(),
            ..self.extras
        }
    }

    /// With a nut the screw takes the length that reaches it, until a
    /// length is typed.
    fn propose_length(&mut self, stacks: &[Option<Stack>]) {
        if !self.extras.nut || self.own_length {
            return;
        }
        let choice = self.chooser.choice();
        let extras = self.wanted(choice);
        let lengths = stacks.iter().flatten();
        let lengths = lengths.filter_map(|s| length_for(choice, extras, s));
        if let Some(longest) = lengths.reduce(f64::max) {
            self.chooser.set(LENGTH, &FieldValue::Length(longest));
        }
    }

    /// What stands in a gap starts at the end of the hole that looks into
    /// it. Done once for a family: Other end turns it as the user likes.
    fn turn_to_the_gaps(&mut self, ground: &Ground) {
        let choice = self.chooser.choice();
        if self.turned_for == choice.family {
            return;
        }
        self.turned_for = choice.family.clone();
        if reach::reach(choice) == Reach::Gap {
            for site in &mut self.sites {
                *site = towards_the_gap(ground, site);
            }
        }
    }

    /// The length or the groove the place asks for, until one is typed.
    fn fit_the_room(&mut self, rooms: &[Room]) {
        if self.own_length {
            return;
        }
        let fitted = reach::fitted(self.chooser.choice(), rooms);
        if let Some(length) = fitted.length {
            self.chooser.set(LENGTH, &FieldValue::Length(length));
        }
        if let Some((key, value)) = fitted.value {
            self.chooser.set(key, &FieldValue::Length(value));
        }
        self.note = fitted.note;
    }

    /// The holes that become as wide as the part needs. An insert or a
    /// grommet is in the picked hole alone; a stand-off is screwed to the
    /// plates on both sides of it.
    fn drilled(
        &self,
        choice: &Choice,
        ground: &Ground,
        sites: &[Site],
        stacks: &[Option<Stack>],
    ) -> Vec<HoleSize> {
        let Some(data) = library::data(choice).ok().filter(|_| self.drill) else {
            return Vec::new();
        };
        let thread = data.thread.as_ref().filter(|_| data.hole.is_none());
        let chosen = thread.and_then(|t| Some(t.clearance?[self.clearance]));
        let Some(wide) = chosen.or(data.hole_to_make()) else {
            return Vec::new();
        };
        let below = stacks.iter().flatten().flat_map(|s| s.holes.clone());
        let holes: Vec<ElementRef> = match data.reach {
            Reach::Hole | Reach::Panel(_) => {
                let holes = sites.iter().filter(|s| s.hole);
                holes.map(|s| s.round.clone()).collect()
            }
            Reach::Gap => {
                let across = sites.iter().filter_map(|s| ground.across(s));
                below
                    .chain(across.flat_map(|(_, far)| ground.stack(&far).holes))
                    .collect()
            }
            Reach::Free | Reach::Grip(_) => below.collect(),
        };
        holes.into_iter().map(|h| (h, wide)).collect()
    }

    fn pick_site(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        // An element of a component below the active product.
        choose(cx, item)?;
        let ground = Ground::of(&cx.build.shapes, &cx.constraints.paths);
        let site = ground.site(item, cx.pick_at).ok_or("err_stdp_round")?;
        let same = |s: &Site| s.round == site.round;
        if let Some(i) = self.sites.iter().position(same) {
            self.sites.remove(i);
            return Ok(());
        }
        if self.sites.is_empty() {
            self.chooser.fit(2.0 * site.radius);
        }
        let in_a_gap = reach::reach(self.chooser.choice()) == Reach::Gap;
        self.sites.push(if in_a_gap {
            towards_the_gap(&ground, &site)
        } else {
            site
        });
        Ok(())
    }

    /// Takes the holes of this size in all parts that nothing stands in.
    fn take_empty(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let choice = self.chooser.choice();
        let family = library::catalogue::family(&choice.family).ok_or("err_std_family")?;
        let ground = Ground::of(&cx.build.shapes, &cx.constraints.paths);
        let found = ground.empty(&|diameter| {
            library::catalogue::size_for(family, &choice.size, diameter)
                == Some(choice.size.as_str())
        });
        let new = |site: &Site| {
            let near = 1e-3 * (1.0 + site.radius);
            !self.sites.iter().any(|s| s.at.distance(site.at) <= near)
        };
        let found: Vec<Site> = found.into_iter().filter(new).collect();
        if found.is_empty() {
            return Err("err_stdp_no_empty");
        }
        self.sites.extend(found);
        Ok(())
    }

    /// Can holes be looked for: is it a screw or a stud?
    fn goes_through_holes(&self) -> bool {
        let data = library::data(self.chooser.choice()).ok();
        self.chooser.own().is_none()
            && data.is_some_and(|d| d.thread.is_some() && !d.seat.around && d.hole.is_none())
    }

    /// The rows under More about what goes with a screw.
    fn stack_rows(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let kinds = |now: Washers| FieldValue::Choice {
            options: Washers::KEYS,
            selected: Washers::ALL.iter().position(|w| *w == now).unwrap_or(0),
        };
        let [washer, nut] = self.belonging();
        let washer = washer.is_some() && self.extras.washer;
        let nut = nut.is_some() && self.extras.nut;
        let mut rows = Vec::new();
        if washer {
            rows.push(row(BELOW_HEAD, kinds(self.extras.below_head)));
        }
        if washer && nut {
            rows.push(row(BELOW_NUT, kinds(self.extras.below_nut)));
        }
        if nut {
            rows.push(row(SECOND, FieldValue::Bool(self.extras.second)));
            rows.push(row(TURNS, FieldValue::Number(self.extras.turns)));
        }
        rows
    }

    fn set_stack(&mut self, key: &str, value: &FieldValue) -> bool {
        let extras = &mut self.extras;
        match (key, value) {
            (BELOW_HEAD | BELOW_NUT, FieldValue::Choice { selected, .. }) => {
                let kind = Washers::ALL.get(*selected).copied().unwrap_or_default();
                match key {
                    BELOW_HEAD => extras.below_head = kind,
                    _ => extras.below_nut = kind,
                }
            }
            (SECOND, FieldValue::Bool(b)) => extras.second = *b,
            (TURNS, FieldValue::Number(n)) if (0.0..=50.0).contains(n) => extras.turns = *n,
            _ => return false,
        }
        self.own_length = false;
        true
    }

    fn pick_face(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let (chosen, _) = choose(cx, item)?;
        if !chosen.is_plane() {
            return Err("err_std_plane");
        }
        self.face = Some(chosen);
        self.picks_face = false;
        Ok(())
    }
}

fn unheld(piece: Piece, at: Transform) -> StandardPlace {
    StandardPlace {
        piece,
        at,
        holds: Vec::new(),
    }
}

type HoleSize = (ElementRef, f64);

/// The end of the hole of `site` that looks to another part, if only the
/// other one does.
fn towards_the_gap(ground: &Ground, site: &Site) -> Site {
    let far = ground
        .other_end(site)
        .filter(|_| ground.across(site).is_none());
    let far = far.filter(|end| ground.across(end).is_some());
    far.unwrap_or_else(|| site.clone())
}

/// The parts in triangles, each shape made once and kept in `shapes`. The
/// mesh keeps the solids: the view draws all places of a part with one finer
/// mesh.
fn drawn(parts: &[StandardPlace], shapes: &mut Vec<(Piece, Mesh)>) -> Mesh {
    shapes.retain(|(q, _)| parts.iter().any(|p| p.piece == *q));
    let mut all = Mesh::default();
    for p in parts {
        if !shapes.iter().any(|(q, _)| *q == p.piece) {
            let mesh = match &p.piece {
                Piece::Standard(choice) => {
                    let shape = library::shape(choice);
                    shape.map_or(Mesh::default(), |s| preview_mesh(&s.solid))
                }
                Piece::Own(part) => part.mesh().clone(),
            };
            shapes.push((p.piece.clone(), mesh));
        }
        if let Some((_, mesh)) = shapes.iter().find(|(q, _)| *q == p.piece) {
            add_moved(&mut all, mesh, &p.at);
        }
    }
    all
}

impl Command for StandardParts {
    fn id(&self) -> &'static str {
        "asm_standard_parts"
    }

    fn prompt(&self) -> &'static str {
        if self.picks_face {
            "prompt_asm_standard_parts_face"
        } else {
            "prompt_asm_standard_parts"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        let face = self.face.iter().map(|f| f.item.clone());
        let sites = self.sites.iter().map(|s| s.item.clone());
        sites.chain(face).collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        kept_rows::recall(cx, self, KEPT);
        cx.read_own_parts();
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = self.chooser.rows();
        let picked = (!self.sites.is_empty()).then(|| Pick::Several(self.sites.len()));
        rows.push(row(
            ON,
            FieldValue::Slot {
                filled: picked,
                active: !self.picks_face,
            },
        ));
        if !self.sites.is_empty() {
            rows.push(row(ALIKE, FieldValue::Bool(self.alike)));
            rows.push(row(OTHER_END, FieldValue::Button { enabled: true }));
        }
        let [washer, nut] = self.belonging();
        if washer.is_some() {
            rows.push(row(WASHER, FieldValue::Bool(self.extras.washer)));
        }
        if nut.is_some() {
            rows.push(row(NUT, FieldValue::Bool(self.extras.nut)));
        }
        // After the washer and the nut: before them it pushed the nut out of
        // sight in a window 800 high.
        if self.goes_through_holes() {
            rows.push(row(EMPTY, FieldValue::Button { enabled: true }));
        }
        rows.extend(self.note.map(|key| row(NOTE, FieldValue::Info(key))));
        rows.push(more_heading());
        rows.extend(self.stack_rows());
        rows.push(row(FACE, slot(self.face.as_ref(), self.picks_face)));
        rows.push(row(OFFSET, FieldValue::Length(self.offset)));
        rows.push(row(HOLD, FieldValue::Bool(self.hold)));
        if self.chooser.own().is_none() {
            rows.push(row(DRILL, FieldValue::Bool(self.drill)));
            if self.drill && self.goes_through_holes() {
                rows.push(row(
                    CLEARANCE,
                    FieldValue::Choice {
                        options: CLEARANCES,
                        selected: self.clearance,
                    },
                ));
            }
        }
        rows.extend(self.chooser.more());
        rows
    }

    fn live_text(&self, key: &str) -> bool {
        key == SEARCH
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == FOLDER {
            return self.folder.clone();
        }
        self.chooser.text(key, lang).unwrap_or_default()
    }

    fn set_text(&mut self, cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            SEARCH => self.chooser.search(text),
            FOLDER => {
                let folder = RowValue::Text(text.trim().to_owned());
                let set = cx.options.set(&OWN_PARTS_FOLDER, &folder);
                set.map_err(|why| why.key())?;
                cx.read_own_parts();
            }
            _ => {}
        }
        Ok(())
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.chooser.list(key).unwrap_or_default()
    }

    fn list_columns(&self, key: &str, _lang: Lang) -> Vec<String> {
        self.chooser.columns(key)
    }

    fn pictures(&self, key: &str) -> Vec<Arc<Picture>> {
        self.chooser.pictures(key)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.chooser.format = cx.options.reading_format();
        self.chooser.offer_used(&cx.options);
        self.folder = cx.options.text(&OWN_PARTS_FOLDER);
        if crate::platform::file_backup() {
            self.chooser.offer(&cx.memory.own_parts);
        }
        self.arrange(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, &value) {
            (ON, FieldValue::Slot { filled, .. }) => {
                self.picks_face = false;
                if filled.is_none() {
                    self.sites.clear();
                }
            }
            (FACE, FieldValue::Slot { filled, .. }) => {
                self.picks_face = true;
                if filled.is_none() {
                    self.face = None;
                }
            }
            (ALIKE, FieldValue::Bool(b)) => self.alike = *b,
            (WASHER, FieldValue::Bool(b)) => self.extras.washer = *b,
            (NUT, FieldValue::Bool(b)) => {
                self.extras.nut = *b;
                self.own_length = false;
            }
            (HOLD, FieldValue::Bool(b)) => self.hold = *b,
            (DRILL, FieldValue::Bool(b)) => self.drill = *b,
            (CLEARANCE, FieldValue::Choice { selected, .. }) => {
                self.clearance = (*selected).min(CLEARANCES.len() - 1);
            }
            _ if self.set_stack(key, &value) => {}
            (OFFSET, FieldValue::Length(v)) if v.is_finite() => self.offset = *v,
            _ => {
                let before = self.chooser.choice().clone();
                self.chooser.set(key, &value);
                let now = self.chooser.choice();
                let sized = before.size != now.size || before.family != now.family;
                let typed = reach::decided(&before) != reach::decided(now);
                self.own_length = !sized && (self.own_length || typed);
            }
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        if key == EMPTY {
            self.take_empty(cx)?;
        }
        if key == OTHER_END {
            let ground = Ground::of(&cx.build.shapes, &cx.constraints.paths);
            let turned = |s: &Site| ground.other_end(s).unwrap_or_else(|| s.clone());
            self.sites = self.sites.iter().map(turned).collect();
        }
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let done = if self.picks_face {
            self.pick_face(cx, item)
        } else {
            self.pick_site(cx, item)
        };
        self.refused = done.err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn refusal(&self, cx: &Cx, item: &SelItem) -> Option<&'static str> {
        refusal_of(cx, item)
    }

    /// A round face or its rim before the flat face around it.
    fn prefers(&self, cx: &Cx, item: &SelItem) -> bool {
        if self.picks_face {
            return choose(cx, item).is_ok_and(|(c, _)| c.is_plane());
        }
        let ground = Ground::of(&cx.build.shapes, &cx.constraints.paths);
        ground.site(item, None).is_some()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        Some(self.preview.clone())
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.refusal_of_part().map_or(Ok(()), Err))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.arrange(cx);
        if let Some(why) = self.refusal_of_part() {
            return Err(why);
        }
        kept_rows::remember(cx, self, KEPT);
        if self.chooser.own().is_none() {
            remember_use(cx, self.chooser.choice());
        }
        cx.constraints.standard = Some(self.request.clone());
        Ok(Flow::Finish)
    }
}
