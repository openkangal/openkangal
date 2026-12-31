// SPDX-License-Identifier: AGPL-3.0-or-later
//! The texts of this crate for its own tests, which run without the program
//! that installs them (docs/design/registry.md).

use crate::i18n::Lang;
use crate::modules::analysis;
use crate::picture::Words;
use crate::registry::{install_built_in, BuiltIn, Module, Openers};
use crate::units::NumberFormat;
use std::sync::LazyLock;

static BUILT_IN: BuiltIn = BuiltIn {
    modules: &[Module {
        name: "analysis",
        register: analysis::register,
    }],
    partial: true,
    open: Openers {
        edit_feature: |_, _, _| None,
        edit_point: |_, _, _| None,
        edit_constraint: |_, _, _| None,
        import_mesh: |_| unreachable!("no test here opens a mesh"),
        choose_product: |_| unreachable!("no test here opens a product"),
    },
};

static FORMAT: LazyLock<NumberFormat> = LazyLock::new(NumberFormat::default);

/// English texts and the usual units.
pub(crate) fn words() -> Words<'static> {
    install_built_in(&BUILT_IN);
    Words {
        lang: Lang::En,
        format: &FORMAT,
    }
}
