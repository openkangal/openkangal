// SPDX-License-Identifier: AGPL-3.0-or-later
//! Everything a parameter study can vary (docs/design/parameter-study.md,
//! "What can be varied"): the parameters of the design, the numbers of the
//! analysis and its materials, with their names, what they are now and how
//! their values are written.

use crate::analysis::{
    is_material, Analysis, MeshPart, ParameterStudy, Reads, Varied, VariedValues, SIZE,
};
use crate::analysis_case::size_of;
use crate::analysis_source::Source;
use crate::analysis_state::material;
use crate::design_bench::Materials;
use crate::doc::FeatureId;
use crate::params::{ParamKind, ParamRef};
use crate::units::{NumberFormat, Quantity};

/// Something that can be varied.
pub(crate) struct Input {
    /// Empty: it is of the analysis itself.
    pub(crate) document: String,
    /// `Flange: Thickness` in a product.
    pub(crate) name: String,
    pub(crate) parameter: ParamRef,
    pub(crate) kind: ParamKind,
    pub(crate) quantity: Quantity,
    pub(crate) now: Now,
}

/// What an input is in the design as it is.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Now {
    Value(f64),
    /// The name of a material; empty: none is known.
    Material(String),
}

impl Input {
    pub(crate) fn is(&self, v: &Varied) -> bool {
        v.document == self.document && v.parameter == self.parameter
    }
}

/// The element size `mesh` has by itself, when it has none of its own and is
/// not that of several bodies.
fn size_by_itself(a: &Analysis, source: &Source, mesh: &MeshPart) -> Option<f64> {
    if mesh.size.is_some() || !a.bodies.is_empty() {
        return None;
    }
    Some(size_of(mesh, source.solid(mesh.body)?))
}

/// The name of the material at `at` as the design is.
fn material_now(a: &Analysis, source: &Source, at: &ParamRef) -> String {
    if let Some(own) = a.material_at(at) {
        return own.name.clone();
    }
    let item = at.feature_id().map_or(0, |f| f.0);
    let of_study = (a.study(item)).and_then(|s| material(a, s, source));
    if let Some(m) = of_study {
        return m.name.clone();
    }
    let body = a.body(item).and_then(|b| source.material(b.shown()));
    body.map_or_else(String::new, |m| m.name.clone())
}

/// All that can be varied: the parameters of the design first, then the
/// numbers of the analysis, then its materials.
pub(crate) fn all(a: &Analysis, source: Option<&Source>) -> Vec<Input> {
    let several = source.is_some_and(|s| s.designs.len() > 1);
    let rows = source.map_or_else(Vec::new, Source::free_params);
    let of_design = rows.into_iter().map(|(document, row)| Input {
        document: document.meta.id.clone(),
        name: match several {
            true => format!("{}: {}", document.state.name, row.name),
            false => row.name,
        },
        parameter: row.target,
        kind: row.kind,
        quantity: row.kind.quantity(),
        now: Now::Value(row.value),
    });
    let mut out: Vec<Input> = of_design.collect();
    out.extend(a.own_numbers().into_iter().map(|n| Input {
        document: String::new(),
        name: n.row.name,
        parameter: n.row.target,
        kind: n.row.kind,
        quantity: n.quantity,
        now: Now::Value(n.row.value),
    }));
    let Some(source) = source else { return out };
    for m in &a.meshes {
        if let Some(size) = size_by_itself(a, source, m) {
            out.push(Input {
                document: String::new(),
                name: format!("{}\\element size", m.name),
                parameter: ParamRef::feature(FeatureId(m.id), SIZE),
                kind: ParamKind::Length,
                quantity: Quantity::Length,
                now: Now::Value(size),
            });
        }
    }
    out.extend(a.material_places().into_iter().map(|(at, name)| Input {
        document: String::new(),
        name,
        now: Now::Material(material_now(a, source, &at)),
        parameter: at,
        kind: ParamKind::Integer,
        quantity: Quantity::Real,
    }));
    out
}

/// What a design has now where `v` would put a value; of a material its place
/// in the list, none when it is not in it.
pub(crate) fn value_now(a: &Analysis, source: &Source, v: &Varied) -> Option<f64> {
    if !v.document.is_empty() {
        return source.value_now(&v.document, &v.parameter);
    }
    if is_material(&v.parameter) {
        let VariedValues::Materials(all) = &v.values else {
            return None;
        };
        let name = material_now(a, source, &v.parameter);
        return all.iter().position(|m| m.name == name).map(|i| i as f64);
    }
    let own = a.own_number(&v.parameter).map(|n| n.0);
    own.or_else(|| {
        let mut meshes = a.meshes.iter();
        let mesh = meshes.find(|m| v.parameter == ParamRef::feature(FeatureId(m.id), SIZE))?;
        size_by_itself(a, source, mesh)
    })
}

/// The same in words.
pub(crate) fn now_text(a: &Analysis, source: &Source, v: &Varied, f: &NumberFormat) -> String {
    let shown = match v.document.is_empty() && is_material(&v.parameter) {
        true => material_now(a, source, &v.parameter),
        false => {
            value_now(a, source, v).map_or_else(String::new, |now| f.text(a.quantity_of(v), now))
        }
    };
    if shown.is_empty() {
        return "-".to_owned();
    }
    shown
}

/// The materials the inputs of `study` choose from.
pub(crate) fn materials_of(study: &ParameterStudy) -> Materials {
    let own = study.varied.iter().filter_map(|v| match &v.values {
        VariedValues::Materials(all) => Some((v.parameter.clone(), all.clone())),
        _ => None,
    });
    own.collect()
}

/// What a parameter is called where there is little room: `Pad.1 Length`.
pub(crate) fn short_name(v: &Varied) -> String {
    let mut parts = v.name.split('\\');
    let first = parts.next().unwrap_or_default();
    parts
        .next_back()
        .map_or(first.to_owned(), |last| format!("{first} {last}"))
}

/// The value of `v` in a design as it is shown, with its unit.
pub(crate) fn value_text(a: &Analysis, v: &Varied, value: f64, f: &NumberFormat) -> String {
    match &v.values {
        VariedValues::Materials(all) => {
            let own = all.get(value as usize);
            own.map_or_else(|| "?".to_owned(), |m| m.name.clone())
        }
        _ => f.text(a.quantity_of(v), value),
    }
}

/// The input of `study` called `name`, for a formula or the head of a table:
/// its full or its short name, whatever the case of its letters.
pub(crate) fn named<'s>(study: &'s ParameterStudy, name: &str) -> Option<(usize, &'s Varied)> {
    let name = name.trim().to_lowercase();
    let mut all = study.varied.iter().enumerate();
    all.find(|(_, v)| v.name.to_lowercase() == name || short_name(v).to_lowercase() == name)
}

/// What a formula reads of `v`.
pub(crate) fn read_as(v: &Varied) -> Reads {
    Reads::Input {
        document: v.document.clone(),
        parameter: v.parameter.clone(),
    }
}
