// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a call names in an analysis (docs/design/analysis-bodies.md): a
//! solid of the analysed part or product, or a row of the tree.

use super::*;

/// The solid or tree row with this name or id.
pub(super) fn analysed(s: &Session, value: Option<&Value>) -> Result<FeatureId, String> {
    let rows = s.analysis_tree();
    let source = s.cx.analysis.source.as_ref();
    let solids = source.map_or(&[][..], |s| s.placed());
    let by_id = |id: u64| {
        let ids = solids.iter().map(|p| p.shown);
        let mut ids = ids.chain(rows.iter().filter_map(|r| r.item));
        ids.find(|f| f.0 == id)
    };
    // A row says more than its name: `Clamp.1 : ...`.
    let named = |text: &str, name: &str| text.split(" : ").next() == Some(name);
    let by_name = |name: &str| {
        let solid = solids.iter().find(|p| p.name == name);
        let row = || {
            rows.iter()
                .find(|r| r.item.is_some() && named(&r.text, name))
        };
        solid.map(|p| p.shown).or_else(|| row()?.item)
    };
    let found = match value {
        Some(Value::Number(n)) => n.as_u64().and_then(by_id),
        Some(Value::String(name)) => by_name(name).or_else(|| by_id(id_text(name)?)),
        _ => return Err("'feature' must be a name or id".into()),
    };
    found.ok_or_else(|| {
        let names: Vec<&str> = solids.iter().map(|p| p.name.as_str()).collect();
        format!(
            "no solid or tree row with this name or id; solids: {}; the rows are in \
             get_state's analysis.tree",
            names.join(", ")
        )
    })
}
