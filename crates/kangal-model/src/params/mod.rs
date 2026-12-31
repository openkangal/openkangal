// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parameters and formulas (docs/design/parameters.md): user parameters,
//! feature parameters by path, relations (formulas) that drive them, and
//! how the values reach the features.
//!
//! The model: a feature keeps its own numbers (a pad its
//! length, in mm); every such number is a *feature parameter* reachable by
//! a stable path (`fields.rs`). A *user parameter* is a named value of the
//! document. A *relation* drives one parameter with a formula over others.
//! Formulas store ids, never names, so renaming a feature or a parameter
//! keeps them valid; they are shown with names.
//!
//! The update: [`Document::apply_relations`] evaluates the relations in
//! dependency order and writes their values into what they drive. The
//! update engine then sees changed definitions only where a formula's value
//! changed, so only the features that read a changed parameter run again
//! (features.md §14). A broken formula is an error of the feature it
//! drives ([`Document::formula_failures`]), never a panic.

pub mod carry;
pub mod condition;
pub mod costing;
mod dependence;
mod evaluate;
pub mod expr;
pub mod fields;
mod graph;
mod held;
pub mod judged;
mod knowledge;
mod lex;
pub mod limits;
mod logic;
mod numbers;
mod order;
pub mod own;
pub mod readers;
pub mod rule;
pub mod switch;
pub mod table;
pub mod table_rows;
mod unit_lit;
pub mod value;

pub use dependence::Change;
pub use evaluate::Evaluated;
pub use graph::ValueGraph;
pub use knowledge::Driver;
pub use rule::{Check, CheckKind, Rule};
pub use table::{DesignTable, TableError, TableLink};

use crate::doc::{Document, FeatureId, FeatureKind};
use crate::i18n::{tr, Lang};
use crate::standard_part;
use expr::{BareUnits, Expr, FormulaError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The name of the node that holds a product's constraints, the first
/// part of a constraint value's path (`Constraints\Offset.1\Offset`).
pub const CONSTRAINTS: &str = "Constraints";

/// The id of a user parameter or of a relation: never reused in a
/// document.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub struct ParamId(pub u64);

/// What a parameter holds (the parameter types).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum ParamKind {
    /// mm.
    #[default]
    Length,
    /// Radians (shown in the display unit).
    Angle,
    /// A number without a unit.
    Real,
    /// A whole number.
    Integer,
    /// Yes or no.
    Truth,
    Text,
    /// One word out of a list.
    Choice,
    /// mm².
    Area,
    /// mm³.
    Volume,
    /// kg.
    Mass,
    /// N.
    Force,
}

impl ParamKind {
    pub const ALL: [ParamKind; 11] = [
        ParamKind::Length,
        ParamKind::Angle,
        ParamKind::Real,
        ParamKind::Integer,
        ParamKind::Truth,
        ParamKind::Text,
        ParamKind::Choice,
        ParamKind::Area,
        ParamKind::Volume,
        ParamKind::Mass,
        ParamKind::Force,
    ];

    /// Does it hold a number (not yes or no, no text)?
    pub fn is_number(self) -> bool {
        !matches!(self, ParamKind::Truth | ParamKind::Text | ParamKind::Choice)
    }

    /// Does it hold words (a text or a choice)?
    pub fn is_words(self) -> bool {
        matches!(self, ParamKind::Text | ParamKind::Choice)
    }

    /// What its values are in a formula.
    pub(crate) fn sort(self) -> value::Sort {
        match self {
            ParamKind::Truth => value::Sort::Truth,
            ParamKind::Text => value::Sort::Text,
            ParamKind::Choice => value::Sort::Choice,
            kind => value::Sort::Number(expr::Dim::of(kind)),
        }
    }

    /// The factor from the unit it is held in to that of the formula language.
    pub(crate) fn coherent(self) -> f64 {
        self.quantity().dim().1
    }

    /// The base of default names: `Length.1`, `Angle.1`, ...
    pub fn base(self) -> &'static str {
        match self {
            ParamKind::Length => "Length",
            ParamKind::Angle => "Angle",
            ParamKind::Real => "Real",
            ParamKind::Integer => "Integer",
            ParamKind::Truth => "Truth",
            ParamKind::Text => "Text",
            ParamKind::Choice => "Choice",
            ParamKind::Area => "Area",
            ParamKind::Volume => "Volume",
            ParamKind::Mass => "Mass",
            ParamKind::Force => "Force",
        }
    }

    /// The i18n key of the kind's name.
    pub fn key(self) -> &'static str {
        match self {
            ParamKind::Length => "pk_length",
            ParamKind::Angle => "pk_angle",
            ParamKind::Real => "pk_real",
            ParamKind::Integer => "pk_integer",
            ParamKind::Truth => "pk_truth",
            ParamKind::Text => "pk_text",
            ParamKind::Choice => "pk_choice",
            ParamKind::Area => "pk_area",
            ParamKind::Volume => "pk_volume",
            ParamKind::Mass => "pk_mass",
            ParamKind::Force => "pk_force",
        }
    }

    /// The kind by its base name (`Length`), any case.
    pub fn from_name(name: &str) -> Option<ParamKind> {
        Self::ALL
            .into_iter()
            .find(|k| k.base().eq_ignore_ascii_case(name.trim()))
    }

    /// The quantity its values are shown as.
    pub fn quantity(self) -> crate::units::Quantity {
        match self {
            ParamKind::Length => crate::units::Quantity::Length,
            ParamKind::Angle => crate::units::Quantity::Angle,
            ParamKind::Area => crate::units::Quantity::Area,
            ParamKind::Volume => crate::units::Quantity::Volume,
            ParamKind::Mass => crate::units::Quantity::Mass,
            ParamKind::Force => crate::units::Quantity::Force,
            ParamKind::Real
            | ParamKind::Integer
            | ParamKind::Truth
            | ParamKind::Text
            | ParamKind::Choice => crate::units::Quantity::Real,
        }
    }

    /// The quantity a plain number row needs to be told: `None` for lengths
    /// and angles, which have rows of their own, and for numbers without unit.
    pub fn told_quantity(self) -> Option<crate::units::Quantity> {
        match self {
            ParamKind::Area | ParamKind::Volume | ParamKind::Mass | ParamKind::Force => {
                Some(self.quantity())
            }
            _ => None,
        }
    }

    /// The dialog row that edits a value of this kind.
    pub fn row(self, v: f64) -> crate::command::FieldValue {
        use crate::command::FieldValue;
        match self {
            ParamKind::Length => FieldValue::Length(v),
            ParamKind::Angle => FieldValue::Angle(v),
            ParamKind::Integer => FieldValue::Integer {
                value: v.round() as i64,
                min: i64::from(i32::MIN),
                max: i64::from(i32::MAX),
            },
            ParamKind::Truth => FieldValue::Bool(v != 0.0),
            ParamKind::Text | ParamKind::Choice => FieldValue::Edit,
            _ => FieldValue::Number(v),
        }
    }

    /// The kind of value a dialog row holds (`None` for rows that are not
    /// numbers).
    pub fn of_field(value: &crate::command::FieldValue) -> Option<ParamKind> {
        use crate::command::FieldValue;
        match value {
            FieldValue::Length(_) => Some(ParamKind::Length),
            FieldValue::Angle(_) => Some(ParamKind::Angle),
            FieldValue::Number(_) => Some(ParamKind::Real),
            FieldValue::Integer { .. } => Some(ParamKind::Integer),
            _ => None,
        }
    }

    /// The dialog row value `v` of a row shaped like `like`.
    pub fn field_value(
        v: f64,
        like: &crate::command::FieldValue,
    ) -> Option<crate::command::FieldValue> {
        use crate::command::FieldValue;
        Some(match *like {
            FieldValue::Length(_) => FieldValue::Length(v),
            FieldValue::Angle(_) => FieldValue::Angle(v),
            FieldValue::Number(_) => FieldValue::Number(v),
            FieldValue::Integer { min, max, .. } => FieldValue::Integer {
                value: (v.round() as i64).clamp(min, max),
                min,
                max,
            },
            _ => return None,
        })
    }
}

/// A parameter: a user parameter, or a number of a feature by its path.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ParamRef {
    User(ParamId),
    /// A feature's number (`FirstLimit\Length`) or a sketch's dimension
    /// (`Dimension.3`), see `fields.rs`.
    Feature {
        feature: FeatureId,
        path: String,
    },
}

impl ParamRef {
    pub fn feature(feature: FeatureId, path: impl Into<String>) -> ParamRef {
        ParamRef::Feature {
            feature,
            path: path.into(),
        }
    }

    /// The feature whose number it is.
    pub fn feature_id(&self) -> Option<FeatureId> {
        match self {
            ParamRef::Feature { feature, .. } => Some(*feature),
            ParamRef::User(_) => None,
        }
    }
}

/// A user parameter (the Parameters node).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct UserParam {
    pub id: ParamId,
    pub name: String,
    pub kind: ParamKind,
    /// In the unit of its kind; the formula's value when a relation drives
    /// it. 1 for yes and 0 for no; 0 for a text or a choice.
    pub value: f64,
    /// What a text or a choice holds.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// The words a choice is out of.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub options: Vec<String>,
    /// Important: it stands on top of the lists.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// The folder it stands in, by name; empty: none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub folder: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub comment: String,
    /// The values it may have.
    #[serde(default, skip_serializing_if = "limits::ParamLimits::is_empty")]
    pub limits: limits::ParamLimits,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// A relation (a formula): drives `target` with `formula`.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Relation {
    pub id: ParamId,
    /// `Formula.1`, ...
    pub name: String,
    pub target: ParamRef,
    /// The formula in its stored form: references by id (`{u:3} * 2`).
    pub formula: String,
    /// A deactivated relation is kept but does not drive its target.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub deactivated: bool,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// The parameter table of a document.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Parameters {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub user: Vec<UserParam>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relations: Vec<Relation>,
    /// Design tables (docs/design/design-table.md).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<DesignTable>,
    /// Rules.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rules: Vec<Rule>,
    /// Checks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Check>,
    /// What its bodies cost (docs/design/cost.md).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub costs: Vec<costing::Costing>,
    /// The id the next parameter or relation gets.
    #[serde(default = "first_id")]
    pub next_id: u64,
    /// Per base name (`Length`, `Formula`), how many were made.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub counters: BTreeMap<String, u32>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn first_id() -> u64 {
    1
}

impl Parameters {
    pub fn new() -> Parameters {
        Parameters {
            next_id: 1,
            ..Default::default()
        }
    }

    /// Nothing to write: no parameter was ever made.
    pub fn is_empty(&self) -> bool {
        self.user.is_empty()
            && self.relations.is_empty()
            && self.tables.is_empty()
            && self.rules.is_empty()
            && self.checks.is_empty()
            && self.costs.is_empty()
            && self.next_id <= 1
            && self.counters.is_empty()
            && self.extra.is_empty()
    }

    pub fn user(&self, id: ParamId) -> Option<&UserParam> {
        self.user.iter().find(|p| p.id == id)
    }

    pub fn relation(&self, id: ParamId) -> Option<&Relation> {
        self.relations.iter().find(|r| r.id == id)
    }

    /// The relation that drives `target`, if one does.
    pub fn relation_of(&self, target: &ParamRef) -> Option<&Relation> {
        self.relations.iter().find(|r| &r.target == target)
    }

    fn take_id(&mut self) -> ParamId {
        let id = ParamId(self.next_id.max(1));
        self.next_id = id.0 + 1;
        id
    }

    fn next_name(&mut self, base: &str) -> String {
        loop {
            let n = self.counters.entry(base.into()).or_insert(0);
            *n += 1;
            let name = format!("{base}.{n}");
            if !self.has_name(&name, None) {
                return name;
            }
        }
    }

    /// Every id given to a parameter, relation, table, rule, check or
    /// costing.
    fn ids(&self) -> impl Iterator<Item = (ParamId, &str)> {
        let user = self.user.iter().map(|p| (p.id, p.name.as_str()));
        let relations = self.relations.iter().map(|r| (r.id, r.name.as_str()));
        let tables = self.tables.iter().map(|t| (t.id, t.name.as_str()));
        let rules = self.rules.iter().map(|r| (r.id, r.name.as_str()));
        let checks = self.checks.iter().map(|c| (c.id, c.name.as_str()));
        user.chain(relations)
            .chain(tables)
            .chain(rules)
            .chain(checks)
            .chain(self.costs.iter().map(|c| (c.id, c.name.as_str())))
    }

    /// Does anything but `except` carry this name?
    fn has_name(&self, name: &str, except: Option<ParamId>) -> bool {
        self.ids().any(|(id, n)| n == name && Some(id) != except)
    }

    /// Relations that read `r`.
    pub fn readers_of(&self, r: &ParamRef) -> Vec<ParamId> {
        self.relations
            .iter()
            .filter(|rel| stored_refs(&rel.formula).contains(r))
            .map(|rel| rel.id)
            .collect()
    }

    /// Drops the relations that drive a number of `feature` (a deleted
    /// feature). What reads one of them: [`readers`].
    pub(crate) fn forget_feature(&mut self, feature: FeatureId) {
        for t in &mut self.tables {
            t.links.retain(|l| l.target.feature_id() != Some(feature));
        }
        self.relations
            .retain(|rel| rel.target.feature_id() != Some(feature));
    }
}

impl Relation {
    /// The parameters its formula reads (none when it cannot be read).
    pub fn reads(&self) -> Vec<ParamRef> {
        stored_refs(&self.formula)
    }
}

/// A word of the language, which no new parameter may carry.
fn condition_word(name: &str) -> bool {
    [
        "and", "or", "not", "if", "else", "yes", "no", "true", "false",
    ]
    .iter()
    .any(|w| name.eq_ignore_ascii_case(w))
}

/// The references of a stored formula (none when it cannot be read).
fn stored_refs(formula: &str) -> Vec<ParamRef> {
    expr::parse(formula, &|_| None)
        .map(|e| e.refs())
        .unwrap_or_default()
}

/// Why a parameter operation was refused.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamError {
    Formula(FormulaError),
    /// No parameter has this name or path.
    Unknown(String),
    /// The parameter is driven by a formula: remove it first.
    Driven(String),
    /// A name that cannot be given (empty, reserved, with `\` or quotes).
    BadName(String),
    /// Another parameter has this name.
    NameTaken(String),
    /// Only user parameters can be renamed or deleted this way.
    NotUser(String),
    /// The value is not a finite number.
    BadValue,
    /// A typed value below 0 for a parameter that cannot be negative.
    Negative(f64, ParamKind),
    /// A parameter nothing but its feature sets (an Artisan output).
    ReadOnly(String),
    /// The parameter is set by a design table or a rule (the parameter,
    /// the driver's name).
    DrivenBy(String, String),
    /// Another refusal of a design table, rule or check: an i18n key and
    /// what fills its `{}`.
    Refused(&'static str, String),
    /// Formulas, rules or checks read the parameter that is to be deleted
    /// (the parameter, the readers).
    Used(String, Vec<String>),
}

impl From<FormulaError> for ParamError {
    fn from(e: FormulaError) -> Self {
        ParamError::Formula(e)
    }
}

impl ParamError {
    pub fn text(&self, lang: Lang) -> String {
        let t = |key: &str, arg: &str| tr(lang, key).replacen("{}", arg, 1);
        match self {
            ParamError::Formula(e) => e.text(lang),
            ParamError::Unknown(n) => t("fx_err_name", n),
            ParamError::Driven(n) => t("fx_err_driven", n),
            ParamError::ReadOnly(n) => t("fx_err_read_only", n),
            ParamError::DrivenBy(n, by) => t("fx_err_driven_by", n).replacen("{}", by, 1),
            ParamError::Refused(key, arg) => t(key, arg),
            ParamError::Used(n, by) => t("fx_err_used", n).replacen("{}", &by.join("; "), 1),
            ParamError::BadName(n) => t("fx_err_bad_name", n),
            ParamError::NameTaken(n) => t("fx_err_name_taken", n),
            ParamError::NotUser(n) => t("fx_err_not_user", n),
            ParamError::BadValue => tr(lang, "fx_err_value").to_owned(),
            ParamError::Negative(v, kind) => t(
                "fx_err_negative_value",
                &expr::negative_text(lang, *v, *kind),
            ),
        }
    }
}

/// One parameter as the Formula dialog, the tree and MCP list it.
#[derive(Clone, Debug, PartialEq)]
pub struct ParamRow {
    pub target: ParamRef,
    /// The name or path as shown (`Length.1`, `Pad.1\FirstLimit\Length`).
    pub name: String,
    pub kind: ParamKind,
    pub value: f64,
    /// What a text or a choice holds.
    pub text: String,
    /// The relation that drives it and its formula as shown.
    pub relation: Option<(ParamId, String)>,
    /// A user parameter (else a feature's).
    pub user: bool,
    /// False: a cost that lacks a price; `value` is only what is known of it.
    pub known: bool,
}

impl Document {
    /// A value typed into a field of `kind` (the Sketcher value bar): a number
    /// with or without a unit, arithmetic, and parameter names (`W / 4`,
    /// `PartBody\Pad.1\FirstLimit\Length + 2`), each name read at its value
    /// now. Nothing is kept: the value is used once, as a typed number would
    /// be. Bare numbers are in `bare` units.
    pub fn typed_value(
        &self,
        kind: ParamKind,
        text: &str,
        bare: BareUnits,
    ) -> Result<f64, FormulaError> {
        let e = self.parse_formula(text)?;
        let value =
            |r: &ParamRef| -> Result<(f64, ParamKind), FormulaError> { self.known_value(r) };
        let q = expr::eval(&e, &value, bare)?;
        expr::assign(q, kind, bare)
    }

    /// Is `r` a parameter no value or formula can set: an output of an
    /// Artisan graph (what the graph gives) or the reading of a measure?
    pub fn read_only_param(&self, r: &ParamRef) -> bool {
        match r {
            ParamRef::Feature { feature, .. } => {
                self.feature(*feature).is_some_and(|f| match f.kind {
                    FeatureKind::Measure(_) => true,
                    _ => fields::read_only(&f.kind) && !self.is_switch(r),
                })
            }
            ParamRef::User(_) => false,
        }
    }

    /// A parameter's value (mm, radians) and kind, as stored now.
    pub fn param_value(&self, r: &ParamRef) -> Option<(f64, ParamKind)> {
        match r {
            ParamRef::User(id) => self.state.parameters.user(*id).map(|p| (p.value, p.kind)),
            ParamRef::Feature { feature, path } => {
                if let Some(k) = self.asm_constraint(*feature) {
                    return k.param().filter(|p| p.0 == path).map(|p| (p.2, p.1));
                }
                if let Some(row) = self.asm_row(*feature) {
                    let p = row.params().into_iter().find(|p| p.0 == path);
                    return p.map(|p| (p.2, p.1));
                }
                let f = self.feature(*feature)?;
                if let Some((kind, v)) = fields::get(&f.kind, path) {
                    return Some((v, kind));
                }
                match self.switch_value(f, path) {
                    Some(v) => Some((v, ParamKind::Truth)),
                    None => self.reading_value(r, &f.kind, path),
                }
            }
        }
    }

    /// The assembly constraint a parameter's feature id stands for
    /// (`product::constraint_item`), in a product document.
    pub fn asm_constraint(&self, f: FeatureId) -> Option<&crate::product::Constraint> {
        let id = crate::product::constraint_of(f)?;
        self.product()?.constraint(id)
    }

    /// The row of a product (asm_follow/) a parameter's feature id stands for.
    pub fn asm_row(&self, f: FeatureId) -> Option<&crate::asm_follow::Row> {
        let id = crate::product::constraint_of(f)?;
        self.product()?.row(id)
    }

    /// Writes `v` into the parameter `path` of the assembly constraint or the
    /// row `f` stands for; false when there is none.
    fn set_asm_constraint(&mut self, f: FeatureId, path: &str, v: f64) -> bool {
        let Some(id) = crate::product::constraint_of(f) else {
            return false;
        };
        let Some(p) = self.product_mut() else {
            return false;
        };
        match p.constraint_mut(id) {
            Some(k) => k.set_param(path, v),
            None => p.row_mut(id).is_some_and(|r| r.set_param(path, v)),
        }
    }

    /// The name of a parameter as shown and as typed: a user parameter's
    /// name, a feature's path (`Pad.1\FirstLimit\Length`), in backquotes
    /// when it cannot be written as it is; `#id` for one that is gone.
    pub fn param_name(&self, r: &ParamRef) -> String {
        let quote = |s: String| {
            if expr::is_plain_name(&s) {
                s
            } else {
                format!("`{s}`")
            }
        };
        quote(self.param_label(r))
    }

    /// [`Self::param_name`] without backquotes.
    pub fn param_label(&self, r: &ParamRef) -> String {
        match r {
            ParamRef::User(id) => match self.state.parameters.user(*id) {
                Some(p) => p.name.clone(),
                None => format!("#{}", id.0),
            },
            ParamRef::Feature { feature, path } => match self.feature(*feature) {
                Some(f) => {
                    let shown =
                        fields::shown_of_path(&f.kind, path).unwrap_or_else(|| path.clone());
                    format!("{}\\{shown}", f.name)
                }
                None => match self.asm_constraint(*feature) {
                    Some(k) => format!("{CONSTRAINTS}\\{}\\{path}", k.name),
                    None => match self.asm_row(*feature) {
                        Some(r) => format!("{}\\{path}", r.name),
                        None => format!("#{}\\{path}", feature.0),
                    },
                },
            },
        }
    }

    /// The parameter a name or path stands for: a user parameter's name
    /// (exact, else any case when one matches), or `Feature\path` with the
    /// feature's tree name, optionally after its body's name
    /// (`PartBody\Pad.1\FirstLimit\Length`).
    pub fn resolve_param(&self, name: &str) -> Option<ParamRef> {
        let name = name.trim();
        let user = &self.state.parameters.user;
        if let Some(p) = user.iter().find(|p| p.name == name) {
            return Some(ParamRef::User(p.id));
        }
        let loose: Vec<&UserParam> = user
            .iter()
            .filter(|p| p.name.eq_ignore_ascii_case(name))
            .collect();
        if let [p] = loose.as_slice() {
            return Some(ParamRef::User(p.id));
        }
        self.resolve_path(name)
    }

    fn resolve_path(&self, text: &str) -> Option<ParamRef> {
        // A constraint's value in a product (`Constraints\Offset.1\Offset`,
        // the node's name optional).
        if let Some(p) = self.product() {
            let rest = text
                .strip_prefix(CONSTRAINTS)
                .and_then(|t| t.strip_prefix('\\'));
            let rest = rest.unwrap_or(text);
            if let Some((name, path)) = rest.rsplit_once('\\') {
                if let Some(k) = p.constraints.iter().find(|k| k.name == name) {
                    if let Some((own, ..)) = k.param().filter(|q| q.0.eq_ignore_ascii_case(path)) {
                        return Some(ParamRef::feature(
                            crate::product::constraint_item(k.id),
                            own,
                        ));
                    }
                }
                if let Some(f) = p.features.iter().find(|f| f.name() == name) {
                    let params = p.row(f.id()).map(|r| r.params()).unwrap_or_default();
                    let same = |q: &&(&'static str, ParamKind, f64)| q.0.eq_ignore_ascii_case(path);
                    if let Some((own, ..)) = params.iter().find(same) {
                        let item = crate::product::constraint_item(f.id());
                        return Some(ParamRef::feature(item, *own));
                    }
                }
            }
        }
        for (i, _) in text.match_indices('\\') {
            let (head, rest) = (&text[..i], &text[i + 1..]);
            let Some(f) = self.state.features.iter().find(|f| f.name == head) else {
                continue;
            };
            if let Some(path) = fields::path_of_shown(&f.kind, rest) {
                return Some(ParamRef::feature(f.id, path));
            }
            if let (FeatureKind::Measure(_), Some(path)) =
                (&f.kind, crate::measure::readings::path_of(rest))
            {
                let r = ParamRef::feature(f.id, path);
                return self.param_value(&r).is_some().then_some(r);
            }
            if rest.eq_ignore_ascii_case(switch::ACTIVE) {
                if let Some(r) = self.switch_of(f.id) {
                    return Some(r);
                }
            }
            if f.kind.is_container() {
                if let Some(r) = self.resolve_path(rest) {
                    return Some(r);
                }
            }
        }
        None
    }

    /// Parses a formula as the user types it (names, not ids).
    pub fn parse_formula(&self, text: &str) -> Result<Expr, FormulaError> {
        expr::parse(text, &|name| self.resolve_param(name))
    }

    /// A stored formula as shown, with names.
    pub fn formula_text(&self, stored: &str) -> String {
        match expr::parse(stored, &|_| None) {
            Ok(e) => e.print(&|r| self.param_name(r)),
            Err(_) => stored.to_owned(),
        }
    }

    /// The formula of the relation driving `target`, as shown.
    pub fn formula_of(&self, target: &ParamRef) -> Option<String> {
        self.state
            .parameters
            .relation_of(target)
            .map(|r| self.formula_text(&r.formula))
    }

    /// The relation that drives `target` and its formula as shown, else the
    /// table or rule by its name.
    fn relation_shown(&self, target: &ParamRef) -> Option<(ParamId, String)> {
        match self.state.parameters.relation_of(target) {
            Some(r) => Some((r.id, self.formula_text(&r.formula))),
            None => self.table_or_rule_of(target).map(|d| (d.id, d.name)),
        }
    }

    /// Every parameter: the user parameters ([`Parameters::in_order`]), then each feature's numbers and
    /// what a kept measure reads, in tree order. `Active` of a feature is
    /// among them when something sets it; all of them:
    /// [`Document::switch_rows`].
    pub fn param_rows(&self) -> Vec<ParamRow> {
        let table = &self.state.parameters;
        let relation = |target: &ParamRef| self.relation_shown(target);
        let mut rows: Vec<ParamRow> = table
            .in_order()
            .into_iter()
            .map(|p| {
                let target = ParamRef::User(p.id);
                ParamRow {
                    name: self.param_label(&target),
                    kind: p.kind,
                    value: p.value,
                    text: p.text.clone(),
                    relation: relation(&target),
                    user: true,
                    known: self.not_known(&target).is_none(),
                    target,
                }
            })
            .collect();
        if let Some(p) = self.product() {
            let of_rows = p.features.iter().filter_map(|f| p.row(f.id()));
            let of_rows = of_rows.flat_map(|r| r.params().into_iter().map(|q| (r.id, q)));
            let of_constraints = (p.constraints.iter()).filter_map(|k| Some((k.id, k.param()?)));
            for (id, (path, kind, value)) in of_constraints.chain(of_rows) {
                let target = ParamRef::feature(crate::product::constraint_item(id), path);
                rows.push(ParamRow {
                    name: self.param_label(&target),
                    kind,
                    value,
                    text: String::new(),
                    relation: relation(&target),
                    user: false,
                    known: true,
                    target,
                });
            }
        }
        for f in &self.state.features {
            for p in fields::params(&f.kind) {
                let target = ParamRef::feature(f.id, p.path.clone());
                rows.push(ParamRow {
                    name: format!("{}\\{}", f.name, p.shown),
                    kind: p.kind,
                    value: p.value,
                    text: String::new(),
                    relation: relation(&target),
                    user: false,
                    known: true,
                    target,
                });
            }
            if matches!(f.kind, FeatureKind::Measure(_)) {
                rows.extend(self.reading_rows(f.id));
            }
            rows.extend(self.switch_row(f.id).filter(|r| r.relation.is_some()));
        }
        rows
    }

    /// Evaluates the document's relations and writes their values into the
    /// parameters they drive; a sketch whose dimension changed is solved
    /// again. Returns the relations that failed. Writes nothing that is
    /// already so, so an unchanged document stays unchanged.
    pub fn apply_relations(&mut self) -> Vec<(ParamId, FormulaError)> {
        if !self.has_drivers() {
            self.refresh_laws();
            return Vec::new();
        }
        let results = self.evaluate_relations(&self.state.parameters.relations);
        let mut failures = Vec::new();
        let mut sketches: Vec<FeatureId> = Vec::new();
        for e in results {
            let v = match e.result {
                Ok(v) => v,
                Err(err) => {
                    failures.push((e.id, err));
                    continue;
                }
            };
            if self.param_held(&e.target).is_some_and(|h| h.0 == v) {
                continue;
            }
            match &e.target {
                ParamRef::User(id) => {
                    if let Some(p) = self.state.parameters.user.iter_mut().find(|p| p.id == *id) {
                        p.value = v.number();
                        v.words().clone_into(&mut p.text);
                    }
                }
                ParamRef::Feature { feature, path } => {
                    let v = v.number();
                    if self.set_asm_constraint(*feature, path, v) {
                        continue;
                    }
                    if self.write_field(*feature, path, v) && !sketches.contains(feature) {
                        sketches.push(*feature);
                    }
                }
            }
        }
        for id in sketches {
            let driven = self.driven_sketch_points(id);
            if let Some(s) = self.sketch_mut(id) {
                crate::constrain::solve(s, &driven);
            }
        }
        self.refresh_laws();
        failures
    }

    /// A formula takes over a sketch point's coordinate: the dimension
    /// that held it to the axis would contradict the next value.
    fn release_point_coordinate(&mut self, target: &ParamRef) {
        use crate::sketch::{ConstraintKind, Geom};
        let ParamRef::Feature { feature, path } = target else {
            return;
        };
        let Some((element, v)) = fields::point_of(path) else {
            return;
        };
        let at = crate::sketch::Ref::start(element);
        let axis = if v { Geom::HAxis } else { Geom::VAxis };
        if let Some(s) = self.sketch_mut(*feature) {
            s.constraints.retain(|c| {
                !matches!(&c.kind, ConstraintKind::Distance { a, b, .. }
                    if *a == at && b.geom == axis)
            });
        }
    }

    /// The points of sketch `id` whose coordinates a formula drives, held
    /// where they are while the sketch is solved again.
    fn driven_sketch_points(&self, id: FeatureId) -> Vec<crate::constrain::Drag> {
        let Some(s) = self.sketch(id) else {
            return Vec::new();
        };
        let mut out: Vec<crate::constrain::Drag> = Vec::new();
        for r in &self.state.parameters.relations {
            let ParamRef::Feature { feature, path } = &r.target else {
                continue;
            };
            let Some((element, _)) = fields::point_of(path).filter(|_| *feature == id) else {
                continue;
            };
            let at = crate::sketch::Ref::start(element);
            if let Some(to) = s.point(&at) {
                if !r.deactivated && !out.iter().any(|d| d.point == at) {
                    out.push(crate::constrain::Drag { point: at, to });
                }
            }
        }
        out
    }

    /// The relations that drive a number of one of `features` (what Copy
    /// carries with them, features.md §15).
    pub fn relations_on(&self, features: &[FeatureId]) -> Vec<Relation> {
        self.state
            .parameters
            .relations
            .iter()
            .filter(|r| r.target.feature_id().is_some_and(|f| features.contains(&f)))
            .cloned()
            .collect()
    }

    /// Paste in the same document (features.md §15): copies of
    /// `relations` driving the pasted copies, as new relations
    /// (`Formula.N`). References are remapped by `copy_of` (a copied
    /// feature's number becomes its copy's), the others kept (user
    /// parameters, features that were not copied). A relation whose target
    /// was not copied, or whose target already has one, is left out.
    pub(crate) fn paste_relations(
        &mut self,
        relations: &[Relation],
        copy_of: &dyn Fn(FeatureId) -> Option<FeatureId>,
    ) {
        let remap = |r: &ParamRef| match r {
            ParamRef::Feature { feature, path } => {
                copy_of(*feature).map(|f| ParamRef::feature(f, path.clone()))
            }
            ParamRef::User(_) => None,
        };
        for r in relations {
            let Some(target) = remap(&r.target) else {
                continue;
            };
            if self.param_value(&target).is_none()
                || self.state.parameters.relation_of(&target).is_some()
            {
                continue;
            }
            let Ok(e) = expr::parse(&r.formula, &|_| None) else {
                continue;
            };
            let formula = e
                .map_refs(&|p| remap(p).unwrap_or_else(|| p.clone()))
                .print(&expr::stored_ref);
            let table = &mut self.state.parameters;
            let id = table.take_id();
            let name = table.next_name("Formula");
            table.relations.push(Relation {
                id,
                name,
                target,
                formula,
                deactivated: r.deactivated,
                extra: r.extra.clone(),
            });
        }
    }

    /// The features a broken formula drives, with why (an update error of
    /// the feature, features.md §14).
    pub fn formula_failures(&self) -> Vec<(FeatureId, FormulaError)> {
        let mut out = self.law_failures();
        if !self.has_drivers() {
            return out;
        }
        out.extend(
            self.evaluate_relations(&self.state.parameters.relations)
                .into_iter()
                .filter_map(|e| match (e.target.feature_id(), e.result) {
                    (Some(f), Err(err)) if self.feature(f).is_some() => Some((f, err)),
                    _ => None,
                }),
        );
        out
    }

    fn check_name(&self, name: &str, except: Option<ParamId>) -> Result<String, ParamError> {
        let name = name.trim();
        if name.is_empty()
            || expr::is_reserved(name)
            || name.contains(['\\', '`', '{', '}'])
            || name.starts_with('#')
        {
            return Err(ParamError::BadName(name.to_owned()));
        }
        if condition_word(name) {
            return Err(ParamError::BadName(name.to_owned()));
        }
        if self.state.parameters.has_name(name, except) {
            return Err(ParamError::NameTaken(name.to_owned()));
        }
        Ok(name.to_owned())
    }

    /// Adds a user parameter of `kind` (named `Length.1` ... unless `name`
    /// is given) with `value` (mm, radians). No undo step of its own.
    pub fn add_user_param(
        &mut self,
        kind: ParamKind,
        name: Option<&str>,
        value: f64,
    ) -> Result<ParamId, ParamError> {
        if !value.is_finite() {
            return Err(ParamError::BadValue);
        }
        let name = match name {
            Some(n) => self.check_name(n, None)?,
            None => self.state.parameters.next_name(kind.base()),
        };
        let value = match kind {
            ParamKind::Integer => value.round(),
            ParamKind::Truth => f64::from(u8::from(value != 0.0)),
            ParamKind::Text | ParamKind::Choice => 0.0,
            _ => value,
        };
        let table = &mut self.state.parameters;
        let id = table.take_id();
        table.user.push(UserParam {
            id,
            name,
            kind,
            value,
            text: String::new(),
            options: Vec::new(),
            shown: false,
            folder: String::new(),
            comment: String::new(),
            limits: Default::default(),
            extra: Map::new(),
        });
        Ok(id)
    }

    /// Gives a parameter a plain value (refused while a formula drives it);
    /// the relations that read it follow.
    pub fn set_param_value(&mut self, target: &ParamRef, value: f64) -> Result<(), ParamError> {
        if let Some(by) = crate::artisan_dimension::driving_graph(self, target, None) {
            return Err(ParamError::DrivenBy(self.param_label(target), by));
        }
        let value = self.check_param_value(target, value)?;
        self.write_param(target, value);
        self.apply_relations();
        Ok(())
    }

    /// Whether `value` may be given to `target`; returns it as it is kept
    /// (a count rounded).
    pub fn check_param_value(&self, target: &ParamRef, value: f64) -> Result<f64, ParamError> {
        if !value.is_finite() {
            return Err(ParamError::BadValue);
        }
        if self.read_only_param(target) {
            return Err(ParamError::ReadOnly(self.param_label(target)));
        }
        let (_, kind) = self
            .param_value(target)
            .ok_or_else(|| ParamError::Unknown(self.param_label(target)))?;
        if self.state.parameters.relation_of(target).is_some() {
            return Err(ParamError::Driven(self.param_label(target)));
        }
        self.refuse_table_or_rule(target)?;
        if kind.is_words() || (kind == ParamKind::Truth && value != 0.0 && value != 1.0) {
            return Err(ParamError::BadValue);
        }
        self.check_row_value(target, value)?;
        let value = if kind == ParamKind::Integer {
            value.round()
        } else {
            value
        };
        self.check_limits(target, value)?;
        // The same rule as for a formula: a count or a sketch dimension is
        // never negative (an angle's sense is the order of its lines), so a
        // typed value cannot turn it the other way round by its sign.
        if let ParamRef::Feature { feature, path } = target {
            let f = self.feature(*feature);
            if value < 0.0 && f.is_some_and(|f| fields::non_negative(&f.kind, path)) {
                return Err(ParamError::Negative(value, kind));
            }
        }
        Ok(value)
    }

    /// Writes a parameter of a feature; true when it is a sketch, which then
    /// has to be solved. The names of a standard part follow its size.
    fn write_field(&mut self, feature: FeatureId, path: &str, value: f64) -> bool {
        let choice = |doc: &Document| {
            let part = standard_part::whole_part(doc).filter(|(id, _)| *id == feature);
            part.map(|(_, p)| p.choice.clone())
        };
        let before = choice(self);
        let Some(f) = self.feature_mut(feature) else {
            return false;
        };
        if path == switch::ACTIVE && fields::get(&f.kind, path).is_none() {
            f.deactivated = value == 0.0;
            return false;
        }
        fields::set(&mut f.kind, path, value);
        let is_sketch = matches!(f.kind, FeatureKind::Sketch(_));
        if let Some((before, now)) = before.zip(choice(self)).filter(|(a, b)| a != b) {
            standard_part::describe(&mut self.state, Some(&before), &now);
        }
        is_sketch
    }

    /// Writes a checked value ([`Document::check_param_value`]) into the
    /// parameter; a sketch whose dimension it is is solved again.
    pub(crate) fn write_param(&mut self, target: &ParamRef, value: f64) {
        match target {
            ParamRef::User(id) => {
                if let Some(p) = self.state.parameters.user.iter_mut().find(|p| p.id == *id) {
                    p.value = value;
                }
            }
            ParamRef::Feature { feature, path } => {
                self.set_asm_constraint(*feature, path, value);
                if self.write_field(*feature, path, value) {
                    if let Some(s) = self.sketch_mut(*feature) {
                        crate::constrain::solve(s, &[]);
                    }
                }
            }
        }
    }

    /// Drives `target` with the formula `text` (names as the user types
    /// them), replacing a formula it had. Refused, with the reason, when
    /// the formula cannot be read, has the wrong dimension, reads its own
    /// target through other relations (a cycle) or cannot be evaluated now.
    /// The values are applied. Returns the relation.
    pub fn set_formula(&mut self, target: &ParamRef, text: &str) -> Result<ParamId, ParamError> {
        let e = self.parse_formula(text)?;
        self.set_formula_expr(target, &e)
    }

    /// The value `e` would give `target` as its formula, with the same
    /// checks as [`Self::set_formula`]; nothing is written.
    pub fn try_formula(&self, target: &ParamRef, e: &Expr) -> Result<f64, ParamError> {
        if self.param_value(target).is_none() {
            return Err(ParamError::Unknown(self.param_label(target)));
        }
        let stored = e.print(&expr::stored_ref);
        let mut trial = self.state.parameters.relations.clone();
        trial.retain(|r| &r.target != target);
        let id = ParamId(u64::MAX);
        trial.push(Relation {
            id,
            name: String::new(),
            target: target.clone(),
            formula: stored,
            deactivated: false,
            extra: Map::new(),
        });
        let result = self
            .evaluate_relations(&trial)
            .into_iter()
            .find(|e| e.id == id)
            .map(|e| e.result)
            .unwrap_or(Err(FormulaError::Empty));
        Ok(result?.number())
    }

    /// [`Self::set_formula`] with a parsed formula.
    pub fn set_formula_expr(&mut self, target: &ParamRef, e: &Expr) -> Result<ParamId, ParamError> {
        if self.param_value(target).is_none() {
            return Err(ParamError::Unknown(self.param_label(target)));
        }
        if self.read_only_param(target) {
            return Err(ParamError::ReadOnly(self.param_label(target)));
        }
        self.refuse_table_or_rule(target)?;
        let stored = e.print(&expr::stored_ref);
        let mut trial = self.state.parameters.relations.clone();
        let existing = trial.iter().position(|r| &r.target == target);
        let id = match existing {
            Some(i) => {
                trial[i].formula = stored.clone();
                trial[i].deactivated = false;
                trial[i].id
            }
            None => {
                let id = ParamId(self.state.parameters.next_id.max(1));
                trial.push(Relation {
                    id,
                    name: String::new(),
                    target: target.clone(),
                    formula: stored.clone(),
                    deactivated: false,
                    extra: Map::new(),
                });
                id
            }
        };
        if let Some(e) = self
            .evaluate_relations(&trial)
            .into_iter()
            .find(|e| e.id == id)
        {
            e.result?;
        }
        if let Some(round) = self.circle_of(&trial, target) {
            return Err(round.into());
        }
        self.release_point_coordinate(target);
        let table = &mut self.state.parameters;
        match existing {
            Some(i) => {
                table.relations[i].formula = stored;
                table.relations[i].deactivated = false;
            }
            None => {
                let id = table.take_id();
                let name = table.next_name("Formula");
                table.relations.push(Relation {
                    id,
                    name,
                    target: target.clone(),
                    formula: stored,
                    deactivated: false,
                    extra: Map::new(),
                });
            }
        }
        self.apply_relations();
        Ok(id)
    }

    /// Removes the formula that drives `target`; the value stays. Whether
    /// there was one.
    pub fn remove_formula(&mut self, target: &ParamRef) -> bool {
        let before = self.state.parameters.relations.len();
        self.state
            .parameters
            .relations
            .retain(|r| &r.target != target);
        before != self.state.parameters.relations.len()
    }

    /// Renames a user parameter or a relation. Formulas that read it keep
    /// working (they store its id).
    pub fn rename_param(&mut self, id: ParamId, name: &str) -> Result<(), ParamError> {
        let name = self.check_name(name, Some(id))?;
        let table = &mut self.state.parameters;
        if let Some(p) = table.user.iter_mut().find(|p| p.id == id) {
            p.name = name;
        } else if let Some(r) = table.relations.iter_mut().find(|r| r.id == id) {
            r.name = name;
        } else if let Some(t) = table.tables.iter_mut().find(|t| t.id == id) {
            t.name = name;
        } else if let Some(r) = table.rules.iter_mut().find(|r| r.id == id) {
            r.name = name;
        } else if let Some(c) = table.checks.iter_mut().find(|c| c.id == id) {
            c.name = name;
        } else if let Some(c) = table.costs.iter_mut().find(|c| c.id == id) {
            c.name = name;
        } else {
            return Err(ParamError::Unknown(format!("#{}", id.0)));
        }
        Ok(())
    }

    /// Deletes a user parameter with the relations that drive or read it,
    /// or a relation (its target keeps its value). What reads it can keep the
    /// value it has: [`Document::delete_param_as`].
    pub fn delete_param(&mut self, id: ParamId) -> Result<(), ParamError> {
        if self.delete_knowledge(id) {
            return Ok(());
        }
        let table = &mut self.state.parameters;
        if let Some(t) = table.tables.iter().find(|t| t.row == id) {
            return Err(ParamError::Refused("err_dt_row_param", t.name.clone()));
        }
        if table.user.iter().any(|p| p.id == id) {
            let r = ParamRef::User(id);
            for t in &mut table.tables {
                t.links.retain(|l| l.target != r);
            }
            let readers = table.readers_of(&r);
            table
                .relations
                .retain(|rel| rel.target != r && !readers.contains(&rel.id));
            table.user.retain(|p| p.id != id);
            Ok(())
        } else if table.relations.iter().any(|rel| rel.id == id) {
            table.relations.retain(|rel| rel.id != id);
            Ok(())
        } else {
            Err(ParamError::Unknown(format!("#{}", id.0)))
        }
    }

    /// Drops relations on sketch dimensions that were deleted: their
    /// sketch is there, the constraint is not. True if any went.
    pub fn prune_dimension_relations(&mut self) -> bool {
        let gone = |doc: &Document, r: &ParamRef| match r {
            // A deleted assembly constraint, or one whose value went (an
            // angle made parallel): nothing to drive any more.
            ParamRef::Feature { feature, .. }
                if crate::product::constraint_of(*feature).is_some() =>
            {
                doc.param_value(r).is_none()
            }
            ParamRef::Feature { feature, path } => match doc.feature(*feature).map(|f| &f.kind) {
                Some(FeatureKind::Sketch(_)) => {
                    fields::dimension_of(path).is_some() && doc.param_value(r).is_none()
                }
                _ => false,
            },
            ParamRef::User(_) => false,
        };
        let drop: Vec<ParamId> = self
            .state
            .parameters
            .relations
            .iter()
            .filter(|rel| {
                gone(self, &rel.target) || stored_refs(&rel.formula).iter().any(|r| gone(self, r))
            })
            .map(|rel| rel.id)
            .collect();
        let links: Vec<ParamRef> = self
            .state
            .parameters
            .tables
            .iter()
            .flat_map(|t| &t.links)
            .filter(|l| gone(self, &l.target))
            .map(|l| l.target.clone())
            .collect();
        for t in &mut self.state.parameters.tables {
            t.links.retain(|l| !links.contains(&l.target));
        }
        if drop.is_empty() {
            return !links.is_empty();
        }
        self.state
            .parameters
            .relations
            .retain(|r| !drop.contains(&r.id));
        true
    }

    /// The parameter-table part of the file check: ids once and below
    /// `next_id`, one relation per target, every stored formula readable and
    /// every id it names given out.
    pub(crate) fn check_parameters(&self) -> Result<(), crate::doc::Problem> {
        use crate::doc::Problem;
        let table = &self.state.parameters;
        let mut ids: Vec<ParamId> = Vec::new();
        for (id, _) in table.ids() {
            if ids.contains(&id) || id.0 >= table.next_id {
                return Err(Problem::BadParameter(id.0));
            }
            ids.push(id);
        }
        let given = |r: &ParamRef| match r {
            ParamRef::User(id) => id.0 < table.next_id,
            ParamRef::Feature { feature, .. } => match crate::product::constraint_of(*feature) {
                Some(k) => self.product().is_some_and(|p| k < p.next_id),
                None => feature.0 < self.state.next_id,
            },
        };
        for (i, rel) in table.relations.iter().enumerate() {
            if table.relations[..i].iter().any(|o| o.target == rel.target) {
                return Err(Problem::BadRelation(rel.name.clone()));
            }
            let Ok(e) = expr::parse(&rel.formula, &|_| None) else {
                return Err(Problem::BadRelation(rel.name.clone()));
            };
            if !given(&rel.target) || !e.refs().iter().all(given) {
                return Err(Problem::BadRelation(rel.name.clone()));
            }
        }
        self.check_costs()?;
        self.check_knowledge()
    }
}

#[cfg(test)]
mod costing_tests;
#[cfg(test)]
mod knowledge_tests;
#[cfg(test)]
mod table_rows_tests;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod value_tests;
