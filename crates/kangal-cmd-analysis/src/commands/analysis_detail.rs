// SPDX-License-Identifier: AGPL-3.0-or-later
//! Small Detail of an analysis (docs/design/small-detail.md, "For an analysis
//! alone"): which small detail of a body its studies are computed without, or
//! the plain body that stands in its place. The part keeps its shape. One body
//! is dealt with at a time; everything is changed on a copy of the analysis
//! until OK.

use super::analysis_cases::text_row;
use super::analysis_setup::{write, NO_ANALYSIS};
use super::small_detail::SmallDetail;
use crate::analysis::{Analysis, Simpler, StandIn};
use crate::analysis_detail::body_of;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign, SelFilter, SelItem,
};
use crate::detail::{self, StandIn as Plain};
use crate::doc::FeatureId;
use crate::i18n::{tr, Lang};
use crate::measure::solid_properties;
use crate::naming::{FaceName, SubName};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const BODIES: &str = "f_ana_detail_bodies";
const SHAPE: &str = "f_ana_detail_shape";
const PLAIN: &str = "f_ana_detail_plain";
const NOTE: &str = "f_detail_note";
const SHAPES: &[&str] = &["ana_detail_without", "ana_detail_box", "ana_detail_bar"];

/// A plain body in place of the one shown.
struct InPlace {
    solid: Solid,
    preview: Mesh,
    /// Its volume over that of the body.
    volume: f64,
}

/// The dialog.
pub struct DetailAway {
    draft: Analysis,
    /// The solids of the analysis, by the ids they are shown under.
    bodies: Vec<(FeatureId, String)>,
    /// The one dealt with.
    at: usize,
    list: SmallDetail,
    stand_in: Option<StandIn>,
    plain: Option<InPlace>,
    /// The body as it is drawn, shown while nothing is computed.
    drawn: Option<Mesh>,
    /// Faces of the body something stands on.
    stood_on: Vec<FaceName>,
    /// Something was changed for this body.
    is_touched: bool,
    held: Vec<SelItem>,
    refused: Option<&'static str>,
}

/// The faces of the solid shown under `shown` which restraints, loads,
/// connections, groups, local sizes and pictures of `a` stand on.
fn stood_on(a: &Analysis, shown: FeatureId) -> Vec<FaceName> {
    let mut out = Vec::new();
    a.clone().each_support(&mut |s| {
        if s.shown() == shown {
            let edge = s.edge.iter().flat_map(|e| e.faces.iter().copied());
            out.extend(edge.chain([s.face]));
        }
    });
    out
}

impl DetailAway {
    pub fn new(cx: &Cx) -> Self {
        DetailAway {
            draft: Analysis::new(),
            bodies: Vec::new(),
            at: 0,
            list: SmallDetail::new(cx.options.reading_format(), cx.options.language),
            stand_in: None,
            plain: None,
            drawn: None,
            stood_on: Vec::new(),
            is_touched: false,
            held: Vec::new(),
            refused: None,
        }
    }

    fn shown(&self) -> Option<FeatureId> {
        self.bodies.get(self.at).map(|b| b.0)
    }

    /// Shows body `at` with what is set for it.
    fn open(&mut self, cx: &Cx, at: usize) {
        self.at = at;
        self.is_touched = false;
        let source = cx.analysis.source.as_ref();
        let Some(shown) = self.shown() else {
            return;
        };
        let Some(shape) = source.and_then(|s| s.as_drawn(shown)) else {
            return;
        };
        let how = self.draft.simpler_of(shown).cloned();
        self.stood_on = stood_on(&self.draft, shown);
        let below = how.as_ref().and_then(|h| h.below);
        let held = self.stood_on.clone();
        self.list.look_at(body_of(shape), held, below);
        self.stand_in = how.as_ref().and_then(|h| h.stand_in);
        if let Some(h) = how.filter(|h| !h.away.is_empty()) {
            self.list.choose(&h.away);
        }
        self.drawn = Some(preview_mesh(&shape.solid));
        self.make_plain(shape);
        self.follow(cx);
    }

    fn make_plain(&mut self, shape: &Shape) {
        self.plain = self.stand_in.and_then(|kind| {
            let kind = match kind {
                StandIn::Box => Plain::Box,
                StandIn::Cylinder => Plain::Cylinder,
            };
            let own = detail::stand_in(&body_of(shape), &shape.mesh, kind, shape.feature)?;
            let volume = |s: &Solid| solid_properties(s).map(|p| p.volume);
            Some(InPlace {
                preview: preview_mesh(&own.solid),
                volume: volume(&own.solid)? / volume(&shape.solid)?,
                solid: own.solid,
            })
        });
    }

    /// The faces that go, for the view.
    fn follow(&mut self, cx: &Cx) {
        self.held.clear();
        if self.stand_in.is_some() {
            return;
        }
        let shape = self.shown().and_then(|b| cx.build.shape(b));
        if let Some(shape) = shape {
            let names = self.list.faces().into_iter().map(SubName::Face);
            let there = names.filter(|n| shape.resolve(n).is_ok());
            let feature = shape.feature;
            let item = |name| SelItem::Sub { feature, name };
            self.held.extend(there.map(item));
        }
    }

    /// Writes what is set for the body into the draft. Refused when some of
    /// the detail turns out to stay, which the list then marks.
    fn keep(&mut self, source: &Source) -> Result<(), &'static str> {
        let Some(placed) = self.shown().and_then(|b| source.placed_as(b)) else {
            return Err("ana_body_gone");
        };
        let mut how = Simpler::none(placed.component.clone(), placed.body);
        if self.stand_in.is_some() {
            if self.plain.is_none() {
                return Err("err_ana_detail_plain");
            }
            how.stand_in = self.stand_in;
        } else if !self.list.is_empty() {
            if self.list.compute() {
                return Err("err_detail_some_stay");
            }
            how.away = self.list.steps().to_vec();
            if how.away.is_empty() {
                return Err("err_detail_stopped");
            }
            how.below = Some(self.list.below());
        }
        self.draft.make_simpler(how);
        Ok(())
    }

    /// Goes on with body `at`, keeping what was set for this one.
    fn go_to(&mut self, cx: &Cx, at: usize) {
        if at == self.at || at >= self.bodies.len() {
            return;
        }
        if let Some(source) = cx.analysis.source.as_ref().filter(|_| self.is_touched) {
            if let Err(why) = self.keep(source) {
                self.refused = Some(why);
                return self.follow(cx);
            }
        }
        self.open(cx, at);
    }

    fn said(&self, lang: Lang) -> String {
        if let Some(why) = self.refused {
            return tr(lang, why).to_owned();
        }
        match self.stand_in.is_some() && !self.stood_on.is_empty() {
            true => tr(lang, "ana_detail_pick_again").to_owned(),
            false => String::new(),
        }
    }
}

impl Command for DetailAway {
    fn id(&self) -> &'static str {
        "ana_small_detail"
    }

    fn prompt(&self) -> &'static str {
        match self.stand_in.is_some() {
            true => "prompt_ana_detail_plain",
            false => "prompt_ana_small_detail",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Face),
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.draft = cx.doc.analysis().ok_or(NO_ANALYSIS)?.clone();
        let source = cx.analysis.source.as_ref().ok_or("err_ana_no_part")?;
        // Bodies left out are not meshed.
        let is_on = |b: FeatureId| self.draft.body_shown(b).is_none_or(|b| b.on);
        let solids = source.solids().map(|s| s.feature).filter(|b| is_on(*b));
        self.bodies = solids.map(|b| (b, source.name(b))).collect();
        if self.bodies.is_empty() {
            return Err("err_ana_no_part");
        }
        // The body selected before the command, else the first.
        let selected = cx.selected_features().find_map(|f| {
            let home = cx.build.home(f);
            self.bodies.iter().position(|b| b.0 == home)
        });
        self.open(cx, selected.unwrap_or(0));
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        let mut push = |key, value| out.push(Field { key, value });
        if self.bodies.len() > 1 {
            let (rows, selected) = (self.bodies.len(), Some(self.at));
            push(BODIES, FieldValue::List { rows, selected });
        }
        let selected = match self.stand_in {
            None => 0,
            Some(StandIn::Box) => 1,
            Some(StandIn::Cylinder) => 2,
        };
        let options = SHAPES;
        push(SHAPE, FieldValue::Choice { options, selected });
        if self.stand_in.is_none() {
            self.list.push_fields(&mut out);
        } else {
            push(PLAIN, FieldValue::Text);
        }
        let is_said = self.stand_in.is_some() && !self.stood_on.is_empty();
        if self.refused.is_some() || is_said {
            out.push(Field {
                key: NOTE,
                value: FieldValue::Text,
            });
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            NOTE => self.said(lang),
            PLAIN => match &self.plain {
                Some(p) => {
                    let percent = format!("{:.1}", 100.0 * p.volume);
                    tr(lang, "ana_detail_mass_kept").replacen("{}", &percent, 1)
                }
                None => tr(lang, "err_ana_detail_plain").to_owned(),
            },
            _ => self.list.text(key).unwrap_or_default(),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != BODIES {
            return self.list.rows(key).unwrap_or_default();
        }
        // Those in a simpler shape carry a sign.
        self.bodies.iter().map(|b| text_row(b.1.clone())).collect()
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        if key != BODIES {
            return self.list.sign(key, row);
        }
        let shown = self.bodies.get(row)?.0;
        self.draft.simpler_of(shown).map(|_| RowSign::Chosen)
    }

    fn select_row(&mut self, cx: &mut Cx, key: &str, row: Option<usize>) {
        self.refused = None;
        if key == BODIES {
            return self.go_to(cx, row.unwrap_or(self.at));
        }
        self.is_touched = true;
        self.refused = self.list.select_row(key, row).err();
        self.follow(cx);
    }

    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        self.refused = None;
        self.is_touched = true;
        match (key, value) {
            (SHAPE, FieldValue::Choice { selected, .. }) => {
                self.stand_in = match selected {
                    1 => Some(StandIn::Box),
                    2 => Some(StandIn::Cylinder),
                    _ => None,
                };
                let source = cx.analysis.source.as_ref();
                let shape = self.shown().and_then(|b| source?.as_drawn(b));
                if let Some(shape) = shape {
                    self.make_plain(shape);
                }
            }
            (key, value) => {
                self.list.set_field(key, value);
            }
        }
        self.follow(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.refused = None;
        self.is_touched = true;
        if let Some(Some(view)) = self.list.press(key) {
            cx.request_view(view);
        }
        self.follow(cx);
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let SelItem::Sub { feature, name } = item else {
            return Flow::Continue;
        };
        self.refused = None;
        let home = cx.build.home(*feature);
        let at = self.bodies.iter().position(|b| b.0 == home);
        match (at, name) {
            (Some(at), _) if at != self.at => self.go_to(cx, at),
            (Some(_), SubName::Face(face)) if self.stand_in.is_none() => {
                self.is_touched = true;
                self.refused = match self.list.pick(face) {
                    Ok(true) => None,
                    Ok(false) => Some("err_detail_no_such"),
                    Err(why) => Some(why),
                };
                self.follow(cx);
            }
            _ => {}
        }
        Flow::Continue
    }

    fn held(&self) -> Vec<SelItem> {
        self.held.clone()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        let made = match self.stand_in.is_some() {
            true => self.plain.as_ref().map(|p| &p.preview),
            false => self.list.preview(),
        };
        made.or(self.drawn.as_ref()).cloned()
    }

    fn preview_replaces(&self, _cx: &Cx) -> Option<FeatureId> {
        self.drawn.as_ref()?;
        self.shown()
    }

    fn preview_solid(&self) -> Option<&Solid> {
        match self.stand_in.is_some() {
            true => self.plain.as_ref().map(|p| &p.solid),
            false => self.list.preview_solid(),
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let source = cx.analysis.source.as_ref().ok_or("err_ana_no_part")?;
        let kept = self.keep(source);
        if kept.is_err() {
            self.follow(cx);
        }
        kept?;
        write(cx, self.draft.clone());
        Ok(Flow::Finish)
    }
}
