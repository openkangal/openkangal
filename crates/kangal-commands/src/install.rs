// SPDX-License-Identifier: AGPL-3.0-or-later
//! Installing the commands: what a program calls once when it starts.

use crate::commands::{self, choose_product::ChooseProduct, mesh_import::MeshImportCommand};
use crate::registry::{self, BuiltIn, Openers};

static BUILT_IN: BuiltIn = BuiltIn {
    modules: crate::modules::BUILTIN,
    partial: !cfg!(all(
        feature = "part",
        feature = "surface",
        feature = "assembly",
        feature = "drafting",
        feature = "analysis",
        feature = "texture",
        feature = "graph",
        feature = "composite"
    )),
    open: Openers {
        edit_feature: commands::open_feature,
        edit_point: commands::definition,
        edit_constraint: commands::constraint_definition,
        import_mesh: |mesh| Box::new(MeshImportCommand::new(mesh)),
        choose_product: |id| Box::new(ChooseProduct::new(id)),
    },
};

/// Gives the core the built-in modules and commands. Call it once at program
/// start, before anything reads the registry (a session, a text, a help
/// entry); the core stops with a message when it was forgotten. Calling it
/// again changes nothing.
pub fn install() {
    registry::install_built_in(&BUILT_IN);
}

/// [`install`] for a test program, written once in its root file: the test
/// harness has no `main` of ours, so the call stands in the list of functions
/// the system runs before `main`.
#[doc(hidden)]
#[macro_export]
macro_rules! install_for_tests {
    () => {
        #[used]
        #[cfg_attr(windows, link_section = ".CRT$XCU")]
        #[cfg_attr(target_vendor = "apple", link_section = "__DATA,__mod_init_func")]
        #[cfg_attr(all(unix, not(target_vendor = "apple")), link_section = ".init_array")]
        static INSTALL_COMMANDS: extern "C" fn() = {
            extern "C" fn install_commands() {
                $crate::install();
            }
            install_commands
        };
    };
}
