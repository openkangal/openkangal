// SPDX-License-Identifier: AGPL-3.0-or-later
//! The macros kept in the open part (docs/design/macros.md, "In a
//! document").

use crate::document_macros::{DocumentMacro, LONGEST};
use crate::journal::Step;
use crate::session::Session;
use crate::workspace::DocumentKind;

impl Session {
    /// Keeps `text` in the part as the macro `name`, in the place of one of
    /// that name; without a text it is taken out. The error is a text key.
    pub fn keep_macro(&mut self, name: &str, text: Option<&str>) -> Result<(), &'static str> {
        let name = name.trim();
        if name.is_empty() {
            return Err("err_macro_name");
        }
        if text.is_some_and(|t| t.len() > LONGEST) {
            return Err("err_macro_long");
        }
        if self.cx.read_only.is_some() || DocumentKind::of(&self.cx.doc) != DocumentKind::Part {
            return Err("err_macro_place");
        }
        let at = self.cx.doc.state.macros.iter().position(|m| m.name == name);
        let same = match (at, text) {
            (None, None) => true,
            (Some(i), Some(t)) => self.cx.doc.state.macros[i].text == t,
            _ => false,
        };
        if same {
            return Ok(());
        }
        let _rec = self.rec(|_| {
            Some(Step::KeepMacro {
                name: name.to_owned(),
                text: text.map(str::to_owned),
            })
        });
        self.cx.doc.checkpoint();
        let macros = &mut self.cx.doc.state.macros;
        match (at, text) {
            (Some(i), Some(t)) => macros[i].text = t.to_owned(),
            (Some(i), None) => {
                macros.remove(i);
            }
            (None, Some(t)) => macros.push(DocumentMacro {
                name: name.to_owned(),
                text: t.to_owned(),
                ..DocumentMacro::default()
            }),
            (None, None) => {}
        }
        Ok(())
    }
}
