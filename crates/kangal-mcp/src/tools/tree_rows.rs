// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rows of the trees that are no features, by name: a group, a parameter,
//! relation, table, rule or check, a material, the product a part is edited
//! in; and in a product's tree the planes, axes and points of its parts
//! (`Shaft.1\xy plane`).

use super::*;
use kangal_core::asm_constraint::ElementRef;
use kangal_core::material::Target;
use kangal_core::params::{ParamId, ParamRef};
use kangal_core::product::{component_at, component_of, view_id, ComponentId};
use kangal_core::workspace::assembly::RowKind;

enum Row {
    /// The product at the top of the tree of a part edited in its place.
    Product,
    Group(u32),
    Parameter(ParamRef),
    Knowledge(ParamId),
    Material(Target),
}

fn row(s: &Workspace, name: &str) -> Option<Row> {
    if s.context_name() == Some(name) {
        return Some(Row::Product);
    }
    let state = &s.cx.doc.state;
    if let Some(g) = state.organisation.groups.iter().find(|g| g.name == name) {
        return Some(Row::Group(g.id));
    }
    let p = &state.parameters;
    if let Some(r) = p.relations.iter().find(|r| r.name == name) {
        return Some(Row::Parameter(r.target.clone()));
    }
    let tables = p.tables.iter().map(|t| (&t.name, t.id));
    let rules = p.rules.iter().map(|r| (&r.name, r.id));
    let checks = p.checks.iter().map(|c| (&c.name, c.id));
    let mut known = tables.chain(rules).chain(checks);
    if let Some((_, id)) = known.find(|(n, _)| *n == name) {
        return Some(Row::Knowledge(id));
    }
    if let Some(target) = material(s, name) {
        return Some(Row::Material(target));
    }
    s.resolve_param(name).map(Row::Parameter)
}

/// The part and the bodies that have a material of their own, with it.
fn materials(s: &Workspace) -> Vec<(Target, String, &str)> {
    let table = &s.cx.doc.state.materials;
    let part = table.part.iter();
    let part = part.map(|m| (Target::Part, "material".to_owned(), m.name.as_str()));
    let bodies = table.bodies.iter().map(|b| {
        let row = format!("{}\\material", state::feature_name(s, b.body));
        (Target::Body(b.body), row, b.material.name.as_str())
    });
    part.chain(bodies).collect()
}

/// `why` nothing is called so, with the rows that are no features and could
/// have been named: for a double-click (`opens`) or a click.
pub(super) fn refused(s: &Workspace, why: String, opens: bool) -> String {
    const NAMED: usize = 30;
    let state = &s.cx.doc.state;
    let mut rows: Vec<String> = Vec::new();
    rows.extend(state.organisation.groups.iter().map(|g| g.name.clone()));
    if opens {
        let p = &state.parameters;
        rows.extend(s.context_name().map(str::to_owned));
        rows.extend(materials(s).into_iter().map(|m| m.1));
        rows.extend(p.tables.iter().map(|t| t.name.clone()));
        rows.extend(p.rules.iter().map(|r| r.name.clone()));
        rows.extend(p.checks.iter().map(|c| c.name.clone()));
        rows.extend(p.relations.iter().map(|r| r.name.clone()));
        rows.extend(p.user.iter().map(|u| u.name.clone()));
    }
    let more = if rows.len() > NAMED { ", ..." } else { "" };
    rows.truncate(NAMED);
    match rows.is_empty() {
        true => why,
        false => format!("{why}; other rows: {}{more}", rows.join(", ")),
    }
}

/// `material`: that of the part; `PartBody\material`: that of a body; or its
/// own name, as the tree shows it.
fn material(s: &Workspace, name: &str) -> Option<Target> {
    if let Some((target, ..)) = materials(s).into_iter().find(|m| m.2 == name) {
        return Some(target);
    }
    let is_it = |text: &str| text.eq_ignore_ascii_case("material");
    let target = match name.rsplit_once('\\') {
        None if is_it(name) => Target::Part,
        Some((body, last)) if is_it(last) => Target::Body(feature(s, Some(&json!(body))).ok()?),
        _ => return None,
    };
    s.cx.doc.state.materials.own(target).map(|_| target)
}

/// A double-click on the row called `name`; none: there is no such row.
pub(super) fn open(s: &mut Workspace, name: &str) -> Option<Result<Vec<String>, String>> {
    let row = row(s, name)?;
    if matches!(row, Row::Product) {
        let left = s.leave_context();
        return Some(match left {
            true => Ok(vec![format!("back in {name}")]),
            false => Err(format!("{name} is not open")),
        });
    }
    s.cancel();
    let opened = match row {
        Row::Product => true,
        Row::Group(id) => s.edit_group(id),
        Row::Parameter(target) => s.edit_parameter(&target),
        Row::Knowledge(id) => s.edit_knowledge(id),
        Row::Material(target) => {
            s.edit_material(target);
            s.active_id() == Some("apply_material")
        }
    };
    Some(match opened {
        true => Ok(vec![]),
        false => Err(format!("'{name}' cannot be edited now")),
    })
}

/// A click on the row called `name` that is no feature: a group's members
/// are selected, a plane, axis or point of a part goes to the constraint
/// that waits for one, or stands for its component. False: no such row.
pub(super) fn click(s: &mut Workspace, name: &str, additive: bool) -> bool {
    if let Some(element) = element(s, name) {
        if !s.pick_element(&element) && s.error.is_none() {
            s.click(view_id(element.component, 0), additive);
        }
        return true;
    }
    let groups = &s.cx.doc.state.organisation.groups;
    let group = groups.iter().find(|g| g.name == name).map(|g| g.id);
    if let Some(id) = group {
        s.click_group(id, additive);
    }
    group.is_some()
}

/// The planes, axes and points of the parts in the tree of the active
/// product, by name: `Shaft.1\xy plane`, `Gears.1\Shaft.1\Axis System.1\X
/// Axis`.
fn elements(s: &Workspace) -> Vec<(String, ElementRef)> {
    let mut out = Vec::new();
    // The components from the top down to the row, with their depth.
    let mut above: Vec<(usize, String)> = Vec::new();
    // The feature whose rows these are.
    let mut of: Option<(RowKind, usize, String)> = None;
    for row in s.product_tree() {
        if let Some(names) = &row.names {
            above.retain(|(depth, _)| *depth < row.depth);
            above.push((row.depth, names.instance.clone()));
            continue;
        }
        if !matches!(row.kind, RowKind::Feature { .. }) {
            continue;
        }
        let part = above.iter().map(|(_, name)| name.as_str());
        let part = part.collect::<Vec<_>>().join("\\");
        let below = of.as_ref();
        let below = below.filter(|(kind, depth, _)| *kind == row.kind && row.depth > *depth);
        let name = match below {
            Some((_, _, feature)) => format!("{part}\\{feature}\\{}", row.text),
            None => format!("{part}\\{}", row.text),
        };
        if below.is_none() {
            of = Some((row.kind, row.depth, row.text.clone()));
        }
        out.extend(row.element().map(|element| (name, element)));
    }
    out
}

pub(super) fn element(s: &Workspace, name: &str) -> Option<ElementRef> {
    if !s.is_product() || !name.contains('\\') {
        return None;
    }
    let mut all = elements(s);
    let at = all.iter().position(|(n, _)| n == name);
    let at = at.or_else(|| all.iter().position(|(n, _)| n.eq_ignore_ascii_case(name)));
    at.map(|at| all.swap_remove(at).1)
}

/// The names of those of component `of`.
pub(super) fn element_names(s: &Workspace, of: &Value) -> Result<Vec<String>, String> {
    let of = components(s, &json!([of]))?[0];
    let all = elements(s).into_iter();
    let own = all.filter(|(_, e)| e.component == of);
    Ok(own.map(|(name, _)| name).collect())
}

/// The components of the active product that `list` names.
pub(super) fn components(s: &Workspace, list: &Value) -> Result<Vec<ComponentId>, String> {
    let names = list.as_array().filter(|l| !l.is_empty());
    let names = names.ok_or("a list of components is needed")?;
    let product = s.cx.doc.product().ok_or("the document is not a product")?;
    let one = |name: &Value| {
        let item = feature(s, Some(name))?;
        match component_at(product, item) {
            Some(_) => Ok(component_of(item)),
            None => Err(format!(
                "{name} is no component; list_components gives them"
            )),
        }
    };
    names.iter().map(one).collect()
}
