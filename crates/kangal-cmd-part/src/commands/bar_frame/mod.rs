// SPDX-License-Identifier: AGPL-3.0-or-later
//! Frame (Part Design): the Frame Definition dialog (docs/design/frame.md): lines,
//! the profile, how bars meet, plates. Every bar gets a body of its own
//! (docs/adr/0013-several-bodies.md). `rows.rs` shows the data, `edit.rs` takes what
//! was changed.

mod edit;
mod rows;

use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::frame::{self, CornerKind, Frame, Made, Profile, Section};
use crate::i18n::Lang;
use crate::material::{self, Target};
use crate::params::ParamRef;
use crate::standard_part::library::Choice;
use crate::transformation::{item_of, pick_of};
use crate::units::NumberFormat;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const BASE: &str = "Frame";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Lines,
    Sketch,
    Up,
}

struct Computed {
    data: Frame,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    made: Option<Made>,
}

/// The Frame Definition dialog; also used to redefine one.
pub struct BarFrameCommand {
    editing: Option<FeatureId>,
    data: Frame,
    active: Active,
    /// Picks one line of a sketch, not the sketch.
    single: bool,
    /// What the boxes show, as of the last update.
    up: Option<Pick>,
    sketch: Option<Pick>,
    /// The rows chosen in the lists: a bar, a corner (a node), a plate.
    bar: Option<Vec<u32>>,
    corner: Option<usize>,
    plate: Option<u32>,
    /// The library profile while a drawn one is used, and the other way round.
    choice: Choice,
    drawn: Option<FeatureId>,
    computed: Option<Computed>,
    format: NumberFormat,
}

impl Default for BarFrameCommand {
    fn default() -> Self {
        let choice = Choice::new("tube_square", "50x50x3");
        let section = Section::new(Profile::Library(choice.clone()));
        BarFrameCommand {
            editing: None,
            data: Frame::new(section),
            active: Active::Lines,
            single: false,
            up: None,
            sketch: None,
            bar: None,
            corner: None,
            plate: None,
            choice,
            drawn: None,
            computed: None,
            format: NumberFormat::default(),
        }
    }
}

impl BarFrameCommand {
    pub fn edit(id: FeatureId, data: &Frame) -> Self {
        let mut out = BarFrameCommand {
            editing: Some(id),
            data: data.clone(),
            ..BarFrameCommand::default()
        };
        match &data.section.profile {
            Profile::Library(choice) => out.choice = choice.clone(),
            Profile::Drawn(sketch) => out.drawn = Some(*sketch),
        }
        out
    }

    /// Selects the lines in the view.
    pub fn show_selection(&self, cx: &mut Cx) {
        let lines = self.data.lines.iter().map(|l| &l.of);
        cx.selection = lines.filter_map(item_of).collect();
    }

    fn made(&self) -> Option<&Made> {
        self.computed.as_ref()?.made.as_ref()
    }

    fn failure(&self) -> Option<&Failure> {
        self.computed.as_ref()?.outcome.failure()
    }

    /// What is missing before anything can be made.
    fn check(&self) -> Result<(), &'static str> {
        if self.data.lines.is_empty() {
            return Err("err_frame_no_line");
        }
        match self.data.section.profile {
            Profile::Drawn(FeatureId(0)) => Err("err_frame_no_sketch"),
            _ => Ok(()),
        }
    }

    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            let body = match (&c.input, &input) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            };
            body && c.data == self.data
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut kept = None;
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            Ok(()) => {
                let body_of = |f: FeatureId| cx.build.body(cx.build.home(f));
                let (doc, build) = (&cx.doc, &cx.build);
                let made = frame::every(
                    doc,
                    build,
                    &self.data,
                    self.editing,
                    input.as_deref(),
                    &body_of,
                );
                Outcome::noted(made.map(|made| {
                    let mesh = drawn(&made);
                    let note = made.note.clone();
                    kept = Some(made);
                    (mesh, note)
                }))
            }
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            made: kept,
        });
    }
}

/// All bars and plates in one picture.
fn drawn(made: &Made) -> Mesh {
    let mut mesh = Mesh::default();
    for piece in &made.found {
        let part = preview_mesh(&piece.body.solid);
        mesh.tris.extend(part.tris);
        mesh.edges.extend(part.edges);
        mesh.edge_of.extend(part.edge_of);
        mesh.exact.extend(part.exact);
    }
    mesh
}

impl Command for BarFrameCommand {
    fn id(&self) -> &'static str {
        "bar_frame"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Lines => "prompt_bar_frame",
            Active::Sketch => "prompt_bar_frame_sketch",
            Active::Up => "prompt_bar_frame_up",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Lines if self.single => SelFilter::WireframeElement,
                Active::Lines => SelFilter::Wireframe,
                Active::Sketch => SelFilter::Sketch,
                Active::Up => SelFilter::Direction,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        self.shown()
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.listed(key)
    }

    fn row_help(&self, key: &str, lang: Lang) -> String {
        rows::help(key, lang)
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, rows::NOTE, self.failure(), lang)
    }

    fn param_target(&self, key: &str) -> Option<ParamRef> {
        let what = match key {
            rows::PLATE_THICKNESS => "Thickness",
            rows::PLATE_ROOM => "Room",
            rows::PLATE_BORDER => "Border",
            rows::PLATE_HOLE => "Hole",
            rows::PLATE_EDGE => "Edge",
            rows::PLATE_LEG1 => "FirstLeg",
            rows::PLATE_LEG2 => "SecondLeg",
            rows::PLATE_CLEAR => "Clear",
            _ => return None,
        };
        let path = format!("Plate.{}\\{what}", self.plate?);
        Some(ParamRef::feature(self.editing?, path))
    }

    /// The section of one bar is no parameter: that of the frame is.
    fn formula_row(&self, key: &str) -> Option<bool> {
        let section = [rows::TURN, rows::OFFSET_X, rows::OFFSET_Y].contains(&key);
        (section && self.own_section().is_some()).then_some(false)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.format = cx.options.reading_format();
        self.up = self.data.up.as_ref().map(|r| pick_of(cx, r));
        self.sketch = match self.section().profile {
            Profile::Drawn(FeatureId(0)) | Profile::Library(_) => None,
            Profile::Drawn(sketch) => Some(Pick::Feature(sketch)),
        };
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.set(key, value);
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        self.choose(key, row);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.pressed(key)?;
        self.update(cx);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.take(cx, item);
        self.show_selection(cx);
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.computed.as_ref()?.outcome.made().cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn holds_pick(&self) -> bool {
        !self.data.lines.is_empty()
    }

    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.computed.as_ref()?.outcome.ready().map(|_| ()))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        let Some(Computed {
            outcome,
            made: Some(made),
            ..
        }) = &self.computed
        else {
            self.check()?;
            return Err(self.failure().map_or("err_frame_no_line", |f| f.key));
        };
        outcome.ready()?;
        let found: Vec<Vec<u32>> = made.found.iter().map(|f| f.behind.clone()).collect();
        let material = made.layout.bars.first().and_then(|b| b.cut.material);
        let kind = FeatureKind::Frame(Box::new(self.data.clone()));
        // A bar does not grow together with a body that has a solid.
        let taken = self.editing.is_none() && cx.build.input(&cx.doc, None).is_some();
        let id = match taken {
            true => {
                cx.doc.checkpoint();
                let id = cx.doc.add_body_of(None, BASE, kind);
                cx.select_only(id);
                cx.committed = Some(id);
                id
            }
            false => feature::commit(cx, self.editing, BASE, kind),
        };
        if let Some(body) = cx.doc.body_of(id) {
            let materials = &mut cx.doc.state.materials;
            if self.editing.is_none() && materials.of_body(body).is_none() {
                materials.set(Target::Body(body), material.and_then(material::builtin));
            }
        }
        cx.doc.settle_frame(id, &found);
        Ok(Flow::Finish)
    }
}

/// The name of a bar in the lists: `1.3`.
fn label(key: &[u32]) -> String {
    let all: Vec<String> = key.iter().map(u32::to_string).collect();
    all.join(".")
}

const CORNERS: [CornerKind; 2] = [CornerKind::Mitre, CornerKind::InTurn];

/// Is `r` something lines can be taken from?
fn gives_lines(cx: &Cx, r: &Reference) -> bool {
    match r {
        Reference::Plane(id) => {
            cx.doc.sketch(*id).is_some()
                || crate::rib::reference_line(&cx.doc, &cx.build, *id).is_some()
                || crate::rib::is_wire(&cx.doc, &cx.build, *id)
        }
        Reference::Element { .. } => true,
        Reference::Sub(name) => matches!(name, crate::naming::SubName::Edge(_)),
        Reference::Frame(_) => false,
    }
}
