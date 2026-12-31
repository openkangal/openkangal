// SPDX-License-Identifier: AGPL-3.0-or-later
//! An item of any document opened by its id, as the double-click on its row
//! of the tree does (docs/design/mcp.md §4, `activate`): what edits it
//! opens, or the caller is told why not.

use super::Workspace;
use crate::doc::FeatureId;
use crate::product;
use crate::session::Refusal;

/// The refusal of an item that nothing edits.
const NOTHING: Refusal = Refusal {
    key: "refuse_nothing_to_open",
    command: None,
};

/// The refusal of a component whose document is not open.
const NOT_OPEN: Refusal = Refusal {
    key: "refuse_component_not_open",
    command: None,
};

impl Workspace {
    /// A double-click on what the 3D view shows of `item`: a feature opens
    /// its dialog, a component of a product its document in its place, one
    /// around the part being edited likewise. The status bar tells why
    /// nothing opened.
    pub fn open_shown(&mut self, item: FeatureId) {
        if let Err(refusal) = self.shown_opened(item) {
            if self.error.is_none() {
                let why = refusal.text(self.lang);
                self.tell_refusal(why);
            }
        }
    }

    fn shown_opened(&mut self, item: FeatureId) -> Result<(), Refusal> {
        let around = product::is_context_item(item);
        let own = self.cx.doc.is_part() && !around;
        if !own && self.active_id().is_some() {
            // The first of the two clicks was a pick for the command.
            return Ok(());
        }
        if around {
            self.open_around(item)
        } else if own {
            self.open_feature(item)
        } else if self.is_product() {
            self.open_item(item)
        } else {
            // An analysis shows faces of its part, no rows of its own.
            Err(NOTHING)
        }
    }

    /// Another component of the product a part or product is edited in,
    /// opened in its place there.
    fn open_around(&mut self, item: FeatureId) -> Result<(), Refusal> {
        let source = self.context.as_ref().and_then(|scene| scene.source(item));
        let path = source.map(|s| s.path.clone()).unwrap_or_default();
        let (&component, inside) = path.split_first().ok_or(NOTHING)?;
        let opened = self.leave_context() && self.open_inside(component, inside);
        opened.then_some(()).ok_or(NOT_OPEN)
    }

    /// Opens what edits `item`, whatever document is active. The running
    /// command ends.
    pub fn open_item(&mut self, item: FeatureId) -> Result<(), Refusal> {
        self.cancel();
        self.error = None;
        let opened = if self.is_analysis() {
            self.opened_by("ana_edit", |ws| ws.open_analysis_row(item))
        } else if self.is_product() {
            self.open_in_product(item)
        } else if self.is_drawing() {
            self.open_in_drawing(item)
        } else {
            self.open_feature(item)
        };
        // What refused it says why itself.
        opened.map_err(|refusal| match self.error {
            Some(key) => Refusal { key, command: None },
            None => refusal,
        })
    }

    /// What `open` answers, which runs `command`.
    fn opened_by(
        &mut self,
        command: &'static str,
        open: impl FnOnce(&mut Self) -> bool,
    ) -> Result<(), Refusal> {
        open(self).then_some(()).ok_or(Refusal {
            key: "refuse_cannot_open",
            command: Some(command),
        })
    }

    fn open_in_product(&mut self, item: FeatureId) -> Result<(), Refusal> {
        if let Some(command) = self.relation_editor(item) {
            return self.opened_by(command, |ws| {
                ws.click(item, false);
                ws.run(command) && ws.active_id().is_some()
            });
        }
        if product::is_root_item(item) {
            // The product at the top is the active one again.
            return self.activate_product(None).then_some(()).ok_or(NOTHING);
        }
        let component = self.cx.doc.product();
        let component = component.and_then(|p| product::component_at(p, item));
        let component = component.map(|c| c.id).ok_or(NOTHING)?;
        let part = product::part_of(item);
        let path = self.cx.constraints.paths.path(part).to_vec();
        self.open_inside(component, &path)
            .then_some(())
            .ok_or(NOT_OPEN)
    }

    /// The command that edits the constraint, mechanism or joint `item`
    /// stands for.
    fn relation_editor(&self, item: FeatureId) -> Option<&'static str> {
        let id = product::constraint_of(item)?;
        let p = self.cx.doc.product()?;
        if let Some((look, _)) = p.look(id) {
            Some(look.command())
        } else if p.constraint(id).is_some() {
            Some("asm_constraint_edit")
        } else if p.feature_of(id).is_some() {
            Some("asm_row_edit")
        } else if p.mechanisms.iter().any(|m| m.id == id) {
            Some("kin_analysis")
        } else if p.cut(id).is_some() {
            Some("asm_drill")
        } else if p.seam(id).is_some() {
            Some("asm_weld")
        } else {
            p.has_relation(id).then_some("kin_joint_edit")
        }
    }

    fn open_in_drawing(&mut self, item: FeatureId) -> Result<(), Refusal> {
        let sheet = self.cx.doc.drawing();
        if sheet.is_some_and(|d| d.sheet(item.0).is_some()) {
            return self.opened_by("drw_activate_sheet", |ws| {
                // The command takes the row clicked.
                let runs = ws.run("drw_activate_sheet");
                if runs {
                    ws.click(item, false);
                }
                runs
            });
        }
        self.open_drawing_item(item.0).then_some(()).ok_or(NOTHING)
    }

    /// A feature of a part: its dialog, a sketch in the Sketcher, a graph on
    /// its canvas.
    fn open_feature(&mut self, item: FeatureId) -> Result<(), Refusal> {
        self.activate(item);
        let opened = self.active_id().is_some()
            || self.cx.active_sketch == Some(item)
            || self.artisan(item).is_ok();
        opened.then_some(()).ok_or(NOTHING)
    }
}
