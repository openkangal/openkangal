// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every way out of a document (docs/design/macros.md, "Files"): what a
//! command leaves for the program or the front end to do with files, the
//! vault, a script or the user's library. Steps that are not the user's own
//! at this moment, those of a macro, a plugin or a journal, get none of it:
//! what they left is taken back after each of them.
//!
//! A new field of `Cx` that reaches out of the document belongs in here.

use crate::asm_journal::ProductStep;
use crate::command::{Cx, FileRequest};
use crate::journal::{Step, Val};
use crate::product::Link;

/// What waited in the outlets of a document.
#[derive(Default)]
pub(crate) struct Outlets {
    file: Option<FileRequest>,
    files: Vec<crate::file_management::Order>,
    vault: Vec<crate::vault_bridge::VOrder>,
    assembly_export: Option<crate::command::AssemblyExport>,
    script: Option<crate::plugin_script::ScriptCall>,
}

impl Outlets {
    /// Empties the outlets of `cx`.
    pub fn take(cx: &mut Cx) -> Outlets {
        Outlets {
            file: cx.file_request.take(),
            files: std::mem::take(&mut cx.files.orders),
            vault: std::mem::take(&mut cx.vault.orders),
            assembly_export: cx.assembly_export.take(),
            script: cx.script.take(),
        }
    }

    /// Puts back what waited there before.
    pub fn give_back(self, cx: &mut Cx) {
        cx.file_request = self.file;
        cx.files.orders = self.files;
        cx.vault.orders = self.vault;
        cx.assembly_export = self.assembly_export;
        cx.script = self.script;
    }

    /// Was anything there that reads or writes a file? Not told are the
    /// choice of a file for a component and the file found in its place, whose answer is the next step of the
    /// journal, and the folder of own parts, which the user has set.
    pub fn reached_out(&self) -> bool {
        let quiet = |r: &FileRequest| {
            matches!(
                r,
                FileRequest::OwnParts { .. }
                    | FileRequest::BlockLibrary { .. }
                    | FileRequest::OpenComponents
                    | FileRequest::ReadComponents { .. }
            )
        };
        self.file.as_ref().is_some_and(|r| !quiet(r))
            || !self.files.is_empty()
            || !self.vault.is_empty()
            || self.assembly_export.is_some()
            || self.script.is_some()
    }
}

/// The links a step carries lead nowhere but into the folder of the document
/// itself and those below it: a step of somebody else must not have the
/// program look at a place of their choice.
pub(crate) fn keep_near(step: &mut Step) {
    // The file a table is read from, before its text.
    if let Step::Set {
        key,
        value: Val::Text { v },
    } = step
    {
        let named = [crate::params::table::FILE_ROW, crate::table_curve::FILE_ROW];
        if named.contains(&key.as_str()) {
            let (file, text) = v.split_once('\n').unwrap_or((v.as_str(), ""));
            if leads_away(file) {
                *v = format!("\n{text}");
            }
        }
        return;
    }
    // A feature that follows a file.
    if let Step::ChangeResult { change } = step {
        for p in &mut change.features {
            if let crate::doc::FeatureKind::TableCurve(x) = &mut p.feature.kind {
                x.file.take_if(|f| leads_away(f));
            }
        }
        return;
    }
    let Step::Product { edit } = step else {
        return;
    };
    match edit {
        ProductStep::Insert { links, .. } => links.iter_mut().for_each(near),
        ProductStep::Replace { link, .. } => near(link),
        _ => {}
    }
}

fn leads_away(path: &str) -> bool {
    let mut parts = path.split(['/', '\\']);
    path.contains(':') || path.starts_with(['/', '\\']) || parts.any(|p| p == "..")
}

fn near(link: &mut Link) {
    link.path.take_if(|p| leads_away(p));
    // The file is looked for by the name too.
    if link.name.contains(['/', '\\', ':']) {
        link.name = link.name.replace(['/', '\\', ':'], "_");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::product::LinkKind;

    fn kept(path: &str, name: &str) -> (Option<String>, String) {
        let link = Link {
            id: "a".into(),
            kind: LinkKind::Part,
            name: name.into(),
            part_number: None,
            path: Some(path.into()),
            revision: None,
            extra: Default::default(),
        };
        let mut step = Step::Product {
            edit: ProductStep::Insert {
                parent: None,
                links: vec![link],
                at: Vec::new(),
                fix: false,
            },
        };
        keep_near(&mut step);
        let Step::Product {
            edit: ProductStep::Insert { mut links, .. },
        } = step
        else {
            unreachable!()
        };
        let link = links.remove(0);
        (link.path, link.name)
    }

    #[test]
    fn the_file_of_a_table_stays_in_the_folder() {
        for key in [crate::params::table::FILE_ROW, crate::table_curve::FILE_ROW] {
            for (file, kept) in [("cams/a.csv", "cams/a.csv"), ("//server/a.csv", "")] {
                let mut step = Step::Set {
                    key: key.into(),
                    value: Val::Text {
                        v: format!("{file}\n1,2\n3,4"),
                    },
                };
                keep_near(&mut step);
                let v = format!("{kept}\n1,2\n3,4");
                let value = Val::Text { v };
                assert_eq!(
                    step,
                    Step::Set {
                        key: key.into(),
                        value
                    }
                );
            }
        }
    }

    #[test]
    fn the_links_of_a_step_stay_in_the_folder() {
        for away in [
            "../Bolt.kpart",
            "parts/../../Bolt.kpart",
            "/etc/Bolt.kpart",
            "\\\\server\\share\\Bolt.kpart",
            "C:/Bolt.kpart",
        ] {
            assert_eq!(kept(away, "Bolt").0, None, "{away}");
        }
        let near = "parts/Bolt.kpart";
        assert_eq!(kept(near, "Bolt"), (Some(near.into()), "Bolt".into()));
        assert_eq!(kept(near, "//server/Bolt").1, "__server_Bolt");
    }
}
