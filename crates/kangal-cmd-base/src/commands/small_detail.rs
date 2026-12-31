// SPDX-License-Identifier: AGPL-3.0-or-later
//! The list of small detail in a dialog (docs/design/small-detail.md, "In the
//! window"): what is found below a size, which of it goes and which stays, and
//! the body without it once it is asked for. The Small Detail command of a part
//! and that of an analysis hold one.

use crate::body::Body;
use crate::command::{Field, FieldValue, ListRow, RowSign, ViewRequest};
use crate::detail::{self, Detail, Kind};
use crate::i18n::{tr, Lang};
use crate::measure::solid_properties;
use crate::naming::FaceName;
use crate::progress;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::defeature::DefeatureError;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::{preview_mesh, tessellate};

const BELOW: &str = "f_detail_below";
const LIST: &str = "f_detail_list";
const ALL: &str = "f_detail_all";
const SHOW: &str = "f_detail_show";
/// The button that computes the body without what goes.
pub const TRY: &str = "f_detail_try";
const CHANGE: &str = "f_detail_change";
const EDGES: &str = "f_detail_edges";

/// In the order of [`Kind::ALL`]: the row that lists a kind or not, and what one
/// of it is called.
const KINDS: [(&str, &str); 6] = [
    ("f_detail_holes", "detail_hole"),
    ("f_detail_sunk", "detail_sunk"),
    ("f_detail_raised", "detail_raised"),
    ("f_detail_rounds", "detail_round"),
    ("f_detail_chamfers", "detail_chamfer"),
    ("f_detail_slivers", "detail_sliver"),
];

fn at(kind: Kind) -> usize {
    Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0)
}

struct Row {
    detail: Detail,
    goes: bool,
    /// Something stands on it: it stays.
    is_held: bool,
    /// Why it cannot go, once that was tried.
    why: Option<&'static str>,
}

/// The body without what goes.
struct Done {
    /// What went, by its faces.
    of: Vec<Vec<FaceName>>,
    steps: Vec<Vec<FaceName>>,
    solid: Solid,
    preview: Mesh,
    /// The change of the volume, percent.
    change: Option<f64>,
}

/// The list and what is chosen in it.
pub struct SmallDetail {
    body: Option<Body>,
    mesh: Mesh,
    below: f64,
    kinds: [bool; 6],
    list: Vec<Row>,
    /// Faces something stands on.
    held: Vec<FaceName>,
    /// Edges too short that go with none.
    short_edges: usize,
    last: Option<usize>,
    done: Option<Done>,
    format: NumberFormat,
    lang: Lang,
}

/// The size proposed for a body: a sixteenth of its longest side, as the
/// element size of a mesh is.
fn proposed(mesh: &Mesh) -> f64 {
    let size = (mesh.bounds()).map_or(16.0, |(lo, hi)| (hi - lo).max_element());
    let v = size / 16.0;
    if !v.is_finite() || v <= 0.0 {
        return 1.0;
    }
    // Two digits are enough.
    let step = 10.0_f64.powf(v.log10().floor() - 1.0);
    (v / step).round() * step
}

impl SmallDetail {
    pub fn new(format: NumberFormat, lang: Lang) -> SmallDetail {
        SmallDetail {
            body: None,
            mesh: Mesh::default(),
            below: 1.0,
            kinds: [true; 6],
            list: Vec::new(),
            held: Vec::new(),
            short_edges: 0,
            last: None,
            done: None,
            format,
            lang,
        }
    }

    /// Looks at `body`. `held`: faces something stands on, which stay. `below`:
    /// up to which size; else a size is proposed. Of what is found only slivers
    /// go until the person says more.
    pub fn look_at(&mut self, body: Body, held: Vec<FaceName>, below: Option<f64>) {
        self.mesh = tessellate(&body.solid);
        self.below = below.unwrap_or_else(|| proposed(&self.mesh));
        self.body = Some(body);
        self.held = held;
        self.kinds = [true; 6];
        self.list.clear();
        self.find();
    }

    /// Only what `steps` ([`SmallDetail::steps`]) took away goes: how it was
    /// left last.
    pub fn choose(&mut self, steps: &[Vec<FaceName>]) {
        let Some(body) = &self.body else {
            return;
        };
        let away = detail::gone(body, steps);
        for row in &mut self.list {
            let is_away = |f: &FaceName| away.contains(f);
            row.goes = !row.is_held && row.detail.faces.iter().all(is_away);
        }
    }

    pub fn has_body(&self) -> bool {
        self.body.is_some()
    }

    pub fn below(&self) -> f64 {
        self.below
    }

    /// Lists what there is up to the size; what was chosen before stays chosen.
    fn find(&mut self) {
        let Some(body) = &self.body else {
            return;
        };
        let was: Vec<(Vec<FaceName>, bool)> = (self.list.iter())
            .map(|r| (r.detail.faces.clone(), r.goes))
            .collect();
        let found = detail::find(body, &self.mesh, self.below);
        self.short_edges = found.short_edges;
        let held = &self.held;
        let row = |detail: Detail| {
            let is_held = detail.faces.iter().any(|f| held.contains(f));
            let before = was.iter().find(|w| w.0 == detail.faces);
            // Nobody asks for a sliver; anything else may have been drawn
            // for a reason.
            let goes = before.map_or(detail.kind == Kind::Sliver, |w| w.1);
            Row {
                goes: !is_held && goes,
                is_held,
                why: None,
                detail,
            }
        };
        self.list = found.details.into_iter().map(row).collect();
        self.last = None;
        self.done = None;
    }

    /// The rows of the kinds that are asked for, by their place in `list`.
    fn listed(&self) -> impl Iterator<Item = usize> + '_ {
        (0..self.list.len()).filter(move |i| self.kinds[at(self.list[*i].detail.kind)])
    }

    fn going(&self) -> impl Iterator<Item = &Row> + '_ {
        self.listed().map(move |i| &self.list[i]).filter(|r| r.goes)
    }

    /// The faces of all that goes.
    pub fn faces(&self) -> Vec<FaceName> {
        self.going().flat_map(|r| r.detail.faces.clone()).collect()
    }

    /// Does nothing go?
    pub fn is_empty(&self) -> bool {
        self.going().next().is_none()
    }

    /// The other way for `row`; one that something stands on stays.
    fn turn(&mut self, i: usize) -> Result<(), &'static str> {
        self.last = Some(i);
        let row = &mut self.list[i];
        if row.is_held {
            return Err("err_detail_held");
        }
        row.goes = !row.goes;
        row.why = None;
        self.done = None;
        Ok(())
    }

    /// A face was clicked in the view: the detail it belongs to. False when it
    /// belongs to none.
    pub fn pick(&mut self, face: &FaceName) -> Result<bool, &'static str> {
        let found = (self.listed()).find(|i| self.list[*i].detail.faces.contains(face));
        match found {
            Some(i) => self.turn(i).map(|()| true),
            None => Ok(false),
        }
    }

    /// The body without what goes, computed unless it is there. What cannot go
    /// is marked and stays; true when there was some.
    pub fn compute(&mut self) -> bool {
        let of: Vec<Vec<FaceName>> = self.going().map(|r| r.detail.faces.clone()).collect();
        if self.done.as_ref().is_some_and(|d| d.of == of) {
            return false;
        }
        self.done = None;
        let Some(body) = self.body.as_ref().filter(|_| !of.is_empty()) else {
            return false;
        };
        let mut asked = 0;
        let away = detail::take_away(body, &of, &mut || {
            // How often it asks is not known before.
            progress::part(asked, 0);
            asked += 1;
            !progress::cancelled()
        });
        if progress::cancelled() {
            return false;
        }
        let volume = |s: &Solid| solid_properties(s).map(|p| p.volume);
        let change = volume(&away.body.solid).zip(volume(&body.solid));
        let change = change.map(|(now, was)| 100.0 * (now / was - 1.0));
        let left: Vec<&Vec<FaceName>> = away.stay.iter().map(|(i, _)| &of[*i]).collect();
        for (faces, (_, why)) in left.iter().zip(&away.stay) {
            for row in &mut self.list {
                if row.detail.faces == **faces {
                    (row.goes, row.why) = (false, Some(reason(why)));
                }
            }
        }
        let is_partly = !left.is_empty();
        let went = of.iter().filter(|f| !left.contains(f)).cloned().collect();
        self.done = Some(Done {
            of: went,
            steps: away.steps,
            preview: preview_mesh(&away.body.solid),
            solid: away.body.solid,
            change,
        });
        is_partly
    }

    /// The faces that go, step by step ([`detail::take_away`]).
    pub fn steps(&self) -> &[Vec<FaceName>] {
        self.done.as_ref().map_or(&[], |d| d.steps.as_slice())
    }

    pub fn preview(&self) -> Option<&Mesh> {
        self.done.as_ref().map(|d| &d.preview)
    }

    pub fn preview_solid(&self) -> Option<&Solid> {
        self.done.as_ref().map(|d| &d.solid)
    }

    pub fn push_fields(&self, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        push(BELOW, FieldValue::Length(self.below));
        for ((key, _), on) in KINDS.into_iter().zip(self.kinds) {
            push(key, FieldValue::Bool(on));
        }
        let rows = self.listed().count();
        let selected = self.last.and_then(|l| self.listed().position(|i| i == l));
        push(LIST, FieldValue::List { rows, selected });
        push(ALL, FieldValue::Button { enabled: rows > 0 });
        let enabled = selected.is_some();
        push(SHOW, FieldValue::Button { enabled });
        let enabled = !self.is_empty() && self.done.is_none();
        push(TRY, FieldValue::Button { enabled });
        if self.done.is_some() {
            push(CHANGE, FieldValue::Text);
        }
        if self.short_edges > 0 {
            push(EDGES, FieldValue::Text);
        }
    }

    /// The text of row `key`, when it is one of these.
    pub fn text(&self, key: &str) -> Option<String> {
        let with = |key, a: &str, b: &str| {
            let text = tr(self.lang, key).replacen("{}", a, 1);
            text.replacen("{}", b, 1)
        };
        match key {
            CHANGE => {
                let done = self.done.as_ref()?;
                let change = done.change.map_or("?".into(), |v| format!("{v:+.3}"));
                Some(with("detail_change", &done.of.len().to_string(), &change))
            }
            EDGES => {
                let short = self.format.result(Quantity::Length, self.shortest());
                let count = self.short_edges.to_string();
                Some(with("detail_edges", &count, &short))
            }
            _ => None,
        }
    }

    fn shortest(&self) -> f64 {
        kangal_kernel::detail::SLIVER * self.below
    }

    pub fn rows(&self, key: &str) -> Option<Vec<ListRow>> {
        let row = |i: usize| {
            let r = &self.list[i];
            let name = tr(self.lang, KINDS[at(r.detail.kind)].1);
            let size = self.format.result(Quantity::Length, r.detail.size);
            let said = match (r.is_held, r.why) {
                (true, _) => Some("detail_held"),
                (false, Some(why)) => Some(why),
                (false, None) => (!r.goes).then_some("detail_kept"),
            };
            let said = said.map_or(String::new(), |k| format!(": {}", tr(self.lang, k)));
            ListRow::plain(format!("{name} {size}{said}"))
        };
        (key == LIST).then(|| self.listed().map(row).collect())
    }

    pub fn sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let i = self.listed().nth(row).filter(|_| key == LIST)?;
        let r = &self.list[i];
        match (r.goes, r.why) {
            (true, _) => Some(RowSign::Chosen),
            (false, Some(_)) => Some(RowSign::Bad),
            (false, None) => None,
        }
    }

    /// A click on row `row` of list `key`.
    pub fn select_row(&mut self, key: &str, row: Option<usize>) -> Result<(), &'static str> {
        let i = row.filter(|_| key == LIST);
        match i.and_then(|r| self.listed().nth(r)) {
            Some(i) => self.turn(i),
            None => Ok(()),
        }
    }

    /// Takes a value of one of its rows; false for a row that is not its own.
    pub fn set_field(&mut self, key: &str, value: FieldValue) -> bool {
        match value {
            FieldValue::Length(v) if key == BELOW => {
                if v.is_finite() && v > 0.0 && v != self.below {
                    self.below = v;
                    self.find();
                }
                true
            }
            FieldValue::Bool(on) => {
                let Some(k) = KINDS.iter().position(|(own, _)| *own == key) else {
                    return false;
                };
                self.kinds[k] = on;
                self.last = None;
                self.done = None;
                true
            }
            _ => false,
        }
    }

    /// A button; `None` for one that is not its own. It may ask for a view.
    pub fn press(&mut self, key: &str) -> Option<Option<ViewRequest>> {
        match key {
            ALL => {
                let all: Vec<usize> = self.listed().filter(|i| !self.list[*i].is_held).collect();
                let goes = !all.iter().all(|i| self.list[*i].goes);
                for i in all {
                    (self.list[i].goes, self.list[i].why) = (goes, None);
                }
                self.done = None;
                Some(None)
            }
            SHOW => Some(self.last.and_then(|i| self.close_up(i))),
            TRY => {
                self.compute();
                Some(None)
            }
            _ => None,
        }
    }

    /// The view close to detail `i`, with some of what is around it.
    fn close_up(&self, i: usize) -> Option<ViewRequest> {
        let body = self.body.as_ref()?;
        let faces = self.list.get(i)?.detail.faces.iter();
        let ids: Vec<usize> = faces.filter_map(|f| body.resolve_face(f).ok()).collect();
        let on = |f: u32| ids.contains(&(f as usize));
        let points = (self.mesh.tris.iter())
            .filter(|t| on(t.face))
            .flat_map(|t| t.p);
        let (lo, hi) = points.fold((DVec3::MAX, DVec3::MIN), |(lo, hi), p| {
            (lo.min(p), hi.max(p))
        });
        let around = DVec3::splat((hi - lo).max_element());
        around.is_finite().then_some(ViewRequest::ShowBox {
            lo: lo - around,
            hi: hi + around,
        })
    }
}

fn reason(why: &DefeatureError) -> &'static str {
    match why {
        DefeatureError::UnsupportedSurface { .. } => "detail_free_neighbour",
        DefeatureError::DoesNotClose { .. } | DefeatureError::AllFaces => "detail_open",
        _ => "detail_refused",
    }
}

/// `(key, English, Turkish)`; English only for now.
pub const TEXT: &[(&str, &str, &str)] = &[
    (BELOW, "Not larger than", ""),
    ("f_detail_holes", "Holes", ""),
    ("f_detail_sunk", "Pockets and sunk letters", ""),
    ("f_detail_raised", "Bosses and raised letters", ""),
    ("f_detail_rounds", "Rounds", ""),
    ("f_detail_chamfers", "Chamfers", ""),
    ("f_detail_slivers", "Slivers", ""),
    (LIST, "Small detail (marked: goes)", ""),
    (ALL, "All go, or all stay", ""),
    (SHOW, "Zoom to it", ""),
    (TRY, "Show what is left", ""),
    (CHANGE, "Taken away", ""),
    (EDGES, "Short edges", ""),
    ("detail_hole", "Hole", ""),
    ("detail_sunk", "Pocket", ""),
    ("detail_raised", "Boss", ""),
    ("detail_round", "Round", ""),
    ("detail_chamfer", "Chamfer", ""),
    ("detail_sliver", "Sliver", ""),
    ("detail_kept", "stays", ""),
    ("detail_held", "stays, something stands on it", ""),
    (
        "detail_open",
        "cannot go, the faces around it do not close over it",
        "",
    ),
    (
        "detail_free_neighbour",
        "cannot go, a free-form face beside it cannot be carried on",
        "",
    ),
    ("detail_refused", "cannot go", ""),
    ("detail_change", "{}; the volume changes by {} %", ""),
    (
        "detail_edges",
        "{} shorter than {} stay: they go with no face",
        "",
    ),
    (
        "err_detail_held",
        "Something of the analysis stands on it: move that first",
        "",
    ),
    (
        "err_detail_no_such",
        "This face belongs to no detail of the list: raise the size, or show its kind",
        "",
    ),
    ("err_detail_stopped", "Stopped: nothing was taken away", ""),
    ("f_detail_note", "Note", ""),
    ("err_detail_none", "Nothing is chosen to go", ""),
    (
        "err_detail_some_stay",
        "Some of it cannot go and is marked in the list; OK again takes the rest away",
        "",
    ),
];
