// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where documents named by a path are read from and written to.
//!
//! The core never touches storage: it asks the front end through
//! `Cx::file_request`. The MCP handler answers those requests through a
//! [`Storage`], chosen by whoever hosts the handler (the `openkangal-mcp` binary
//! uses the file system; tests use [`MemoryStorage`]; a sandboxed host can use
//! [`NoStorage`] and let agents move documents as text).

use std::collections::BTreeMap;

pub trait Storage: Send {
    /// The text stored at `location`, or a message saying why it cannot be read.
    fn read(&mut self, location: &str) -> Result<String, String>;
    /// The bytes stored at `location` (a foreign file to open or import:
    /// STL, STEP). The default reads it as text.
    fn read_bytes(&mut self, location: &str) -> Result<Vec<u8>, String> {
        self.read(location).map(String::into_bytes)
    }
    /// Stores `text` at `location`, or says why it cannot.
    fn write(&mut self, location: &str, text: &str) -> Result<(), String>;
    /// Stores binary `bytes` (an export) at `location`, or says why it cannot.
    fn write_bytes(&mut self, location: &str, bytes: &[u8]) -> Result<(), String>;
    /// Whether a file is at `location` already. Default: one that can be read.
    fn holds(&mut self, location: &str) -> bool {
        self.read_bytes(location).is_ok()
    }
    /// Whether a document that is handed over as text may be said to come from
    /// `location`: it is saved there, and what is kept beside a document is
    /// looked for there. An error says why not. Default: a name like any other.
    fn takes_place(&mut self, _location: &str) -> Result<(), String> {
        Ok(())
    }
    /// `location` as another program finds it too: a full path where there
    /// are folders. Default: as it is.
    fn full_place(&mut self, location: &str) -> String {
        location.to_owned()
    }
    /// Whether the file at `location` can only be read: its document then
    /// refuses edits, as in the window. Default: no.
    fn is_read_only(&mut self, _location: &str) -> bool {
        false
    }
    /// How many earlier versions of a file a save keeps beside it (0: none;
    /// `Options::backup_copies`); told before each save.
    fn set_backup(&mut self, _copies: usize) {}
    /// The locations of the files in `folder`, where it can be listed (to
    /// find a document a product points to by its id); default none.
    fn list(&mut self, _folder: &str) -> Vec<String> {
        Vec::new()
    }
    /// [`Storage::list`] of `folder`, `top` or one below it, without links
    /// that lead out of `top`.
    fn list_below(&mut self, _top: &str, folder: &str) -> Vec<String> {
        self.list(folder)
    }
    /// Makes sure files can be written into `folder`, making it where it is
    /// missing: asked before a step that cannot be taken back (a check-out)
    /// and hands out files afterwards. Default: nothing to prepare.
    fn prepare_folder(&mut self, _folder: &str) -> Result<(), String> {
        Ok(())
    }
    /// The store of the vault in `directory` (made when `create`), for
    /// `FileRequest::OpenVault`; default: none, this storage has no folders
    /// to keep a vault in.
    fn vault_store(
        &mut self,
        _directory: &str,
        _create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        Err("this server has no file storage to keep a vault in".into())
    }
}

/// The name of the person at the keyboard, from the operating system (the
/// default user of a vault; Options may change it).
pub fn os_user() -> String {
    std::env::var("USERNAME")
        .or_else(|_| std::env::var("USER"))
        .ok()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or_else(|| "user".into())
}

/// No storage at all: every path is refused. Documents can still be moved as
/// text (`get_document_text`, `load_document_text`).
#[derive(Debug, Default)]
pub struct NoStorage;

impl Storage for NoStorage {
    fn read(&mut self, _location: &str) -> Result<String, String> {
        Err("this server has no file storage; use load_document_text".into())
    }

    fn write(&mut self, _location: &str, _text: &str) -> Result<(), String> {
        Err("this server has no file storage; use get_document_text".into())
    }

    fn write_bytes(&mut self, _location: &str, _bytes: &[u8]) -> Result<(), String> {
        Err("this server has no file storage; call export_file without a path to get the file as base64".into())
    }
}

/// Why the file at `location` was not read. The system's own words are in the
/// language of the machine, so the usual reasons are said in ours.
#[cfg(not(target_arch = "wasm32"))]
fn not_read(location: &str, e: &std::io::Error) -> String {
    use std::io::ErrorKind;
    match e.kind() {
        ErrorKind::NotFound => format!("{location}: there is no such file"),
        ErrorKind::PermissionDenied => format!("{location}: this file may not be read"),
        _ => format!("{location}: {e}"),
    }
}

/// Why the file at `location` was not written.
#[cfg(not(target_arch = "wasm32"))]
fn not_written(location: &str, e: &std::io::Error) -> String {
    let why = match e.kind() {
        std::io::ErrorKind::NotFound => {
            "this folder does not exist; make it first or give another path".to_owned()
        }
        _ => crate::disk::why(e),
    };
    format!("{location} was not saved: {why}")
}

/// Documents as files: a location is a path. Used by the `openkangal-mcp` binary
/// and by the GUI for the paths agents give to `open_file` / `save_file`.
///
/// [`FileSystem::default`] is unrestricted: a location is any path the process
/// can reach, relative ones to its working directory (the stdio server, where
/// the agent's host started the process and is trusted as the user is).
/// [`FileSystem::rooted`] confines every location to a folder; the HTTP
/// transports use it, because any local program can connect to their port.
#[cfg(not(target_arch = "wasm32"))]
#[derive(Debug, Default)]
pub struct FileSystem {
    backup: usize,
    /// The canonical folder everything stays inside, when confined.
    root: Option<std::path::PathBuf>,
    /// The same folder as it was named, made absolute: a full path may begin
    /// with either.
    named: Option<std::path::PathBuf>,
}

#[cfg(not(target_arch = "wasm32"))]
impl FileSystem {
    /// A file system confined to `root` (which must exist): relative
    /// locations are taken from it, absolute ones have to begin with it,
    /// `..` is refused, and a symbolic link that leads out of it does not
    /// work.
    pub fn rooted(root: impl AsRef<std::path::Path>) -> Result<FileSystem, String> {
        let root = root.as_ref();
        let canonical = std::fs::canonicalize(root)
            .map_err(|e| format!("the root folder {}: {e}", root.display()))?;
        if !canonical.is_dir() {
            return Err(format!("the root {} is not a folder", root.display()));
        }
        Ok(FileSystem {
            backup: 0,
            named: std::path::absolute(root).ok(),
            root: Some(canonical),
        })
    }

    /// The canonical root folder, when confined.
    pub fn root(&self) -> Option<&std::path::Path> {
        self.root.as_deref()
    }

    /// The path `location` names, or why it is outside the root.
    fn resolve(&self, location: &str) -> Result<std::path::PathBuf, String> {
        use std::path::Component;
        let Some(root) = &self.root else {
            return Ok(location.into());
        };
        let outside = |why: &str| {
            format!(
                "{location}: {why}; this server only reaches files inside {}",
                crate::root_path::shown(root)
            )
        };
        let mut path = root.clone();
        let given = std::path::Path::new(location);
        // Only by its text: a place outside is not even looked at.
        let inside = [Some(root), self.named.as_ref()]
            .into_iter()
            .flatten()
            .find_map(|r| crate::root_path::below(given, r));
        for part in inside.as_deref().unwrap_or(given).components() {
            match part {
                Component::Normal(name) => path.push(name),
                Component::CurDir => {}
                Component::ParentDir => return Err(outside("'..' is not allowed")),
                Component::RootDir | Component::Prefix(_) => {
                    return Err(outside("the path is outside the root folder"))
                }
            }
        }
        // Follow symbolic links on the part that exists (the file itself, or
        // for a new file the nearest existing folder above it) and check the
        // result is still inside.
        let mut existing = path.as_path();
        let mut tail = Vec::new();
        let real = loop {
            match std::fs::canonicalize(existing) {
                Ok(real) => break real,
                Err(_) => match (existing.parent(), existing.file_name()) {
                    (Some(parent), Some(name)) if parent.starts_with(root) => {
                        tail.push(name.to_owned());
                        existing = parent;
                    }
                    _ => return Err(outside("the path cannot be resolved")),
                },
            }
        };
        if !real.starts_with(root) {
            return Err(outside("the path leads out of the root folder"));
        }
        let mut resolved = real;
        resolved.extend(tail.iter().rev());
        Ok(resolved)
    }

    /// The file `location` names for a write: [`FileSystem::resolve`], and
    /// never the root itself (`""`, `"."`, `"sub/.."`) or an existing folder,
    /// whose temporary file would land in the folder above.
    fn resolve_file(&self, location: &str) -> Result<std::path::PathBuf, String> {
        let path = self.resolve(location)?;
        if self.root.as_deref() == Some(path.as_path()) {
            return Err(format!(
                "{location}: names the root folder itself; give a file name inside it"
            ));
        }
        if path.is_dir() {
            return Err(format!("{location}: is a folder; give a file name"));
        }
        Ok(path)
    }
}

/// The folder given with `--root DIR` or `--root=DIR`; `Err` when the value
/// is missing.
#[cfg(not(target_arch = "wasm32"))]
pub fn root_option(args: &[String]) -> Result<Option<String>, String> {
    for (i, a) in args.iter().enumerate() {
        let value = if a == "--root" {
            args.get(i + 1).map(String::as_str)
        } else if let Some(v) = a.strip_prefix("--root=") {
            Some(v)
        } else {
            continue;
        };
        return match value {
            Some(v) if !v.is_empty() => Ok(Some(v.to_owned())),
            _ => Err("--root needs a folder".into()),
        };
    }
    Ok(None)
}

/// The file system an HTTP transport serves files from: confined to `root`,
/// or without one to the process's current directory (any local program can
/// connect to the port, so it never gets the whole disk).
#[cfg(not(target_arch = "wasm32"))]
pub fn http_file_system(root: Option<&str>) -> Result<FileSystem, String> {
    FileSystem::rooted(root.unwrap_or("."))
}

#[cfg(not(target_arch = "wasm32"))]
impl Storage for FileSystem {
    fn read(&mut self, location: &str) -> Result<String, String> {
        let path = self.resolve(location)?;
        std::fs::read_to_string(path).map_err(|e| not_read(location, &e))
    }

    fn read_bytes(&mut self, location: &str) -> Result<Vec<u8>, String> {
        let path = self.resolve(location)?;
        std::fs::read(path).map_err(|e| not_read(location, &e))
    }

    fn holds(&mut self, location: &str) -> bool {
        self.resolve(location).is_ok_and(|path| path.is_file())
    }

    fn is_read_only(&mut self, location: &str) -> bool {
        let file = self.resolve(location).ok();
        let about = file.and_then(|path| std::fs::metadata(path).ok());
        about.is_some_and(|m| m.is_file() && m.permissions().readonly())
    }

    fn takes_place(&mut self, location: &str) -> Result<(), String> {
        match &self.root {
            Some(_) => self.resolve_file(location).map(drop),
            None => Ok(()),
        }
    }

    fn full_place(&mut self, location: &str) -> String {
        let full = self.resolve(location).ok();
        let full = full.and_then(|p| std::path::absolute(p).ok());
        full.map_or_else(|| location.to_owned(), |p| crate::root_path::shown(&p))
    }

    fn vault_store(
        &mut self,
        directory: &str,
        create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        let path = self.resolve(directory)?;
        crate::vault_store::FolderStore::open(&path, create)
            .map(|s| Box::new(s) as Box<dyn kangal_vault::VaultStore>)
    }

    fn prepare_folder(&mut self, folder: &str) -> Result<(), String> {
        let path = self.resolve(folder)?;
        crate::disk::prepare_folder(&path)
    }

    /// Atomic, with a `.bak` of the old file when the option asks for it
    /// ([`crate::disk::save_file`]).
    fn write(&mut self, location: &str, text: &str) -> Result<(), String> {
        let path = self.resolve_file(location)?;
        crate::disk::save_file(&path, text.as_bytes(), self.backup)
            .map_err(|e| not_written(location, &e))
    }

    fn write_bytes(&mut self, location: &str, bytes: &[u8]) -> Result<(), String> {
        let path = self.resolve_file(location)?;
        crate::disk::write_file(&path, bytes).map_err(|e| not_written(location, &e))
    }

    fn set_backup(&mut self, copies: usize) {
        self.backup = copies;
    }

    fn list(&mut self, folder: &str) -> Vec<String> {
        let Ok(path) = self.resolve(folder) else {
            return Vec::new();
        };
        let Ok(dir) = std::fs::read_dir(path) else {
            return Vec::new();
        };
        // Locations in the form the caller gave the folder in.
        dir.filter_map(|e| {
            Some(
                std::path::Path::new(folder)
                    .join(e.ok()?.file_name())
                    .to_string_lossy()
                    .into_owned(),
            )
        })
        .collect()
    }

    fn list_below(&mut self, top: &str, folder: &str) -> Vec<String> {
        let Ok(within) = self.resolve(top) else {
            return Vec::new();
        };
        let mut all = self.list(folder);
        all.retain(|l| {
            // Confined, a link is resolved to its target already.
            let inside = |e: &std::path::Path| {
                e.starts_with(&within) && !crate::disk::leads_outside(&within, e)
            };
            self.resolve(l).is_ok_and(|e| inside(&e))
        });
        all
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use super::*;
    use crate::vault_store::tests::link_folder;

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("kangal-root-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("root").join("sub")).unwrap();
        std::fs::create_dir_all(dir.join("outside")).unwrap();
        std::fs::write(dir.join("outside").join("secret.txt"), "secret").unwrap();
        dir
    }

    #[test]
    fn a_rooted_file_system_stays_inside_its_root() {
        let dir = scratch("guard");
        let mut fs = FileSystem::rooted(dir.join("root")).unwrap();
        // Relative paths work, new files too, in folders that exist.
        fs.write("sub/a.kpart", "text").unwrap();
        assert_eq!(fs.read("sub/a.kpart").unwrap(), "text");
        assert!(fs
            .read("./sub/../sub/a.kpart")
            .unwrap_err()
            .contains("'..'"));
        fs.write_bytes("b.bin", &[1, 2]).unwrap();
        assert_eq!(fs.read_bytes("b.bin").unwrap(), vec![1, 2]);
        assert_eq!(
            fs.list("sub"),
            vec![format!("sub{}a.kpart", std::path::MAIN_SEPARATOR)]
        );
        // A full path inside the root is the same file, however the root is
        // written.
        let full = dir.join("root").join("sub").join("a.kpart");
        assert_eq!(fs.read(full.to_str().unwrap()).unwrap(), "text");
        let canonical = std::fs::canonicalize(&full).unwrap();
        assert_eq!(fs.read(canonical.to_str().unwrap()).unwrap(), "text");
        let new = dir.join("root").join("new.kpart");
        fs.write(new.to_str().unwrap(), "new").unwrap();
        assert_eq!(fs.read("new.kpart").unwrap(), "new");
        // A folder beside the root whose name begins like it, and a way out.
        for bad in ["root2/a.kpart", "root/../outside/secret.txt"] {
            let bad = dir.join(bad);
            assert!(fs.read(bad.to_str().unwrap()).is_err(), "{}", bad.display());
        }
        // Everything that names a place outside is an error, not a panic.
        let secret = dir.join("outside").join("secret.txt");
        for bad in [
            secret.to_str().unwrap(),
            "../outside/secret.txt",
            "sub/../../outside/secret.txt",
            "..",
            "/etc/passwd",
            "C:/Windows/win.ini",
            "C:win.ini",
        ] {
            assert!(fs.read(bad).is_err(), "{bad}");
            assert!(fs.write(bad, "x").is_err(), "{bad}");
            assert!(fs.write_bytes(bad, b"x").is_err(), "{bad}");
            assert!(fs.takes_place(bad).is_err(), "{bad}");
        }
        assert!(fs.takes_place("").is_err(), "beside the root is outside");
        assert!(fs.takes_place("sub/b.kpart").is_ok());
        assert!(FileSystem::default().takes_place("/etc/a.kpart").is_ok());
        assert!(fs.list("..").is_empty());
        assert_eq!(
            std::fs::read_to_string(&secret).unwrap(),
            "secret",
            "nothing outside was touched"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The root itself (`""`, `"."`) or a folder inside it is never a write
    /// target: before, the temporary file of such a write was made as
    /// `<root>.tmp` in the folder above the root, then removed.
    #[test]
    fn a_rooted_file_system_never_writes_to_the_root_or_a_folder() {
        let dir = scratch("self");
        let beside = dir.join("root.tmp");
        std::fs::write(&beside, "beside").unwrap();
        std::fs::write(dir.join("root").join("sub.tmp"), "inside").unwrap();
        let mut fs = FileSystem::rooted(dir.join("root")).unwrap();
        for target in ["", ".", "./", "sub", "sub/.", "sub/"] {
            assert!(fs.write(target, "x").is_err(), "{target:?}");
            assert!(fs.write_bytes(target, b"x").is_err(), "{target:?}");
        }
        fs.set_backup(1);
        assert!(fs.write(".", "x").is_err());
        assert_eq!(std::fs::read_to_string(&beside).unwrap(), "beside");
        assert_eq!(
            std::fs::read_to_string(dir.join("root").join("sub.tmp")).unwrap(),
            "inside"
        );
        assert!(dir.join("root").is_dir() && dir.join("root").join("sub").is_dir());
        // The root can still be listed and files inside it written.
        fs.write("./a.kpart", "a").unwrap();
        assert_eq!(fs.list(".").len(), 3);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rooted_file_system_refuses_links_out_of_the_root() {
        let dir = scratch("link");
        let link = dir.join("root").join("escape");
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(dir.join("outside"), &link).is_ok();
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_dir(dir.join("outside"), &link).is_ok();
        if made {
            let mut fs = FileSystem::rooted(dir.join("root")).unwrap();
            assert!(fs.read("escape/secret.txt").is_err());
            assert!(fs.write("escape/new.txt", "x").is_err());
            assert!(!dir.join("outside").join("new.txt").exists());
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A search below a folder stays in it: a link out of it is not listed,
    /// one to a folder within it is.
    #[test]
    fn a_list_below_a_folder_leaves_out_links_that_lead_out_of_it() {
        let dir = scratch("below");
        let top = dir.join("root");
        std::fs::write(top.join("a.kpart"), "a").unwrap();
        let links = [top.join("away"), top.join("near")];
        link_folder(&dir.join("outside"), &links[0]);
        link_folder(&top.join("sub"), &links[1]);
        let confined = FileSystem::rooted(dir.clone()).unwrap();
        for mut fs in [FileSystem::default(), confined] {
            let at = top.to_string_lossy().into_owned();
            assert_eq!(fs.list(&at).len(), 4);
            let mut below = fs.list_below(&at, &at);
            below.sort();
            let names = ["a.kpart", "near", "sub"].map(|n| top.join(n));
            assert_eq!(below, names.map(|n| n.to_string_lossy().into_owned()));
        }
        // The links go first, so that cleaning up cannot follow them.
        for link in links {
            let _ = std::fs::remove_dir(&link).or_else(|_| std::fs::remove_file(&link));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_root_option_is_parsed() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(root_option(&args(&["--http", "1"])), Ok(None));
        assert_eq!(root_option(&args(&["--root", "d"])), Ok(Some("d".into())));
        assert_eq!(root_option(&args(&["--root=d e"])), Ok(Some("d e".into())));
        assert!(root_option(&args(&["--root"])).is_err());
        assert!(root_option(&args(&["--root="])).is_err());
    }

    #[test]
    fn the_unrooted_file_system_takes_any_path() {
        let dir = scratch("open");
        let secret = dir.join("outside").join("secret.txt");
        let mut fs = FileSystem::default();
        assert_eq!(fs.read(secret.to_str().unwrap()).unwrap(), "secret");
        assert!(FileSystem::rooted(dir.join("missing")).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Documents kept in memory by location (tests, sandboxes).
#[derive(Debug, Default, Clone)]
pub struct MemoryStorage {
    pub files: BTreeMap<String, String>,
    /// Binary files (exports) by location.
    pub blobs: BTreeMap<String, Vec<u8>>,
    /// The vaults by their folder; clones of a store share their contents.
    pub vaults: kangal_core::held::Shared<BTreeMap<String, kangal_vault::MemoryStore>>,
}

impl MemoryStorage {
    /// Not over a file another version of the program made, as on a disk.
    fn may_be_written(&mut self, location: &str) -> Result<(), String> {
        let there = self.read_bytes(location).unwrap_or_default();
        match kangal_core::file_version::other_version(location, &there) {
            Some(other) => Err(format!("{location} was not saved: {}", other.refusal())),
            None => Ok(()),
        }
    }
}

impl Storage for MemoryStorage {
    fn vault_store(
        &mut self,
        directory: &str,
        create: bool,
    ) -> Result<Box<dyn kangal_vault::VaultStore>, String> {
        let mut vaults = self.vaults.borrow_mut();
        if !create && !vaults.contains_key(directory) {
            return Err(format!("{directory} is not a folder"));
        }
        let store = vaults.entry(directory.to_owned()).or_default().clone();
        Ok(Box::new(store))
    }

    fn read(&mut self, location: &str) -> Result<String, String> {
        self.files
            .get(location)
            .cloned()
            .ok_or_else(|| format!("{location}: no such file"))
    }

    fn read_bytes(&mut self, location: &str) -> Result<Vec<u8>, String> {
        match self.blobs.get(location) {
            Some(b) => Ok(b.clone()),
            None => self.read(location).map(String::into_bytes),
        }
    }

    fn write(&mut self, location: &str, text: &str) -> Result<(), String> {
        self.may_be_written(location)?;
        self.files.insert(location.to_owned(), text.to_owned());
        Ok(())
    }

    fn write_bytes(&mut self, location: &str, bytes: &[u8]) -> Result<(), String> {
        self.may_be_written(location)?;
        self.blobs.insert(location.to_owned(), bytes.to_vec());
        Ok(())
    }

    fn list(&mut self, folder: &str) -> Vec<String> {
        self.files
            .keys()
            .filter(|k| kangal_core::product::folder_of(k) == Some(folder))
            .cloned()
            .collect()
    }
}
