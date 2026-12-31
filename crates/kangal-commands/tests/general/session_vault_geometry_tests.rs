// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of the vault comes out with the shape it went in with
//! (docs/design/kept-geometry.md, "In a vault").

use crate::command::FieldValue;
use crate::common::products::{saved_parts, Disk};
use crate::kept_geometry::{of_another_program, KeptGeometry, MemoryStore};
use crate::options::table::KEEP_BESIDE;
use crate::options::RowValue;
use crate::vault_tests::{dialog, pick, VAULT};
use crate::workspace::Workspace;
use kangal_vault::VaultStore;

/// A vault in a folder: `files` are the files of one computer, and those of
/// the shared folder.
struct Folder {
    texts: kangal_vault::MemoryStore,
    files: MemoryStore,
}

impl VaultStore for Folder {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        self.texts.get(key)
    }
    fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        self.texts.put(key, text)
    }
    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String> {
        self.texts.put_new(key, text)
    }
    fn delete(&mut self, key: &str) -> Result<(), String> {
        self.texts.delete(key)
    }
    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        self.texts.list(prefix)
    }
    fn append(&mut self, key: &str, line: &str) -> Result<(), String> {
        self.texts.append(key, line)
    }
    fn file_to_read(&mut self, key: &str) -> Result<Option<String>, String> {
        let at = format!("{VAULT}/{key}");
        Ok(self.files.beside().contains_key(&at).then_some(at))
    }
    fn file_to_write(&mut self, key: &str) -> Result<Option<String>, String> {
        let at = format!("{VAULT}/{key}");
        Ok((!self.files.beside().contains_key(&at)).then_some(at))
    }
}

/// The program on a computer with `files`, at the vault with `texts`.
fn at_vault(ws: &mut Workspace, texts: &kangal_vault::MemoryStore, files: &MemoryStore, new: bool) {
    ws.set_kept_geometry(Some(KeptGeometry::of_everything(files.clone())));
    let folder = Folder {
        texts: texts.clone(),
        files: files.clone(),
    };
    ws.attach_vault(Box::new(folder), VAULT, new).unwrap();
}

/// The files of the vault, as another computer sees them: the folder of the
/// program and the working files stay behind.
fn shared(files: &MemoryStore) -> MemoryStore {
    let there = MemoryStore::default();
    let root = format!("{VAULT}/geometry/");
    let all = files.beside().clone();
    let of_vault = all.into_iter().filter(|(at, _)| at.starts_with(&root));
    there.beside().extend(of_vault);
    there
}

#[test]
fn a_part_of_the_vault_opens_with_the_shape_it_was_saved_with() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let (texts, files) = (kangal_vault::MemoryStore::new(), MemoryStore::default());
    at_vault(&mut ws, &texts, &files, true);
    let bolt = ws.cx.build.shapes[0].clone();
    let note = dialog(&mut ws, &mut disk, "vault_save", |_| {});
    assert!(note.contains("saved to the vault"), "{note}");
    // What is being written is written.
    ws.set_kept_geometry(None);
    drop(ws);

    let there = shared(&files);
    assert!(!there.beside().is_empty(), "it is in the vault");
    // By a version whose features have other keys.
    for bytes in there.beside().values_mut() {
        *bytes = of_another_program(bytes).unwrap();
    }
    let mut bob = Workspace::new();
    bob.set_vault_user("bob", None);
    at_vault(&mut bob, &texts, &there, false);
    dialog(&mut bob, &mut disk, "vault_open_item", |ws| {
        pick(ws, "f_vd_items", "Bolt");
        let rule = FieldValue::Choice {
            options: &kangal_vault::Rule::KEYS,
            selected: 0,
        };
        ws.set_field("f_vd_rule", rule);
    });
    assert_eq!(bob.cx.doc.state.name, "Bolt");
    assert_eq!(bob.update_runs(), 0, "no feature ran");
    let shown = &bob.cx.build.shapes[0];
    assert_eq!(format!("{:?}", shown.solid), format!("{:?}", bolt.solid));
}

/// Without a file beside the part there is none in the vault either.
#[test]
fn the_setting_for_the_file_beside_a_part_holds_for_the_vault() {
    let mut disk = Disk::new();
    let mut ws = saved_parts(&mut disk);
    let mut options = ws.cx.options.clone();
    options.set(&KEEP_BESIDE, &RowValue::Flag(false)).unwrap();
    ws.change_options(options);
    let (texts, files) = (kangal_vault::MemoryStore::new(), MemoryStore::default());
    at_vault(&mut ws, &texts, &files, true);
    dialog(&mut ws, &mut disk, "vault_save", |_| {});
    ws.set_kept_geometry(None);
    assert!(shared(&files).beside().is_empty());
}
