// SPDX-License-Identifier: AGPL-3.0-or-later
//! Multi-sections Solid and Removed Multi-sections Solid (Part Design): the
//! Multi-sections Solid Definition dialog for both (the removed
//! one only differs in the boolean, docs/design/multi_sections.md §4).
//!
//! The Sections list holds the sections in order. A click on a sketch or a
//! planar face adds it at the end, or after, before or in place of the
//! selected section when one of those buttons was pressed first; a click
//! on a listed section takes it out. The selected section's Reverse, its
//! closing point and, on the first and the last section, its Tangent face
//! sit under the list. Then the Coupling, the Guides and Spine boxes, the
//! Relimitation and the Smooth parameters, each under its heading. A click
//! on a box makes it active, a click on the active box empties it; after a
//! pick in a box the next pick adds a section again. An empty selection is
//! never an error: the note and OK say what is missing.

use super::choices::MS_COUPLINGS;
use super::feature::{self, Outcome};
use crate::body::{Body, Failure};
use crate::command::{
    Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, MultiSection, MultiSections, Reference, SectionCoupling};
use crate::i18n::{tr, Lang};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

const H_SECTIONS: &str = "f_ms_h_sections";
const SECTIONS: &str = "f_ms_sections";
const ADD: &str = "f_ms_add";
const ADD_AFTER: &str = "f_ms_add_after";
const ADD_BEFORE: &str = "f_ms_add_before";
const REPLACE: &str = "f_ms_replace";
const REMOVE: &str = "f_ms_remove";
const REVERSE: &str = "f_ms_reverse";
const CLOSING: &str = "f_ms_closing";
const CLOSING_USED: &str = "f_ms_closing_used";
const TANGENT: &str = "f_ms_tangent";
const H_COUPLING: &str = "f_ms_h_coupling";
const COUPLING: &str = "f_ms_coupling";
const H_GUIDES: &str = "f_ms_h_guides";
const GUIDES: &str = "f_ms_guides";
const SPINE: &str = "f_ms_spine";
const H_RELIMIT: &str = "f_ms_h_relimitation";
const RELIMIT_START: &str = "f_ms_relimit_start";
const RELIMIT_END: &str = "f_ms_relimit_end";
const H_SMOOTH: &str = "f_ms_h_smooth";
const SMOOTH_ANGULAR: &str = "f_ms_smooth_angular";
const ANGULAR_CORRECTION: &str = "f_ms_angular_correction";
const SMOOTH_DEVIATION: &str = "f_ms_smooth_deviation";
const DEVIATION: &str = "f_ms_deviation";
const NOTE: &str = "f_ms_state";

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Sections,
    Tangent,
    Guides,
    Spine,
}

/// Where the next picked section goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Place {
    End,
    After,
    Before,
    Replace,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    data: MultiSections,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
    /// Per section: its vertex count and the vertex of the closing point
    /// used (see `multi_sections::Made`).
    vertices: Vec<(usize, Option<usize>)>,
}

/// The Multi-sections Solid or Removed Multi-sections Solid Definition
/// dialog; also used to redefine one.
pub struct MultiSectionsCommand {
    /// A removed multi-sections solid (cuts) rather than one that adds.
    removed: bool,
    editing: Option<FeatureId>,
    data: MultiSections,
    active: Active,
    place: Place,
    /// The selected row of the Sections list.
    selected: Option<usize>,
    /// What the boxes and the list show, as of the last update: the
    /// sections, the selected section's tangent face, the guides, the spine.
    sections: Vec<Pick>,
    filled: [Option<Pick>; 3],
    computed: Option<Computed>,
}

impl Default for MultiSectionsCommand {
    fn default() -> Self {
        MultiSectionsCommand::new(false)
    }
}

impl MultiSectionsCommand {
    /// A new Multi-sections Solid (`removed` false) or Removed
    /// Multi-sections Solid dialog.
    pub fn new(removed: bool) -> Self {
        MultiSectionsCommand {
            removed,
            editing: None,
            data: MultiSections::new(),
            active: Active::Sections,
            place: Place::End,
            selected: None,
            sections: Vec::new(),
            filled: [None; 3],
            computed: None,
        }
    }

    /// The dialog redefining multi-sections solid `id`.
    pub fn edit(id: FeatureId, data: &MultiSections, removed: bool) -> Self {
        MultiSectionsCommand {
            editing: Some(id),
            data: data.clone(),
            selected: (!data.sections.is_empty()).then_some(0),
            ..MultiSectionsCommand::new(removed)
        }
    }

    /// Selects what the list and the boxes hold in the view (highlighted
    /// while the dialog is open), as far as it exists in the displayed
    /// solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self
            .data
            .sections
            .iter()
            .flat_map(|s| std::iter::once(&s.profile).chain(s.tangent.iter()))
            .chain(self.data.guides.iter())
            .chain(self.data.spine.iter())
            .filter_map(crate::transformation::item_of)
            .collect();
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.outcome().failure()
    }

    /// The selected section, when there is one.
    fn current(&self) -> Option<&MultiSection> {
        self.data.sections.get(self.selected?)
    }

    /// Does the selected section take a tangent face (the first or the
    /// last one)?
    fn takes_tangent(&self) -> bool {
        self.selected.is_some_and(|i| {
            i < self.data.sections.len() && (i == 0 || i + 1 == self.data.sections.len())
        })
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// list is only "missing".
    fn check(&self) -> Result<(), &'static str> {
        match self.data.sections.len() {
            0 => Err("err_ms_no_sections"),
            1 => Err("err_ms_few_sections"),
            _ => Ok(()),
        }
    }

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.data == self.data
                && match (&c.input, &input) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
        });
        if same || kangal_kernel::interrupt::stopped() {
            return;
        }
        let mut solid = None;
        let mut vertices = Vec::new();
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            // Nothing to cut without a solid before it.
            Ok(()) if self.removed && input.is_none() => Outcome::Failed("err_ms_no_body".into()),
            // The body takes the tool as the update will (features.md §11).
            Ok(()) => Outcome::noted(
                crate::multi_sections::make(
                    &cx.doc,
                    &cx.build,
                    &self.data,
                    self.editing,
                    input.as_deref(),
                )
                .and_then(|made| {
                    let (base, empty) = if self.removed {
                        ("RemovedMultiSections", "err_ms_empty")
                    } else {
                        ("MultiSections", "")
                    };
                    feature::body_takes(cx, self.editing, base, !self.removed, empty, &made.body)
                        .map(|note| (made, note))
                }),
            )
            .map(|made| {
                vertices = made.vertices;
                let mesh = preview_mesh(&made.body.solid);
                solid = Some(made.body.solid);
                mesh
            }),
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            data: self.data.clone(),
            input,
            outcome,
            solid,
            vertices,
        });
    }

    /// A section picked: into the list where the last button said, or out
    /// of it when it is listed already.
    fn pick_section(&mut self, r: Reference) {
        let list = &mut self.data.sections;
        if let Some(at) = list.iter().position(|s| s.profile == r) {
            if self.place != Place::Replace {
                list.remove(at);
                self.selected = match self.selected {
                    _ if list.is_empty() => None,
                    Some(i) if i > at || i == list.len() => Some(i - 1),
                    s => s,
                };
                self.place = Place::End;
                return;
            }
        }
        let new = MultiSection::new(r);
        let at = match (self.place, self.selected) {
            (Place::After, Some(i)) if i < list.len() => i + 1,
            (Place::Before, Some(i)) if i < list.len() => i,
            (Place::Replace, Some(i)) if i < list.len() => {
                // Keep the place; the new section's closing point and
                // tangent face are its own.
                if list
                    .iter()
                    .enumerate()
                    .any(|(k, s)| k != i && s.profile == new.profile)
                {
                    return;
                }
                list[i] = new;
                self.place = Place::End;
                return;
            }
            _ => list.len(),
        };
        list.insert(at, new);
        self.selected = Some(at);
        self.place = Place::End;
    }

    /// An object picked while the dialog is open: into the active box or
    /// list, out of it when it is there already.
    fn pick_item(&mut self, item: &SelItem) {
        let Some(r) = crate::transformation::reference_of(item) else {
            return;
        };
        match self.active {
            Active::Sections => self.pick_section(r),
            Active::Tangent => {
                if let Some(s) = self.selected.and_then(|i| self.data.sections.get_mut(i)) {
                    s.tangent = if s.tangent.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
                self.active = Active::Sections;
            }
            Active::Guides => {
                if let Some(at) = self.data.guides.iter().position(|g| *g == r) {
                    self.data.guides.remove(at);
                } else {
                    self.data.guides.push(r);
                }
            }
            Active::Spine => {
                self.data.spine = if self.data.spine.as_ref() == Some(&r) {
                    None
                } else {
                    Some(r)
                };
                self.active = Active::Sections;
            }
        }
    }

    fn slot(&self, i: usize, active: Active) -> FieldValue {
        FieldValue::Slot {
            filled: self.filled[i],
            active: self.active == active,
        }
    }

    /// The closing point used by the selected section, in words.
    fn closing_text(&self, lang: Lang) -> String {
        let Some(i) = self.selected else {
            return String::new();
        };
        let used = self
            .computed
            .as_ref()
            .filter(|c| c.outcome.made().is_some())
            .and_then(|c| c.vertices.get(i).copied());
        match used {
            Some((n, Some(v))) => format!("{} {} / {n}", tr(lang, "ms_vertex"), v + 1),
            Some((_, None)) => tr(lang, "ms_inside_curve").to_owned(),
            None => String::new(),
        }
    }
}

fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

impl Command for MultiSectionsCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        if self.removed {
            "removed_multi_sections"
        } else {
            "multi_sections"
        }
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Sections => match self.place {
                Place::End => "prompt_ms_section",
                Place::After => "prompt_ms_section_after",
                Place::Before => "prompt_ms_section_before",
                Place::Replace => "prompt_ms_section_replace",
            },
            Active::Tangent => "prompt_ms_tangent",
            Active::Guides => "prompt_ms_guides",
            Active::Spine => "prompt_ms_spine",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Sections => SelFilter::Section,
                Active::Tangent => SelFilter::Face,
                Active::Guides | Active::Spine => SelFilter::CenterCurve,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let has = self.current().is_some();
        let mut rows = vec![
            row(H_SECTIONS, FieldValue::Heading),
            row(
                SECTIONS,
                FieldValue::List {
                    rows: self.data.sections.len(),
                    selected: self.selected.filter(|&i| i < self.data.sections.len()),
                },
            ),
            row(ADD, FieldValue::Button { enabled: true }),
            row(ADD_AFTER, FieldValue::Button { enabled: has }),
            row(ADD_BEFORE, FieldValue::Button { enabled: has }),
            row(REPLACE, FieldValue::Button { enabled: has }),
            row(REMOVE, FieldValue::Button { enabled: has }),
        ];
        if let Some(s) = self.current() {
            rows.push(row(REVERSE, FieldValue::Bool(s.reversed)));
            rows.push(row(
                CLOSING,
                FieldValue::Integer {
                    value: s.closing.map_or(0, |c| i64::from(c) + 1),
                    min: 0,
                    max: 999,
                },
            ));
            rows.push(row(CLOSING_USED, FieldValue::Text));
            if self.takes_tangent() {
                rows.push(row(TANGENT, self.slot(0, Active::Tangent)));
            }
        }
        rows.extend([
            row(H_COUPLING, FieldValue::Heading),
            row(
                COUPLING,
                FieldValue::Choice {
                    options: MS_COUPLINGS,
                    selected: SectionCoupling::ALL
                        .iter()
                        .position(|c| *c == self.data.coupling)
                        .unwrap_or(0),
                },
            ),
            row(H_GUIDES, FieldValue::Heading),
            row(GUIDES, self.slot(1, Active::Guides)),
            row(SPINE, self.slot(2, Active::Spine)),
            row(H_RELIMIT, FieldValue::Heading),
            row(RELIMIT_START, FieldValue::Bool(self.data.relimit_start)),
            row(RELIMIT_END, FieldValue::Bool(self.data.relimit_end)),
            row(H_SMOOTH, FieldValue::Heading),
            row(SMOOTH_ANGULAR, FieldValue::Bool(self.data.smooth_angular)),
            row(
                ANGULAR_CORRECTION,
                FieldValue::Angle(self.data.angular_correction),
            ),
            row(
                SMOOTH_DEVIATION,
                FieldValue::Bool(self.data.smooth_deviation),
            ),
            row(DEVIATION, FieldValue::Length(self.data.deviation)),
        ]);
        rows.extend(feature::note_row(NOTE, self.note()));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == CLOSING_USED {
            return self.closing_text(lang);
        }
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key != SECTIONS {
            return Vec::new();
        }
        self.data
            .sections
            .iter()
            .zip(&self.sections)
            .map(|(s, p)| ListRow {
                key: if s.reversed {
                    "ms_row_reversed"
                } else {
                    "ms_row"
                },
                items: vec![*p],
                text: None,
            })
            .collect()
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == SECTIONS {
            self.selected = row.filter(|&i| i < self.data.sections.len());
            self.active = Active::Sections;
            self.place = Place::End;
        }
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        let has = self.current().is_some();
        match key {
            ADD => {
                self.place = Place::End;
                self.active = Active::Sections;
            }
            ADD_AFTER | ADD_BEFORE | REPLACE if !has => return Err("err_ms_select_section"),
            ADD_AFTER => {
                self.place = Place::After;
                self.active = Active::Sections;
            }
            ADD_BEFORE => {
                self.place = Place::Before;
                self.active = Active::Sections;
            }
            REPLACE => {
                self.place = Place::Replace;
                self.active = Active::Sections;
            }
            REMOVE => {
                let Some(i) = self.selected.filter(|_| has) else {
                    return Err("err_ms_select_section");
                };
                self.data.sections.remove(i);
                self.selected = if self.data.sections.is_empty() {
                    None
                } else {
                    Some(i.min(self.data.sections.len() - 1))
                };
                self.place = Place::End;
                self.active = Active::Sections;
                self.show_selection(cx);
            }
            _ => {}
        }
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.sections = self
            .data
            .sections
            .iter()
            .map(|s| crate::transformation::pick_of(cx, &s.profile))
            .collect();
        let tangent = self
            .current()
            .filter(|_| self.takes_tangent())
            .and_then(|s| s.tangent.as_ref())
            .map(|r| crate::transformation::pick_of(cx, r));
        let guides = match self.data.guides.as_slice() {
            [] => None,
            [g] => Some(crate::transformation::pick_of(cx, g)),
            many => Some(Pick::Several(many.len())),
        };
        let spine = self
            .data
            .spine
            .as_ref()
            .map(|r| crate::transformation::pick_of(cx, r));
        self.filled = [tangent, guides, spine];
        if self.active == Active::Tangent && !self.takes_tangent() {
            self.active = Active::Sections;
        }
        self.update(cx);
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let selected = self.selected.filter(|&i| i < self.data.sections.len());
        match (key, value) {
            (REVERSE, FieldValue::Bool(v)) => {
                if let Some(i) = selected {
                    self.data.sections[i].reversed = v;
                }
            }
            (CLOSING, FieldValue::Integer { value, .. }) => {
                if let Some(i) = selected {
                    self.data.sections[i].closing =
                        u32::try_from(value - 1).ok().filter(|_| value > 0);
                }
            }
            (TANGENT, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    if let Some(i) = selected {
                        self.data.sections[i].tangent = None;
                    }
                }
                if active {
                    self.active = Active::Tangent;
                }
            }
            (COUPLING, FieldValue::Choice { selected, .. }) => {
                if let Some(&c) = SectionCoupling::ALL.get(selected) {
                    self.data.coupling = c;
                }
            }
            (GUIDES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.guides.clear();
                }
                if active {
                    self.active = Active::Guides;
                }
            }
            (SPINE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.spine = None;
                }
                if active {
                    self.active = Active::Spine;
                }
            }
            (RELIMIT_START, FieldValue::Bool(v)) => self.data.relimit_start = v,
            (RELIMIT_END, FieldValue::Bool(v)) => self.data.relimit_end = v,
            (SMOOTH_ANGULAR, FieldValue::Bool(v)) => self.data.smooth_angular = v,
            (SMOOTH_DEVIATION, FieldValue::Bool(v)) => self.data.smooth_deviation = v,
            (ANGULAR_CORRECTION, FieldValue::Angle(v)) => self.data.angular_correction = v,
            (DEVIATION, FieldValue::Length(v)) => self.data.deviation = v,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.pick_item(item);
        self.show_selection(cx);
        Flow::Continue
    }

    fn refusal(&self, _cx: &Cx, _item: &SelItem) -> Option<&'static str> {
        match self.active {
            Active::Sections => Some("err_ms_section_kind"),
            Active::Guides | Active::Spine => Some("err_ms_guide_kind"),
            Active::Tangent => None,
        }
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.outcome().made().cloned()
    }

    fn preview_solid(&self) -> Option<&kangal_kernel::brep::Solid> {
        self.computed.as_ref()?.solid.as_ref()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    /// The list and boxes are shown as the selection: Cancel takes them
    /// back.
    fn holds_pick(&self) -> bool {
        !self.data.sections.is_empty() || !self.data.guides.is_empty() || self.data.spine.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let mut data = self.data.clone();
        // Only the end sections keep a tangent face.
        let last = data.sections.len().saturating_sub(1);
        for (k, s) in data.sections.iter_mut().enumerate() {
            if k != 0 && k != last {
                s.tangent = None;
            }
        }
        let kind = if self.removed {
            FeatureKind::RemovedMultiSections(data)
        } else {
            FeatureKind::MultiSections(data)
        };
        // Both kinds are Multi-sections Solid.n. The section
        // sketches stay shown: they are left in the view, unlike a pad's
        // profile.
        let base = kind.base_name();
        feature::commit(cx, self.editing, base, kind);
        Ok(Flow::Finish)
    }
}
