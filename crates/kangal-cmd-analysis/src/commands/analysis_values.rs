// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialogs on faces make, and the rows of its values
//! (docs/design/analysis-options.md, "Restraints", "Loads", "Local size"):
//! the one place that says which value stands in which row, for making and
//! for editing.

use super::{
    analysis_flow_values, analysis_heat_values, bearing_values, join_rows, point_rows, ring_rows,
    swept_rows,
};
use crate::analysis::{
    quantity_of_setting, Divisions, FacesNeeded, Layers, Load, LocalSize, Restraint, ShortAt,
    Support, SupportAxes, FORCE_PAIR, PRESSURE_ALONG,
};
use crate::analysis_axes::directions_on;
use crate::analysis_case::axes_of;
use crate::analysis_state::{corner_of, face_of};
use crate::analysis_symbols::{axis_of, Glyph};
use crate::build::Shape;
use crate::command::{Field, FieldValue, SelFilter, Unit};
use crate::forms;
use crate::units::Quantity;
use kangal_kernel::surface::{Cylinder, Surface};

/// What a dialog makes or changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum What {
    Restraint(Restraint),
    Load(Load),
    Size(LocalSize),
}

/// The six directions of the axes, as their list shows them.
pub(super) const DIRECTIONS: &[&str] = &[
    "ana_dir_x",
    "ana_dir_y",
    "ana_dir_z",
    "ana_dir_minus_x",
    "ana_dir_minus_y",
    "ana_dir_minus_z",
];
const PRESSURE_AS: &[&str] = &["ana_as_pressure", "ana_as_force"];
const SIZE_AS: &[&str] = &["ana_as_size", "ana_as_count"];

const HOLD: [&str; 3] = ["f_ana_hold_1", "f_ana_hold_2", "f_ana_hold_3"];
const MOVE: [&str; 3] = ["f_ana_move_1", "f_ana_move_2", "f_ana_move_3"];
/// Does the support let go of what is pulled off it?
const ONLY_PRESSES: &str = "f_ana_only_presses";
/// Does a force turn along with its faces?
const FOLLOWS: &str = "f_ana_follows";
pub(super) const FORCE: [&str; 3] = ["f_ana_force_x", "f_ana_force_y", "f_ana_force_z"];
pub(super) const MOMENT: [&str; 3] = ["f_ana_moment_x", "f_ana_moment_y", "f_ana_moment_z"];
const PULL: [&str; 3] = ["f_ana_pull_x", "f_ana_pull_y", "f_ana_pull_z"];
pub(super) const POINT: [&str; 3] = ["f_ana_point_x", "f_ana_point_y", "f_ana_point_z"];

/// The stress in a body before the loads.
pub(super) const LOCKED_STRESS: [&str; 3] = ["f_ana_locked_1", "f_ana_locked_2", "f_ana_locked_3"];

pub(super) fn row(key: &'static str, value: FieldValue) -> Field {
    Field { key, value }
}

pub(super) fn numbers(keys: [&'static str; 3], v: [f64; 3], out: &mut Vec<Field>) {
    out.extend((0..3).map(|i| row(keys[i], FieldValue::Number(v[i]))));
}

pub(super) fn lengths(keys: [&'static str; 3], v: [f64; 3], out: &mut Vec<Field>) {
    out.extend((0..3).map(|i| row(keys[i], FieldValue::Length(v[i]))));
}

pub(super) fn choice(
    key: &'static str,
    options: &'static [&'static str],
    selected: usize,
) -> Field {
    row(key, FieldValue::Choice { options, selected })
}

/// The one of the six directions `v` points most along.
pub(super) fn direction_index(v: [f64; 3]) -> usize {
    let most = (0..3).max_by(|a, b| v[*a].abs().total_cmp(&v[*b].abs()));
    let i = most.unwrap_or(2);
    i + if v[i] < 0.0 { 3 } else { 0 }
}

pub(super) fn direction(index: usize) -> [f64; 3] {
    let mut v = [0.0; 3];
    v[index % 3] = if index < 3 { 1.0 } else { -1.0 };
    v
}

/// Puts `value` where `key` is one of `keys`.
pub(super) fn put(keys: [&str; 3], key: &str, value: FieldValue, into: &mut [f64; 3]) -> bool {
    let Some(i) = keys.iter().position(|k| *k == key) else {
        return false;
    };
    if let FieldValue::Number(v) | FieldValue::Length(v) = value {
        if v.is_finite() {
            into[i] = v;
        }
    }
    true
}

/// The cylinder `face` lies on. A cone is none: a pin does not fit it.
fn cylinder(solid: &Shape, face: usize) -> Option<Cylinder> {
    match solid.solid.faces.get(face)?.surface {
        Surface::Cylinder(c) => Some(c),
        _ => None,
    }
}

/// Why a force cannot act on `supports` together: faces, edges and corners share
/// none.
fn mixed(solid: &Shape, supports: &[Support]) -> Option<&'static str> {
    let on = |edge: bool| supports.iter().filter(move |s| s.edge.is_some() == edge);
    let corners = on(true).filter(|s| corner_of(solid, s).is_some()).count();
    match on(true).count() {
        0 => None,
        _ if on(false).next().is_some() => Some("err_ana_edges_and_faces"),
        edges if corners > 0 && corners < edges => Some("err_ana_edges_and_corners"),
        _ => None,
    }
}

impl What {
    /// The command that makes it.
    pub(crate) fn command(self) -> &'static str {
        match self {
            What::Restraint(r) => r.command(),
            What::Load(l) => l.command(),
            What::Size(s) => s.command(),
        }
    }

    /// Why there is no case it could go into.
    pub(crate) fn no_case(self) -> &'static str {
        match self {
            What::Load(Load::Form(f)) => f.of.no_study,
            What::Load(l) if l.is_heat() => "err_ana_no_heat",
            What::Load(l) if !l.is_of_structure() => "err_ana_no_flow",
            What::Restraint(r) if r.is_of_rotor() => "err_ana_no_rotor",
            What::Restraint(_) => "err_ana_no_held",
            _ => "err_ana_no_static",
        }
    }

    /// The base name of what it makes: `Clamp.1`.
    pub(crate) fn base(self) -> &'static str {
        match self {
            What::Restraint(r) => r.base(),
            What::Load(l) => l.base(),
            What::Size(s) => s.base(),
        }
    }

    pub(crate) fn glyph(self) -> Option<Glyph> {
        match self {
            What::Restraint(r) => Some(Glyph::Restraint(r)),
            What::Load(l) => Some(Glyph::Load(l)),
            What::Size(_) => None,
        }
    }

    pub(crate) fn needs(self) -> FacesNeeded {
        match self {
            What::Load(l) => l.faces(),
            _ => FacesNeeded::Some,
        }
    }

    /// What can be clicked for it.
    pub(crate) fn filter(self) -> Option<SelFilter> {
        match (self, self.needs()) {
            (_, FacesNeeded::None) => None,
            (What::Size(s), _)
                if [s.layers.is_none(), s.swept.is_none(), s.rings.is_none()] == [true; 3] =>
            {
                Some(SelFilter::EdgeOrFace)
            }
            // Edges and corners too; a plane it takes is no support.
            (
                What::Restraint(Restraint::Clamp | Restraint::Directions { .. })
                | What::Load(Load::DistributedForce(_) | Load::Remote { .. }),
                _,
            ) => Some(SelFilter::Geometry),
            _ if self.has_way() => Some(SelFilter::EdgeOrFace),
            _ => Some(SelFilter::Face),
        }
    }

    /// The prompt while it stands on nothing.
    pub(crate) fn empty_prompt(self) -> &'static str {
        match (self, self.needs()) {
            (_, FacesNeeded::None) => "prompt_ana_values",
            (_, FacesNeeded::Axis) => "prompt_ana_axis",
            (What::Load(l), _) if l.is_on_sheet_line() => "prompt_ana_sheet_line",
            (_, FacesNeeded::Bodies) => "prompt_ana_bodies_of",
            (What::Load(l), _) if l.is_of_flow() => "prompt_ana_openings",
            (What::Load(l), _) if l.is_zone() => "prompt_ana_zone",
            (What::Size(s), _) if s.joined.is_some() => "prompt_ana_join",
            (What::Size(s), _) if s.swept.is_some() => "prompt_ana_swept",
            (What::Size(s), _) if s.rings.is_some() => "prompt_ana_rings",
            (What::Size(s), _) if s.layers.is_none() => "prompt_ana_edges",
            (What::Restraint(Restraint::Clamp | Restraint::Directions { .. }), _) => {
                "prompt_ana_held"
            }
            (What::Load(Load::DistributedForce(_) | Load::Remote { .. }), _) => "prompt_ana_loaded",
            _ => "prompt_ana_faces",
        }
    }

    /// Do edges say where it goes, beside the faces it is on?
    pub(crate) fn has_way(self) -> bool {
        matches!(self, What::Load(Load::MovingHeat(_)))
    }

    pub(crate) fn has_values(self) -> bool {
        match self {
            What::Restraint(r) => !matches!(r, Restraint::Clamp | Restraint::Wheel),
            What::Load(Load::Form(f)) => f.settings.asked().next().is_some(),
            _ => true,
        }
    }

    /// The rows of its values.
    pub(crate) fn rows(self, supports: &[Support]) -> Vec<Field> {
        let mut out = Vec::new();
        match self {
            What::Restraint(r) => restraint_rows(r, &mut out),
            What::Load(l) => load_rows(l, supports, &mut out),
            What::Size(s) => size_rows(s, supports, &mut out),
        }
        let note = match self {
            What::Restraint(r) if r.is_idle() => "ana_note_idle",
            What::Load(l) if l.is_zero() => "ana_note_zero",
            _ => return out,
        };
        out.push(row("f_ana_note", FieldValue::Info(note)));
        out
    }

    /// The value of row `key` changed.
    pub(crate) fn set(&mut self, key: &str, value: FieldValue) {
        match self {
            What::Restraint(r) => set_restraint(r, key, value),
            What::Load(l) => set_load(l, key, value),
            What::Size(s) => set_size(s, key, value),
        }
    }

    /// A button of its rows was pressed.
    pub(crate) fn press(&mut self, key: &str) {
        if let (What::Load(Load::Acceleration(pull)), "f_ana_weight") = (self, key) {
            *pull = [0.0, 0.0, -Load::GRAVITY];
        }
    }

    /// Why it cannot act on `supports`, when it cannot.
    pub(crate) fn problem(self, solid: &Shape, supports: &[Support]) -> Option<&'static str> {
        let faces = || supports.iter().filter_map(|s| face_of(solid, s));
        let round = |f: usize| axis_of(solid, f).is_some();
        match self {
            What::Restraint(Restraint::Directions { axes, .. }) if !supports.is_empty() => {
                (axes_of(solid, axes, supports).is_none()).then_some("err_ana_no_axes")
            }
            What::Restraint(Restraint::Point(_)) if supports.iter().any(|s| s.edge.is_some()) => {
                Some("err_ana_point_on_edge")
            }
            What::Restraint(Restraint::Point(own)) if !supports.is_empty() => {
                (directions_on(solid, own.axes, supports).is_none()).then_some("err_ana_no_axes")
            }
            What::Load(Load::Remote { axes, follows, .. }) if !supports.is_empty() => {
                let edges = supports.iter().any(|s| s.edge.is_some());
                match directions_on(solid, axes, supports) {
                    None => Some("err_ana_no_axes"),
                    Some(_) if edges && follows => Some("err_ana_follows_edge"),
                    Some(_) => mixed(solid, supports),
                }
            }
            What::Load(Load::Bearing(_)) => {
                let first = faces().next().and_then(|f| cylinder(solid, f));
                let same = |f: usize| match (cylinder(solid, f), first) {
                    (Some(a), Some(b)) => {
                        let (d, e) = (a.frame.z, b.frame.z);
                        let apart = (a.frame.origin - b.frame.origin).cross(e).length();
                        d.cross(e).length() < 1e-6
                            && apart < 1e-4
                            && (a.radius - b.radius).abs() < 1e-4
                    }
                    _ => false,
                };
                (!faces().all(same)).then_some("err_ana_bearing")
            }
            What::Load(Load::DistributedForce(_)) => mixed(solid, supports),
            What::Load(Load::Form(f)) if f.of.id == FORCE_PAIR.id => {
                let edges = supports.iter().any(|s| s.edge.is_some());
                (edges || supports.len() < 2).then_some("err_ana_pair")
            }
            What::Load(Load::Form(f)) if f.of.id == PRESSURE_ALONG.id => {
                let still = ["x", "y", "z"].iter().all(|id| f.settings.get(id) == 0.0);
                still.then_some("err_ana_no_direction")
            }
            What::Restraint(Restraint::ShaftBearing { .. }) => {
                (!faces().all(round)).then_some("err_ana_no_axis")
            }
            What::Load(Load::MovingHeat(m)) => {
                let bare = m.from == m.to && supports.iter().all(|s| s.edge.is_none());
                bare.then_some("err_ana_no_way")
            }
            What::Load(l) if !l.is_of_structure() => {
                analysis_flow_values::problem(l, solid, supports)
            }
            What::Load(Load::Rotation { .. }) => (!faces().all(round)).then_some("err_ana_no_axis"),
            What::Size(LocalSize {
                divisions: Some(_), ..
            }) => {
                let faces = supports.iter().any(|s| s.edge.is_none());
                faces.then_some("err_ana_count_on_face")
            }
            _ => None,
        }
    }
}

/// What the number in row `key` measures, when it is more than a number.
pub(crate) fn quantity_of(key: &str) -> Option<Quantity> {
    let is = |keys: [&str; 3]| keys.contains(&key);
    if let Some(of_heat) = analysis_heat_values::quantity_of(key) {
        return Some(of_heat);
    }
    if let Some(of_flow) = analysis_flow_values::quantity_of(key) {
        return Some(of_flow);
    }
    Some(match key {
        "f_ana_pressure" => Quantity::Pressure,
        _ if is(LOCKED_STRESS) => Quantity::Pressure,
        "f_ana_normal_force" => Quantity::Force,
        "f_ana_stiff_across" | "f_ana_stiff_along" => Quantity::Stiffness,
        "f_ana_density" => Quantity::Density,
        "f_ana_speed" | bearing_values::SPEED => Quantity::AngularVelocity,
        "f_ana_spin_up" => Quantity::AngularAcceleration,
        "f_ana_warmer" => Quantity::TemperatureDifference,
        _ if is(FORCE) => Quantity::Force,
        _ if is(MOMENT) => Quantity::Moment,
        _ if is(PULL) => Quantity::Acceleration,
        key => return quantity_of_setting(key),
    })
}

fn restraint_rows(r: Restraint, out: &mut Vec<Field>) {
    out.extend(point_rows::switch(r));
    match r {
        Restraint::Point(own) => point_rows::rows(&own, out),
        Restraint::Clamp | Restraint::SurfaceSlider | Restraint::Wheel | Restraint::AsInStudy => {}
        Restraint::Resting { across: None, .. } => {}
        Restraint::ShaftBearing { .. } => bearing_values::rows(r, out),
        Restraint::Directions { axes, values } => {
            let of = SupportAxes::ALL.iter().position(|a| *a == axes);
            out.push(choice("f_ana_axes", SupportAxes::KEYS, of.unwrap_or(0)));
            for (i, v) in values.into_iter().enumerate() {
                out.push(row(HOLD[i], FieldValue::Bool(v.is_some())));
                if let Some(v) = v {
                    out.push(row(MOVE[i], FieldValue::Length(v)));
                }
            }
        }
        Restraint::Elastic { across, along }
        | Restraint::Resting {
            across: Some(across),
            along,
        } => {
            out.push(row("f_ana_stiff_across", FieldValue::Number(across)));
            out.push(row("f_ana_stiff_along", FieldValue::Number(along)));
        }
    }
    if let Some(only) = r.only_presses() {
        out.push(row(ONLY_PRESSES, FieldValue::Bool(only)));
    }
}

fn set_restraint(r: &mut Restraint, key: &str, value: FieldValue) {
    if let (ONLY_PRESSES, FieldValue::Bool(on)) = (key, &value) {
        *r = r.pressing_only(*on);
        return;
    }
    if let (point_rows::FROM_POINT, FieldValue::Bool(on)) = (key, &value) {
        *r = r.from_point(*on);
        return;
    }
    match (r, value) {
        (Restraint::Point(own), value) => point_rows::set(own, key, value),
        (Restraint::Directions { axes, .. }, FieldValue::Choice { selected, .. })
            if key == "f_ana_axes" =>
        {
            *axes = SupportAxes::ALL.get(selected).copied().unwrap_or(*axes);
        }
        (Restraint::Directions { values, .. }, FieldValue::Bool(on)) => {
            if let Some(i) = HOLD.iter().position(|k| *k == key) {
                values[i] = on.then_some(values[i].unwrap_or(0.0));
            }
        }
        (Restraint::Directions { values, .. }, FieldValue::Length(v)) if v.is_finite() => {
            if let Some(i) = MOVE.iter().position(|k| *k == key) {
                values[i] = Some(v);
            }
        }
        (r @ Restraint::ShaftBearing { .. }, value) => bearing_values::set(r, key, value),
        (
            Restraint::Elastic { across, along }
            | Restraint::Resting {
                across: Some(across),
                along,
            },
            FieldValue::Number(v),
        ) if v.is_finite() && v >= 0.0 => match key {
            "f_ana_stiff_across" => *across = v,
            "f_ana_stiff_along" => *along = v,
            _ => {}
        },
        _ => {}
    }
}

fn load_rows(l: Load, supports: &[Support], out: &mut Vec<Field>) {
    match l {
        Load::Pressure(p) => {
            out.push(row("f_ana_pressure", FieldValue::Number(p)));
            out.push(choice("f_ana_pressure_as", PRESSURE_AS, 0));
        }
        Load::NormalForce(f) => {
            out.push(row("f_ana_normal_force", FieldValue::Number(f)));
            out.push(choice("f_ana_pressure_as", PRESSURE_AS, 1));
        }
        Load::DistributedForce(f) | Load::Bearing(f) => numbers(FORCE, f, out),
        Load::Remote {
            force,
            moment,
            at,
            axes,
            follows,
        } => {
            numbers(FORCE, force, out);
            numbers(MOMENT, moment, out);
            point_rows::point_rows(at, out);
            point_rows::axes_rows(axes, out);
            out.push(row(FOLLOWS, FieldValue::Bool(follows)));
        }
        Load::Liquid { density, level, up } => {
            out.push(row("f_ana_density", FieldValue::Number(density)));
            out.push(row("f_ana_level", FieldValue::Length(level)));
            out.push(choice("f_ana_up", DIRECTIONS, direction_index(up)));
        }
        Load::Acceleration(pull) => {
            numbers(PULL, pull, out);
            out.push(row("f_ana_weight", FieldValue::Button { enabled: true }));
        }
        Load::Rotation {
            speed,
            spin_up,
            point,
            direction,
        } => {
            out.push(row("f_ana_speed", FieldValue::Number(speed)));
            out.push(row("f_ana_spin_up", FieldValue::Number(spin_up)));
            // The axis of the face counts when there is one.
            if supports.is_empty() {
                let along = direction_index(direction);
                out.push(choice("f_ana_axis", DIRECTIONS, along));
                lengths(POINT, point, out);
            }
        }
        Load::Temperature(rise) => out.push(row("f_ana_warmer", FieldValue::Number(rise))),
        Load::Form(f) => out.extend(forms::rows(&f.settings)),
        l if l.is_heat() => analysis_heat_values::rows(l, supports, out),
        flow => analysis_flow_values::rows(flow, out),
    }
}

fn set_load(l: &mut Load, key: &str, value: FieldValue) {
    if analysis_heat_values::set(l, key, value) || analysis_flow_values::set(l, key, value) {
        return;
    }
    if let ("f_ana_pressure_as", FieldValue::Choice { selected, .. }) = (key, value) {
        if let Load::Pressure(v) | Load::NormalForce(v) = *l {
            *l = match selected {
                0 => Load::Pressure(v),
                _ => Load::NormalForce(v),
            };
        }
        return;
    }
    let number = match value {
        FieldValue::Number(v) | FieldValue::Length(v) if v.is_finite() => Some(v),
        _ => None,
    };
    match l {
        Load::Form(f) => forms::set(&mut f.settings, key, value),
        Load::Pressure(v) if key == "f_ana_pressure" => *v = number.unwrap_or(*v),
        Load::NormalForce(v) if key == "f_ana_normal_force" => *v = number.unwrap_or(*v),
        Load::Temperature(v) if key == "f_ana_warmer" => *v = number.unwrap_or(*v),
        Load::DistributedForce(f) | Load::Bearing(f) => {
            put(FORCE, key, value, f);
        }
        Load::Acceleration(pull) => {
            put(PULL, key, value, pull);
        }
        Load::Remote {
            force,
            moment,
            at,
            axes,
            follows,
        } => match (key, value) {
            (FOLLOWS, FieldValue::Bool(on)) => *follows = on,
            _ => {
                let _taken = put(FORCE, key, value, force)
                    || put(MOMENT, key, value, moment)
                    || point_rows::set_axes(axes, key, value)
                    || point_rows::set_point(at, key, value);
            }
        },
        Load::Liquid { density, level, up } => match (key, value) {
            ("f_ana_density", _) => *density = number.filter(|v| *v >= 0.0).unwrap_or(*density),
            ("f_ana_level", _) => *level = number.unwrap_or(*level),
            ("f_ana_up", FieldValue::Choice { selected, .. }) if selected < DIRECTIONS.len() => {
                *up = direction(selected);
            }
            _ => {}
        },
        Load::Rotation {
            speed,
            spin_up,
            point,
            direction: along,
        } => match (key, value) {
            ("f_ana_speed", _) => *speed = number.unwrap_or(*speed),
            ("f_ana_spin_up", _) => *spin_up = number.unwrap_or(*spin_up),
            ("f_ana_axis", FieldValue::Choice { selected, .. }) if selected < DIRECTIONS.len() => {
                *along = direction(selected);
            }
            _ => {
                put(POINT, key, value, point);
            }
        },
        _ => {}
    }
}

/// The layers a dialog starts with; the first height comes from the size.
pub(crate) const LAYERS: Layers = Layers {
    first: 1.0,
    growth: 1.4,
    count: 3,
};

/// How many elements a number of them starts with.
const COUNT: Divisions = Divisions {
    count: 10,
    ratio: 1.0,
    short: ShortAt::BothEnds,
};

fn layer_rows(l: Layers, out: &mut Vec<Field>) {
    out.push(row("f_ana_layer_first", FieldValue::Length(l.first)));
    out.push(row("f_ana_layer_growth", FieldValue::Number(l.growth)));
    out.push(row(
        "f_ana_layer_count",
        FieldValue::Integer {
            value: l.count.into(),
            min: 1,
            max: Layers::MOST.into(),
        },
    ));
    out.push(row(
        "f_ana_layer_all",
        FieldValue::Reading {
            value: l.thickness(),
            unit: Unit::Length,
            approx: false,
        },
    ));
}

fn set_layers(l: &mut Layers, key: &str, value: FieldValue) {
    let [least, most] = Layers::GROWTH_LIMITS;
    match (key, value) {
        ("f_ana_layer_first", FieldValue::Length(v)) if v > 0.0 => l.first = v,
        ("f_ana_layer_growth", FieldValue::Number(v)) if (least..=most).contains(&v) => {
            l.growth = v;
        }
        ("f_ana_layer_count", FieldValue::Integer { value, .. }) => {
            l.count = value.clamp(1, Layers::MOST.into()) as u32;
        }
        _ => {}
    }
}

fn size_rows(s: LocalSize, supports: &[Support], out: &mut Vec<Field>) {
    if let Some(join) = s.joined {
        return join_rows::rows(join, out);
    }
    if let Some(s) = s.swept {
        return swept_rows::rows(s, out);
    }
    if let Some(r) = s.rings {
        return ring_rows::rows(r, out);
    }
    if let Some(l) = s.layers {
        return layer_rows(l, out);
    }
    // A number of elements makes sense along edges only.
    if s.divisions.is_some() || supports.iter().any(|s| s.edge.is_some()) {
        let as_count = usize::from(s.divisions.is_some());
        out.push(choice("f_ana_size_as", SIZE_AS, as_count));
    }
    let Some(d) = s.divisions else {
        out.push(row("f_ana_local_size", FieldValue::Length(s.size)));
        return;
    };
    out.push(row(
        "f_ana_count",
        FieldValue::Integer {
            value: d.count.into(),
            min: 1,
            max: LocalSize::MOST.into(),
        },
    ));
    out.push(row("f_ana_ratio", FieldValue::Number(d.ratio)));
    if d.ratio != 1.0 {
        let short = ShortAt::ALL.iter().position(|a| *a == d.short);
        out.push(choice("f_ana_short", ShortAt::KEYS, short.unwrap_or(0)));
    }
}

fn set_size(s: &mut LocalSize, key: &str, value: FieldValue) {
    if s.joined.is_some() {
        return join_rows::set(s, key, value);
    }
    if let Some(own) = &mut s.swept {
        return swept_rows::set(own, key, value);
    }
    if let Some(own) = &mut s.rings {
        return ring_rows::set(own, key, value);
    }
    if let Some(l) = &mut s.layers {
        return set_layers(l, key, value);
    }
    match (key, value, &mut s.divisions) {
        ("f_ana_size_as", FieldValue::Choice { selected, .. }, d) => {
            *d = (selected == 1).then_some(d.unwrap_or(COUNT));
        }
        ("f_ana_local_size", FieldValue::Length(v), _) if v > 0.0 => s.size = v,
        ("f_ana_count", FieldValue::Integer { value, .. }, Some(d)) => {
            d.count = value.clamp(1, LocalSize::MOST.into()) as u32;
        }
        ("f_ana_ratio", FieldValue::Number(v), Some(d)) if (1.0..=100.0).contains(&v) => {
            d.ratio = v;
        }
        ("f_ana_short", FieldValue::Choice { selected, .. }, Some(d)) => {
            d.short = ShortAt::ALL.get(selected).copied().unwrap_or(d.short);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Motion, PointAxes, PointHold};

    /// Every row a dialog shows can be set, and comes back with the value.
    #[test]
    fn a_row_shows_what_was_typed_into_it() {
        let all = [
            What::Restraint(Restraint::Directions {
                axes: SupportAxes::Part,
                values: [Some(0.0); 3],
            }),
            What::Restraint(Restraint::Elastic {
                across: 0.0,
                along: 0.0,
            }),
            What::Load(Load::Pressure(0.0)),
            What::Load(Load::NormalForce(0.0)),
            What::Load(Load::DistributedForce([0.0; 3])),
            What::Load(Load::Bearing([0.0; 3])),
            What::Load(Load::Remote {
                force: [0.0; 3],
                moment: [0.0; 3],
                at: Some([0.0; 3]),
                axes: PointAxes::Turned([0.0; 3]),
                follows: false,
            }),
            What::Restraint(Restraint::Point(PointHold {
                at: Some([0.0; 3]),
                axes: PointAxes::Turned([0.0; 3]),
                motions: [
                    Motion::Driven(0.0),
                    Motion::Elastic(0.0),
                    Motion::Free,
                    Motion::Driven(0.0),
                    Motion::Elastic(0.0),
                    Motion::Free,
                ],
                stiff: false,
                within: Some(1.0),
            })),
            What::Load(Load::Liquid {
                density: 1000.0,
                level: 0.0,
                up: [0.0, 0.0, 1.0],
            }),
            What::Load(Load::Acceleration([0.0; 3])),
            What::Load(Load::Rotation {
                speed: 0.0,
                spin_up: 0.0,
                point: [0.0; 3],
                direction: [0.0, 0.0, 1.0],
            }),
            What::Load(Load::Temperature(0.0)),
            What::Size(LocalSize::of(3.0)),
            What::Size(LocalSize {
                divisions: Some(Divisions {
                    ratio: 2.0,
                    ..COUNT
                }),
                ..LocalSize::of(3.0)
            }),
            What::Size(LocalSize {
                layers: Some(LAYERS),
                ..LocalSize::of(3.0)
            }),
        ];
        for what in all {
            for (i, f) in what.rows(&[]).into_iter().enumerate() {
                let typed = match f.value {
                    // Within the growth of layers too.
                    FieldValue::Number(_) => FieldValue::Number(4.5),
                    FieldValue::Length(_) => FieldValue::Length(7.5),
                    FieldValue::Angle(_) => FieldValue::Angle(0.25),
                    FieldValue::Bool(b) => FieldValue::Bool(!b),
                    FieldValue::Integer { min, max, .. } => FieldValue::Integer {
                        value: 12,
                        min,
                        max,
                    },
                    FieldValue::Choice { options, .. } => FieldValue::Choice {
                        options,
                        selected: 1,
                    },
                    _ => continue,
                };
                let mut changed = what;
                changed.set(f.key, typed);
                let rows = changed.rows(&[]);
                let now = rows.iter().find(|r| r.key == f.key).or(rows.get(i));
                assert_eq!(now.map(|r| r.value), Some(typed), "{what:?} {}", f.key);
            }
        }
    }

    /// Held from a point instead of at every place, and back.
    #[test]
    fn the_directions_go_over_to_a_point_and_back() {
        let at_faces = What::Restraint(Restraint::Directions {
            axes: SupportAxes::Face,
            values: [Some(0.0), None, Some(0.5)],
        });
        let mut own = at_faces;
        own.set("f_ana_from_point", FieldValue::Bool(true));
        let What::Restraint(Restraint::Point(hold)) = own else {
            panic!("{own:?}");
        };
        assert_eq!(hold.axes, PointAxes::Face);
        let (free, held) = (Motion::Free, Motion::Held);
        let by = Motion::Driven(0.5);
        assert_eq!(hold.motions, [held, free, by, free, free, free]);
        own.set("f_ana_from_point", FieldValue::Bool(false));
        assert_eq!(own, at_faces);
    }

    #[test]
    fn a_number_out_of_its_range_is_not_taken() {
        let mut soft = What::Restraint(Restraint::Elastic {
            across: 50.0,
            along: 1.0,
        });
        let before = soft;
        soft.set("f_ana_stiff_across", FieldValue::Number(-1.0));
        soft.set("f_ana_stiff_along", FieldValue::Number(f64::NAN));
        assert_eq!(soft, before);
        let mut size = What::Size(LocalSize::of(2.0));
        size.set("f_ana_local_size", FieldValue::Length(0.0));
        assert_eq!(size, What::Size(LocalSize::of(2.0)));
    }

    #[test]
    fn the_directions_of_a_list_are_the_ones_it_stores() {
        for i in 0..6 {
            assert_eq!(direction_index(direction(i)), i);
        }
    }
}
