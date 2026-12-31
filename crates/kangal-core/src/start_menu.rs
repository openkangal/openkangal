// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Start menu and the workbench switcher at the left of the ribbon
//! (docs/adr/0006-window-layout.md): what each row of
//! [`crate::workbench::START_MENU`] does from the
//! current state, and doing it. Front ends draw the rows with
//! [`Session::start_row`] and report a choice with [`Workspace::start`]; they
//! hold no workbench logic.
//!
//! In the Start menu the row of the workbench shown is checked (the
//! switcher shows its name); Part Design and Surface Design are
//! Part Design's SOLID and SURFACE groups inside, chosen only here (the
//! ribbon has no tab strip); choosing a workbench while in the Sketcher
//! finishes the sketch first; choosing Assembly Design in a part (or with no
//! document) opens a new product, and Part Design or Surface Design
//! in a product a new part. The Sketcher has no row: a sketch starts from
//! the SKETCH group of either part workbench.

use crate::session::Session;
use crate::workbench::{workbench, StartEntry, WorkbenchId};
use crate::workspace::Workspace;

/// How a Start menu row is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StartRow {
    /// The row of the workbench (and tab) shown now: drawn checked.
    pub current: bool,
    pub enabled: bool,
    /// i18n key of the row's tooltip: why it is disabled, or what choosing
    /// it does besides switching (finishing the sketch, opening a new part).
    pub note: Option<&'static str>,
}

/// What choosing a row does now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// It is the row shown: nothing.
    Current,
    /// Shows the row's tab of the workbench of this document.
    Switch,
    /// Finishes the sketch, then goes on from the workbench it returns to.
    LeaveSketch,
    /// Runs the command (`new`, `new_product`): a new document in the row's
    /// workbench.
    New(&'static str),
    /// Cannot be chosen now; the i18n key says why.
    Refused(&'static str),
}

impl Session {
    fn start_plan(&self, entry: &StartEntry) -> Plan {
        let doc = self.has_document();
        let shown = self.cx.workbench;
        if doc && shown == entry.workbench && entry.tab.is_none_or(|t| self.ribbon_tab() == Some(t))
        {
            return Plan::Current;
        }
        if doc && shown == WorkbenchId::Sketcher {
            return Plan::LeaveSketch;
        }
        let product = doc && self.cx.doc.is_product();
        let drawing = doc && self.cx.doc.is_drawing();
        let analysis = doc && self.cx.doc.is_analysis();
        let graph = doc && self.cx.doc.is_design_loop();
        let new = match entry.workbench {
            WorkbenchId::PartDesign if doc && self.cx.doc.is_part() => return Plan::Switch,
            WorkbenchId::Assembly if product => return Plan::Switch,
            WorkbenchId::Drafting if drawing => return Plan::Switch,
            WorkbenchId::Analysis if analysis => return Plan::Switch,
            WorkbenchId::DesignGraph if graph => return Plan::Switch,
            WorkbenchId::PartDesign => "new",
            WorkbenchId::Assembly => "new_product",
            WorkbenchId::Drafting => "new_drawing",
            WorkbenchId::Analysis => "new_analysis",
            WorkbenchId::DesignGraph => "new_design_graph",
            WorkbenchId::Sketcher => return Plan::Refused("start_why_new"),
        };
        if self.enabled(new) {
            Plan::New(new)
        } else {
            Plan::Refused("start_why_new")
        }
    }

    /// How the Start menu row `entry` is drawn now.
    pub fn start_row(&self, entry: &StartEntry) -> StartRow {
        let row = |current, enabled, note| StartRow {
            current,
            enabled,
            note,
        };
        match self.start_plan(entry) {
            Plan::Current => row(true, true, None),
            Plan::Switch => row(false, true, None),
            Plan::LeaveSketch => row(false, true, Some("start_leaves_sketch")),
            Plan::New("new_product") => row(false, true, Some("start_new_product")),
            Plan::New("new_drawing") => row(false, true, Some("start_new_drawing")),
            Plan::New("new_analysis") => row(false, true, Some("start_new_analysis")),
            Plan::New("new_design_graph") => row(false, true, Some("start_new_design_graph")),
            Plan::New(_) => row(false, true, Some("start_new_part")),
            Plan::Refused(why) => row(false, false, Some(why)),
        }
    }
}

impl Session {
    /// The Start menu row of what is shown now (the switcher's name and
    /// icon); `None` in the Sketcher or with no document.
    pub fn start_current(&self) -> Option<&'static StartEntry> {
        crate::workbench::start_entries().find(|e| self.start_plan(e) == Plan::Current)
    }
}

impl Workspace {
    /// The user chose Start menu row `entry` (the menu bar's Start menu or
    /// the workbench switcher). False when it cannot be chosen now
    /// ([`Session::start_row`] says why) or the sketch could not be left.
    pub fn start(&mut self, entry: &StartEntry) -> bool {
        // At most one sketch to leave, then one of the other steps.
        for _ in 0..2 {
            match self.start_plan(entry) {
                Plan::Current => return true,
                Plan::Refused(_) => return false,
                Plan::LeaveSketch => {
                    let Some(finish) = workbench(self.cx.workbench).finish else {
                        return false;
                    };
                    self.run(finish);
                    if self.cx.workbench == WorkbenchId::Sketcher {
                        return false;
                    }
                }
                Plan::Switch => {
                    self.cx.workbench = entry.workbench;
                    if let Some(tab) = entry.tab {
                        self.set_ribbon_tab(tab);
                    }
                    return true;
                }
                Plan::New(id) => {
                    if !self.run(id) {
                        return false;
                    }
                    if let Some(tab) = entry.tab {
                        self.set_ribbon_tab(tab);
                    }
                    return true;
                }
            }
        }
        false
    }
}
