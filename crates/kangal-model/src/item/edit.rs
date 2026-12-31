// SPDX-License-Identifier: AGPL-3.0-or-later
//! The changes a user makes to a catalogue: on the canvas, or an agent.
//! Items and columns are named by their names. A refused change leaves the
//! catalogue as it was.

use super::block::{column_port, list_port};
use super::read::{cell, from_text, head, name};
use super::{same, store, Catalogue, Column, Item, Kind, Role, MAX_COLUMNS, MAX_ITEMS};
use kangal_artisan::{Graph, NodeId, Registry, Value};
use serde::{Deserialize, Serialize};

/// One change of a catalogue.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "do", rename_all = "snake_case")]
pub enum CatalogueEdit {
    /// All of it from a table as text: pasted, or read from `file`.
    Fill {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
    },
    /// What the items are.
    Name {
        name: String,
    },
    /// A column headed `header`: `Mass (g)`.
    AddColumn {
        header: String,
        #[serde(default)]
        kind: Kind,
    },
    RemoveColumn {
        column: String,
    },
    /// Another name, unit, kind or role. Wires stay on it.
    SetColumn {
        column: String,
        header: String,
        kind: Kind,
        #[serde(default)]
        role: Option<Role>,
    },
    AddItem {
        name: String,
    },
    RemoveItem {
        item: String,
    },
    RenameItem {
        item: String,
        name: String,
    },
    /// What the item has in the column, as it is typed; nothing: not known.
    SetCell {
        item: String,
        column: String,
        value: String,
    },
}

/// The new name of a column, as its wires need it.
#[derive(Clone, Debug, PartialEq)]
pub struct Renamed {
    pub from: String,
    pub to: String,
}

fn column_of(c: &Catalogue, name: &str) -> Result<usize, String> {
    let found = c.column(name);
    found.ok_or_else(|| format!("the catalogue has no column '{name}'"))
}

fn item_of(c: &Catalogue, name: &str) -> Result<usize, String> {
    let found = c.items.iter().position(|i| same(&i.name, name));
    found.ok_or_else(|| format!("the catalogue has no item '{name}'"))
}

/// Refuses a name that something else but `own` has.
fn free<'a>(
    mut names: impl Iterator<Item = &'a str>,
    wanted: &str,
    own: Option<usize>,
    what: &str,
) -> Result<(), String> {
    match names.position(|n| same(n, wanted)) {
        Some(at) if Some(at) != own => Err(format!("another {what} is called '{wanted}'")),
        // Only the first one can be `own`: the names were unlike before.
        _ => Ok(()),
    }
}

impl CatalogueEdit {
    pub fn apply(&self, c: &mut Catalogue) -> Result<Option<Renamed>, String> {
        match self {
            CatalogueEdit::Fill { text, file } => {
                *c = Catalogue {
                    name: std::mem::take(&mut c.name),
                    file: file.clone(),
                    ..from_text(text)?
                };
            }
            CatalogueEdit::Name { name } => c.name = name.trim().to_owned(),
            CatalogueEdit::AddColumn { header, kind } => add_column(c, header, *kind)?,
            CatalogueEdit::RemoveColumn { column } => {
                let at = column_of(c, column)?;
                c.columns.remove(at);
                for i in &mut c.items {
                    i.cells.remove(at);
                }
            }
            CatalogueEdit::SetColumn {
                column,
                header,
                kind,
                role,
            } => return set_column(c, column, header, *kind, *role).map(Some),
            CatalogueEdit::AddItem { name: new } => {
                let name = name(new)?;
                free(names(c), &name, None, "item")?;
                if c.items.len() >= MAX_ITEMS {
                    return Err(format!("a catalogue has at most {MAX_ITEMS} items"));
                }
                let cells = vec![None; c.columns.len()];
                c.items.push(Item { name, cells });
            }
            CatalogueEdit::RemoveItem { item } => {
                let at = item_of(c, item)?;
                c.items.remove(at);
            }
            CatalogueEdit::RenameItem { item, name: new } => {
                let at = item_of(c, item)?;
                let name = name(new)?;
                free(names(c), &name, Some(at), "item")?;
                c.items[at].name = name;
            }
            CatalogueEdit::SetCell {
                item,
                column,
                value,
            } => {
                let (i, k) = (item_of(c, item)?, column_of(c, column)?);
                c.items[i].cells[k] = typed(value, c.columns[k].kind)?;
            }
        }
        Ok(None)
    }

    /// Changes the catalogue of block `node`; the wires of a renamed column
    /// stay on it.
    pub fn apply_to(
        &self,
        registry: &Registry,
        graph: &mut Graph,
        node: NodeId,
    ) -> Result<Option<Renamed>, String> {
        let own = graph.node(node);
        let own = own.ok_or_else(|| format!("there is no node {node}"))?;
        let mut catalogue = (*store::of_node(own)?).clone();
        let renamed = self.apply(&mut catalogue)?;
        let kept = store::written(&catalogue);
        let set = graph.set_option(registry, node, store::CATALOGUE, kept);
        set.map_err(|e| e.0)?;
        let Some(renamed) = renamed else {
            return Ok(None);
        };
        let to_own = |port: &mut kangal_artisan::PortRef| {
            if port.node == node {
                rename_port(&mut port.port, &renamed);
            }
        };
        graph.wires.iter_mut().for_each(|w| to_own(&mut w.from));
        graph.outputs.iter_mut().for_each(|o| to_own(&mut o.from));
        let own = graph.node_mut(node).expect("it was there");
        if let Some(Value::Text(best)) = own.options.get_mut("best") {
            if same(best, &renamed.from) {
                *best = renamed.to.clone();
            }
        }
        Ok(Some(renamed))
    }
}

/// `port` of a block whose column was renamed.
pub fn rename_port(port: &mut String, renamed: &Renamed) {
    for named in [column_port, list_port] {
        if *port == named(&renamed.from) {
            *port = named(&renamed.to);
            return;
        }
    }
}

fn names(c: &Catalogue) -> impl Iterator<Item = &str> {
    c.items.iter().map(|i| i.name.as_str())
}

/// A cell as it is typed: a comma may be the decimal one.
fn typed(value: &str, kind: Kind) -> Result<Option<super::Cell>, String> {
    cell(value, kind, ';')
}

fn add_column(c: &mut Catalogue, header: &str, kind: Kind) -> Result<(), String> {
    let (own, unit) = head(header);
    let own = name(own)?;
    free(
        c.columns.iter().map(|c| c.name.as_str()),
        &own,
        None,
        "column",
    )?;
    if c.columns.len() >= MAX_COLUMNS {
        return Err(format!("a catalogue has at most {MAX_COLUMNS} columns"));
    }
    let mut column = Column::new(&own, kind, unit);
    if column.role.is_some_and(|r| c.with_role(r).is_some()) {
        column.role = None;
    }
    c.columns.push(column);
    for i in &mut c.items {
        i.cells.push(None);
    }
    Ok(())
}

fn set_column(
    c: &mut Catalogue,
    column: &str,
    header: &str,
    kind: Kind,
    role: Option<Role>,
) -> Result<Renamed, String> {
    let at = column_of(c, column)?;
    let (own, unit) = head(header);
    let own = name(own)?;
    let others = c.columns.iter().map(|c| c.name.as_str());
    free(others, &own, Some(at), "column")?;
    if role.is_some_and(|r| r.kind() != kind) {
        return Err("a mass and a price are numbers, what else an order names is text".into());
    }
    // As the cells were typed, so they are read in the other kind.
    let cells = c.items.iter().map(|i| {
        let text = i.cells[at]
            .as_ref()
            .map_or_else(String::new, |v| v.to_string());
        typed(&text, kind).map_err(|why| format!("{}: {why}", i.name))
    });
    let cells: Vec<_> = cells.collect::<Result<_, _>>()?;
    for (i, cell) in c.items.iter_mut().zip(cells) {
        i.cells[at] = cell;
    }
    for other in c.columns.iter_mut().filter(|_| role.is_some()) {
        if other.role == role {
            other.role = None;
        }
    }
    let new = Column {
        name: own.clone(),
        kind,
        unit: unit.to_owned(),
        role,
    };
    let old = std::mem::replace(&mut c.columns[at], new);
    Ok(Renamed {
        from: old.name,
        to: own,
    })
}
