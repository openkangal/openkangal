// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a macro reads of the model: features and their parts, parameters,
//! measures, what is selected. Lengths are in mm, angles in degrees.

use crate::names::{feature, map};
use kangal_core::doc::{Feature, FeatureId};
use kangal_core::kernel::brep::Solid;
use kangal_core::params::{ParamKind, ParamRef};
use kangal_core::session::Session;
use kangal_script::Value;

fn find(s: &Session, id: u64) -> Result<&Feature, String> {
    s.cx.doc
        .feature(FeatureId(id))
        .ok_or_else(|| "this feature is not in the document any more".into())
}

pub(crate) fn name(s: &Session, id: u64) -> String {
    find(s, id).map_or_else(|_| format!("object {id}"), |f| f.name.clone())
}

/// Part `part` of feature `id`: `feature.name`.
pub(crate) fn part(s: &Session, id: u64, part: &str) -> Result<Value, String> {
    let f = find(s, id)?;
    Ok(match part {
        "name" => Value::from(f.name.as_str()),
        "kind" => Value::from(f.kind.tag()),
        "id" => Value::Number(id as f64),
        "hidden" => Value::Bool(f.hidden),
        "active" => Value::Bool(!f.deactivated),
        "failed" => Value::Bool(s.cx.build.failed(f.id)),
        // Why it failed or what it warns of; nil when all is well.
        "message" => {
            s.cx.build
                .error_text(s.lang, f.id)
                .map_or(Value::Nil, Value::text)
        }
        // The body whose solid it is in, for `measure`: of a body that was added
        // to another one, that other one. Nil when there is none.
        "solid" => match solid_of(s, f) {
            Some(_) => feature(s.cx.build.home(f.id).0),
            None => Value::Nil,
        },
        _ => {
            return Err(format!(
                "a feature has name, kind, id, hidden, active, failed, message and solid, no {part}"
            ))
        }
    })
}

/// The `n`th feature called `name`, from 1.
pub(crate) fn named(s: &Session, name: &str, n: usize) -> Result<Value, String> {
    let mut alike = s.cx.doc.state.features.iter().filter(|f| f.name == name);
    match alike.nth(n.saturating_sub(1)) {
        Some(f) => Ok(feature(f.id.0)),
        None if n > 1 => Err(format!("there are not {n} features called {name}")),
        None => Err(format!("there is no feature called {name}")),
    }
}

/// Every feature, or those of one kind, in the order of the tree.
pub(crate) fn features(s: &Session, kind: Option<&str>) -> Result<Value, String> {
    let all = s.cx.doc.state.features.iter();
    let of_kind = all.filter(|f| kind.is_none_or(|k| f.kind.tag() == k));
    Value::list(of_kind.map(|f| feature(f.id.0)).collect())
}

pub(crate) fn selected(s: &Session) -> Result<Value, String> {
    Value::list(s.cx.selected_features().map(|id| feature(id.0)).collect())
}

fn parameter(s: &Session, name: &str) -> Result<(ParamRef, f64, ParamKind), String> {
    let missing = || format!("there is no parameter called {name}");
    let target = s.resolve_param(name).ok_or_else(missing)?;
    let (value, kind) = s.cx.doc.param_value(&target).ok_or_else(missing)?;
    Ok((target, value, kind))
}

pub(crate) fn parameter_value(s: &Session, name: &str) -> Result<Value, String> {
    let (_, value, kind) = parameter(s, name)?;
    Ok(Value::Number(shown(value, kind)))
}

/// The parameter `name` and the stored form of `value` for it.
pub(crate) fn parameter_target(
    s: &Session,
    name: &str,
    value: f64,
) -> Result<(ParamRef, f64), String> {
    let (target, _, kind) = parameter(s, name)?;
    let stored = if kind == ParamKind::Angle {
        value.to_radians()
    } else {
        value
    };
    Ok((target, stored))
}

/// Angles in degrees.
fn shown(value: f64, kind: ParamKind) -> f64 {
    if kind == ParamKind::Angle {
        crate::rows::degrees(value)
    } else {
        value
    }
}

pub(crate) fn parameters(s: &Session) -> Result<Value, String> {
    let rows = s.param_rows();
    Value::list(rows.iter().map(|r| Value::from(r.name.as_str())).collect())
}

/// The solid feature `f` is in, unless it is a mesh, a surface or a curve.
fn solid_of<'s>(s: &'s Session, f: &Feature) -> Option<&'s Solid> {
    let shape = s.cx.build.shape(f.id).filter(|b| !b.is_mesh())?;
    Some(&shape.solid)
        .filter(|b| !b.faces.is_empty() && kangal_core::measure::solid_properties(b).is_some())
}

/// `name`, or with a number behind it when a feature has that name already.
pub(crate) fn free_name(s: &Session, name: &str) -> Result<Value, String> {
    Ok(Value::text(s.free_feature_name(name)))
}

/// Volume (mm³), area (mm²), centre, box along the axes and mass (kg; nil
/// without a material) of the solid feature `id` is in.
pub(crate) fn measure(s: &Session, id: u64) -> Result<Value, String> {
    let f = find(s, id)?;
    let none = || format!("{} has no solid to measure", f.name);
    let solid = solid_of(s, f).ok_or_else(none)?;
    let p = kangal_core::measure::solid_properties(solid).ok_or_else(none)?;
    let point = |p: [f64; 3]| Value::list(p.map(Value::Number).to_vec());
    let (low, high) = kangal_core::body::extents(solid).ok_or_else(none)?;
    // Without the last digits of the search: 0 stays 0. `+ 0.0`: not -0.
    let clean = |p: [f64; 3]| p.map(|v| (v * 1e9).round() / 1e9 + 0.0);
    let doc = &s.cx.doc;
    let body = s.cx.build.home(f.id);
    let (density, known) = kangal_core::material::density_of(doc, body);
    let mass = known.then_some(Value::Number(p.volume * density));
    map(vec![
        ("volume", Value::Number(p.volume)),
        ("area", Value::Number(p.area)),
        ("centre", point(p.centroid.to_array())?),
        ("low", point(clean(low.to_array()))?),
        ("high", point(clean(high.to_array()))?),
        ("mass", mass.unwrap_or(Value::Nil)),
    ])
}
