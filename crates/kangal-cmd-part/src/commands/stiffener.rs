// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stiffener (Part Design): the Stiffener Definition dialog. A sketch's
//! profile thickened and extruded until it meets the material of the body
//! (docs/design/stiffener.md §3).

use super::dress_up_command::body;
use super::feature::{self, Outcome};
use super::pad::{press_analyse, state_rows};
use super::stiffener_mould as mould;
use crate::body::Body;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::doc::{FeatureId, FeatureKind, RibMould, Stiffener, StiffenerMode};
use crate::i18n::Lang;
use crate::sketch_analysis::{analyse, Analysis};
use kangal_kernel::geom::Mesh;
use kangal_kernel::tess::preview_mesh;

const MODE: &str = "f_stiffener_mode";
const THICKNESS1: &str = "f_stiffener_thickness1";
const THICKNESS2: &str = "f_stiffener_thickness2";
const NEUTRAL: &str = "f_stiffener_neutral";
const REVERSE_THICKNESS: &str = "f_stiffener_reverse_thickness";
const REVERSE_DEPTH: &str = "f_stiffener_reverse_depth";
const NOTE: &str = "f_stiffener_state";

/// The Mode list, in `StiffenerMode::ALL` order (i18n keys).
pub const STIFFENER_MODES: &[&str] = &["stiffener_from_side", "stiffener_from_top"];

/// The Stiffener Definition dialog; also used to redefine one.
pub struct StiffenerCommand {
    editing: Option<FeatureId>,
    sketch: Option<FeatureId>,
    mode: StiffenerMode,
    thickness1: f64,
    thickness2: f64,
    neutral: bool,
    reverse_thickness: bool,
    reverse_depth: bool,
    mould: RibMould,
    /// The rib in numbers.
    told: Option<String>,
    /// What is wrong with the profile, when the sketch cannot be used.
    analysis: Option<Analysis>,
    /// The added material as of the last update: its mesh for the preview,
    /// or why it cannot be made.
    tool: Outcome<Mesh>,
}

impl Default for StiffenerCommand {
    fn default() -> Self {
        let d = Stiffener::new(FeatureId(0));
        StiffenerCommand {
            editing: None,
            sketch: None,
            mode: d.mode,
            thickness1: d.thickness1,
            thickness2: d.thickness2,
            neutral: d.neutral,
            reverse_thickness: d.reverse_thickness,
            reverse_depth: d.reverse_depth,
            mould: d.mould,
            told: None,
            analysis: None,
            tool: Outcome::Missing("err_stiffener_no_profile"),
        }
    }
}

impl StiffenerCommand {
    pub fn edit(id: FeatureId, data: &Stiffener) -> Self {
        StiffenerCommand {
            editing: Some(id),
            sketch: Some(data.sketch),
            mode: data.mode,
            thickness1: data.thickness1,
            thickness2: data.thickness2,
            neutral: data.neutral,
            reverse_thickness: data.reverse_thickness,
            reverse_depth: data.reverse_depth,
            mould: data.mould,
            ..StiffenerCommand::default()
        }
    }

    fn data(&self) -> Option<Stiffener> {
        Some(Stiffener {
            sketch: self.sketch?,
            mode: self.mode,
            thickness1: self.thickness1,
            thickness2: self.thickness2,
            neutral: self.neutral,
            reverse_thickness: self.reverse_thickness,
            reverse_depth: self.reverse_depth,
            mould: self.mould,
        })
    }

    /// What the dialog's values add to the body now, which the body takes
    /// as the update will (`feature::body_takes`). When redefining, a
    /// sketch made after the feature cannot be its profile.
    fn tool(&self, cx: &Cx) -> Outcome<Body> {
        let Some(data) = self.data() else {
            return Outcome::Missing("err_stiffener_no_profile");
        };
        if let Some(me) = self.editing {
            if cx.doc.is_downstream(data.sketch, me) {
                return Outcome::Failed("err_ref_later".into());
            }
        }
        let input = cx.build.input(&cx.doc, self.editing);
        let feature = self.editing.unwrap_or(FeatureId(0));
        Outcome::noted(
            crate::stiffener::tool(&cx.doc, &cx.build, &data, feature, input.as_deref()).and_then(
                |tool| {
                    let note = feature::body_takes(cx, self.editing, "Stiffener", true, "", &tool)?;
                    // The rounds lie on the part: with them it is the whole.
                    let shown = match data.mould.is_round() {
                        true => crate::stiffener::stiffener(
                            &cx.doc,
                            &cx.build,
                            &data,
                            feature,
                            input.as_deref(),
                        )?,
                        false => tool,
                    };
                    Ok((shown, note))
                },
            ),
        )
    }
}

impl StiffenerCommand {
    /// The rib in numbers, once a value of a moulded part is given.
    fn reading(&self, cx: &Cx) -> Option<String> {
        if self.mould.is_plain() || self.tool.made().is_none() {
            return None;
        }
        let input = cx.build.input(&cx.doc, self.editing)?;
        let data = self.data()?;
        let r = crate::stiffener::mould::reading(&cx.doc, &cx.build, &data, &input)?;
        Some(mould::told(
            &r,
            &cx.options.reading_format(),
            cx.options.language,
        ))
    }
}

impl Command for StiffenerCommand {
    fn ok_ready(&self) -> Option<Result<(), &'static str>> {
        Some(self.tool.ready().map(|_| ()))
    }

    fn id(&self) -> &'static str {
        "stiffener"
    }

    fn prompt(&self) -> &'static str {
        if self.sketch.is_none() {
            "prompt_stiffener_profile"
        } else {
            "prompt_stiffener"
        }
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Sketch),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: MODE,
                value: FieldValue::Choice {
                    options: STIFFENER_MODES,
                    selected: StiffenerMode::ALL
                        .iter()
                        .position(|m| *m == self.mode)
                        .unwrap_or(0),
                },
            },
            Field {
                key: THICKNESS1,
                value: FieldValue::Length(self.thickness1),
            },
        ];
        // Neutral Fiber: symmetric about the profile, the second thickness
        // has no say (it is greyed).
        if !self.neutral {
            rows.push(Field {
                key: THICKNESS2,
                value: FieldValue::Length(self.thickness2),
            });
        }
        rows.extend([
            Field {
                key: NEUTRAL,
                value: FieldValue::Bool(self.neutral),
            },
            Field {
                key: REVERSE_THICKNESS,
                value: FieldValue::Bool(self.reverse_thickness),
            },
            Field {
                key: REVERSE_DEPTH,
                value: FieldValue::Bool(self.reverse_depth),
            },
            Field {
                key: "f_profile",
                value: FieldValue::Slot {
                    filled: self.sketch.map(Pick::Feature),
                    active: true,
                },
            },
        ]);
        rows.push(more_heading());
        rows.extend(mould::rows(&self.mould, self.mode, self.told.is_some()));
        rows.extend(state_rows(
            self.analysis.as_ref(),
            NOTE,
            self.tool.failure(),
        ));
        rows
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key == mould::TOLD {
            return self.told.clone().unwrap_or_default();
        }
        feature::note_text(key, NOTE, self.tool.failure(), lang)
    }

    fn sync(&mut self, cx: &mut Cx) {
        // Only a sketch with nothing a stiffener can use is "unusable" here:
        // open profiles are what a stiffener is made of.
        self.analysis = self
            .sketch
            .and_then(|id| cx.doc.sketch(id))
            .map(analyse)
            .filter(|a| a.profiles.is_empty() && a.problems.is_empty());
        self.tool = self.tool(cx).map(|tool| preview_mesh(&tool.solid));
        self.told = self.reading(cx);
    }

    fn press(&mut self, cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        press_analyse(cx, self.sketch, key)
    }

    fn refined(&self) -> bool {
        !self.mould.is_plain()
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if mould::set(&mut self.mould, key, &value) {
            return;
        }
        match (key, value) {
            (MODE, FieldValue::Choice { selected, .. }) => {
                if let Some(&m) = StiffenerMode::ALL.get(selected) {
                    self.mode = m;
                    // The row is gone there, so its value goes too.
                    if m == StiffenerMode::FromSide {
                        self.mould.lean = 0.0;
                    }
                }
            }
            (THICKNESS1, FieldValue::Length(v)) => self.thickness1 = v,
            (THICKNESS2, FieldValue::Length(v)) => self.thickness2 = v,
            (NEUTRAL, FieldValue::Bool(v)) => self.neutral = v,
            (REVERSE_THICKNESS, FieldValue::Bool(v)) => self.reverse_thickness = v,
            (REVERSE_DEPTH, FieldValue::Bool(v)) => self.reverse_depth = v,
            ("f_profile", FieldValue::Slot { filled, .. }) => {
                self.sketch = match filled {
                    Some(Pick::Feature(id)) => Some(id),
                    _ => None,
                };
            }
            _ => {}
        }
    }

    fn pick(&mut self, _cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(id) = item {
            self.sketch = Some(*id);
        }
        Flow::Continue
    }

    fn preview(&self, _cx: &Cx) -> Option<Mesh> {
        self.tool.made().cloned()
    }

    /// With rounds the preview is the whole changed body.
    fn preview_replaces(&self, cx: &Cx) -> Option<FeatureId> {
        let round = self.mould.is_round() && self.tool.made().is_some();
        round.then(|| body(cx, self.editing)).flatten()
    }

    /// A solid feature: refused while a geometrical set is in work.
    fn needs_body(&self) -> bool {
        true
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        // The values must make the stiffener now; the note says why not.
        self.tool(cx).ready()?;
        let data = self.data().ok_or("err_stiffener_no_profile")?;
        let sketch = data.sketch;
        feature::commit(cx, self.editing, "Stiffener", FeatureKind::Stiffener(data));
        // The consumed sketch goes to the hidden space (the same
        // undo step).
        if let Some(f) = cx.doc.feature_mut(sketch) {
            f.hidden = true;
        }
        Ok(Flow::Finish)
    }
}
