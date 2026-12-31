// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks of the graphs on the map: no command makes them, so a search
//! among the commands does not find "axial compressor". A row says which
//! graph has the block and how it gets there.

use super::words::{asked, count, known_in, weight};
use kangal_core::artisan::engine::node::{NodeDef, PortSpec};
use kangal_core::artisan::engine::Registry;
use serde_json::{json, Value};

/// One kind of graph.
struct Graph {
    name: &'static str,
    /// What has to be there before the edit.
    first: &'static str,
    tool: &'static str,
    blocks: fn() -> &'static Registry,
}

static GRAPHS: [Graph; 3] = [
    Graph {
        name: "design graph",
        first: "a design graph in front (new_document {\"kind\": \"graph\"})",
        tool: "graph_edit",
        blocks: || kangal_core::registry::registry().graph_blocks().registry(),
    },
    Graph {
        name: "Artisan",
        first: "an Artisan graph in a part (artisan_create)",
        tool: "artisan_edit",
        blocks: kangal_core::artisan::registry,
    },
    Graph {
        name: "block diagram",
        first: "an analysis with a Blocks over Time study (ana_case_blocks)",
        tool: "graph_edit",
        blocks: kangal_core::diagram::registry,
    },
];

/// A block of the first graph that has it.
pub struct Block {
    pub def: &'static NodeDef,
    graph: &'static Graph,
}

fn all() -> Vec<Block> {
    let mut out: Vec<Block> = Vec::new();
    for graph in &GRAPHS {
        for def in (graph.blocks)().defs() {
            if !out.iter().any(|b| b.def.id == def.id) {
                out.push(Block { def, graph });
            }
        }
    }
    out
}

impl Block {
    /// The call that puts it into its graph.
    fn how(&self) -> String {
        let edit = json!({"edits": [{"edit": "add_node", "type": self.def.id, "at": [0, 0]}]});
        format!("{} {edit}; needs {}", self.graph.tool, self.graph.first)
    }

    pub fn json(&self) -> Value {
        json!({
            "type": self.def.id,
            "name": self.def.title,
            "summary": self.def.summary,
            "in": self.graph.name,
            "how": self.how(),
        })
    }

    pub fn line(&self) -> String {
        format!(
            "- {} ({}, {}): {}\n",
            self.def.id, self.def.title, self.graph.name, self.def.summary
        )
    }
}

/// The blocks that fit `text`, best first, at most `most`.
pub fn blocks_for(text: &str, most: usize) -> Vec<Block> {
    let all = all();
    // The id without its version: `sizing.axial_compressor@1`.
    let names = |d: &NodeDef| {
        let id = d.id.split('@').next().unwrap_or(d.id);
        format!("{} {}", id.replace(['.', '_'], " "), d.title)
    };
    let texts: Vec<[String; 2]> = (all.iter())
        .map(|b| [names(b.def), b.def.summary.to_owned()])
        .collect();
    let asked = known_in(asked(text), &texts);
    let worth: usize = asked.iter().map(|w| weight(w)).sum();
    let mut found: Vec<(usize, Block)> = (all.into_iter().zip(&texts))
        .filter_map(|(b, [name, summary])| {
            let (by_name, by_all) = (
                count(&asked, name),
                count(&asked, &format!("{name} {summary}")),
            );
            // Its name has one of the words, and most of them are told of it.
            let fits = by_name > 0 && 3 * by_all >= 2 * worth;
            fits.then_some((2 * by_name + by_all, b))
        })
        .collect();
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    found.into_iter().take(most).map(|f| f.1).collect()
}

/// The page of the block `id`.
pub fn block_page(id: &str) -> Option<String> {
    let block = all().into_iter().find(|b| b.def.id == id)?;
    let port = |p: &PortSpec| format!("- {}: {}\n", p.name, p.summary);
    let ports = |list: &[PortSpec]| list.iter().map(port).collect::<String>();
    let def = block.def;
    let options: String = (def.options.iter())
        .map(|o| format!("- {}: {}\n", o.name, o.summary))
        .collect();
    let mut out = format!(
        "# {} ({id})\n\nA block of the {} graphs. {}\n\nCall: {}\n",
        def.title,
        block.graph.name,
        def.summary,
        block.how()
    );
    for (title, rows) in [
        ("Inputs", ports(&def.inputs)),
        ("Outputs", ports(&def.outputs)),
        ("Options", options),
    ] {
        if !rows.is_empty() {
            out += &format!("\n{title}:\n{rows}");
        }
    }
    Some(out)
}
