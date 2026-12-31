// SPDX-License-Identifier: AGPL-3.0-or-later
//! The commands of a product the workspace runs, and the products opened and
//! made active from its tree (docs/design/assembly.md).

use super::*;

impl Workspace {
    /// The commands of a product the workspace runs: the structure
    /// commands, and Save, Save As and Delete while a product is active.
    /// `None`: not one of them now.
    pub(in crate::workspace) fn run_assembly(&mut self, id: &str) -> Option<bool> {
        let i = self.active?;
        let product = self.docs[i].session.cx.doc.is_product();
        if !is_structure_command(id) && !(product && matches!(id, "save" | "save_as" | "delete")) {
            return None;
        }
        if !self.holder().enabled(id) {
            return Some(false);
        }
        self.docs[i].session.cancel();
        self.assembly.taking = None;
        let inserts = matches!(
            id,
            "asm_new_part" | "asm_new_product" | "asm_new_component" | "asm_existing_component"
        );
        let (j, parent) = if inserts {
            match self.insert_target(i) {
                Ok(target) => target,
                Err(Some(key)) => {
                    self.docs[i].session.error = Some(key);
                    return Some(false);
                }
                Err(None) => {
                    // Nothing selected: wait for the product.
                    let id: &'static str = match id {
                        "asm_new_part" => "asm_new_part",
                        "asm_new_product" => "asm_new_product",
                        "asm_new_component" => "asm_new_component",
                        _ => "asm_existing_component",
                    };
                    let s = &mut self.docs[i].session;
                    s.note_command_start();
                    s.active = Some((crate::registry::openers().choose_product)(id));
                    self.assembly.awaiting = Some(id);
                    return Some(true);
                }
            }
        } else {
            (i, None)
        };
        // New Part, New Product and New Component leave the product they
        // went into selected, so the next one goes there too.
        let target: Vec<SelItem> = self.docs[i].session.cx.selection.clone();
        match id {
            "asm_new_part" => {
                let mut part = self.fresh_part();
                part.begin_in_units(self.units_beside_active());
                self.untaken(j, &mut part, false);
                let link = link_of(&part, LinkKind::Part);
                self.insert_inactive(part);
                let before = self.depth_of(j);
                self.add_instances(j, parent, vec![link]);
                self.link_steps(i, j, before);
                self.docs[i].session.cx.selection = target;
            }
            "asm_new_product" => {
                let mut sub = self.fresh_product();
                sub.begin_in_units(self.units_beside_active());
                self.untaken(j, &mut sub, true);
                let link = link_of(&sub, LinkKind::Product);
                self.insert_inactive(sub);
                let before = self.depth_of(j);
                self.add_instances(j, parent, vec![link]);
                self.link_steps(i, j, before);
                self.docs[i].session.cx.selection = target;
            }
            "asm_new_component" => {
                self.products_made += 1;
                let mut name = format!("Product{}", self.products_made);
                let known = self.known_for(j);
                while crate::part_number::taken(
                    &known,
                    &crate::part_number::Owner::Own(String::new(), 0),
                    &name,
                ) {
                    self.products_made += 1;
                    name = format!("Product{}", self.products_made);
                }
                let before = self.depth_of(j);
                self.docs[j].session.insert_own_component(parent, name);
                self.link_steps(i, j, before);
                self.docs[i].session.cx.selection = target;
            }
            "asm_existing_component" => {
                self.assembly.inserting = Some((self.docs[j].id, parent));
                self.docs[i].session.cx.file_request = Some(FileRequest::OpenComponents);
            }
            "asm_take_found" => return Some(self.ask_for_found(i)),
            "save" | "save_as" => self.plan_save(i, id == "save_as"),
            "delete" => {
                let ids = self.selected_components();
                let s = &mut self.docs[i].session;
                // Constraints selected in the tree go too.
                let constraints: Vec<ConstraintId> =
                    s.cx.selection
                        .iter()
                        .filter_map(|item| match item {
                            SelItem::Feature(f) => product::constraint_of(*f),
                            _ => None,
                        })
                        .collect();
                if ids.is_empty() && constraints.is_empty() {
                    return Some(false);
                }
                s.remove_from_product(&ids, &constraints);
            }
            _ => return Some(false),
        }
        Some(true)
    }

    /// Where a new component goes: the product itself (its tree row
    /// selected), the selected component of the product's own, or the
    /// product document of a selected instance. (document index, component
    /// of its own). A selected part is refused (`Err(Some(key))`);
    /// nothing selected is `Err(None)`: the command waits for the
    /// product.
    fn insert_target(
        &self,
        i: usize,
    ) -> Result<(usize, Option<ComponentId>), Option<&'static str>> {
        let s = &self.docs[i].session;
        let Some(p) = s.cx.doc.product() else {
            return Ok((i, None));
        };
        let root =
            s.cx.selection.iter().any(
                |item| matches!(item, SelItem::Feature(f) if crate::product::is_root_item(*f)),
            );
        if root {
            return Ok((i, None));
        }
        if let Some(c) = self.selected_components().into_iter().next() {
            crate::product::takes_components(p, view_id(c, 0)).map_err(Some)?;
            let comp = p.component(c).ok_or(None)?;
            return match &comp.source {
                Source::Component { .. } => Ok((i, Some(c))),
                Source::Document(id) => match self.index_permanent(id) {
                    Some(j) => Ok((j, None)),
                    None => Err(Some("err_asm_target_part")),
                },
            };
        }
        Err(None)
    }

    /// Between events: a command that waited for its product and got it
    /// runs on it; one cancelled is forgotten.
    pub(in crate::workspace) fn run_awaited(&mut self) {
        let Some(id) = self.assembly.awaiting else {
            return;
        };
        let Some(i) = self.active else {
            self.assembly.awaiting = None;
            return;
        };
        if self.docs[i].session.active_id() == Some(id) {
            return;
        }
        self.assembly.awaiting = None;
        if self.insert_target(i).is_ok() {
            self.run_assembly(id);
        }
    }

    /// A double-click on component `c` of the active document in the tree:
    /// a component of the product's own (New Component) becomes the active
    /// product; an instance of a part document opens that part for editing
    /// in the product's context (in-context.md); an instance of a product
    /// document opens that product in the same way. False when nothing
    /// happened (the document is not open).
    /// A row below an instance opens the part or the product it stands for
    /// the same way, at its place inside (`path`, `ProductRow::path`).
    pub fn open_inside(&mut self, c: ComponentId, path: &[ComponentId]) -> bool {
        let Some(product) = self.active_document() else {
            return false;
        };
        let mut instance = vec![c];
        instance.extend(path);
        // A component of a document's own has none to open: the product
        // that holds it does.
        while instance.len() > 1 {
            if let Some(d) = self.document_at(product, &instance) {
                return self.edit_in_context(product, instance, d);
            }
            instance.pop();
        }
        self.open_component(c)
    }

    /// See [`Workspace::open_inside`]; `c` itself.
    pub fn open_component(&mut self, c: ComponentId) -> bool {
        let own = self
            .active()
            .and_then(|s| s.cx.doc.product())
            .and_then(|p| p.component(c))
            .is_some_and(|k| matches!(k.source, Source::Component { .. }));
        if own {
            return self.activate_product(Some(c));
        }
        let Some(id) = self
            .active()
            .and_then(|s| s.cx.doc.product())
            .and_then(|p| p.component(c))
            .and_then(|c| c.document().map(str::to_owned))
        else {
            return false;
        };
        let Some(d) = self.find_permanent(&id) else {
            return self.load_component(c);
        };
        match self.active_document() {
            Some(product) => self.edit_in_context(product, vec![c], d),
            None => self.activate_document(d),
        }
    }

    /// Makes `c` the active product of the active document: a component
    /// of the product's own, or `None` for the product at the top (a
    /// double-click on its row). New constraints belong to it;
    /// moves and constraint picks act on the components just below it.
    /// False when `c` is not a sub-product of the product's own.
    pub fn activate_product(&mut self, c: Option<ComponentId>) -> bool {
        self.active_mut().is_some_and(|s| s.set_active_product(c))
    }
}
