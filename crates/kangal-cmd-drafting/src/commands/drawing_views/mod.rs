// SPDX-License-Identifier: AGPL-3.0-or-later
//! The view commands of Drafting (docs/design/drafting.md, "Views"):
//! Front, Unfolded, Projection, Isometric, Auxiliary, Section and Detail
//! View. Each
//! opens a dialog with its selection boxes: the Front View's plane (picked
//! in a 3D window and handed over by the workspace, or XY, YZ or ZX of the
//! chosen document), the parent view of the others. A section's cut line
//! and a detail's circle are typed in the dialog or clicked on the sheet
//! (two points each). OK makes the view on the active sheet, projected at
//! once when its 3D is open, placed beside its parent as ISO's first-angle
//! projection puts it (`view_arrange`), as one undo step. Views that do not
//! go on the sheet are not made: the dialog offers what fits (`no_room`).

mod add;
mod clicks;
mod dialog;
mod frames;
mod make;
mod no_room;

use super::region_rows::{RegionKind, RegionRows};
use super::view_arrange::Offer;
use super::view_rows::ViewRows;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, SelFilter, SelItem};
use crate::drawing::{self, ItemId, View};
use crate::drawing_dim::GeomRef;
use crate::drawing_view as dv;
use crate::drawing_view_look::ViewDress;
use glam::DVec2;
use kangal_kernel::draw2d::Stroke;

/// The kinds of view the commands make.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Which {
    Front,
    /// The flat pattern of a sheet metal part.
    Unfolded,
    Projection,
    Isometric,
    Auxiliary,
    Section,
    Detail,
}

/// The origin planes a Front View can lie on when no plane is picked.
const PLANES: &[&str] = &["drw_plane_xy", "drw_plane_yz", "drw_plane_zx"];

/// The regions a Detail View shows.
const DETAIL_SHAPES: &[&str] = &[
    "drw_detail_circle",
    "drw_detail_rectangle",
    "drw_limit_outline",
];

/// The region of a Detail View.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum DetailShape {
    Circle,
    Rectangle,
    Outline,
}

/// The command of every view kind.
pub struct ViewCommand {
    which: Which,
    /// The index in `Sources::open` of the document shown (Front,
    /// Isometric without a parent).
    source: Option<usize>,
    /// The plane picked in a 3D window, taken from `Sources::picked`.
    reference: Option<crate::drawing_source::Picked>,
    plane: usize,
    parent: Option<ItemId>,
    direction: usize,
    /// Auxiliary: radians.
    angle: f64,
    flip: bool,
    from: DVec2,
    to: DVec2,
    center: DVec2,
    radius: f64,
    shape: DetailShape,
    /// Detail: the half sizes of its rectangle.
    half: DVec2,
    /// Section: further parallel cuts, by the points they end at.
    stepped: bool,
    /// Section: the further cuts go on in any direction, turned into the
    /// first.
    aligned: bool,
    steps: Vec<[f64; 2]>,
    /// Auxiliary: the line of the parent it is square to.
    edge: Option<GeomRef>,
    /// Detail: a drawn outline.
    outline: RegionRows,
    /// Front: the largest standard scale that leaves room for the others.
    fit: bool,
    /// Front: the views made along with it (`view_set::SET_KEYS`).
    others: usize,
    /// Front: it looks as this named view of the document.
    named: Option<String>,
    hover: Option<DVec2>,
    /// Front, Isometric: the view turned on the paper, radians.
    turn: f64,
    /// Isometric: the corner it looks from (`view_pictures::CORNERS`), and
    /// is its depth drawn at half?
    corner: usize,
    half_depth: bool,
    /// What the view shows.
    rows: ViewRows,
    /// Points clicked on the sheet so far (section, detail).
    clicks: usize,
    /// Why the last click could not make the view (`Command::take_refusal`).
    refused: Option<&'static str>,
    /// The names of the open documents (the Source list), as of the last
    /// event.
    names: Vec<String>,
    /// The named views of the chosen one, the same way.
    view_names: Vec<String>,
    /// Typed scale; empty: the default (the sheet's, a detail twice its
    /// parent's).
    scale: String,
    /// What to offer after OK found no room on the sheet, until something
    /// is changed.
    offer: Option<Offer>,
    /// How the views go on the sheet then.
    way: no_room::Way,
}

impl ViewCommand {
    pub fn new(which: Which) -> Self {
        ViewCommand {
            which,
            source: None,
            reference: None,
            plane: 2,
            parent: None,
            direction: 0,
            angle: std::f64::consts::FRAC_PI_4,
            flip: false,
            from: DVec2::new(-50.0, 0.0),
            to: DVec2::new(50.0, 0.0),
            center: DVec2::ZERO,
            radius: 10.0,
            shape: DetailShape::Circle,
            half: DVec2::splat(10.0),
            stepped: false,
            aligned: false,
            steps: Vec::new(),
            edge: None,
            outline: RegionRows::new(RegionKind::Outline, true),
            fit: false,
            others: 0,
            named: None,
            hover: None,
            turn: 0.0,
            corner: 0,
            half_depth: false,
            rows: ViewRows::default(),
            clicks: 0,
            refused: None,
            names: Vec::new(),
            view_names: Vec::new(),
            scale: String::new(),
            offer: None,
            way: Default::default(),
        }
    }

    /// The rows about the parts of the document chosen in the list.
    fn show_source(&mut self, cx: &Cx) {
        if self.parent.is_none() {
            let shown = self.listed(cx).map(|r| r.link.id.clone());
            self.rows.show_parts(cx, shown.as_deref());
        }
    }

    fn named_row(&self) -> Option<usize> {
        let name = self.named.as_ref()?;
        self.view_names.iter().position(|n| n == name)
    }

    fn has_parent_box(&self) -> bool {
        !matches!(self.which, Which::Front | Which::Unfolded)
    }

    /// The parent view (for clicks on the sheet).
    fn parent_view<'a>(&self, cx: &'a Cx) -> Option<&'a View> {
        cx.doc.drawing()?.view(self.parent?).map(|(_, v)| v)
    }
}

impl Command for ViewCommand {
    fn id(&self) -> &'static str {
        match self.which {
            Which::Front => "drw_front_view",
            Which::Unfolded => "drw_unfolded_view",
            Which::Projection => "drw_projection_view",
            Which::Isometric => "drw_isometric_view",
            Which::Auxiliary => "drw_auxiliary_view",
            Which::Section => "drw_section_view",
            Which::Detail => "drw_detail_view",
        }
    }

    fn prompt(&self) -> &'static str {
        if self.offer.is_some() {
            return "prompt_drw_no_room";
        }
        match self.which {
            Which::Front => "prompt_drw_front_view",
            Which::Unfolded => "prompt_drw_unfolded",
            Which::Section if self.parent.is_some() && self.aligned => "prompt_drw_cut_aligned",
            Which::Section if self.parent.is_some() && self.stepped => "prompt_drw_cut_steps",
            Which::Section if self.parent.is_some() => "prompt_drw_cut_line",
            Which::Detail if self.parent.is_some() => match self.shape {
                DetailShape::Circle => "prompt_drw_detail_circle",
                DetailShape::Rectangle => "prompt_drw_detail_rectangle",
                DetailShape::Outline => "prompt_drw_region_outline",
            },
            Which::Auxiliary if self.edge.is_some() => "prompt_drw_aux_side",
            Which::Auxiliary if self.parent.is_some() => "prompt_drw_aux_edge",
            _ => "prompt_drw_pick_view",
        }
    }

    fn request(&self) -> Request {
        let pick = match self.which {
            Which::Front => Some(SelFilter::DrawingReference),
            Which::Unfolded => None,
            _ => Some(SelFilter::DrawingView),
        };
        Request {
            pick,
            point: self.parent.is_some()
                && matches!(
                    self.which,
                    Which::Section | Which::Detail | Which::Auxiliary
                ),
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.parent
            .map(|id| SelItem::Feature(drawing::item(id)))
            .into_iter()
            .collect()
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.names = cx
            .drawing
            .open
            .iter()
            .map(|id| {
                cx.drawing
                    .get(id)
                    .map_or_else(String::new, |r| r.link.name.clone())
            })
            .collect();
        if self.source.is_some_and(|i| i >= self.names.len()) {
            self.source = None;
        }
        let views = self.named_views(cx).iter();
        self.view_names = views.map(|v| v.name.clone()).collect();
        self.show_source(cx);
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        self.rows = ViewRows::remembered(cx, self.id(), self.which == Which::Section);
        self.sync(cx);
        let open = &cx.drawing.open;
        // The document made active last, else the one opened last.
        let last = cx.drawing.last.as_ref();
        let last = last.and_then(|id| open.iter().position(|o| o == id));
        self.source = last.or(open.len().checked_sub(1));
        if self.which == Which::Unfolded {
            let flat = |id: &String| cx.drawing.get(id).is_some_and(|r| r.flat.is_some());
            let shown = self.source.filter(|&i| flat(&open[i]));
            self.source = shown.or(open.iter().rposition(flat)).or(self.source);
        }
        self.show_source(cx);
        // A plane handed over before the command started is not this one's.
        cx.drawing.picked = None;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        self.dialog()
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.offer = None;
        self.set_row(cx, key, value);
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        let (key, names) = match key {
            "f_drw_source" => ("f_drw_source", &self.names),
            "f_drw_named" => ("f_drw_named", &self.view_names),
            _ => return self.rows.rows(key),
        };
        names
            .iter()
            .map(|n| ListRow {
                key,
                items: Vec::new(),
                text: Some(n.clone()),
            })
            .collect()
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        self.offer = None;
        if key == "f_drw_source" {
            self.source = row.filter(|&i| i < cx.drawing.open.len());
            self.reference = None;
            self.named = None;
        } else if key == "f_drw_named" {
            self.named = row.and_then(|i| self.view_names.get(i).cloned());
            self.reference = None;
        } else {
            self.rows.select_row(key, row);
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.offer = None;
        let SelItem::Feature(f) = item else {
            return Flow::Continue;
        };
        if *f == drawing::reference_item() {
            if let Some(p) = cx.drawing.picked.take() {
                self.source = cx.drawing.open.iter().position(|id| *id == p.link.id);
                self.reference = Some(p);
                self.named = None;
            }
            return Flow::Continue;
        }
        if let Some((_, v)) = cx.doc.drawing().and_then(|d| d.view(f.0)) {
            self.parent = Some(f.0);
            self.clicks = 0;
            self.steps.clear();
            self.edge = None;
            self.outline.clear();
            self.rows.show_parts(cx, v.source.as_deref());
            if self.which == Which::Detail {
                // A circle in the middle of the view to start with.
                let bounds = v
                    .source
                    .as_deref()
                    .and_then(|id| cx.drawing.get(id))
                    .and_then(|r| r.shown(v.look.unfolded).bounds);
                if let Some((lo, hi)) = dv::extent(v, bounds) {
                    self.center = (lo + hi) / 2.0;
                    self.radius = ((hi - lo).min_element() / 4.0).max(1.0);
                    self.half = ((hi - lo) / 4.0).max(DVec2::ONE);
                }
            }
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.clicked(cx, p)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn sheet_hover(&mut self, _cx: &Cx, p: DVec2) {
        self.hover = Some(p);
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<Stroke> {
        self.drawn_so_far(cx)
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_scale" => self.scale.clone(),
            _ => self.room_text(key).unwrap_or_default(),
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.take_offer(cx, key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_drw_scale" {
            if !text.trim().is_empty() && drawing::parse_scale(text).is_none() {
                return Err("err_drw_scale");
            }
            self.scale = text.to_owned();
            self.offer = None;
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let (view, resolved) = self.projected(cx)?;
        let bounds = resolved.as_ref().and_then(|r| r.bounds);
        let mut plain = ViewDress::default();
        plain.look.ribs_whole = self.which == Which::Section && view.look.ribs_whole;
        let dressed = ViewDress::of(&view) != plain;
        let before = cx.doc.state.clone();
        let id = self.add(cx, view, &resolved)?;
        let mut made = vec![id];
        for other in self.companions(id) {
            let added = other
                .projected(cx)
                .and_then(|(view, shown)| other.add(cx, view, &shown));
            match added {
                Ok(id) => made.push(id),
                Err(why) => {
                    // All of them or none.
                    cx.doc.state = before;
                    return Err(why);
                }
            }
        }
        let note = match self.settle(cx, &made, bounds) {
            Ok(note) => note,
            Err(offer) => {
                cx.doc.state = before;
                self.offer = offer;
                return Err("err_drw_no_room");
            }
        };
        self.offer = None;
        if dressed || cx.memory.drafting.views.contains_key(self.id()) {
            self.rows.remember(cx, self.id());
        }
        if note.is_some() {
            cx.note = note;
        }
        cx.doc.checkpoint_from(before);
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        cx.drawing.picked = None;
        Ok(Flow::Finish)
    }
}
