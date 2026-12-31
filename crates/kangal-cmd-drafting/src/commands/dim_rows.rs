// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows that say how a dimension is written (docs/design/
//! product-drawing-options.md): its texts, tolerance, arrows and, under
//! More, decimals, inches, frame, arrow side, chamfer form and the spacing
//! of stacked lines. The dimension tools and Dimension Properties show the
//! same rows; Dimension Properties takes several dimensions at once.

use super::dim_lines;
use super::drawing_dims::dimension_at;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
};
use crate::drafting_symbols::iso286;
use crate::drawing::{self, ItemId};
use crate::drawing_dim::{DimKind, Dimension, StoredArrow, StoredTolerance, STACK_SPACING};
use crate::drawing_dim_look::{
    DimLook, StoredChamfer, StoredFrame, StoredSide, StoredSlope, MAX_DECIMALS,
};
use crate::i18n::{tr, Lang};
use crate::units::UnitSystem;
use glam::DVec2;

/// The fit rows offer by what it is for; the first leaves the typed one.
const FITS: &[&str] = &[
    "drw_fit_typed",
    "drw_fit_loose",
    "drw_fit_free",
    "drw_fit_running",
    "drw_fit_sliding",
    "drw_fit_located",
    "drw_fit_light",
    "drw_fit_tapped",
    "drw_fit_pressed",
    "drw_fit_hard",
];
const FIT_CLASSES: [&str; 10] = [
    "", "H11/c11", "H9/d9", "H8/f7", "H7/g6", "H7/h6", "H7/k6", "H7/n6", "H7/p6", "H7/s6",
];
/// What the class or fit comes to at the size measured.
const FIT_SIZES: &str = "f_drw_tol_sizes";

pub(super) const DECIMALS: &[&str] = &[
    "drw_decimals_auto",
    "drw_decimals_0",
    "drw_decimals_1",
    "drw_decimals_2",
    "drw_decimals_3",
    "drw_decimals_4",
];

pub(super) fn choice(
    key: &'static str,
    options: &'static [&'static str],
    selected: usize,
) -> Field {
    Field {
        key,
        value: FieldValue::Choice { options, selected },
    }
}

pub(super) fn edit(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Edit,
    }
}

pub(super) fn flag(key: &'static str, on: bool) -> Field {
    Field {
        key,
        value: FieldValue::Bool(on),
    }
}

fn place<T: PartialEq>(all: &[T], one: &T) -> usize {
    all.iter().position(|a| a == one).unwrap_or(0)
}

/// How a dimension is written, as its dialog holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct DimRows {
    prefix: String,
    value: String,
    suffix: String,
    below: String,
    above: String,
    /// Rounds like it are counted before the value.
    count: bool,
    tolerance: usize,
    upper: String,
    lower: String,
    class: String,
    values: bool,
    arrow: usize,
    look: DimLook,
    /// The units the drawing keeps: a tolerance is typed in them.
    units: Option<UnitSystem>,
    /// The drawing writes its lengths in a second unit too.
    two_units: bool,
}

/// mm in the unit the tolerance of a dimension of `kind` is typed in, in a
/// drawing that keeps `units`. That of an angle is in degrees, that of a
/// slope a ratio.
fn unit_of(kind: DimKind, units: Option<UnitSystem>) -> f64 {
    match kind {
        DimKind::Angle | DimKind::Slope | DimKind::Taper => 1.0,
        _ => units.map_or(1.0, UnitSystem::length),
    }
}

/// The kinds that decide which rows matter.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct DimShape {
    pub chamfer: bool,
    pub stacked: bool,
    pub angle: bool,
    /// A slope or a taper.
    pub slope: bool,
    /// One length between two ends: it can be drawn half.
    pub length: bool,
    /// A length with extension lines of its own to change.
    pub straight: bool,
    /// The radius of a round.
    pub radius: bool,
    /// The size of a round: others like it can be counted.
    pub round: bool,
}

impl DimShape {
    pub fn of(kind: DimKind) -> DimShape {
        DimShape {
            chamfer: kind == DimKind::Chamfer,
            stacked: matches!(kind, DimKind::Stacked { .. }),
            angle: kind == DimKind::Angle,
            slope: matches!(kind, DimKind::Slope | DimKind::Taper),
            length: matches!(kind, DimKind::Linear { .. } | DimKind::Diameter),
            straight: matches!(kind, DimKind::Linear { .. }),
            radius: kind == DimKind::Radius,
            round: matches!(kind, DimKind::Radius | DimKind::Diameter),
        }
    }
}

/// The rows that take a number; the others are texts of the drawing.
pub(super) const TYPED_NUMBERS: [&str; 3] =
    ["f_drw_tol_value", "f_drw_tol_upper", "f_drw_tol_lower"];

fn number(text: &str) -> Result<f64, &'static str> {
    text.trim()
        .replace(',', ".")
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .ok_or("err_drw_tol_number")
}

/// `class` is a tolerance class of ISO 286: its position and grade are
/// looked up at a size every position has (10 mm), so "Q9" (no such position)
/// is refused as well as "H" (no grade). "z6" is one, though its deviations
/// are not held.
fn known_class(class: &str) -> bool {
    use iso286::FitError::{NoValues, Size, Sizes};
    let grade = iso286::ToleranceClass::parse(class).map(|c| c.grade);
    match iso286::deviations(class, 10.0) {
        Ok(_) | Err(Size | Sizes { .. }) => true,
        Err(NoValues(_)) => grade.is_ok_and(|g| iso286::it_grade(g, 10.0).is_ok()),
        Err(_) => false,
    }
}

/// Can the deviations `x` is to show with its class be written at the size
/// it measures?
pub(super) fn deviations_known(x: &Dimension) -> Result<(), &'static str> {
    let StoredTolerance::Class {
        class,
        values: true,
    } = &x.tolerance
    else {
        return Ok(());
    };
    let first = class.split('/').next().unwrap_or(class);
    // A row of lengths has several sizes: its class is looked up at a usual one.
    let size = x.measured().unwrap_or(10.0);
    let found = iso286::deviations(first, size);
    found.map(|_| ()).map_err(|_| "err_drw_tol_no_values")
}

impl DimRows {
    /// What a tool starts with: the arrows and the look used last, no
    /// texts and no tolerance.
    pub fn remembered(cx: &Cx) -> DimRows {
        let m = &cx.memory.drafting;
        DimRows {
            arrow: place(&StoredArrow::ALL, &m.arrow),
            look: m.dimension,
            units: cx.doc.units(),
            two_units: cx.doc.drawing().is_some_and(|d| d.words.inches.is_some()),
            ..DimRows::default()
        }
    }

    pub fn remember(&self, cx: &mut Cx) {
        // Exact, reference, half and where its lines run are said of one dimension, not of the
        // next.
        cx.memory.drafting.dimension = DimLook {
            frame: StoredFrame::None,
            half: false,
            slant: None,
            no_extension: [false; 2],
            beside: false,
            radius: Default::default(),
            one_unit: false,
            ..self.look
        };
        cx.memory.drafting.arrow = self.arrow();
    }

    /// What `x` says, in a drawing that keeps `units`.
    fn of(x: &Dimension, units: Option<UnitSystem>) -> DimRows {
        let k = unit_of(x.kind, units);
        let n = |v: f64| crate::drafting_symbols::format_number(v / k, 1e-6, '.');
        let mut out = DimRows {
            prefix: x.prefix.clone(),
            value: x.value.clone().unwrap_or_default(),
            suffix: x.suffix.clone(),
            below: x.below.clone(),
            above: x.above.clone(),
            count: x.count.is_some(),
            tolerance: x.tolerance.index(),
            arrow: place(&StoredArrow::ALL, &x.arrow),
            look: x.look,
            units,
            ..DimRows::default()
        };
        match &x.tolerance {
            StoredTolerance::Symmetric(t) => out.upper = n(*t),
            StoredTolerance::Deviations { upper, lower }
            | StoredTolerance::Limits { upper, lower } => {
                out.upper = n(*upper);
                out.lower = n(*lower);
            }
            StoredTolerance::Class { class, values } => {
                out.class = class.clone();
                out.values = *values;
            }
            StoredTolerance::None => {}
        }
        out
    }

    fn arrow(&self) -> StoredArrow {
        StoredArrow::ALL[self.arrow.min(StoredArrow::ALL.len() - 1)]
    }

    /// The tolerance for a dimension of `kind`.
    fn stored_tolerance(&self, kind: DimKind) -> Result<StoredTolerance, &'static str> {
        let k = unit_of(kind, self.units);
        let number = |text: &str| number(text).map(|v| v * k);
        Ok(match self.tolerance {
            1 => StoredTolerance::Symmetric(number(&self.upper)?.abs()),
            2 | 3 => {
                let (upper, lower) = (number(&self.upper)?, number(&self.lower)?);
                if upper < lower {
                    return Err("err_drw_tol_order");
                }
                if self.tolerance == 2 {
                    StoredTolerance::Deviations { upper, lower }
                } else {
                    StoredTolerance::Limits { upper, lower }
                }
            }
            4 => {
                let class = self.class.trim().to_owned();
                let ok = !class.is_empty() && class.split('/').all(|c| known_class(c.trim()));
                if !ok {
                    return Err("err_drw_tol_class");
                }
                StoredTolerance::Class {
                    class,
                    values: self.values,
                }
            }
            _ => StoredTolerance::None,
        })
    }

    /// Writes it on `x`, just made by a tool: a typed prefix goes before
    /// the sign of the kind (`2x Ø`).
    pub fn dress(&self, x: &mut Dimension) -> Result<(), &'static str> {
        let sign = match x.kind {
            DimKind::Diameter => "Ø",
            DimKind::Radius => "R",
            _ => x.prefix.as_str(),
        };
        let prefix = if self.prefix.trim().is_empty() {
            x.prefix.clone()
        } else {
            format!("{}{sign}", self.prefix)
        };
        self.put_on(x)?;
        x.prefix = prefix;
        deviations_known(x)
    }

    /// Writes all of it on `x`.
    fn put_on(&self, x: &mut Dimension) -> Result<(), &'static str> {
        x.tolerance = self.stored_tolerance(x.kind)?;
        x.prefix = self.prefix.clone();
        x.value = Some(self.value.trim().to_owned()).filter(|v| !v.is_empty());
        x.suffix = self.suffix.clone();
        x.below = self.below.trim().to_owned();
        x.above = self.above.trim().to_owned();
        let round = matches!(x.kind, DimKind::Radius | DimKind::Diameter);
        // How many there are is counted in the view (`Dimension::recount`).
        x.count = (self.count && round).then(|| x.count.unwrap_or(1));
        x.arrow = self.arrow();
        x.look = self.look;
        Ok(())
    }

    /// Writes on `x` only what differs from `before`: several dimensions
    /// changed together keep what each had of its own.
    fn put_changes(&self, before: &DimRows, x: &mut Dimension) -> Result<(), &'static str> {
        let mut own = DimRows::of(x, self.units);
        macro_rules! take {
            ($($f:ident),*) => {$( if self.$f != before.$f { own.$f = self.$f.clone(); } )*};
        }
        take!(prefix, value, suffix, below, above, count, arrow);
        let tol = |r: &DimRows| {
            (
                r.tolerance,
                r.upper.clone(),
                r.lower.clone(),
                r.class.clone(),
                r.values,
            )
        };
        if tol(self) != tol(before) {
            (own.tolerance, own.upper, own.lower, own.class, own.values) = tol(self);
        }
        macro_rules! look {
            ($($f:ident),*) => {$( if self.look.$f != before.look.$f { own.look.$f = self.look.$f; } )*};
        }
        look!(decimals, keep_zeros, inches, frame, arrows, chamfer, slope, half, spacing);
        look!(slant, no_extension, beside, radius, one_unit);
        own.put_on(x)
    }

    /// Does a typed text stand in place of the measured value?
    pub fn has_value(&self) -> bool {
        !self.value.trim().is_empty()
    }

    /// Is it written in a way the rows under More say?
    pub fn refined(&self) -> bool {
        !self.look.is_default()
    }

    pub fn fields(&self, shape: DimShape, out: &mut Vec<Field>) {
        out.extend([
            edit("f_drw_dim_prefix"),
            edit("f_drw_dim_value"),
            edit("f_drw_dim_suffix"),
            edit("f_drw_dim_below"),
            edit("f_drw_dim_above"),
        ]);
        self.tolerance_fields(out);
        out.push(choice("f_drw_dim_arrow", StoredArrow::KEYS, self.arrow));
        out.push(more_heading());
        self.more_fields(shape, out);
    }

    /// The rows of a tool: the tolerance, and all else under More.
    pub fn tool_fields(&self, shape: DimShape, out: &mut Vec<Field>) {
        self.tolerance_fields(out);
        out.extend([
            more_heading(),
            edit("f_drw_dim_prefix"),
            edit("f_drw_dim_value"),
            edit("f_drw_dim_suffix"),
            edit("f_drw_dim_below"),
            edit("f_drw_dim_above"),
            choice("f_drw_dim_arrow", StoredArrow::KEYS, self.arrow),
        ]);
        self.more_fields(shape, out);
    }

    fn tolerance_fields(&self, out: &mut Vec<Field>) {
        out.push(choice(
            "f_drw_tolerance",
            StoredTolerance::KEYS,
            self.tolerance,
        ));
        match self.tolerance {
            1 => out.push(edit("f_drw_tol_value")),
            2 | 3 => out.extend([edit("f_drw_tol_upper"), edit("f_drw_tol_lower")]),
            4 => out.extend([
                choice(
                    "f_drw_tol_fit",
                    FITS,
                    place(&FIT_CLASSES, &self.class.trim()),
                ),
                edit("f_drw_tol_class"),
                flag("f_drw_tol_values", self.values),
                Field {
                    key: FIT_SIZES,
                    value: FieldValue::Text,
                },
            ]),
            _ => {}
        }
    }

    fn more_fields(&self, shape: DimShape, out: &mut Vec<Field>) {
        let l = &self.look;
        if shape.round {
            out.push(flag("f_drw_dim_count_like", self.count));
        }
        out.push(choice(
            "f_drw_dim_decimals",
            DECIMALS,
            l.decimals.map_or(0, |d| usize::from(d) + 1),
        ));
        out.push(flag("f_drw_dim_zeros", l.keep_zeros));
        if shape.slope {
            out.push(choice(
                "f_drw_dim_slope",
                StoredSlope::KEYS,
                place(&StoredSlope::ALL, &l.slope),
            ));
        }
        if shape.length {
            out.push(flag("f_drw_dim_half", l.half));
        }
        if !shape.angle && !shape.chamfer && !shape.slope {
            out.push(flag("f_drw_dim_inches", l.inches.is_some()));
            if let Some(d) = l.inches {
                out.push(Field {
                    key: "f_drw_dim_inch_decimals",
                    value: FieldValue::Integer {
                        value: i64::from(d),
                        min: 0,
                        max: i64::from(MAX_DECIMALS),
                    },
                });
            }
        }
        if !shape.angle && !shape.slope && self.two_units {
            out.push(flag("f_drw_dim_one_unit", l.one_unit));
        }
        out.push(choice(
            "f_drw_dim_frame",
            StoredFrame::KEYS,
            place(&StoredFrame::ALL, &l.frame),
        ));
        if shape.chamfer {
            out.push(choice(
                "f_drw_dim_chamfer",
                StoredChamfer::KEYS,
                place(&StoredChamfer::ALL, &l.chamfer),
            ));
        } else {
            out.push(choice(
                "f_drw_dim_arrow_side",
                StoredSide::KEYS,
                place(&StoredSide::ALL, &l.arrows),
            ));
        }
        if shape.stacked {
            out.push(Field {
                key: "f_drw_dim_spacing",
                value: FieldValue::Length(l.spacing.unwrap_or(STACK_SPACING)),
            });
        }
        dim_lines::fields(l, shape, out);
    }

    pub fn set_field(&mut self, key: &str, value: FieldValue) {
        let l = &mut self.look;
        if dim_lines::set(l, key, &value) {
            return;
        }
        match (key, value) {
            ("f_drw_dim_count_like", FieldValue::Bool(b)) => self.count = b,
            ("f_drw_tolerance", FieldValue::Choice { selected, .. }) => {
                self.tolerance = selected.min(StoredTolerance::KEYS.len() - 1)
            }
            ("f_drw_dim_arrow", FieldValue::Choice { selected, .. }) => {
                self.arrow = selected.min(StoredArrow::KEYS.len() - 1)
            }
            ("f_drw_tol_values", FieldValue::Bool(b)) => self.values = b,
            ("f_drw_tol_fit", FieldValue::Choice { selected, .. }) => {
                if let Some(fit) = FIT_CLASSES.get(selected).filter(|f| !f.is_empty()) {
                    self.class = (*fit).to_owned();
                }
            }
            ("f_drw_dim_decimals", FieldValue::Choice { selected, .. }) => {
                l.decimals = selected
                    .min(DECIMALS.len() - 1)
                    .checked_sub(1)
                    .map(|d| d as u8)
            }
            ("f_drw_dim_zeros", FieldValue::Bool(b)) => l.keep_zeros = b,
            ("f_drw_dim_inches", FieldValue::Bool(b)) => {
                l.inches = b.then(|| l.inches.unwrap_or(3))
            }
            ("f_drw_dim_inch_decimals", FieldValue::Integer { value, .. }) => {
                l.inches = Some(value.clamp(0, i64::from(MAX_DECIMALS)) as u8)
            }
            ("f_drw_dim_frame", FieldValue::Choice { selected, .. }) => {
                l.frame = StoredFrame::ALL[selected.min(2)]
            }
            ("f_drw_dim_arrow_side", FieldValue::Choice { selected, .. }) => {
                l.arrows = StoredSide::ALL[selected.min(2)]
            }
            ("f_drw_dim_chamfer", FieldValue::Choice { selected, .. }) => {
                l.chamfer = StoredChamfer::ALL[selected.min(3)]
            }
            ("f_drw_dim_slope", FieldValue::Choice { selected, .. }) => {
                l.slope = StoredSlope::ALL[selected.min(2)]
            }
            ("f_drw_dim_half", FieldValue::Bool(b)) => l.half = b,
            ("f_drw_dim_spacing", FieldValue::Length(v)) if v > 0.0 => {
                l.spacing = Some(v).filter(|v| *v != STACK_SPACING)
            }
            _ => {}
        }
    }

    /// What the class or fit comes to at `size` mm: the deviations of a
    /// class, the play of a fit.
    fn fit_text(&self, size: Option<f64>, lang: Lang) -> String {
        let class = self.class.trim();
        let Some(size) = size.filter(|_| !class.is_empty()) else {
            return tr(lang, "drw_fit_no_size").to_owned();
        };
        let n = |v: f64| crate::drafting_symbols::format_number(v, 0.0001, '.');
        let said = |key, a: f64, b: f64| {
            let text = tr(lang, key).replacen("{}", &n(a), 1);
            text.replacen("{}", &n(b), 1)
        };
        let play = |p: iso286::Play| match (p.least >= 0.0, p.greatest <= 0.0) {
            (true, _) => said("drw_fit_play", p.least, p.greatest),
            (_, true) => said("drw_fit_press", -p.greatest, -p.least),
            _ => said("drw_fit_both", p.greatest, -p.least),
        };
        let found = if class.contains('/') {
            iso286::play(class, size).map(play)
        } else {
            let sizes = iso286::deviations(class, size);
            sizes.map(|(up, low)| said("drw_fit_sizes", size + low, size + up))
        };
        found.unwrap_or_else(|why| match why {
            iso286::FitError::NoValues(_)
            | iso286::FitError::Sizes { .. }
            | iso286::FitError::Size => tr(lang, "err_drw_tol_no_values").to_owned(),
            _ => tr(lang, "err_drw_tol_class").to_owned(),
        })
    }

    /// The text of row `key` for a dimension that measures `size` mm.
    pub fn text(&self, key: &str, size: Option<f64>, lang: Lang) -> String {
        match key {
            FIT_SIZES => self.fit_text(size, lang),
            "f_drw_dim_prefix" => self.prefix.clone(),
            "f_drw_dim_value" => self.value.clone(),
            "f_drw_dim_suffix" => self.suffix.clone(),
            "f_drw_dim_below" => self.below.clone(),
            "f_drw_dim_above" => self.above.clone(),
            "f_drw_tol_value" | "f_drw_tol_upper" => self.upper.clone(),
            "f_drw_tol_lower" => self.lower.clone(),
            "f_drw_tol_class" => self.class.clone(),
            _ => String::new(),
        }
    }

    pub fn set_text(&mut self, key: &str, text: &str) {
        let t = text.to_owned();
        match key {
            "f_drw_dim_prefix" => self.prefix = t,
            "f_drw_dim_value" => self.value = t,
            "f_drw_dim_suffix" => self.suffix = t,
            "f_drw_dim_below" => self.below = t,
            "f_drw_dim_above" => self.above = t,
            "f_drw_tol_value" | "f_drw_tol_upper" => self.upper = t,
            "f_drw_tol_lower" => self.lower = t,
            "f_drw_tol_class" => self.class = t,
            _ => {}
        }
    }
}

// ---- Dimension Properties --------------------------------------------------------------

const ROUND: &[&str] = &["drw_round_diameter", "drw_round_radius"];

fn round_of(kind: DimKind) -> Option<usize> {
    match kind {
        DimKind::Diameter => Some(0),
        DimKind::Radius => Some(1),
        _ => None,
    }
}

/// Makes `x`, a diameter or a radius, the other of the two; the sign
/// before its value changes with it.
fn turn_round(x: &mut Dimension, to: usize) {
    let (kind, old, new) = match (x.kind, to) {
        (DimKind::Radius, 0) => (DimKind::Diameter, "R", "Ø"),
        (DimKind::Diameter, 1) => (DimKind::Radius, "Ø", "R"),
        _ => return,
    };
    x.kind = kind;
    if let Some(before) = x.prefix.strip_suffix(old) {
        x.prefix = format!("{before}{new}");
    }
}

/// `drw_dim_properties`: how one or more dimensions are written. The rows
/// show the first; what is changed goes on all of them.
#[derive(Default)]
pub struct DimProperties {
    dims: Vec<ItemId>,
    /// A circle's: 0 its diameter, 1 its radius, and what it was.
    round: Option<(usize, usize)>,
    shape: DimShape,
    before: DimRows,
    rows: DimRows,
    /// What the first of them measures.
    size: Option<f64>,
}

impl DimProperties {
    pub fn new() -> Self {
        Self::default()
    }

    fn toggle(&mut self, cx: &Cx, id: ItemId) {
        let d = cx.doc.drawing();
        let v = d.and_then(|d| d.annotation_view(id));
        let Some(x) = v.and_then(|v| v.dimensions.iter().find(|x| x.id == id)) else {
            return;
        };
        if let Some(i) = self.dims.iter().position(|i| *i == id) {
            // Again on one of several takes it out.
            if self.dims.len() > 1 {
                self.dims.remove(i);
            }
            return;
        }
        if self.dims.is_empty() {
            self.shape = DimShape::of(x.kind);
            self.round = round_of(x.kind).map(|k| (k, k));
            self.before = DimRows::of(x, cx.doc.units());
            self.before.two_units = d.is_some_and(|d| d.words.inches.is_some());
            self.rows = self.before.clone();
            self.size = x.measured();
        }
        self.dims.push(id);
    }
}

impl Command for DimProperties {
    fn id(&self) -> &'static str {
        "drw_dim_properties"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_pick_dim"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingDimension),
            point: true,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.dims
            .iter()
            .map(|id| SelItem::Feature(drawing::item(*id)))
            .collect()
    }

    fn refined(&self) -> bool {
        !self.dims.is_empty() && self.rows.refined()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_dim",
            value: FieldValue::Slot {
                filled: self
                    .dims
                    .first()
                    .map(|id| Pick::Feature(drawing::item(*id))),
                active: true,
            },
        }];
        if self.dims.is_empty() {
            return out;
        }
        if self.dims.len() > 1 {
            out.push(Field {
                key: "f_drw_dim_count",
                value: FieldValue::Count(self.dims.len()),
            });
        }
        if let Some((_, now)) = self.round {
            out.push(choice("f_drw_dim_round", ROUND, now));
        }
        self.rows.fields(self.shape, &mut out);
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_dim", FieldValue::Slot { filled: None, .. }) => self.dims.clear(),
            ("f_drw_dim_round", FieldValue::Choice { selected, .. }) => {
                if let Some((_, now)) = &mut self.round {
                    *now = selected.min(1);
                }
            }
            (_, value) => self.rows.set_field(key, value),
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            self.toggle(cx, f.0);
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if let Some((_, id)) = dimension_at(cx, p) {
            self.toggle(cx, id);
        }
        Flow::Continue
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        self.rows.text(key, self.size, lang)
    }

    fn takes_number(&self, key: &str, _cell: Option<(usize, usize)>) -> bool {
        TYPED_NUMBERS.contains(&key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.rows.set_text(key, text);
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.dims.is_empty() {
            return Err("err_drw_no_dim");
        }
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let mut changed = Vec::new();
        for id in &self.dims {
            let v = d.annotation_view(*id).ok_or("err_drw_no_dim")?;
            let x = v.dimensions.iter().find(|x| x.id == *id);
            let x = x.ok_or("err_drw_no_dim")?;
            let mut new = x.clone();
            self.rows.put_changes(&self.before, &mut new)?;
            if new.tolerance != x.tolerance {
                deviations_known(&new)?;
            }
            if let Some((_, now)) = self.round.filter(|(was, now)| was != now) {
                turn_round(&mut new, now);
            }
            new.recount(&v.cache);
            if new != *x {
                changed.push(new);
            }
        }
        if changed.is_empty() {
            return Ok(Flow::Finish);
        }
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            for new in changed {
                let old = d
                    .annotation_view_mut(new.id)
                    .and_then(|v| v.dimensions.iter_mut().find(|x| x.id == new.id));
                if let Some(old) = old {
                    *old = new;
                }
            }
        }
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec2;

    #[test]
    fn a_diameter_becomes_a_radius_with_its_sign() {
        let mut x = Dimension::new(1, DimKind::Diameter, Vec::new(), DVec2::ZERO);
        x.prefix = "4x Ø".into();
        turn_round(&mut x, 1);
        assert_eq!((x.kind, x.prefix.as_str()), (DimKind::Radius, "4x R"));
        turn_round(&mut x, 1);
        assert_eq!(x.prefix, "4x R", "already one");
        turn_round(&mut x, 0);
        assert_eq!((x.kind, x.prefix.as_str()), (DimKind::Diameter, "4x Ø"));
    }
}
