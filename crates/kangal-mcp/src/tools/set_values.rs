// SPDX-License-Identifier: AGPL-3.0-or-later
//! `set_parameter`: the value of one parameter, or of several at once, which
//! are checked together and computed once (docs/design/mcp.md §4).

use super::*;
use kangal_core::params::ParamRef;
use kangal_core::session_params::Typed;

pub(super) fn set_parameter(s: &mut Workspace, args: &Args) -> Result<Vec<String>, String> {
    let given = |key: &str| args.get(key).filter(|v| !v.is_null());
    let asked: Vec<(&str, &Value)> = match (given("values"), given("parameter")) {
        (Some(_), Some(_)) => {
            return Err("give 'parameter' and 'value', or 'values', not both".into())
        }
        (Some(v), None) => {
            let v = v.as_object().filter(|v| !v.is_empty());
            let v = v.ok_or("'values' is an object: {\"Height\": 1700, \"Twist\": 150}")?;
            v.iter().map(|(name, v)| (name.as_str(), v)).collect()
        }
        _ => {
            let value = args
                .get("value")
                .ok_or("'value' is a number or a formula")?;
            vec![(string(args, "parameter")?, value)]
        }
    };
    let is_one = asked.len() == 1;
    let mut values: Vec<(ParamRef, Typed)> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    for (name, value) in asked.iter().copied() {
        match read(s, name, value) {
            Ok((target, _)) if values.iter().any(|v| v.0 == target) => {
                refused.push(format!("{name}: it is given twice"));
            }
            Ok(one) => values.push(one),
            Err(e) if is_one => return Err(e),
            Err(e) => refused.push(format!("{name}: {e}")),
        }
    }
    if refused.is_empty() {
        let lang = s.lang;
        if let Err(errors) = s.set_parameters(&values) {
            for (target, e) in errors {
                if is_one {
                    return Err(e.text(lang));
                }
                let label = s.cx.doc.param_label(&target);
                refused.push(format!("{label}: {}", e.text(lang)));
            }
        }
    }
    if !refused.is_empty() {
        return Err(format!("nothing was set. {}", refused.join("; ")));
    }
    let now = |(target, _): &(ParamRef, Typed)| {
        format!(
            "{} is now {}",
            s.cx.doc.param_label(target),
            state::param_text(s, target)
        )
    };
    let style = s.number_format().style;
    let texts = asked.iter().filter_map(|(_, v)| v.as_str());
    let twofold = texts.filter_map(|t| Some(style.two_ways(t)?.text(s.lang)));
    Ok(values.iter().map(now).chain(twofold).collect())
}

/// The parameter called `name`, and what `value` says for it.
fn read(s: &Workspace, name: &str, value: &Value) -> Result<(ParamRef, Typed), String> {
    let target = parameter(s, name)?;
    let kind = s.cx.doc.param_value(&target).map(|p| p.1);
    let kind = kind.unwrap_or_default();
    let typed = match value {
        Value::String(text) => s.read_typed(kind, text).map_err(|e| e.text(s.lang))?,
        Value::Bool(yes) => {
            let word = if *yes { "yes" } else { "no" };
            s.read_typed(kind, word).map_err(|e| e.text(s.lang))?
        }
        _ => {
            let v = value.as_f64().filter(|v| v.is_finite());
            let v = v.ok_or("'value' is a number or a formula")?;
            Typed::Value(state::param_from_number(kind, v))
        }
    };
    Ok((target, typed))
}
