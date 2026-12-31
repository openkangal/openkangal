// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a session says of the product it holds (docs/design/assembly.md).

use super::*;

impl Session {
    /// Is this a product document?
    pub fn is_product(&self) -> bool {
        self.cx.doc.is_product()
    }

    /// The state of component `c` as the view resolved it.
    pub fn component_status(&self, c: ComponentId) -> Status {
        self.assembly
            .states
            .iter()
            .find(|s| s.0 == c)
            .map_or(Status::Searching, |s| s.1.clone())
    }

    /// The product changed (one undo step was taken before): the new
    /// component, if one was made, becomes the selection.
    pub(crate) fn product_edited(&mut self, made: Option<ComponentId>) {
        if let Some(c) = made {
            self.cx.selection = vec![SelItem::Feature(view_id(c, 0))];
        }
        self.refresh();
    }

    /// Whether `id` can run in a product, for the commands of no workbench
    /// (those of the Assembly workbench passed its test): the ones about
    /// files, undo, the view and selection do; those that work on part
    /// features do not. `None` for a part, or to apply the command's own
    /// rule.
    pub(crate) fn product_enabled(&self, id: &str, of_workbench: bool) -> Option<bool> {
        if !self.cx.doc.is_product() || of_workbench {
            return None;
        }
        let general = matches!(
            id,
            "new"
                | "new_product"
                | "new_drawing"
                | "new_analysis"
                | "new_design_graph"
                | "open"
                | "save"
                | "save_as"
                | "save_all"
                | "new_from"
                | "save_as_new"
                | "save_management"
                | "send_to_directory"
                | "desk"
                | "links"
                | "compare_shapes"
                | "export"
                | "export_drawings"
                | "open_parts"
                | "close"
                | "exit"
                | "undo"
                | "redo"
                | "fit_all"
                | "zoom_area"
                | "reframe_on"
                | "view_specifications"
                | "options"
                | "view_background"
                | "shortcuts"
                | "about"
                | "open_guide"
                | "report_problem"
                | "window_next"
                | "window_previous"
                | "measure_between"
                | "measure_item"
                | "measure_inertia"
                | "materials"
                | "know_all_checks"
                | "properties"
                | "document_units"
                | "update"
                | "compute_again"
        ) || crate::vault_bridge::is_vault_command(id)
            || id.starts_with("view_")
            || id.starts_with("filter_")
            || id.starts_with("trap_")
            || matches!(
                id,
                "isolate"
                    | "hide_others"
                    | "show_all"
                    | "swap_hidden"
                    | "search"
                    | "select_all"
                    | "select_invert"
                    | "select_other"
                    | "select_preselection"
            );
        match id {
            // Hide/Show of components (session_asm_tree.rs).
            "hide_show" => Some(self.can_hide_show_components()),
            "delete" => Some(self.cx.selection.iter().any(|item| match item {
                SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => {
                    self.cx.doc.product().is_some_and(|p| {
                        product::component_at(p, *f).is_some()
                            || product::constraint_of(*f).is_some_and(|k| p.has_relation(k))
                    })
                }
                _ => false,
            })),
            _ if general => None,
            _ => Some(false),
        }
    }

    /// The instance name of the component a view id stands for.
    pub fn component_name(&self, id: FeatureId) -> Option<String> {
        let p = self.cx.doc.product()?;
        product::component_at(p, id).map(|c| c.instance.clone())
    }
}
