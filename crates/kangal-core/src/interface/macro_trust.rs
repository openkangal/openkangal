// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whether the user has agreed to a macro that came with a part
//! (docs/design/macros.md, "In a document"). It holds for this very text
//! until the program ends and is never stored, so a part cannot bring it
//! along. Only a person at the window agrees.

use super::Interface;
use crate::document_macros::DocumentMacro;
use crate::session::Session;

impl Interface {
    /// Has the user agreed to this text?
    pub fn trusts_macro(&self, text: &str) -> bool {
        self.trusted_macros.contains(text)
    }

    /// The user at the window has read `text` and agreed to it, or wrote it.
    pub fn trust_macro(&mut self, text: &str) {
        self.trusted_macros.insert(text.to_owned());
    }
}

impl Session {
    /// The macro `name` kept in the document.
    pub fn kept_macro(&self, name: &str) -> Option<&DocumentMacro> {
        let mut kept = self.cx.doc.state.macros.iter();
        kept.find(|m| m.name == name)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agreeing_to_a_text_is_for_that_text_and_is_not_stored() {
        let mut i = Interface::default();
        assert!(!i.trusts_macro("print(1);"));
        i.trust_macro("print(1);");
        assert!(i.trusts_macro("print(1);") && !i.trusts_macro("print(2);"));
        let again = Interface::from_json(&i.to_json());
        assert!(!again.trusts_macro("print(1);"));
    }
}
