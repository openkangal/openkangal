// SPDX-License-Identifier: AGPL-3.0-or-later
//! Multi-Pad and Multi-Pocket (docs/design/multi-pad.md): the regions of a
//! profile (a sketch, some of its outlines, a face or a curve) extruded each
//! by its own lengths. The feature is a Pad or Pocket whose
//! `Extrusion::domains` lists the lengths of every region; its tree name is
//! MultiPad.n / MultiPocket.n, and Definition opens this dialog
//! again.

use super::feature::{self, Outcome};
use super::pad::{press_analyse, state_rows};
use super::profile_box::{ProfileBox, OUTLINES};
use crate::body::Body;
use crate::build::extrusion_tool;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Request, SelFilter, SelItem,
};
use crate::doc::{Domain, Extrusion, FeatureId, FeatureKind};
use crate::extrude::Kind;
use crate::i18n::Lang;
use crate::sketch::ElementId;
use crate::sketch_analysis::{analyse, Analysis};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const NOTE: &str = "f_mp_state";

/// The names of the domains in the list, "Extrusion domain.n".
pub const DOMAINS: &[&str] = &[
    "mp_domain_1",
    "mp_domain_2",
    "mp_domain_3",
    "mp_domain_4",
    "mp_domain_5",
    "mp_domain_6",
    "mp_domain_7",
    "mp_domain_8",
    "mp_domain_9",
    "mp_domain_10",
    "mp_domain_11",
    "mp_domain_12",
    "mp_domain_13",
    "mp_domain_14",
    "mp_domain_15",
    "mp_domain_16",
    "mp_domain_17",
    "mp_domain_18",
    "mp_domain_19",
    "mp_domain_20",
    "mp_domain_21",
    "mp_domain_22",
    "mp_domain_23",
    "mp_domain_24",
    "mp_domain_25",
    "mp_domain_26",
    "mp_domain_27",
    "mp_domain_28",
    "mp_domain_29",
    "mp_domain_30",
    "mp_domain_31",
    "mp_domain_32",
    "mp_domain_33",
    "mp_domain_34",
    "mp_domain_35",
    "mp_domain_36",
    "mp_domain_37",
    "mp_domain_38",
    "mp_domain_39",
    "mp_domain_40",
];

/// The Multi-Pad / Multi-Pocket Definition dialog.
pub struct MultiPadCommand {
    kind: Kind,
    editing: Option<FeatureId>,
    profile: ProfileBox,
    /// The next pick goes into the Outlines box.
    outlining: bool,
    reversed: bool,
    /// The lengths of every region, in the profile's order.
    domains: Vec<Domain>,
    /// The domain the Length rows edit.
    selected: usize,
    analysis: Option<Analysis>,
    tool: Outcome<Mesh>,
}

impl MultiPadCommand {
    pub fn new(kind: Kind) -> Self {
        MultiPadCommand {
            kind,
            editing: None,
            profile: ProfileBox::default(),
            outlining: false,
            reversed: false,
            domains: Vec::new(),
            selected: 0,
            analysis: None,
            tool: Outcome::Missing("err_no_profile"),
        }
    }

    pub fn pocket() -> Self {
        Self::new(Kind::Pocket)
    }

    pub fn edit(kind: Kind, id: FeatureId, ext: &Extrusion) -> Self {
        MultiPadCommand {
            editing: Some(id),
            profile: ProfileBox::of(ext.sketch, &ext.profile),
            reversed: ext.reversed,
            domains: ext.domains.clone(),
            ..Self::new(kind)
        }
    }

    fn default_length(&self) -> f64 {
        match self.kind {
            Kind::Pad => 20.0,
            Kind::Pocket => 10.0,
        }
    }

    fn base(&self) -> &'static str {
        match self.kind {
            Kind::Pad => "MultiPad",
            Kind::Pocket => "MultiPocket",
        }
    }

    fn extrusion(&self) -> Option<Extrusion> {
        let mut ext = Extrusion::new(self.profile.owner()?, self.default_length());
        ext.profile = self.profile.source();
        ext.reversed = self.reversed;
        ext.domains = self.domains.clone();
        Some(ext)
    }

    /// Keeps one domain per region of the profile, in its order: a region
    /// already listed keeps its lengths, a new one takes the default.
    fn reconcile(&mut self, regions: &[ElementId]) {
        let default = self.default_length();
        self.domains = regions
            .iter()
            .map(|&r| {
                self.domains
                    .iter()
                    .find(|d| d.region == r)
                    .copied()
                    .unwrap_or(Domain {
                        region: r,
                        first: default,
                        second: 0.0,
                    })
            })
            .collect();
        self.selected = self.selected.min(self.domains.len().saturating_sub(1));
    }

    fn tool(&self, cx: &Cx) -> Outcome<Body> {
        let Some(ext) = self.extrusion() else {
            return Outcome::Missing("err_no_profile");
        };
        if self.domains.is_empty() {
            return Outcome::Missing("err_no_profile");
        }
        if self.domains.len() > DOMAINS.len() {
            return Outcome::Failed("err_mp_too_many".into());
        }
        if let Some(me) = self.editing {
            if cx.doc.is_downstream(ext.sketch, me) {
                return Outcome::Failed("err_ref_later".into());
            }
        }
        let adds = self.kind == Kind::Pad;
        let empty = if adds { "" } else { "err_pocket_empty" };
        Outcome::noted(
            extrusion_tool(&cx.doc, &cx.build, &ext, self.kind, self.editing).and_then(|tool| {
                feature::body_takes(cx, self.editing, self.base(), adds, empty, &tool)
                    .map(|note| (tool, note))
            }),
        )
    }
}

impl Command for MultiPadCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.tool.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        match self.kind {
            Kind::Pad => "multi_pad",
            Kind::Pocket => "multi_pocket",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.kind, self.profile.owner().is_none()) {
            _ if self.outlining => "prompt_profile_outlines",
            (Kind::Pad, true) => "prompt_pad_profile",
            (Kind::Pocket, true) => "prompt_pocket_profile",
            (_, false) => "prompt_mp_define",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    /// The sketch stays visible while its outlines are picked.
    fn shown_sketch(&self) -> Option<FeatureId> {
        self.profile.sketch()
    }

    fn refined(&self) -> bool {
        self.profile.is_partial()
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(if self.outlining {
                SelFilter::ProfileOutline
            } else {
                SelFilter::Profile
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: "f_profile",
                value: FieldValue::Slot {
                    filled: self.profile.filled(),
                    active: !self.outlining,
                },
            },
            Field {
                key: "f_reversed",
                value: FieldValue::Bool(self.reversed),
            },
            Field {
                key: "f_mp_count",
                value: FieldValue::Count(self.domains.len()),
            },
        ];
        let n = self.domains.len().min(DOMAINS.len());
        if let Some(d) = self.domains.get(self.selected).filter(|_| n > 0) {
            rows.push(Field {
                key: "f_mp_domain",
                value: FieldValue::Choice {
                    options: &DOMAINS[..n],
                    selected: self.selected,
                },
            });
            rows.push(Field {
                key: "f_length",
                value: FieldValue::Length(d.first),
            });
            rows.push(Field {
                key: "f_length2",
                value: FieldValue::Length(d.second),
            });
        }
        rows.extend(state_rows(
            self.analysis.as_ref(),
            NOTE,
            self.tool.failure(),
        ));
        if let Some(row) = self.profile.outlines_row(self.outlining) {
            rows.extend([more_heading(), row]);
        }
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.tool.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.profile.sync(cx);
        self.analysis = self.profile.used(&cx.doc).as_deref().map(analyse);
        if let Some(ext) = self.extrusion() {
            let input = cx.build.input(&cx.doc, self.editing);
            let geometry = |f: FeatureId| cx.build.body(cx.build.home(f));
            let (doc, build) = (&cx.doc, &cx.build);
            match crate::extrude::domains_of(doc, build, &ext, input.as_deref(), &geometry) {
                Ok(regions) => self.reconcile(&regions),
                Err(_) => self.domains.clear(),
            }
        }
        self.tool = self.tool(cx).map(|t| preview_mesh(&t.solid));
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        press_analyse(cx, self.profile.sketch(), key)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let selected = self.selected;
        match (key, value) {
            ("f_reversed", FieldValue::Bool(v)) => self.reversed = v,
            ("f_mp_domain", FieldValue::Choice { selected, .. }) => {
                self.selected = selected.min(self.domains.len().saturating_sub(1))
            }
            ("f_length", FieldValue::Length(v)) => {
                if let Some(d) = self.domains.get_mut(selected) {
                    d.first = v;
                }
            }
            ("f_length2", FieldValue::Length(v)) => {
                if let Some(d) = self.domains.get_mut(selected) {
                    d.second = v;
                }
            }
            ("f_profile", FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear();
                    self.domains.clear();
                }
                self.outlining &= !active;
            }
            (OUTLINES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear_outlines();
                }
                self.outlining |= active;
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if self.outlining {
            self.profile.take_outline(item);
            return Flow::Continue;
        }
        let before = self.profile.owner();
        // Lengths belong to the regions of one profile.
        if self.profile.take(&cx.doc, item) && self.profile.owner() != before {
            self.domains.clear();
            self.selected = 0;
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.tool.made().cloned()
    }

    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        self.tool(cx).ready()?;
        let ext = self.extrusion().ok_or("err_no_profile")?;
        let kind = match self.kind {
            Kind::Pad => FeatureKind::Pad(ext),
            Kind::Pocket => FeatureKind::Pocket(ext),
        };
        feature::commit(cx, self.editing, self.base(), kind);
        self.profile.hide(cx);
        Ok(Flow::Finish)
    }
}
