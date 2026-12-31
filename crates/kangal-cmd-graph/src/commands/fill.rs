// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fill Inputs: every block that names something in the documents, with
//! what it names, and what else it could: how a template, or a graph made
//! for another part, is put to work.

use crate::artisan::ArtisanEdit;
use crate::artisan_report::Choice;
use crate::builder;
use crate::chain::{condition, study_block};
use crate::choices;
use crate::command::{Command, Cx, Field, FieldValue, Flow, ListRow, Request, RowSign};
use crate::design_loop::{DesignLoop, RESULT, STUDY};
use crate::graph_source::Sources;
use crate::i18n::{tr, Lang};
use crate::table::text_row;
use crate::words::stands_for;
use kangal_artisan::{Node, NodeId, Value};
use kangal_loop::VARIABLE;
use std::collections::BTreeMap;

const INPUTS: &str = "f_graph_inputs";
const CHOICES: &str = "f_graph_input_choices";

/// The setting in which a block of this type names something.
pub(crate) fn names_with(ty: &str) -> Option<&'static str> {
    match ty {
        VARIABLE => Some("of"),
        condition::VALUE | condition::OVER_TIME => Some(condition::OF),
        ty if ty == RESULT || study_block::is_study(ty) => Some(STUDY),
        _ => None,
    }
}

struct Input {
    node: NodeId,
    option: &'static str,
    /// The name of the block, or its type.
    name: String,
    choices: Vec<Choice>,
}

#[derive(Default)]
pub struct Fill {
    inputs: Vec<Input>,
    /// What each is to name.
    chosen: BTreeMap<NodeId, String>,
    row: Option<usize>,
    lang: Lang,
}

impl Fill {
    fn read(&mut self, own: &DesignLoop, sources: &Sources) {
        let input = |n: &Node| {
            let option = names_with(&n.ty)?;
            let given = own.graph.blocks.layout.names.get(&n.id).cloned();
            let title = || {
                let registry = crate::registry::registry().graph_blocks().registry();
                registry.get(&n.ty).map(|d| format!("{} {}", d.title, n.id))
            };
            Some(Input {
                node: n.id,
                option,
                name: given.or_else(title)?,
                choices: choices::of(sources, self.lang, n, option),
            })
        };
        self.inputs = own.graph.graph().nodes.iter().filter_map(input).collect();
    }

    fn chosen_name<'a>(&self, i: &'a Input) -> Option<&'a str> {
        let own = self.chosen.get(&i.node)?;
        let found = i.choices.iter().find(|c| c.value == *own);
        found.map(|c| c.name.as_str())
    }

    fn open(&self) -> Option<&Input> {
        self.inputs.get(self.row?)
    }
}

impl Command for Fill {
    fn id(&self) -> &'static str {
        "graph_fill"
    }

    fn prompt(&self) -> &'static str {
        "prompt_graph_fill"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.lang = cx.options.language;
        let own = cx.doc.design_loop().ok_or("err_graph_only")?;
        for n in &own.graph.graph().nodes {
            let named = names_with(&n.ty).and_then(|o| n.options.get(o));
            if let Some(named) = named.filter(|_| stands_for(n, &cx.graph).is_some()) {
                self.chosen.insert(n.id, named.to_string());
            }
        }
        self.read(own, &cx.graph);
        // The first that is still open, to go on with.
        let open = |i: &Input| !self.chosen.contains_key(&i.node);
        self.row = self.inputs.iter().position(open);
        Ok(Flow::Continue)
    }

    fn sync(&mut self, cx: &mut Cx) {
        if let Some(own) = cx.doc.design_loop() {
            self.read(own, &cx.graph);
        }
    }

    fn fields(&self) -> Vec<Field> {
        if self.inputs.is_empty() {
            return vec![Field {
                key: "f_graph_note",
                value: FieldValue::Info("graph_no_inputs"),
            }];
        }
        let mut out = vec![Field {
            key: INPUTS,
            value: FieldValue::List {
                rows: self.inputs.len(),
                selected: self.row,
            },
        }];
        if let Some(own) = self.open() {
            let now = self.chosen.get(&own.node);
            let value = match own.choices.len() {
                0 => FieldValue::Info("graph_no_choices"),
                rows => FieldValue::List {
                    rows,
                    selected: own.choices.iter().position(|c| Some(&c.value) == now),
                },
            };
            out.push(Field {
                key: CHOICES,
                value,
            });
        }
        out
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        if key == CHOICES {
            let own = self.open().map_or(&[][..], |i| &i.choices);
            return own.iter().map(|c| text_row(c.name.clone())).collect();
        }
        let text = |i: &Input| {
            let now = self.chosen_name(i);
            let now = now.unwrap_or_else(|| tr(self.lang, "graph_input_open"));
            text_row(format!("{}: {now}", i.name))
        };
        self.inputs.iter().map(text).collect()
    }

    fn list_sign(&self, key: &str, row: usize) -> Option<RowSign> {
        let own = self.inputs.get(row).filter(|_| key == INPUTS)?;
        self.chosen_name(own).map(|_| RowSign::Chosen)
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        if key == INPUTS {
            self.row = row;
            return;
        }
        let picked = self.open().and_then(|own| {
            let choice = own.choices.get(row?)?;
            Some((own.node, choice.value.clone()))
        });
        if let Some((node, value)) = picked {
            self.chosen.insert(node, value);
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let own = cx.doc.design_loop().ok_or("err_graph_only")?;
        let mut changes = Vec::new();
        for i in &self.inputs {
            let now = own.graph.graph().node(i.node);
            let now = now.and_then(|n| n.options.get(i.option));
            let wanted = self.chosen.get(&i.node);
            if let Some(v) = wanted.filter(|v| now.map(Value::to_string).as_ref() != Some(*v)) {
                changes.push(ArtisanEdit::SetOption {
                    node: i.node,
                    name: i.option.to_owned(),
                    value: Value::Text(v.clone()),
                });
            }
        }
        if !changes.is_empty() {
            builder::build(cx, |b| {
                changes
                    .into_iter()
                    .try_for_each(|c| b.change(c).map(|_| ()))
            })?;
        }
        Ok(Flow::Finish)
    }
}
