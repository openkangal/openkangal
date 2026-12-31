// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rib and Slot (Part Design): the Rib Definition and Slot Definition
//! dialogs. A sketch's profile swept along a center curve, added to the
//! body (Rib) or removed from it (Slot) (docs/design/rib_slot.md §3).
//!
//! Three boxes: the profile (a sketch, a planar face or a planar curve; some
//! outlines of the sketch under More), the center curve (a sketch, a
//! sketch curve or an edge) and, for the Pulling direction and Reference
//! surface controls, the reference. A click in the view fills the active
//! box and moves on to the next empty one; a second click on the same
//! object takes it out; a click on a box makes it active, a click on the
//! active box empties it. An empty box is never an error: the note and OK
//! say what is missing.

use super::feature::{self, Outcome};
use super::profile_box::{ProfileBox, OUTLINES};
use super::sweep_rows::{self, GUIDE};
use crate::body::{Body, Failure};
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, PathCorner, ProfileControl, Rib};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;
use std::sync::Arc;

/// The Profile control list, in `ProfileControl::ALL` order (i18n keys).
pub const RIB_CONTROLS: &[&str] = &[
    "rib_keep_angle",
    "rib_pulling_direction",
    "rib_reference_surface",
];

/// The radius a rounded corner starts with (mm).
const BEND: f64 = 20.0;

/// The keys of one dialog's rows and prompts.
struct Keys {
    id: &'static str,
    kind: &'static str,
    profile: &'static str,
    thick: &'static str,
    thickness1: &'static str,
    thickness2: &'static str,
    neutral: &'static str,
    merge_ends: &'static str,
    center: &'static str,
    control: &'static str,
    reference: &'static str,
    move_profile: &'static str,
    twist: &'static str,
    note: &'static str,
    prompt_profile: &'static str,
    prompt_center: &'static str,
    prompt_reference: &'static str,
}

const RIB: Keys = Keys {
    id: "rib",
    kind: "Rib",
    profile: "f_rib_profile",
    thick: "f_rib_thick",
    thickness1: "f_rib_thickness1",
    thickness2: "f_rib_thickness2",
    neutral: "f_rib_neutral",
    merge_ends: "f_rib_merge_ends",
    center: "f_rib_center",
    control: "f_rib_control",
    reference: "f_rib_reference",
    move_profile: "f_rib_move_profile",
    twist: "f_rib_twist",
    note: "f_rib_state",
    prompt_profile: "prompt_rib_profile",
    prompt_center: "prompt_rib_center",
    prompt_reference: "prompt_rib_reference",
};

const SLOT: Keys = Keys {
    id: "slot",
    kind: "Slot",
    profile: "f_slot_profile",
    thick: "f_slot_thick",
    thickness1: "f_slot_thickness1",
    thickness2: "f_slot_thickness2",
    neutral: "f_slot_neutral",
    merge_ends: "f_slot_merge_ends",
    center: "f_slot_center",
    control: "f_slot_control",
    reference: "f_slot_reference",
    move_profile: "f_slot_move_profile",
    twist: "f_slot_twist",
    note: "f_slot_state",
    prompt_profile: "prompt_slot_profile",
    prompt_center: "prompt_slot_center",
    prompt_reference: "prompt_slot_reference",
};

/// The box the next pick fills.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Profile,
    Outlines,
    Center,
    Reference,
    Guide,
}

/// The inputs a result was computed from (see `DressUpCommand`).
struct Computed {
    profile: ProfileBox,
    data: Rib,
    input: Option<Arc<Body>>,
    outcome: Outcome<Mesh>,
    solid: Option<kangal_kernel::brep::Solid>,
}

/// The Rib Definition or Slot Definition dialog; also used to redefine one.
pub struct RibCommand {
    /// A slot (removes material) rather than a rib.
    slot: bool,
    editing: Option<FeatureId>,
    /// The profile; `data` holds it once picked.
    profile: ProfileBox,
    data: Rib,
    active: Active,
    /// What the boxes show, as of the last update.
    filled: [Option<Pick>; 3],
    computed: Option<Computed>,
}

impl Default for RibCommand {
    fn default() -> Self {
        RibCommand::new(false)
    }
}

impl RibCommand {
    /// A new Rib (`slot` false) or Slot dialog.
    pub fn new(slot: bool) -> Self {
        let mut data = Rib::new(FeatureId(0));
        data.more.corner = Some(PathCorner::Mitre);
        RibCommand {
            slot,
            editing: None,
            profile: ProfileBox::default(),
            data,
            active: Active::Profile,
            filled: [None; 3],
            computed: None,
        }
    }

    /// The dialog redefining rib or slot `id`.
    pub fn edit(id: FeatureId, data: &Rib, slot: bool) -> Self {
        RibCommand {
            editing: Some(id),
            profile: ProfileBox::of(data.sketch, &data.profile),
            data: data.clone(),
            active: Active::Center,
            ..RibCommand::new(slot)
        }
    }

    fn keys(&self) -> &'static Keys {
        if self.slot {
            &SLOT
        } else {
            &RIB
        }
    }

    fn needs_reference(&self) -> bool {
        self.data.control != ProfileControl::KeepAngle
    }

    /// Selects what the boxes hold in the view (highlighted while the
    /// dialog is open), as far as it exists in the displayed solid.
    pub fn show_selection(&self, cx: &mut Cx) {
        let mut items = Vec::new();
        items.extend(self.profile.owner().map(SelItem::Feature));
        items.extend(
            self.data
                .center
                .as_ref()
                .and_then(crate::transformation::item_of),
        );
        let guide = self.data.more.guide.as_ref();
        items.extend(guide.and_then(crate::transformation::item_of));
        if self.needs_reference() {
            items.extend(
                self.data
                    .reference
                    .as_ref()
                    .and_then(crate::transformation::item_of),
            );
        }
        cx.selection = items;
    }

    fn outcome(&self) -> &Outcome<Mesh> {
        const NONE: &Outcome<Mesh> = &Outcome::Missing("");
        self.computed.as_ref().map_or(NONE, |c| &c.outcome)
    }

    fn note(&self) -> Option<&Failure> {
        self.outcome().failure()
    }

    /// What is missing before the kernel can run: the i18n key. An empty
    /// box is only "missing".
    fn check(&self) -> Result<(), &'static str> {
        if self.profile.owner().is_none() {
            return Err("err_rib_no_profile");
        }
        if self.data.center.is_none() {
            return Err("err_rib_no_center");
        }
        if self.needs_reference() && self.data.reference.is_none() {
            return Err("err_rib_no_reference");
        }
        Ok(())
    }

    /// Brings the result up to date; the kernel runs only when the data or
    /// the body before the feature changed.
    fn update(&mut self, cx: &Cx) {
        let input = cx.build.input(&cx.doc, self.editing);
        let same = self.computed.as_ref().is_some_and(|c| {
            c.profile == self.profile
                && c.data == self.data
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
        let outcome = match self.check() {
            Err(key) => Outcome::Missing(key),
            // A slot has nothing to cut without a solid before it.
            Ok(()) if self.slot && input.is_none() => Outcome::Failed("err_slot_no_body".into()),
            // The body takes the tool as the update will (features.md §11).
            Ok(()) => Outcome::noted(
                crate::rib::tool(
                    &cx.doc,
                    &cx.build,
                    &self.data,
                    !self.slot,
                    self.editing,
                    input.as_deref(),
                    &|f: FeatureId| cx.build.body(cx.build.home(f)),
                )
                .and_then(|tool| {
                    let empty = if self.slot { "err_slot_empty" } else { "" };
                    let base = self.keys().kind;
                    feature::body_takes(cx, self.editing, base, !self.slot, empty, &tool)
                        .map(|note| (tool, note))
                }),
            )
            .map(|tool| {
                let mesh = preview_mesh(&tool.solid);
                solid = Some(tool.solid);
                mesh
            }),
        };
        // Stopped: no result, the last one stays until it is made again.
        if kangal_kernel::interrupt::stopped() {
            return;
        }
        self.computed = Some(Computed {
            profile: self.profile.clone(),
            data: self.data.clone(),
            input,
            outcome,
            solid,
        });
    }

    /// Writes the profile box into the definition.
    fn store_profile(&mut self) {
        self.data.sketch = self.profile.owner().unwrap_or(FeatureId(0));
        self.data.profile = self.profile.source();
    }

    /// The first empty box, or the active one when none is empty.
    fn next_empty(&self) -> Active {
        if self.profile.owner().is_none() {
            Active::Profile
        } else if self.data.center.is_none() {
            Active::Center
        } else if self.needs_reference() && self.data.reference.is_none() {
            Active::Reference
        } else {
            self.active
        }
    }

    /// An object picked while the dialog is open: into the active box, out
    /// of it when it is there already; then the next empty box is active.
    fn pick_item(&mut self, cx: &Cx, item: &SelItem) {
        match self.active {
            Active::Profile => {
                let same =
                    matches!(item, SelItem::Feature(id) if self.profile.sketch() == Some(*id));
                if same {
                    self.profile.clear();
                } else {
                    self.profile.take(&cx.doc, item);
                }
                self.store_profile();
            }
            Active::Outlines => {
                self.profile.take_outline(item);
                self.store_profile();
                return;
            }
            Active::Center => {
                if let Some(r) = crate::transformation::reference_of(item) {
                    self.data.center = if self.data.center.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
            }
            Active::Guide => {
                if let Some(r) = crate::transformation::reference_of(item) {
                    let guide = &mut self.data.more.guide;
                    *guide = if guide.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
                return;
            }
            Active::Reference => {
                if let Some(r) = crate::transformation::reference_of(item) {
                    self.data.reference = if self.data.reference.as_ref() == Some(&r) {
                        None
                    } else {
                        Some(r)
                    };
                }
            }
        }
        self.active = self.next_empty();
    }
}

impl Command for RibCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        // Not computed yet: OK computes it.
        match self.outcome() {
            Outcome::Missing("") => None,
            outcome => Some(outcome.ready().map(|_| ())),
        }
    }

    fn id(&self) -> &'static str {
        self.keys().id
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Profile => self.keys().prompt_profile,
            Active::Outlines => "prompt_profile_outlines",
            Active::Center => self.keys().prompt_center,
            Active::Reference => self.keys().prompt_reference,
            Active::Guide => "prompt_sweep_guide",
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
        self.profile.is_partial() || self.data.twist != 0.0 || sweep_rows::refined(&self.data.more)
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Profile => SelFilter::Profile,
                Active::Outlines => SelFilter::ProfileOutline,
                Active::Center | Active::Guide => SelFilter::CenterCurve,
                Active::Reference => match self.data.control {
                    ProfileControl::ReferenceSurface => SelFilter::RefSurface,
                    _ => SelFilter::Direction,
                },
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let k = self.keys();
        let mut rows = vec![
            Field {
                key: k.profile,
                value: FieldValue::Slot {
                    filled: self.profile.filled(),
                    active: self.active == Active::Profile,
                },
            },
            Field {
                key: k.thick,
                value: FieldValue::Bool(self.data.thick),
            },
        ];
        if self.data.thick {
            rows.push(Field {
                key: k.thickness1,
                value: FieldValue::Length(self.data.thickness1),
            });
            // Neutral Fiber: symmetric about the profile, the second
            // thickness has no say (it is greyed).
            if !self.data.neutral {
                rows.push(Field {
                    key: k.thickness2,
                    value: FieldValue::Length(self.data.thickness2),
                });
            }
            rows.push(Field {
                key: k.neutral,
                value: FieldValue::Bool(self.data.neutral),
            });
        }
        rows.extend([
            Field {
                key: k.merge_ends,
                value: FieldValue::Bool(self.data.merge_ends),
            },
            Field {
                key: k.center,
                value: FieldValue::Slot {
                    filled: self.filled[0],
                    active: self.active == Active::Center,
                },
            },
            Field {
                key: k.control,
                value: FieldValue::Choice {
                    options: RIB_CONTROLS,
                    selected: ProfileControl::ALL
                        .iter()
                        .position(|c| *c == self.data.control)
                        .unwrap_or(0),
                },
            },
        ]);
        if self.needs_reference() {
            rows.push(Field {
                key: k.reference,
                value: FieldValue::Slot {
                    filled: self.filled[1],
                    active: self.active == Active::Reference,
                },
            });
        }
        rows.extend(sweep_rows::corner_rows(&self.data.more));
        rows.push(Field {
            key: k.move_profile,
            value: FieldValue::Bool(self.data.move_profile),
        });
        rows.extend(feature::note_row(k.note, self.note()));
        rows.push(more_heading());
        rows.push(Field {
            key: k.twist,
            value: FieldValue::Angle(self.data.twist),
        });
        let guided = self.active == Active::Guide;
        rows.extend(sweep_rows::size_rows(
            &self.data.more,
            self.filled[2],
            guided,
        ));
        rows.extend(self.profile.outlines_row(self.active == Active::Outlines));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, self.keys().note, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.profile.sync(cx);
        self.filled = [
            self.data
                .center
                .as_ref()
                .map(|r| crate::transformation::pick_of(cx, r)),
            self.data
                .reference
                .as_ref()
                .map(|r| crate::transformation::pick_of(cx, r)),
            self.data
                .more
                .guide
                .as_ref()
                .map(|r| crate::transformation::pick_of(cx, r)),
        ];
        self.update(cx);
    }

    /// Move profile to path only under Pulling direction and Reference
    /// surface. A saved feature that has it under Keep angle
    /// keeps it (its shape does not change); the box is greyed.
    fn field_enabled(&self, key: &str) -> bool {
        key != self.keys().move_profile || self.needs_reference()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let k = self.keys();
        if sweep_rows::set(&mut self.data.more, key, &value, BEND) {
            return;
        }
        match (key, value) {
            (GUIDE, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.data.more.guide = None;
                }
                if active {
                    self.active = Active::Guide;
                }
            }
            (key, FieldValue::Bool(v)) if key == k.thick => self.data.thick = v,
            (key, FieldValue::Bool(v)) if key == k.neutral => self.data.neutral = v,
            (key, FieldValue::Bool(v)) if key == k.merge_ends => self.data.merge_ends = v,
            (key, FieldValue::Bool(v)) if key == k.move_profile => self.data.move_profile = v,
            (key, FieldValue::Length(v)) if key == k.thickness1 => self.data.thickness1 = v,
            (key, FieldValue::Length(v)) if key == k.thickness2 => self.data.thickness2 = v,
            (key, FieldValue::Angle(v)) if key == k.twist => self.data.twist = v,
            (key, FieldValue::Choice { selected, .. }) if key == k.control => {
                if let Some(&c) = ProfileControl::ALL.get(selected) {
                    if c != self.data.control {
                        self.data.control = c;
                        // A direction is no surface, nor the other way.
                        self.data.reference = None;
                        // Move profile to path is greyed under Keep angle,
                        // and it is off there.
                        if c == ProfileControl::KeepAngle {
                            self.data.move_profile = false;
                        }
                    }
                }
                if self.needs_reference() && self.data.reference.is_none() {
                    self.active = Active::Reference;
                } else if self.active == Active::Reference && !self.needs_reference() {
                    self.active = self.next_empty();
                }
            }
            (key, FieldValue::Slot { filled, active }) if key == k.profile => {
                if filled.is_none() {
                    self.profile.clear();
                    self.store_profile();
                }
                if active {
                    self.active = Active::Profile;
                }
            }
            (OUTLINES, FieldValue::Slot { filled, active }) => {
                if filled.is_none() {
                    self.profile.clear_outlines();
                    self.store_profile();
                }
                if active {
                    self.active = Active::Outlines;
                }
            }
            (key, FieldValue::Slot { filled, active }) if key == k.center => {
                if filled.is_none() {
                    self.data.center = None;
                }
                if active {
                    self.active = Active::Center;
                }
            }
            (key, FieldValue::Slot { filled, active }) if key == k.reference => {
                if filled.is_none() {
                    self.data.reference = None;
                }
                if active {
                    self.active = Active::Reference;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.pick_item(cx, item);
        self.show_selection(cx);
        Flow::Continue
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

    /// The boxes are shown as the selection: Cancel takes them back.
    fn holds_pick(&self) -> bool {
        self.profile.owner().is_some()
            || self.data.center.is_some()
            || self.data.reference.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.update(cx);
        self.outcome().ready()?;
        let mut data = self.data.clone();
        if !self.needs_reference() {
            data.reference = None;
        }
        let kind = if self.slot {
            FeatureKind::Slot(data)
        } else {
            FeatureKind::Rib(data)
        };
        feature::commit(cx, self.editing, self.keys().kind, kind);
        // The consumed profile sketch goes to the hidden space
        // (the same undo step).
        self.profile.hide(cx);
        Ok(Flow::Finish)
    }
}
