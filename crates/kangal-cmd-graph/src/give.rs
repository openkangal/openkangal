// SPDX-License-Identifier: AGPL-3.0-or-later
//! Giving a design to the model: the values of a round go into the open
//! documents, one undo step. Nothing else of a graph ever changes them.

use crate::command::Cx;
use crate::design_loop::DesignLoop;
use crate::documents::factor;
use crate::graph_source::Sources;
use crate::units::NumberFormat;
use crate::workspace::design_trial::DesignChange;
use kangal_artisan::Value;

/// What round `i` gives the documents, in their units.
pub(crate) fn changes(
    graph: &DesignLoop,
    sources: &Sources,
    i: usize,
) -> Result<Vec<DesignChange>, &'static str> {
    let round = graph.history.rounds.get(i).ok_or("err_graph_no_design")?;
    let mut out = Vec::new();
    for (id, value) in &round.design {
        let node = graph.graph.graph().node(*id).ok_or("err_graph_changed")?;
        let of = node
            .options
            .get("of")
            .map_or_else(String::new, Value::to_string);
        let (doc, dimension) = sources.dimension(&of).ok_or("err_ana_design_closed")?;
        let kind = doc.param_value(&dimension.parameter);
        let kind = kind.ok_or("err_ana_design_value")?.1;
        out.push(DesignChange {
            document: dimension.document,
            parameter: dimension.parameter,
            value: value / factor(kind),
        });
    }
    match out.is_empty() {
        true => Err("err_graph_no_design"),
        false => Ok(out),
    }
}

/// `Bracket\Pad.1\...: 4 mm to 9.8 mm`, a line for each change.
pub(crate) fn described(changes: &[DesignChange], sources: &Sources, f: &NumberFormat) -> String {
    let line = |c: &DesignChange| {
        let key = crate::design_loop::DimensionRef {
            document: c.document.clone(),
            parameter: c.parameter.clone(),
        };
        let (doc, _) = sources.dimension(&key.to_string())?;
        let (now, kind) = doc.param_value(&c.parameter)?;
        let name = format!("{}\\{}", doc.state.name, doc.param_label(&c.parameter));
        let [now, next] = [now, c.value].map(|v| f.param_text(kind, v));
        Some(format!("{name}: {now} to {next}"))
    };
    changes
        .iter()
        .filter_map(line)
        .collect::<Vec<_>>()
        .join("\n")
}

/// Asks the workspace to give round `i` to the model.
pub(crate) fn give(cx: &mut Cx, i: usize) -> Result<(), &'static str> {
    let graph = cx.doc.design_loop().ok_or("err_graph_only")?;
    let changes = changes(graph, &cx.graph, i)?;
    cx.note = Some(("note_graph_given", (i + 1).to_string()));
    cx.analysis.design_changes = changes;
    Ok(())
}
