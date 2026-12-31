// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Sweep, Multi-sections Surface, Fill, Form Finding, Shape Fillet, Surface Edge Fillet, Develop and Curve Smooth dialogs of
//! Surface Design (docs/design/surfaces.md §4, docs/design/gsd-depth.md), one command type over
//! their forms.
//!
//! Every dialog opens at once with its selection boxes; an empty box
//! waits (the prompt says what to pick, OK says what is missing). A box
//! takes curves: a wire result (a click on one of its edges takes the
//! whole curve), an edge, a sketch or a sketch element; or surfaces, points,
//! directions, a Law. The boxes of several take a second click to take an
//! element out. The note row says why the values make nothing; the preview
//! shows the sheet.

mod balance;
mod develop;
mod fill;
mod fillet;
mod form;
mod readings;
mod sections;
mod skin_edges;
mod smooth;
mod sweep;

use super::feature::{self, Outcome};
use super::hiding;
use super::profile_box::{after, whole_curve};
use crate::body::Body;
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, Overlay, Pick, Request, SelFilter, SelItem,
};
use crate::curve_smooth::SmoothReading;
use crate::doc::{FeatureId, FeatureKind, Reference};
use crate::gsd_surface::SweepTold;
use crate::i18n::Lang;
use crate::naming::SubName;
use crate::reference::final_body;
use crate::wireframe as wf;
use form::{Form, Want};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::develop::stretch::FlatSkin;
use kangal_kernel::geom::Mesh;
use kangal_kernel::gsd_surface::{Lightened, SideReading};
use kangal_kernel::tess::preview_mesh;

/// The note row of every dialog here.
const NOTE: &str = "f_gsd_state";

/// What making a result told beside it.
enum Told {
    Nothing,
    /// How a fill meets its supports.
    Fill(SideReading),
    /// What a Curve Smooth changed.
    Smooth(SmoothReading),
    /// Where a sweep folds, and how light it was made.
    Sweep(SweepTold),
    /// How light a multi-sections surface was made.
    Sections(Option<Lightened>),
    /// The folds of a sheet that can be laid flat.
    Folds(crate::gsd_surface::Folds),
    /// A surface laid flat with the least stretch.
    Flat(Box<FlatSkin>),
}

/// Which dialog.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SurfaceTool {
    Sweep,
    MultiSections,
    Fill,
    Fillet,
    SkinEdges,
    Develop,
    Smooth,
    FormFinding,
}

impl SurfaceTool {
    fn id(self) -> &'static str {
        match self {
            SurfaceTool::Sweep => "gsd_sweep",
            SurfaceTool::MultiSections => "gsd_multi_sections",
            SurfaceTool::Fill => "gsd_fill",
            SurfaceTool::Fillet => "gsd_shape_fillet",
            SurfaceTool::SkinEdges => "gsd_edge_fillet",
            SurfaceTool::Develop => "gsd_develop",
            SurfaceTool::Smooth => "gsd_curve_smooth",
            SurfaceTool::FormFinding => "gsd_form_finding",
        }
    }

    /// The base of the tree name.
    fn base(self) -> &'static str {
        match self {
            SurfaceTool::Sweep => "Sweep",
            SurfaceTool::MultiSections => "Multi-sections Surface",
            SurfaceTool::Fill => "Fill",
            SurfaceTool::Fillet => "Shape Fillet",
            SurfaceTool::SkinEdges => "Surface Edge Fillet",
            SurfaceTool::Develop => "Develop",
            SurfaceTool::Smooth => "Curve Smooth",
            SurfaceTool::FormFinding => "Form Finding",
        }
    }
}

/// One of these dialogs.
pub struct SurfaceCommand {
    tool: SurfaceTool,
    editing: Option<FeatureId>,
    sweep: sweep::SweepForm,
    sections: sections::SectionsForm,
    fill: fill::FillForm,
    fillet: fillet::FilletForm,
    skin_edges: skin_edges::SkinEdgesForm,
    develop: develop::DevelopForm,
    smooth: smooth::SmoothForm,
    balance: balance::BalanceForm,
    /// The box the next pick fills.
    active: usize,
    /// What each box shows, as of the last update.
    picks: Vec<Vec<Pick>>,
    /// Why the last click was not taken.
    refused: Option<&'static str>,
    result: Outcome<Mesh>,
}

impl SurfaceCommand {
    pub fn new(tool: SurfaceTool) -> SurfaceCommand {
        SurfaceCommand {
            tool,
            editing: None,
            sweep: Default::default(),
            sections: Default::default(),
            fill: Default::default(),
            fillet: Default::default(),
            skin_edges: Default::default(),
            develop: Default::default(),
            smooth: Default::default(),
            balance: Default::default(),
            active: 0,
            picks: Vec::new(),
            refused: None,
            result: Outcome::Missing("err_gsd_missing"),
        }
    }

    /// The dialog redefining feature `id`; `None` for another kind.
    pub fn edit(id: FeatureId, kind: &FeatureKind) -> Option<SurfaceCommand> {
        let mut c;
        match kind {
            FeatureKind::Sweep(x) => {
                c = SurfaceCommand::new(SurfaceTool::Sweep);
                c.sweep.data = x.clone();
            }
            FeatureKind::MultiSectionsSurface(x) => {
                c = SurfaceCommand::new(SurfaceTool::MultiSections);
                c.sections.data = x.clone();
            }
            FeatureKind::Fill(x) => {
                c = SurfaceCommand::new(SurfaceTool::Fill);
                c.fill.data = x.clone();
            }
            FeatureKind::SurfaceFillet(x) => {
                c = SurfaceCommand::new(SurfaceTool::Fillet);
                c.fillet.data = x.clone();
            }
            FeatureKind::SkinFillet(x) => {
                c = SurfaceCommand::new(SurfaceTool::SkinEdges);
                c.skin_edges.data = x.clone();
            }
            FeatureKind::Develop(x) => {
                c = SurfaceCommand::new(SurfaceTool::Develop);
                c.develop.data = x.clone();
            }
            FeatureKind::CurveSmooth(x) => {
                c = SurfaceCommand::new(SurfaceTool::Smooth);
                c.smooth.data = x.clone();
            }
            FeatureKind::FormFinding(x) => {
                c = SurfaceCommand::new(SurfaceTool::FormFinding);
                c.balance.data = x.clone();
            }
            _ => return None,
        }
        c.editing = Some(id);
        Some(c)
    }

    fn form(&self) -> &dyn Form {
        match self.tool {
            SurfaceTool::Sweep => &self.sweep,
            SurfaceTool::MultiSections => &self.sections,
            SurfaceTool::Fill => &self.fill,
            SurfaceTool::Fillet => &self.fillet,
            SurfaceTool::SkinEdges => &self.skin_edges,
            SurfaceTool::Develop => &self.develop,
            SurfaceTool::Smooth => &self.smooth,
            SurfaceTool::FormFinding => &self.balance,
        }
    }

    fn form_mut(&mut self) -> &mut dyn Form {
        match self.tool {
            SurfaceTool::Sweep => &mut self.sweep,
            SurfaceTool::MultiSections => &mut self.sections,
            SurfaceTool::Fill => &mut self.fill,
            SurfaceTool::Fillet => &mut self.fillet,
            SurfaceTool::SkinEdges => &mut self.skin_edges,
            SurfaceTool::Develop => &mut self.develop,
            SurfaceTool::Smooth => &mut self.smooth,
            SurfaceTool::FormFinding => &mut self.balance,
        }
    }

    /// What the dialog makes, as the model is now, and what that told.
    fn outcome(&self, cx: &Cx) -> Outcome<(Body, Told)> {
        let form = self.form();
        let kind = form.data();
        let editing = self.editing;
        if kind
            .depends_on()
            .iter()
            .any(|&f| editing.is_some_and(|me| f == me || cx.doc.is_downstream(f, me)))
        {
            return Outcome::Failed("err_ref_later".into());
        }
        if form
            .boxes()
            .iter()
            .any(|(key, _)| !form.optional(key) && form.holds(key).is_empty())
        {
            return Outcome::Missing("err_gsd_missing");
        }
        let feature = editing.unwrap_or(FeatureId(0));
        let body = |f: FeatureId| cx.build.body(cx.build.home(f));
        let (doc, built) = (&cx.doc, &cx.build);
        let plain = |r: Result<Body, _>| r.map(|b| (b, Told::Nothing));
        Outcome::of(match &kind {
            FeatureKind::Sweep(x) => crate::gsd_surface::sweep_told(doc, built, x, feature, &body)
                .map(|(b, t)| (b, Told::Sweep(t))),
            FeatureKind::MultiSectionsSurface(x) if x.unrolls.is_some() => {
                let how = x.unrolls.unwrap_or_default();
                crate::gsd_surface::unrolled(doc, built, x, how, feature, &body)
                    .map(|(b, f)| (b, Told::Folds(f)))
            }
            FeatureKind::MultiSectionsSurface(x) => {
                crate::gsd_surface::multi_sections_told(doc, built, x, feature, &body)
                    .map(|(b, l)| (b, Told::Sections(l)))
            }
            FeatureKind::Fill(x) => crate::gsd_surface::filled(doc, built, x, feature, &body)
                .map(|(b, r)| (b, Told::Fill(r))),
            FeatureKind::SurfaceFillet(x) => plain(crate::surface_fillet::surface_fillet(
                doc, built, x, feature, &body,
            )),
            FeatureKind::SkinFillet(x) => plain(crate::skin_fillet::skin_fillet(
                doc, built, x, feature, &body,
            )),
            FeatureKind::Develop(x) => {
                let told = |s: Option<_>| s.map_or(Told::Nothing, |s| Told::Flat(Box::new(s)));
                crate::develop::develop_told(doc, built, x, feature, &body)
                    .map(|(b, s)| (b, told(s)))
            }
            FeatureKind::CurveSmooth(x) => {
                crate::curve_smooth::curve_smooth_read(doc, built, x, feature, &body)
                    .map(|(b, r)| (b, Told::Smooth(r)))
            }
            FeatureKind::FormFinding(x) => plain(crate::form_finding::form_finding(
                doc, built, x, feature, &body,
            )),
            _ => Err("err_gsd_missing".into()),
        })
    }

    /// Does `r` give what is wanted, as the model is now?
    fn fits(&self, cx: &Cx, want: Want, r: &Reference) -> bool {
        let body = final_body(&cx.build);
        let geo = || {
            let mut geo = wf::Geo::default();
            wf::gather(&cx.doc, &cx.build, &body, r, &mut geo)
                .is_ok()
                .then_some(geo)
        };
        match want {
            Want::Curve => geo()
                .is_some_and(|g| !g.curves.is_empty() && g.points.is_empty() && !g.has_surfaces()),
            Want::Surface => geo()
                .is_some_and(|g| g.has_surfaces() && g.curves.is_empty() && g.points.is_empty()),
            Want::Point => wf::point(&cx.doc, &cx.build, &body, r).is_ok(),
            Want::PointOrCurve => {
                [Want::Point, Want::Curve].map(|w| self.fits(cx, w, r)) != [false; 2]
            }
            Want::Limit => {
                wf::point(&cx.doc, &cx.build, &body, r).is_ok()
                    || wf::plane(&cx.doc, &cx.build, &body, r).is_ok()
            }
            Want::Direction => crate::gsd_surface::direction(
                &cx.doc,
                &cx.build,
                &body,
                self.editing.unwrap_or(FeatureId(0)),
                r,
            )
            .is_ok(),
            Want::SkinEdge | Want::SkinVertex => {
                let Reference::Sub(name) = r else {
                    return false;
                };
                let right = match name {
                    SubName::Vertex(_) => want == Want::SkinVertex,
                    SubName::Edge(_) | SubName::Face(_) => want == Want::SkinEdge,
                };
                let owner = r.features().last().and_then(|&f| body(f));
                right && owner.is_some_and(|b| b.solid.kind() == Some(BodyKind::Sheet))
            }
            Want::Law => matches!(r, Reference::Plane(id)
                if cx.doc.feature(*id).is_some_and(|f| matches!(f.kind, FeatureKind::Law(_)))),
        }
    }
}

impl Command for SurfaceCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.result.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        self.tool.id()
    }

    fn prompt(&self) -> &'static str {
        let form = self.form();
        form.boxes()
            .get(self.active)
            .map_or("prompt_gsd_element", |(key, _)| form.prompt(key))
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Wireframe),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let form = self.form();
        let mut rows = form.head();
        for (k, (key, _)) in form.boxes().into_iter().enumerate() {
            let filled = match self.picks.get(k).map(Vec::as_slice).unwrap_or(&[]) {
                [] => None,
                [one] => Some(*one),
                many => Some(Pick::Several(many.len())),
            };
            rows.push(Field {
                key,
                value: FieldValue::Slot {
                    filled,
                    active: self.active == k,
                },
            });
        }
        rows.extend(form.rows());
        rows.extend(feature::note_row(NOTE, self.result.failure()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.result.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        let form = self.form();
        self.picks = form
            .boxes()
            .iter()
            .map(|(key, _)| {
                form.holds(key)
                    .iter()
                    .map(|r| crate::transformation::pick_of(cx, r))
                    .collect()
            })
            .collect();
        let made = self.outcome(cx);
        self.fill.reading = None;
        self.smooth.reading = None;
        self.sweep.reading = None;
        self.sections.reading = None;
        self.sections.folds = None;
        self.develop.reading = None;
        match made.made().map(|x| &x.1) {
            Some(Told::Fill(r)) => self.fill.reading = Some(*r),
            Some(Told::Smooth(r)) => self.smooth.reading = Some(r.clone()),
            Some(Told::Sweep(t)) => self.sweep.reading = Some(t.clone()),
            Some(Told::Sections(l)) => self.sections.reading = *l,
            Some(Told::Folds(f)) => self.sections.folds = Some(*f),
            Some(Told::Flat(s)) => self.develop.told(s),
            Some(Told::Nothing) | None => {}
        }
        self.result = made.map(|(b, _)| preview_mesh(&b.solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let FieldValue::Slot { filled, active } = value {
            if let Some(k) = self.form().boxes().iter().position(|d| d.0 == key) {
                if filled.is_none() {
                    self.form_mut().clear(key);
                }
                if active {
                    self.active = k;
                }
            }
            return;
        }
        if self.form_mut().set(key, value) {
            self.active = 0;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(&(key, many)) = self.form().boxes().get(self.active) else {
            return Flow::Continue;
        };
        let want = self.form().want(key);
        let Some(r) = crate::transformation::reference_of(item) else {
            self.refused = Some(want.refusal());
            return Flow::Continue;
        };
        if after(cx, self.editing, &r) {
            self.refused = Some("err_ref_later");
            return Flow::Continue;
        }
        let r = if want == Want::Curve {
            whole_curve(cx, r)
        } else {
            r
        };
        if !self.fits(cx, want, &r) {
            self.refused = Some(want.refusal());
            return Flow::Continue;
        }
        if let Some(why) = self.form().refuses(key, &r) {
            self.refused = Some(why);
            return Flow::Continue;
        }
        self.form_mut().put(key, r);
        if !many {
            // On to the next empty box.
            let form = self.form();
            let next = form.boxes().iter().position(|d| form.holds(d.0).is_empty());
            if let Some(next) = next {
                self.active = next;
            }
        }
        Flow::Continue
    }

    fn refusal(&self, _cx: &Cx, _item: &SelItem) -> Option<&'static str> {
        let form = self.form();
        let (key, _) = *form.boxes().get(self.active)?;
        Some(form.want(key).refusal())
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        self.form().overlay()
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.result.made().cloned()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.outcome(cx).ready()?;
        hiding::commit(cx, self.editing, self.tool.base(), self.form().data());
        Ok(Flow::Finish)
    }
}
