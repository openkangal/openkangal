// SPDX-License-Identifier: AGPL-3.0-or-later
//! The session's side of catalogues (docs/design/market-items.md): filling
//! one from a file or from pasted text, storing one, and what the settings
//! of a block of items can be set to. The graph is that of a part or a
//! design graph.

use crate::artisan::ArtisanEdit;
use crate::artisan_cluster::{inside, set_from_outside, Inner};
use crate::artisan_report::Choice;
use crate::command::FileRequest;
use crate::design_loop::LoopEdit;
use crate::doc::FeatureId;
use crate::item::block::CATALOGUE;
use crate::item::read::{changes, to_text};
use crate::item::standard::{self, STANDARD};
use crate::item::{of_node, Catalogue, CatalogueEdit, Kind};
use crate::session::Session;
use kangal_artisan::{Node, NodeId};
use std::sync::Arc;

/// The row a chosen catalogue file goes to, as `Session::text_file` names it.
pub(crate) const FILE_ROW: &str = "artisan_catalogue";
const EXTENSIONS: &[&str] = &["csv", "tsv", "txt"];

/// The block of a graph: of the Artisan feature named, else of the design
/// graph in front; within the clusters `inside`, each in the one before.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Block {
    pub feature: Option<FeatureId>,
    pub inside: Vec<NodeId>,
    pub node: NodeId,
}

/// The catalogue the items of `node` come from; none: it is no block of
/// items.
pub fn catalogue_of(node: &Node) -> Option<Result<Arc<Catalogue>, String>> {
    match node.ty.as_str() {
        CATALOGUE => Some(of_node(node)),
        STANDARD => Some(standard::of_node(node)),
        _ => None,
    }
}

/// What `option` of a block of items, or of a cluster that shows it, can be
/// set to; none: it is typed.
pub fn item_choices(node: &Node, option: &str) -> Vec<Choice> {
    match set_from_outside(node, option) {
        Some((inner, Inner::Option(own))) => return item_choices(&inner, &own),
        Some(_) => return Vec::new(),
        None => {}
    }
    let choice = |value: &str, name: String| Choice {
        value: value.to_owned(),
        name,
    };
    if node.ty == STANDARD {
        match option {
            standard::FAMILY => return standard::families().map(|(id, n)| choice(id, n)).collect(),
            standard::CLASS => {
                let classes = standard::classes(node).iter();
                let mut out: Vec<Choice> = classes.map(|c| choice(c, (*c).to_owned())).collect();
                if !out.is_empty() {
                    out.insert(0, choice("", "The usual one".into()));
                }
                return out;
            }
            _ => {}
        }
    }
    let Some(Ok(c)) = catalogue_of(node) else {
        return Vec::new();
    };
    match option {
        "chosen" => {
            let by_need = choice("", "The best that fits the need".into());
            let items = c.items.iter().map(|i| choice(&i.name, i.name.clone()));
            std::iter::once(by_need).chain(items).collect()
        }
        "best" => {
            let first = choice("", "None: the first that fits".into());
            let numbers = c.columns.iter().filter(|c| c.kind == Kind::Number);
            let numbers = numbers.map(|c| choice(&c.name, c.name.clone()));
            std::iter::once(first).chain(numbers).collect()
        }
        _ => Vec::new(),
    }
}

impl Session {
    fn catalogue(&self, block: &Block) -> Result<Arc<Catalogue>, String> {
        let within;
        let graph = match block.feature {
            Some(id) if !block.inside.is_empty() => {
                let found = inside(&self.artisan(id)?.graph, &block.inside);
                within = found.ok_or("the cluster is not there")?;
                &within.graph
            }
            Some(id) => &self.artisan(id)?.graph.graph,
            None => self.design_graph()?.graph.graph(),
        };
        let node = graph.node(block.node);
        let node = node.ok_or_else(|| format!("there is no node {}", block.node))?;
        catalogue_of(node).unwrap_or_else(|| Err("the block has no catalogue".into()))
    }

    /// Changes the catalogue of `block`.
    fn change_catalogue(&mut self, block: &Block, change: CatalogueEdit) -> Result<(), String> {
        let node = block.node;
        let change = ArtisanEdit::Catalogue { node, change }.within(&block.inside);
        let done = match block.feature {
            Some(id) => self.artisan_edit(id, &change),
            None => self.graph_edit(&LoopEdit::Blocks { change }),
        };
        done.map(|_| ())
    }

    /// Lets the user choose a table for the catalogue of `block`.
    pub fn choose_catalogue_file(&mut self, block: &Block) {
        self.artisan_desk.catalogue = Some(block.clone());
        self.cx.file_request = Some(FileRequest::Text {
            field: FILE_ROW,
            extensions: EXTENSIONS,
        });
    }

    /// Reads the file the catalogue of `block` came from again. Nothing is
    /// read unless a user asks for it, and what changed is said.
    pub fn read_catalogue_again(&mut self, block: &Block) -> Result<(), String> {
        let file = self.catalogue(block)?.file.clone();
        let location = file.ok_or("the catalogue comes from no file")?;
        if crate::linked_files::is_kept_from_script(&location) {
            return Err(format!(
                "{location} lies on another computer: only you can read it"
            ));
        }
        self.artisan_desk.catalogue = Some(block.clone());
        self.cx.file_request = Some(FileRequest::TextAgain {
            field: FILE_ROW,
            location,
        });
        Ok(())
    }

    /// The table a user chose, or the one read again.
    pub(crate) fn catalogue_file(&mut self, location: &str, text: &str) {
        let Some(block) = self.artisan_desk.catalogue.take() else {
            return;
        };
        let said = self.fill_catalogue(&block, text, Some(location).filter(|l| !l.is_empty()));
        match said {
            Ok(said) => self.status_text = Some(said),
            Err(why) => self.tell_refusal(why),
        }
    }

    /// Fills the catalogue of `block` from a table as text; says what
    /// changed.
    pub fn fill_catalogue(
        &mut self,
        block: &Block,
        text: &str,
        file: Option<&str>,
    ) -> Result<String, String> {
        let before = self.catalogue(block)?;
        let change = CatalogueEdit::Fill {
            text: text.to_owned(),
            file: file.map(str::to_owned),
        };
        self.change_catalogue(block, change)?;
        let now = self.catalogue(block)?;
        Ok(match before.items.is_empty() {
            true => format!("{} items, {} columns", now.items.len(), now.columns.len()),
            false => changes(&before, &now),
        })
    }

    /// Stores the catalogue of `block` as a table, for a spreadsheet.
    pub fn save_catalogue(&mut self, block: &Block) -> Result<(), String> {
        let c = self.catalogue(block)?;
        let name = match c.name.as_str() {
            "" => "Catalogue".to_owned(),
            name => name.to_owned(),
        };
        self.cx.file_request = Some(FileRequest::Export {
            name,
            extension: "csv",
            bytes: to_text(&c, ',').into_bytes(),
        });
        Ok(())
    }
}
