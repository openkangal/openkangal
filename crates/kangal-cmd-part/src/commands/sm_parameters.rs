// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sheet Metal Parameters (Generative Sheetmetal Design): the dialog of the
//! part's one set of sheet metal values (docs/design/sheetmetal-core.md §2).
//! The command opens the part's set when it has one, else OK adds it above
//! the bodies as `Sheet Metal Parameter.1`. Thickness, default bend radius,
//! minimum bend radius, the K factor (the DIN rule, or a typed value) and
//! the bend relief (its type, and its lengths L1 and L2), and the corner relief (its type and size;
//! the size `T + R` unless typed, which is the starting value). From the user's shop come
//! a gauge and the measured bends (`sm_shop_rows`); a formula of the part's own
//! for the K factor stands under More.

use super::sm_shop_rows::ShopRows;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, Request};
use crate::doc::{
    Document, FeatureId, FeatureKind, SheetMetalParameters, SmCornerRelief, SmExtremity, SmKFactor,
};
use crate::i18n::Lang;
use crate::sheet_metal::formula_k;
use std::f64::consts::FRAC_PI_2;

const THICKNESS: &str = "f_sm_thickness";
const RADIUS: &str = "f_sm_bend_radius";
const MIN_RADIUS: &str = "f_sm_min_bend_radius";
const DIN: &str = "f_sm_k_din";
const K: &str = "f_sm_k_factor";
const L1: &str = "f_sm_relief_l1";
const L2: &str = "f_sm_relief_l2";
const EXTREMITY: &str = "f_sm_extremity";
const EXTREMITIES: &[&str] = &["sm_relief_none", "sm_relief_square", "sm_relief_round"];
const CORNER: &str = "f_sm_corner_relief";
const CORNERS: &[&str] = &[
    "sm_corner_none",
    "sm_corner_square",
    "sm_corner_round",
    "sm_corner_tear_drop",
];
const CORNER_DEFAULT: &str = "f_sm_corner_default";
const CORNER_RADIUS: &str = "f_sm_corner_radius";
const FORMULA: &str = "f_sm_k_formula";
const FORMULA_NOTE: &str = "f_sm_k_formula_note";

/// The Sheet Metal Parameters dialog.
pub struct SmParametersCommand {
    /// The part's set, when it has one.
    editing: Option<FeatureId>,
    data: SheetMetalParameters,
    /// The K factor typed last (kept while DIN is on).
    k: f64,
    shop: ShopRows,
}

impl Default for SmParametersCommand {
    fn default() -> Self {
        SmParametersCommand {
            editing: None,
            data: SheetMetalParameters::new(),
            k: 0.5,
            shop: ShopRows::default(),
        }
    }
}

impl SmParametersCommand {
    /// The dialog on the part's set, or on the defaults for a new one. A
    /// deactivated set is the part's set too: the dialog edits it (it stays
    /// deactivated), never adds a second one.
    pub fn new(doc: &Document) -> Self {
        match doc.sheet_parameters_feature() {
            Some((id, p)) => SmParametersCommand {
                editing: Some(id),
                data: p.clone(),
                k: match p.k_factor {
                    SmKFactor::Value(k) => k,
                    SmKFactor::Din => p.k(p.bend_radius),
                },
                shop: ShopRows::default(),
            },
            None => SmParametersCommand::default(),
        }
    }

    /// Why the own formula for the K factor cannot be, if there is one.
    fn formula_fault(&self) -> Option<crate::body::Failure> {
        let p = &self.data;
        let text = p.k_formula.as_deref()?;
        formula_k(text, p.bend_radius, p.thickness, FRAC_PI_2).err()
    }

    /// Why the values cannot be the part's: the i18n key.
    fn check(&self) -> Result<(), &'static str> {
        let p = &self.data;
        if !(p.thickness > kangal_kernel::tol::LINEAR) {
            return Err("err_sm_thickness");
        }
        if !(p.bend_radius > kangal_kernel::tol::LINEAR) {
            return Err("err_sm_bend_radius");
        }
        if p.min_bend_radius < 0.0 || p.bend_radius < p.min_bend_radius - kangal_kernel::tol::LINEAR
        {
            return Err("err_sm_radius_below_min");
        }
        if let SmKFactor::Value(k) = p.k_factor {
            if !(0.0..=crate::workshop::FACTOR_MOST).contains(&k) {
                return Err("err_sm_k_factor");
            }
        }
        if let Some(why) = self.formula_fault() {
            return Err(why.key);
        }
        if p.relief_l1 < 0.0 || p.relief_l2 < 0.0 {
            return Err("err_sm_relief");
        }
        if p.corner_relief != SmCornerRelief::None
            && !(p.corner_size() > kangal_kernel::tol::LINEAR)
        {
            return Err("err_sm_corner_radius");
        }
        Ok(())
    }
}

impl Command for SmParametersCommand {
    fn id(&self) -> &'static str {
        "sm_parameters"
    }

    fn prompt(&self) -> &'static str {
        "prompt_sm_parameters"
    }

    fn editing(&self) -> Option<FeatureId> {
        self.editing
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let p = &self.data;
        let din = p.k_factor == SmKFactor::Din;
        let mut rows: Vec<Field> = self.shop.gauge_row(p).into_iter().collect();
        rows.extend([
            Field {
                key: THICKNESS,
                value: FieldValue::Length(p.thickness),
            },
            Field {
                key: RADIUS,
                value: FieldValue::Length(p.bend_radius),
            },
            Field {
                key: MIN_RADIUS,
                value: FieldValue::Length(p.min_bend_radius),
            },
            Field {
                key: DIN,
                value: FieldValue::Bool(din),
            },
            Field {
                key: K,
                // With DIN, the value the rule gives for the bend radius.
                value: FieldValue::Number(if din { p.k(p.bend_radius) } else { self.k }),
            },
        ]);
        rows.extend(self.shop.rows(p));
        rows.extend([
            Field {
                key: EXTREMITY,
                value: FieldValue::Choice {
                    options: EXTREMITIES,
                    selected: match p.extremity {
                        SmExtremity::Minimum => 0,
                        SmExtremity::Square => 1,
                        SmExtremity::Round => 2,
                    },
                },
            },
            Field {
                key: L1,
                value: FieldValue::Length(p.relief_l1),
            },
            Field {
                key: L2,
                value: FieldValue::Length(p.relief_l2),
            },
            Field {
                key: CORNER,
                value: FieldValue::Choice {
                    options: CORNERS,
                    selected: match p.corner_relief {
                        SmCornerRelief::None => 0,
                        SmCornerRelief::Square => 1,
                        SmCornerRelief::Round => 2,
                        SmCornerRelief::TearDrop => 3,
                    },
                },
            },
            Field {
                key: CORNER_DEFAULT,
                value: FieldValue::Bool(p.corner_radius.is_none()),
            },
            Field {
                key: CORNER_RADIUS,
                // The default follows the thickness and the radius.
                value: FieldValue::Length(p.corner_size()),
            },
            more_heading(),
        ]);
        rows.extend(self.shop.more_rows(p));
        rows.push(Field {
            key: FORMULA,
            value: FieldValue::Edit,
        });
        if self.formula_fault().is_some() {
            rows.push(Field {
                key: FORMULA_NOTE,
                value: FieldValue::Text,
            });
        }
        rows
    }

    fn refined(&self) -> bool {
        self.data.k_formula.is_some()
    }

    fn sync(&mut self, cx: &mut Cx) {
        self.shop.sync(cx, &self.data);
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        match key {
            FORMULA => self.data.k_formula.clone().unwrap_or_default(),
            FORMULA_NOTE => {
                let fault = self.formula_fault();
                fault.map_or_else(String::new, |why| why.text(lang))
            }
            _ => self.shop.text(&self.data, key, lang).unwrap_or_default(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == FORMULA {
            let text = text.trim();
            self.data.k_formula = (!text.is_empty()).then(|| text.to_owned());
        }
        Ok(())
    }

    fn press(&mut self, _cx: &mut Cx, key: &str) -> Result<Flow, &'static str> {
        self.shop.press(&mut self.data, key);
        Ok(Flow::Continue)
    }

    fn field_enabled(&self, key: &str) -> bool {
        let p = &self.data;
        let corner = p.corner_relief != SmCornerRelief::None;
        match key {
            K => p.k_factor != SmKFactor::Din,
            CORNER_DEFAULT => corner,
            CORNER_RADIUS => corner && p.corner_radius.is_some(),
            _ => true,
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        let p = &mut self.data;
        self.shop.set(p, key, &value);
        match (key, value) {
            (THICKNESS, FieldValue::Length(v)) => p.thickness = v,
            (RADIUS, FieldValue::Length(v)) => p.bend_radius = v,
            (MIN_RADIUS, FieldValue::Length(v)) => p.min_bend_radius = v,
            (DIN, FieldValue::Bool(true)) => p.k_factor = SmKFactor::Din,
            (DIN, FieldValue::Bool(false)) => p.k_factor = SmKFactor::Value(self.k),
            (K, FieldValue::Number(v)) if p.k_factor != SmKFactor::Din => {
                self.k = v;
                p.k_factor = SmKFactor::Value(v);
            }
            (EXTREMITY, FieldValue::Choice { selected, .. }) => {
                p.extremity = match selected {
                    1 => SmExtremity::Square,
                    2 => SmExtremity::Round,
                    _ => SmExtremity::Minimum,
                }
            }
            (L1, FieldValue::Length(v)) => p.relief_l1 = v,
            (L2, FieldValue::Length(v)) => p.relief_l2 = v,
            (CORNER, FieldValue::Choice { selected, .. }) => {
                p.corner_relief = match selected {
                    1 => SmCornerRelief::Square,
                    2 => SmCornerRelief::Round,
                    3 => SmCornerRelief::TearDrop,
                    _ => SmCornerRelief::None,
                }
            }
            (CORNER_DEFAULT, FieldValue::Bool(b)) => {
                p.corner_radius = if b { None } else { Some(p.corner_size()) }
            }
            (CORNER_RADIUS, FieldValue::Length(v)) if p.corner_radius.is_some() => {
                p.corner_radius = Some(v)
            }
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.check()?;
        let kind = FeatureKind::SheetMetalParameters(self.data.clone());
        match self.editing {
            Some(id) => {
                if cx.doc.feature(id).is_some_and(|f| f.kind == kind) {
                    return Ok(Flow::Finish);
                }
                cx.doc.checkpoint();
                if let Some(f) = cx.doc.feature_mut(id) {
                    f.kind = kind;
                }
                cx.select_only(id);
            }
            None => {
                cx.doc.checkpoint();
                let id = cx.doc.add_sheet_parameters(self.data.clone())?;
                cx.select_only(id);
                cx.committed = Some(id);
            }
        }
        Ok(Flow::Finish)
    }
}
