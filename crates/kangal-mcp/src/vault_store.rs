// SPDX-License-Identifier: AGPL-3.0-or-later
//! The vault in a folder on disk (docs/design/vault.md): `VaultStore` over
//! `std::fs`. Beside `Storage`, as the front ends that read files use it.
//! Locks are files created with create-new, which is the one atomic step a
//! shared network folder gives; object files are made read-only. A link
//! inside the vault is never followed: it could lead out of the folder.
//! The documents (`objects/`), which are most of a vault, are gzip
//! files.

use flate2::{read::GzDecoder, write::GzEncoder, Compression};
use kangal_vault::VaultStore;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug)]
pub struct FolderStore {
    root: PathBuf,
}

impl FolderStore {
    /// The vault in `root`; `create` makes the folder when it is missing.
    pub fn open(root: &Path, create: bool) -> Result<Self, String> {
        if create {
            std::fs::create_dir_all(root).map_err(|e| format!("{}: {e}", root.display()))?;
        } else if !root.is_dir() {
            return Err(format!("{} is not a folder", root.display()));
        }
        Ok(FolderStore {
            root: root.to_path_buf(),
        })
    }

    /// The file a key names; keys that could leave the folder are refused,
    /// and so is a link anywhere on the way from the root to the file.
    fn path(&self, key: &str) -> Result<PathBuf, String> {
        let bad = key.is_empty()
            || key.starts_with('/')
            || key.contains(['\\', ':', '\0'])
            || key
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..");
        if bad {
            return Err(format!("{key} is not a vault key"));
        }
        let mut path = self.root.clone();
        for part in key.split('/') {
            path.push(part);
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.file_type().is_symlink() => {
                    return Err(format!("{key} leads through a link; a vault holds none"));
                }
                Ok(_) => {}
                // Nothing there, so nothing below it either.
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => return Err(io(e)),
            }
        }
        Ok(path)
    }

    /// The compressed file of a document's key.
    fn packed(&self, key: &str) -> Result<PathBuf, String> {
        self.path(&format!("{key}{PACKED_END}"))
    }

    fn walk(dir: &Path, prefix: &str, out: &mut Vec<String>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let Ok(kind) = e.file_type() else { continue };
            let name = e.file_name().to_string_lossy().into_owned();
            let key = format!("{prefix}{name}");
            if kind.is_dir() {
                Self::walk(&e.path(), &format!("{key}/"), out);
            } else if kind.is_file() {
                out.push(key);
            }
        }
    }
}

/// Keys of the documents, which are kept compressed.
const PACKED: &str = "objects/";
/// What the name of a compressed file ends with.
const PACKED_END: &str = ".gz";
/// No document is larger; a damaged or foreign file cannot fill the memory.
const LARGEST: u64 = 4 << 30;

fn pack(text: &str) -> std::io::Result<Vec<u8>> {
    let mut packer = GzEncoder::new(Vec::new(), Compression::default());
    packer.write_all(text.as_bytes())?;
    packer.finish()
}

fn unpack(bytes: &[u8]) -> std::io::Result<String> {
    let mut text = String::new();
    GzDecoder::new(bytes)
        .take(LARGEST)
        .read_to_string(&mut text)?;
    Ok(text)
}

fn io(e: std::io::Error) -> String {
    e.to_string()
}

impl VaultStore for FolderStore {
    fn get(&mut self, key: &str) -> Result<Option<String>, String> {
        let read = match key.starts_with(PACKED) {
            true => std::fs::read(self.packed(key)?).and_then(|bytes| unpack(&bytes)),
            false => std::fs::read_to_string(self.path(key)?),
        };
        match read {
            Ok(text) => Ok(Some(text)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(io(e)),
        }
    }

    fn put(&mut self, key: &str, text: &str) -> Result<(), String> {
        let path = self.path(key)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        // Under a name of its own beside it, then moved over: a reader never
        // sees half a file, and two people who save one item do not mix theirs.
        crate::disk::write_atomic(&path, text.as_bytes()).map_err(io)
    }

    fn put_new(&mut self, key: &str, text: &str) -> Result<bool, String> {
        let (path, bytes) = match key.starts_with(PACKED) {
            true => (self.packed(key)?, pack(text).map_err(io)?),
            false => (self.path(key)?, text.as_bytes().to_vec()),
        };
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path)
        {
            Ok(mut f) => {
                let written = f.write_all(&bytes);
                drop(f);
                if let Err(e) = written {
                    // Half an object would pass for the whole one ever after.
                    let _ = std::fs::remove_file(&path);
                    return Err(io(e));
                }
                if key.starts_with(PACKED) {
                    // Written once, never changed: the file says so.
                    if let Ok(meta) = std::fs::metadata(&path) {
                        let mut p = meta.permissions();
                        p.set_readonly(true);
                        let _ = std::fs::set_permissions(&path, p);
                    }
                }
                Ok(true)
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(false),
            Err(e) => Err(io(e)),
        }
    }

    fn delete(&mut self, key: &str) -> Result<(), String> {
        let path = match key.starts_with(PACKED) {
            true => self.packed(key)?,
            false => self.path(key)?,
        };
        match std::fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(io(e)),
        }
    }

    fn list(&mut self, prefix: &str) -> Result<Vec<String>, String> {
        let dir_part = prefix.rsplit_once('/').map_or("", |(d, _)| d);
        let start = if dir_part.is_empty() {
            self.root.clone()
        } else {
            self.path(dir_part)?
        };
        let lead = if dir_part.is_empty() {
            String::new()
        } else {
            format!("{dir_part}/")
        };
        let mut out = Vec::new();
        Self::walk(&start, &lead, &mut out);
        for key in out.iter_mut().filter(|k| k.starts_with(PACKED)) {
            if let Some(plain) = key.strip_suffix(PACKED_END) {
                *key = plain.to_owned();
            }
        }
        out.retain(|k| k.starts_with(prefix) && !k.ends_with(".tmp"));
        out.sort();
        Ok(out)
    }

    fn append(&mut self, key: &str, line: &str) -> Result<(), String> {
        let path = self.path(key)?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        let mut f = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .map_err(io)?;
        writeln!(f, "{line}").map_err(io)
    }

    fn file_to_read(&mut self, key: &str) -> Result<Option<String>, String> {
        let path = self.path(key)?;
        Ok(path.is_file().then(|| path.to_string_lossy().into_owned()))
    }

    fn file_to_write(&mut self, key: &str) -> Result<Option<String>, String> {
        let path = self.path(key)?;
        if path.exists() {
            return Ok(None);
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).map_err(io)?;
        }
        Ok(Some(path.to_string_lossy().into_owned()))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kangal_vault::{Actor, Ctx, State, Vault};

    fn temp() -> PathBuf {
        let name = kangal_core::platform::new_uuid();
        std::env::temp_dir().join(format!("openkangal-vault-test-{name}"))
    }

    #[test]
    fn a_vault_in_a_folder_keeps_items_locks_and_read_only_objects() {
        let dir = temp();
        let store = FolderStore::open(&dir, true).unwrap();
        let ctx = Ctx {
            actor: Actor {
                name: "alice".into(),
                ..Default::default()
            },
            now: "2026-12-20T09:00:00Z".into(),
        };
        let part = serde_json::json!({"format": "kpart", "id": "p1",
            "document": {"name": "Bracket", "features": []}})
        .to_string();
        let mut v = Vault::create(store.clone(), "T", &ctx.now).unwrap();
        v.save_new(&ctx, &part, "first").unwrap();
        v.check_out(&ctx, "p1", "/w/Bracket.kpart").unwrap();
        assert!(dir.join("locks/p1.lock").is_file());
        // A second user, a second handle on the same folder, sees the lock.
        let mut other = Vault::open(FolderStore::open(&dir, false).unwrap()).unwrap();
        let bob = Ctx {
            actor: Actor {
                name: "bob".into(),
                ..Default::default()
            },
            ..ctx.clone()
        };
        assert!(other.check_out(&bob, "p1", "/w").is_err());
        v.check_in(
            &ctx,
            "p1",
            &part.replace("[]", r#"[{"id":1}]"#),
            "more",
            false,
        )
        .unwrap();
        assert!(!dir.join("locks/p1.lock").exists());
        assert_eq!(other.status("p1").unwrap().unwrap().label, "A.2");
        v.promote(&ctx, "p1", None, false).unwrap();
        assert_eq!(other.status("p1").unwrap().unwrap().state, State::Frozen);
        // Objects are files named by their hash, read-only on disk.
        let mut objects = Vec::new();
        FolderStore::walk(&dir.join("objects"), "", &mut objects);
        assert_eq!(objects.len(), 2);
        for o in &objects {
            let meta = std::fs::metadata(dir.join("objects").join(o)).unwrap();
            assert!(meta.permissions().readonly(), "{o}");
        }
        assert!(dir.join("vault.json").is_file());
        let log: Vec<String> = FolderStore::open(&dir, false)
            .unwrap()
            .list("log/")
            .unwrap();
        assert_eq!(log.len(), 1);
        // Keys that leave the folder are refused.
        let mut s = FolderStore::open(&dir, false).unwrap();
        for bad in ["../x", "/abs", "a//b", "a\\b", "c:x", ""] {
            assert!(s.put(bad, "x").is_err(), "{bad}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn documents_are_kept_compressed() {
        let dir = temp();
        let mut store = FolderStore::open(&dir, true).unwrap();
        let text = r#"{"document": {"name": "Bracket"}}"#.repeat(200);
        assert_eq!(store.put_new("objects/ab/cd.json", &text), Ok(true));
        assert_eq!(store.put_new("objects/ab/cd.json", "other"), Ok(false));
        let file = dir.join("objects/ab/cd.json.gz");
        assert!(std::fs::metadata(&file).unwrap().len() * 5 < text.len() as u64);
        assert_eq!(store.get("objects/ab/cd.json").unwrap(), Some(text));
        assert_eq!(store.list("objects/").unwrap(), ["objects/ab/cd.json"]);
        // Half a file is an error, not a document.
        let bytes = std::fs::read(&file).unwrap();
        std::fs::write(dir.join("objects/ab/99.json.gz"), &bytes[..20]).unwrap();
        assert!(store.get("objects/ab/99.json").is_err());
        store.delete("objects/ab/99.json").unwrap();
        assert_eq!(store.get("objects/ab/99.json").unwrap(), None);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The file another program is writing beside the item (once the shared
    /// name `p1.tmp`) is neither used nor moved.
    #[test]
    fn a_save_does_not_touch_the_unfinished_file_of_another_writer() {
        let dir = temp();
        let mut store = FolderStore::open(&dir, true).unwrap();
        store.put("items/p1.json", "old").unwrap();
        let other = dir.join("items").join("p1.tmp");
        std::fs::write(&other, "half of what bob wri").unwrap();
        store.put("items/p1.json", "new").unwrap();
        assert_eq!(store.get("items/p1.json").unwrap().unwrap(), "new");
        assert_eq!(
            std::fs::read_to_string(&other).unwrap(),
            "half of what bob wri"
        );
        assert_eq!(store.list("items/").unwrap(), ["items/p1.json"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// What is bytes goes by its file: named for writing until it is there,
    /// then for reading; and never outside the vault.
    #[test]
    fn a_file_of_bytes_is_written_once_and_read_after() {
        let dir = temp();
        let mut store = FolderStore::open(&dir, true).unwrap();
        let key = "geometry/ab/cd.kgeom";
        assert_eq!(store.file_to_read(key), Ok(None));
        let file = store.file_to_write(key).unwrap().unwrap();
        std::fs::write(&file, [0, 159, 146]).unwrap();
        assert_eq!(store.file_to_write(key), Ok(None));
        assert_eq!(store.file_to_read(key), Ok(Some(file)));
        assert!(store.file_to_write("../cd.kgeom").is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A link to a folder: symbolic, or on Windows a junction, which needs
    /// no special right.
    pub(crate) fn link_folder(target: &Path, link: &Path) {
        #[cfg(unix)]
        std::os::unix::fs::symlink(target, link).unwrap();
        #[cfg(windows)]
        {
            let made = std::process::Command::new("cmd")
                .args(["/c", "mklink", "/J"])
                .args([link, target])
                .output()
                .unwrap();
            assert!(made.status.success(), "{made:?}");
        }
    }

    #[test]
    fn a_link_in_the_vault_is_neither_followed_nor_listed() {
        let dir = temp();
        let vault = dir.join("vault");
        let mut store = FolderStore::open(&vault, true).unwrap();
        store.put("items/p1.json", "one").unwrap();
        let outside = dir.join("outside");
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(outside.join("secret.json"), "secret").unwrap();
        let away = vault.join("items").join("away");
        link_folder(&outside, &away);
        // A circle: the vault inside itself.
        let round = vault.join("items").join("round");
        link_folder(&vault, &round);

        assert_eq!(store.list("items/").unwrap(), ["items/p1.json"]);
        assert!(store.get("items/away/secret.json").is_err());
        assert!(store.put("items/away/new.json", "x").is_err());
        assert!(store.put_new("items/away/new.json", "x").is_err());
        assert!(store.append("items/away/new.json", "x").is_err());
        assert!(store.delete("items/away/secret.json").is_err());
        assert!(store.list("items/away/").is_err());
        assert_eq!(std::fs::read_dir(&outside).unwrap().count(), 1);

        // The links go first, so that cleaning up cannot follow them.
        for link in [&away, &round] {
            let _ = std::fs::remove_dir(link).or_else(|_| std::fs::remove_file(link));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
