// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solid Combine (Part Design sketch-based): the Solid Combine Definition
//! dialog (docs/design/solid-combine.md). Two profile boxes, the first active,
//! each with a direction under More; a pick fills the active box and the next
//! empty profile box becomes active; a click on a box makes it active, a click
//! on the active box empties it. An empty box is never an error (OK says what
//! is missing). The preview is the tool, drawn through the model like a pad's.

use super::feature::{self, Outcome};
use super::profile_box::ProfileBox;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, Reference, SolidCombine};
use crate::i18n::Lang;
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const NOTE: &str = "f_solid_combine_state";

/// The keys of the two components: the profile box and its direction.
const PROFILES: [&str; 2] = ["f_solid_combine_first", "f_solid_combine_second"];
const DIRECTIONS: [&str; 2] = [
    "f_solid_combine_first_direction",
    "f_solid_combine_second_direction",
];

/// The box the next pick fills, of component 0 or 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Active {
    Profile(usize),
    Direction(usize),
}

/// The boxes of one component.
#[derive(Clone, Debug, Default)]
struct Component {
    profile: ProfileBox,
    direction: Option<Reference>,
    /// What the Direction box shows, as of the last update.
    shown: Option<Pick>,
}

/// The Solid Combine Definition dialog; also used to redefine one.
pub struct SolidCombineCommand {
    editing: Option<FeatureId>,
    components: [Component; 2],
    active: Active,
    /// A pick into a Direction box that gives no direction.
    refused: Option<crate::body::Failure>,
    /// The tool as of the last update, or why it cannot be made.
    tool: Outcome<Mesh>,
}

impl Default for SolidCombineCommand {
    fn default() -> Self {
        SolidCombineCommand {
            editing: None,
            components: Default::default(),
            active: Active::Profile(0),
            refused: None,
            tool: Outcome::Missing("err_solid_combine_no_first"),
        }
    }
}

impl SolidCombineCommand {
    pub fn edit(id: FeatureId, data: &SolidCombine) -> Self {
        let component = |of: Option<FeatureId>, source, direction: &Option<Reference>| Component {
            profile: of.map_or_else(ProfileBox::default, |of| ProfileBox::of(of, source)),
            direction: direction.clone(),
            shown: None,
        };
        SolidCombineCommand {
            editing: Some(id),
            components: [
                component(data.first, &data.first_profile, &data.first_direction),
                component(data.second, &data.second_profile, &data.second_direction),
            ],
            ..SolidCombineCommand::default()
        }
    }

    /// The definition the boxes give.
    fn data(&self) -> SolidCombine {
        let [first, second] = &self.components;
        SolidCombine {
            first: first.profile.owner(),
            second: second.profile.owner(),
            first_profile: first.profile.source(),
            second_profile: second.profile.source(),
            first_direction: first.direction.clone(),
            second_direction: second.direction.clone(),
        }
    }

    /// Selects what the boxes hold in the view.
    pub fn show_selection(&self, cx: &mut Cx) {
        let profiles = self.components.iter().filter_map(|c| c.profile.owner());
        cx.selection = profiles.map(SelItem::Feature).collect();
    }

    fn outcome(&self, cx: &Cx) -> Outcome<crate::body::Body> {
        let data = self.data();
        if data.first.is_none() {
            return Outcome::Missing("err_solid_combine_no_first");
        }
        if data.second.is_none() {
            return Outcome::Missing("err_solid_combine_no_second");
        }
        if let Some(me) = self.editing {
            if data.references().any(|f| cx.doc.is_downstream(f, me)) {
                return Outcome::Failed("err_ref_later".into());
            }
        }
        let input = cx.build.input(&cx.doc, self.editing);
        let tool = crate::solid_combine::tool(
            &cx.doc,
            &cx.build,
            &data,
            self.editing,
            input.as_deref(),
            &|f: FeatureId| cx.build.body(cx.build.home(f)),
        );
        Outcome::noted(tool.and_then(|tool| {
            feature::body_takes(cx, self.editing, "Combine", true, "", &tool)
                .map(|note| (tool, note))
        }))
    }

    /// The other profile box when it is empty, else the active one.
    fn next(&self) -> Active {
        let empty = |i: usize| self.components[i].profile.owner().is_none();
        match self.active {
            Active::Profile(i) if empty(1 - i) => Active::Profile(1 - i),
            Active::Direction(_) if empty(0) => Active::Profile(0),
            Active::Direction(_) if empty(1) => Active::Profile(1),
            active => active,
        }
    }

    fn pick_direction(&mut self, cx: &Cx, i: usize, item: &SelItem) {
        let suits = crate::transformation::item_geometry(cx, item)
            .is_some_and(|g| g.suits(SelFilter::Direction));
        match crate::transformation::reference_of(item).filter(|_| suits) {
            Some(r) => {
                self.components[i].direction = Some(r);
                self.active = self.next();
            }
            None => self.refused = Some("err_ref_not_direction".into()),
        }
    }

    fn note(&self) -> Option<&crate::body::Failure> {
        self.refused.as_ref().or(self.tool.failure())
    }
}

impl Command for SolidCombineCommand {
    fn id(&self) -> &'static str {
        "solid_combine"
    }

    fn prompt(&self) -> &'static str {
        match self.active {
            Active::Profile(0) => "prompt_solid_combine_first",
            Active::Profile(_) => "prompt_solid_combine_second",
            Active::Direction(_) => "prompt_extrude_direction",
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn refined(&self) -> bool {
        self.components.iter().any(|c| c.direction.is_some())
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(match self.active {
                Active::Profile(_) => SelFilter::Profile,
                Active::Direction(_) => SelFilter::Direction,
            }),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let slot = |key, filled, active: Active| Field {
            key,
            value: FieldValue::Slot {
                filled,
                active: self.active == active,
            },
        };
        let profile = |i: usize| {
            let filled = self.components[i].profile.filled();
            slot(PROFILES[i], filled, Active::Profile(i))
        };
        let direction = |i: usize| {
            let c = &self.components[i];
            let filled = c.direction.as_ref().and(c.shown);
            slot(DIRECTIONS[i], filled, Active::Direction(i))
        };
        let mut rows = vec![profile(0), profile(1)];
        rows.extend(feature::note_row(NOTE, self.note()));
        rows.extend([more_heading(), direction(0), direction(1)]);
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.note(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        for c in &mut self.components {
            c.profile.sync(cx);
            let shown = c.direction.as_ref();
            c.shown = shown.map(|r| crate::transformation::pick_of(cx, r));
        }
        self.tool = self.outcome(cx).map(|tool| preview_mesh(&tool.solid));
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let FieldValue::Slot { filled, active } = value else {
            return;
        };
        self.refused = None;
        let box_ = if let Some(i) = PROFILES.iter().position(|k| *k == key) {
            if filled.is_none() {
                self.components[i].profile.clear();
            }
            Active::Profile(i)
        } else if let Some(i) = DIRECTIONS.iter().position(|k| *k == key) {
            if filled.is_none() {
                self.components[i].direction = None;
            }
            Active::Direction(i)
        } else {
            return;
        };
        if active {
            self.active = box_;
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match self.active {
            Active::Direction(i) => self.pick_direction(cx, i, item),
            Active::Profile(i) => {
                let own = &mut self.components[i].profile;
                // A second click on the same sketch takes it out.
                if matches!(item, SelItem::Feature(id) if own.sketch() == Some(*id)) {
                    own.clear();
                } else if own.take(&cx.doc, item) {
                    self.active = self.next();
                }
            }
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.tool.made().cloned()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.sync(cx);
        self.tool.ready()?;
        let kind = FeatureKind::SolidCombine(self.data());
        feature::commit(cx, self.editing, "Combine", kind);
        // Like a Pad, the consumed sketches go to the hidden space (the
        // same undo step).
        for c in &self.components {
            c.profile.hide(cx);
        }
        Ok(Flow::Finish)
    }
}
