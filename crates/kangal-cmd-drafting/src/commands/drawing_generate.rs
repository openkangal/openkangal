// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generate Dimensions and Generate Dimensions Step by Step
//! (docs/design/drafting.md section 12): the part's own dimensions put on the
//! views of the active sheet (`crate::drawing_generate`).
//!
//! Generate Dimensions takes the views picked (none: every view of the
//! sheet), what to generate from (sketch constraints, feature values, the
//! constraints of a product, its parts) and which sorts of dimensions, the
//! sizes over all, and what only holds a sketch; OK
//! generates them all as one undo step and says how many, and which are
//! left out and why. Step by Step
//! shows them one at a time: Next keeps the one shown and shows the next,
//! Skip drops it; OK stops and keeps what was kept and shown, Cancel takes
//! them all back. It takes what Generate Dimensions was last set to.

use super::view_place;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::commands::kept_rows;
use crate::drawing::{self, ItemId};
use crate::drawing_dim::{Dimension, Spacing};
use crate::drawing_generate::{self as gen, DesignDim, Sort, Source, Why};
use crate::i18n::tr;

/// The views of the active sheet that show a part with dimensions.
fn part_views(cx: &Cx) -> Vec<ItemId> {
    let Some(d) = cx.doc.drawing() else {
        return Vec::new();
    };
    d.active()
        .views
        .iter()
        // The part's dimensions are those of its folded shape.
        .filter(|v| !v.look.unfolded)
        .filter(|v| {
            v.source
                .as_deref()
                .and_then(|s| cx.drawing.get(s))
                .is_some_and(|r| !r.design.is_empty())
        })
        .map(|v| v.id)
        .collect()
}

/// The rows of [`Wanted`], in the order they show.
const ROWS: [&str; 9] = [
    "f_drw_gen_sketch",
    "f_drw_gen_features",
    "f_drw_gen_parts",
    "f_drw_gen_lengths",
    "f_drw_gen_rounds",
    "f_drw_gen_angles",
    "f_drw_gen_hidden",
    "f_drw_gen_overall",
    "f_drw_gen_holds",
];

/// Which dimensions to generate: a tick for each of [`ROWS`].
#[derive(Clone, Copy, Debug, PartialEq)]
struct Wanted([bool; 9]);

impl Default for Wanted {
    fn default() -> Self {
        // A product's own constraints; its parts have drawings of theirs.
        // What only holds a sketch is nothing to make or measure.
        let mut on = [true; 9];
        on[2] = false;
        on[8] = false;
        Wanted(on)
    }
}

impl Wanted {
    fn takes(&self, d: &DesignDim) -> bool {
        let [sketch, features, parts, lengths, rounds, angles, ..] = self.0;
        let from = match d.from {
            Source::Sketch => sketch,
            Source::Feature => features,
            Source::Part => parts,
            Source::Product => true,
        };
        from && match d.kind.sort() {
            Sort::Length => lengths,
            Sort::Round => rounds,
            Sort::Angle => angles,
        }
    }

    /// What only holds the sketch, too.
    fn holds(&self) -> bool {
        self.0[8]
    }

    /// The same for the run itself; `part`: a part is shown, whose size over
    /// all is wanted.
    fn run(&self, spacing: Spacing, part: bool) -> gen::Wanted {
        gen::Wanted {
            hidden: self.0[6],
            overall: self.0[7] && self.0[3] && part,
            spacing,
        }
    }

    fn set(&mut self, key: &str, on: bool) {
        if let Some(i) = ROWS.iter().position(|k| *k == key) {
            self.0[i] = on;
        }
    }
}

/// What a run makes, by view, and how many it was to make.
#[derive(Default)]
struct Found {
    made: Vec<(ItemId, Dimension)>,
    of: usize,
    /// What is not made as it stands in the model, by name, and why.
    left: Vec<(String, Why)>,
}

/// So many names of one reason; the rest is a number.
const NAMES: usize = 12;

impl Found {
    /// What the status bar says of a run.
    fn note(&self, cx: &Cx) -> (&'static str, String) {
        let count = format!("{} of {}", self.made.len(), self.of);
        let mut why = String::new();
        for reason in Why::ALL {
            let names: Vec<&str> = (self.left.iter().filter(|l| l.1 == reason))
                .map(|l| l.0.as_str())
                .collect();
            if names.is_empty() {
                continue;
            }
            let mut list = names[..names.len().min(NAMES)].join(", ");
            if names.len() > NAMES {
                list += &format!(" +{}", names.len() - NAMES);
            }
            if reason.is_counted() {
                list = format!("{} ({list})", names.len());
            }
            let text = tr(cx.options.language, reason.key()).replacen("{}", &list, 1);
            why += &format!("; {text}");
        }
        if why.is_empty() {
            ("note_drw_generated", count)
        } else {
            ("note_drw_generated_why", count + &why)
        }
    }
}

/// The dimensions to generate in `views` (none: every view of the sheet
/// showing a part), by view; their names (each source apart) once.
fn candidates(cx: &Cx, views: &[ItemId], wanted: &Wanted) -> Found {
    let Some(d) = cx.doc.drawing() else {
        return Found::default();
    };
    let all = part_views(cx);
    let chosen: Vec<ItemId> = if views.is_empty() {
        all
    } else {
        all.into_iter().filter(|v| views.contains(v)).collect()
    };
    // Each source document apart: its views in sheet order.
    let mut sources: Vec<&str> = Vec::new();
    for v in d.active().views.iter().filter(|v| chosen.contains(&v.id)) {
        if let Some(s) = v.source.as_deref() {
            if !sources.contains(&s) {
                sources.push(s);
            }
        }
    }
    let mut out = Found::default();
    let taken = view_place::taken(d.active(), &cx.drawing, &[]);
    let mut ground = gen::Ground::on(d.active(), taken);
    for s in sources {
        let Some(src) = cx.drawing.get(s) else {
            continue;
        };
        let (designs, holding): (Vec<DesignDim>, Vec<DesignDim>) = src
            .design
            .iter()
            .filter(|x| wanted.takes(x))
            .cloned()
            .partition(|x| wanted.holds() || !x.holds);
        // What any view of the drawing showing this source holds already.
        let done: Vec<String> = d
            .views()
            .filter(|v| v.source.as_deref() == Some(s))
            .flat_map(|v| v.dimensions.iter().filter_map(|x| x.generated.clone()))
            .collect();
        let mut names: Vec<&str> = designs.iter().map(|x| x.name.as_str()).collect();
        names.retain(|n| !done.iter().any(|x| x == n));
        names.dedup();
        out.of += names.len();
        let views = d
            .active()
            .views
            .iter()
            .filter(|v| chosen.contains(&v.id) && v.source.as_deref() == Some(s));
        let spacing = crate::settings::spacing(cx);
        let part = |x: &DesignDim| matches!(x.from, Source::Sketch | Source::Feature);
        let run = wanted.run(spacing, src.design.iter().any(part));
        let run = gen::generate(views, &designs, &done, run, &mut ground);
        // Sizes over all are no dimensions of the part: counted as they come.
        let own = |n: &str| names.contains(&n);
        let more = run.made.iter().filter_map(|m| m.1.generated.as_deref());
        let more = more.chain(run.left.iter().map(|l| l.0.as_str()));
        out.of += more
            .filter(|n| !own(n) && !done.iter().any(|x| x == n))
            .count();
        let mut held: Vec<String> = holding.into_iter().map(|x| x.name).collect();
        held.dedup();
        out.left.extend(held.into_iter().map(|n| (n, Why::Holds)));
        out.made.extend(run.made);
        out.left.extend(run.left);
    }
    out
}

/// Puts `dim` into view `view`, numbered; its id.
fn insert(cx: &mut Cx, view: ItemId, mut dim: Dimension) -> Option<ItemId> {
    let d = cx.doc.drawing_mut()?;
    let id = d.take_id();
    dim.id = id;
    d.view_mut(view)?.dimensions.push(dim);
    Some(id)
}

fn remove(cx: &mut Cx, id: ItemId) {
    if let Some(d) = cx.doc.drawing_mut() {
        for s in &mut d.sheets {
            for v in &mut s.views {
                v.dimensions.retain(|x| x.id != id);
            }
        }
    }
}

/// The views of the active sheet among `items`.
fn views_in(cx: &Cx, items: &[SelItem]) -> Vec<ItemId> {
    let Some(d) = cx.doc.drawing() else {
        return Vec::new();
    };
    items
        .iter()
        .filter_map(|i| match i {
            SelItem::Feature(f) => d.active().views.iter().find(|v| v.id == f.0).map(|v| v.id),
            _ => None,
        })
        .collect()
}

fn views_pick(views: &[ItemId]) -> Option<Pick> {
    match views {
        [] => None,
        [one] => Some(Pick::Feature(drawing::item(*one))),
        many => Some(Pick::Several(many.len())),
    }
}

/// `drw_generate_dimensions`.
pub struct GenerateDims {
    views: Vec<ItemId>,
    wanted: Wanted,
}

impl GenerateDims {
    pub fn new() -> Self {
        GenerateDims {
            views: Vec::new(),
            wanted: Wanted::default(),
        }
    }
}

impl Command for GenerateDims {
    fn id(&self) -> &'static str {
        "drw_generate_dimensions"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_gen_views"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: false,
            dialog: true,
        }
    }

    fn reads_selection(&self) -> bool {
        true
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if part_views(cx).is_empty() {
            return Err("err_drw_gen_no_part");
        }
        self.views = views_in(cx, &cx.selection.clone());
        kept_rows::recall(cx, self, &ROWS);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let views = Field {
            key: "f_drw_gen_views",
            value: FieldValue::Slot {
                filled: views_pick(&self.views),
                active: true,
            },
        };
        let ticks = ROWS.into_iter().zip(self.wanted.0).map(|(key, on)| Field {
            key,
            value: FieldValue::Bool(on),
        });
        std::iter::once(views).chain(ticks).collect()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_gen_views", FieldValue::Slot { filled: None, .. }) => self.views.clear(),
            (key, FieldValue::Bool(on)) => self.wanted.set(key, on),
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        for v in views_in(cx, std::slice::from_ref(item)) {
            match self.views.iter().position(|x| *x == v) {
                // A second pick of a view takes it out again.
                Some(i) => {
                    self.views.remove(i);
                }
                None => self.views.push(v),
            }
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::remember(cx, self, &ROWS);
        let found = candidates(cx, &self.views, &self.wanted);
        let note = found.note(cx);
        let made = found.made;
        if !made.is_empty() {
            cx.doc.checkpoint();
            let mut ids = Vec::new();
            for (view, dim) in made {
                ids.extend(insert(cx, view, dim));
            }
            cx.selection = ids
                .into_iter()
                .map(|id| SelItem::Feature(drawing::item(id)))
                .collect();
        }
        cx.note = Some(note);
        Ok(Flow::Finish)
    }
}

/// `drw_generate_dimensions_step`.
pub struct GenerateStep {
    queue: Vec<(ItemId, Dimension)>,
    /// The one shown now: index into `queue` and its id in the drawing.
    shown: Option<(usize, ItemId)>,
    kept: Vec<ItemId>,
    /// The undo depth before the first one was shown.
    base: Option<usize>,
}

impl GenerateStep {
    pub fn new() -> Self {
        GenerateStep {
            queue: Vec::new(),
            shown: None,
            kept: Vec::new(),
            base: None,
        }
    }

    /// Shows candidate `i`, if there is one; Finish when none is left.
    fn show(&mut self, cx: &mut Cx, i: usize) -> Flow {
        let Some((view, dim)) = self.queue.get(i).cloned() else {
            self.shown = None;
            return self.stop(cx);
        };
        if self.base.is_none() {
            self.base = Some(cx.doc.undo_depth());
            cx.doc.checkpoint();
        }
        match insert(cx, view, dim) {
            Some(id) => {
                self.shown = Some((i, id));
                cx.selection = vec![SelItem::Feature(drawing::item(id))];
                Flow::Continue
            }
            None => self.show(cx, i + 1),
        }
    }

    /// Ends: what was kept and shown stays.
    fn stop(&mut self, cx: &mut Cx) -> Flow {
        if let Some((_, id)) = self.shown.take() {
            self.kept.push(id);
        }
        cx.selection = self
            .kept
            .iter()
            .map(|id| SelItem::Feature(drawing::item(*id)))
            .collect();
        cx.note = Some(("note_drw_generated", self.kept.len().to_string()));
        Flow::Finish
    }
}

impl Command for GenerateStep {
    fn id(&self) -> &'static str {
        "drw_generate_dimensions_step"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_gen_step"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if part_views(cx).is_empty() {
            return Err("err_drw_gen_no_part");
        }
        let views = views_in(cx, &cx.selection.clone());
        let mut set = GenerateDims::new();
        kept_rows::recall(cx, &mut set, &ROWS);
        self.queue = candidates(cx, &views, &set.wanted).made;
        Ok(self.show(cx, 0))
    }

    fn fields(&self) -> Vec<Field> {
        let live = self.shown.is_some();
        vec![
            Field {
                key: "f_drw_gen_current",
                value: FieldValue::Text,
            },
            Field {
                key: "f_drw_gen_kept",
                value: FieldValue::Count(self.kept.len()),
            },
            Field {
                key: "f_drw_gen_left",
                value: FieldValue::Count(
                    self.shown
                        .map_or(0, |(i, _)| self.queue.len().saturating_sub(i + 1)),
                ),
            },
            Field {
                key: "f_drw_gen_next",
                value: FieldValue::Button { enabled: live },
            },
            Field {
                key: "f_drw_gen_skip",
                value: FieldValue::Button { enabled: live },
            },
        ]
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match (key, self.shown) {
            ("f_drw_gen_current", Some((i, _))) => {
                let d = &self.queue[i].1;
                format!(
                    "{} = {}",
                    d.generated.as_deref().unwrap_or_default(),
                    d.label()
                )
            }
            _ => String::new(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let Some((i, id)) = self.shown else {
            return Ok(Flow::Continue);
        };
        match key {
            "f_drw_gen_next" => {
                self.kept.push(id);
                self.shown = None;
                Ok(self.show(cx, i + 1))
            }
            "f_drw_gen_skip" => {
                remove(cx, id);
                self.shown = None;
                Ok(self.show(cx, i + 1))
            }
            _ => Ok(Flow::Continue),
        }
    }

    fn cancel(&mut self, cx: &mut Cx) -> bool {
        match self.base.take() {
            Some(b) => {
                cx.doc.roll_back_to(b);
                true
            }
            None => false,
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // Nothing kept: no undo step is left.
        if self.shown.is_none() && self.kept.is_empty() {
            if let Some(b) = self.base.take() {
                cx.doc.roll_back_to(b);
            }
        }
        Ok(self.stop(cx))
    }
}
