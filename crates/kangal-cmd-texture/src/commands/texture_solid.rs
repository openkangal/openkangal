// SPDX-License-Identifier: AGPL-3.0-or-later
//! Convert to Solid (Generative Texture): the Convert to Solid Definition
//! dialog (docs/design/implicit-core.md §14).
//!
//! The Source box takes a Generative Texture result (picked in the view or
//! the tree); Tolerance, Face budget and Exact faces set the conversion.
//! The conversion runs on OK (it meshes the texture at the tolerance): a
//! failure keeps the dialog with the reason. The feature goes into the
//! body in work when that body holds no solid yet, else into a new body;
//! that body becomes the In Work Object, so the next Fillet or Pocket acts
//! on the converted solid. Redefining shows the readings of the solid made.

use super::feature;
use super::gen_texture::input_of_item;
use crate::body::Failure;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind, SolidConversion};
use crate::i18n::Lang;

const SOURCE: &str = "f_gt_convert_solid_source";
const TOLERANCE: &str = "f_gt_convert_solid_tolerance";
const BUDGET: &str = "f_gt_convert_solid_budget";
const EXACT: &str = "f_gt_convert_solid_exact";
const EXACT_FACES: &str = "f_gt_solid_exact_faces";
const PLANAR_FACES: &str = "f_gt_solid_planar_faces";
const DEVIATION: &str = "f_gt_solid_deviation";
const STATE: &str = "f_gt_solid_state";
const NOTE: &str = "f_gt_convert_solid_state";

/// The most faces a budget may ask for.
const MAX_BUDGET: i64 = 1_000_000;

/// The Convert to Solid Definition dialog; also used to redefine one.
#[derive(Default)]
pub struct SolidConversionCommand {
    editing: Option<FeatureId>,
    data: SolidConversion,
    refused: Option<Failure>,
    /// The readings of the conversion the update made of the feature being
    /// redefined, while the values are still its own.
    made: Option<(SolidConversion, Readings)>,
}

#[derive(Clone, Copy, Debug)]
struct Readings {
    exact: usize,
    planar: usize,
    deviation: f64,
    held: bool,
}

impl SolidConversionCommand {
    pub fn edit(id: FeatureId, data: &SolidConversion) -> Self {
        SolidConversionCommand {
            editing: Some(id),
            data: data.clone(),
            ..SolidConversionCommand::default()
        }
    }

    pub fn show_selection(&self, cx: &mut Cx) {
        cx.selection = self.data.source.map(SelItem::Feature).into_iter().collect();
    }
}

impl Command for SolidConversionCommand {
    fn id(&self) -> &'static str {
        "gt_convert_solid"
    }

    fn prompt(&self) -> &'static str {
        "prompt_gt_convert_solid_source"
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Body),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let mut rows = vec![
            Field {
                key: SOURCE,
                value: FieldValue::Slot {
                    filled: self.data.source.map(Pick::Feature),
                    active: true,
                },
            },
            Field {
                key: TOLERANCE,
                value: FieldValue::Length(self.data.tolerance),
            },
            Field {
                key: BUDGET,
                value: FieldValue::Integer {
                    value: i64::from(self.data.face_budget),
                    min: 1,
                    max: MAX_BUDGET,
                },
            },
            Field {
                key: EXACT,
                value: FieldValue::Bool(self.data.exact),
            },
        ];
        match self.made.as_ref().filter(|m| m.0 == self.data) {
            Some((_, r)) => {
                rows.push(Field {
                    key: EXACT_FACES,
                    value: FieldValue::Count(r.exact),
                });
                rows.push(Field {
                    key: PLANAR_FACES,
                    value: FieldValue::Count(r.planar),
                });
                rows.push(Field {
                    key: DEVIATION,
                    value: FieldValue::Reading {
                        value: r.deviation,
                        unit: crate::command::Unit::Length,
                        approx: true,
                    },
                });
                rows.push(Field {
                    key: STATE,
                    value: FieldValue::Info(if r.held {
                        "gt_solid_budget_held"
                    } else {
                        "gt_solid_budget_over"
                    }),
                });
            }
            None => rows.push(Field {
                key: STATE,
                value: FieldValue::Info("gt_solid_on_ok"),
            }),
        }
        rows.extend(feature::note_row(NOTE, self.refused.as_ref()));
        rows
    }

    fn sync(&mut self, cx: &mut Cx) {
        if self.made.is_some() || kangal_kernel::interrupt::stopped() {
            return;
        }
        let Some(id) = self.editing else { return };
        if let Some(FeatureKind::SolidConversion(d)) = cx.doc.feature(id).map(|f| &f.kind) {
            if *d == self.data {
                if let Ok(c) = crate::texture_solid::convert(&cx.doc, &cx.build, d, id) {
                    self.made = Some((
                        d.clone(),
                        Readings {
                            exact: c.report.exact_faces,
                            planar: c.report.planar_faces,
                            deviation: c.report.deviation,
                            held: c.report.budget_held,
                        },
                    ));
                }
            }
        }
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        feature::note_text(key, NOTE, self.refused.as_ref(), lang)
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        self.refused = None;
        match (key, value) {
            (SOURCE, FieldValue::Slot { filled: None, .. }) => self.data.source = None,
            (TOLERANCE, FieldValue::Length(v)) => self.data.tolerance = v,
            (BUDGET, FieldValue::Integer { value, .. }) => {
                self.data.face_budget = value.clamp(1, MAX_BUDGET) as u32
            }
            (EXACT, FieldValue::Bool(b)) => self.data.exact = b,
            _ => {}
        }
    }

    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        let name = match key {
            TOLERANCE => "Tolerance",
            BUDGET => "FaceBudget",
            _ => return None,
        };
        Some(crate::params::ParamRef::feature(
            self.editing?,
            name.to_string(),
        ))
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = None;
        match input_of_item(cx, item).filter(|&f| cx.doc.is_texture(f)) {
            Some(f) => {
                self.data.source = if self.data.source == Some(f) {
                    None
                } else {
                    Some(f)
                };
            }
            None => self.refused = Some("err_gt_convert_solid_source".into()),
        }
        self.show_selection(cx);
        Flow::Continue
    }

    fn holds_pick(&self) -> bool {
        self.data.source.is_some()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.data.source.is_none() {
            return Err("err_gt_convert_solid_no_source");
        }
        if let Some(me) = self.editing {
            if self
                .data
                .source
                .is_some_and(|s| s == me || cx.doc.is_downstream(s, me))
            {
                return Err("err_ref_later");
            }
        }
        // The conversion itself, before the feature is made: a failure keeps
        // the dialog. The update takes this result (`convert` remembers it).
        if let Err(f) = crate::texture_solid::convert(
            &cx.doc,
            &cx.build,
            &self.data,
            self.editing.unwrap_or(FeatureId(0)),
        ) {
            let key = f.key;
            self.refused = Some(f);
            return Err(key);
        }
        cx.doc.checkpoint();
        let kind = FeatureKind::SolidConversion(self.data.clone());
        let id = match self.editing {
            Some(id) => {
                if let Some(f) = cx.doc.feature_mut(id) {
                    f.kind = kind;
                }
                id
            }
            None => {
                let doc = &cx.doc;
                let empty = |b: FeatureId| {
                    doc.members(b)
                        .iter()
                        .all(|&m| !doc.feature(m).is_some_and(|f| f.kind.is_solid_feature()))
                };
                let body = match cx.doc.in_work_body() {
                    Some(b) if empty(b) => b,
                    _ => cx.doc.add_body(),
                };
                let id = cx.doc.add_to(Some(body), "Solid Conversion", kind);
                cx.doc.set_in_work(id);
                id
            }
        };
        cx.select_only(id);
        cx.committed = Some(id);
        Ok(Flow::Finish)
    }

    fn reads_textures(&self) -> bool {
        true
    }
}
