// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which sources take part in computing the geometry of a part, and their
//! digest (docs/design/kept-geometry.md, "Which kernel"). Part of build.rs;
//! `src/kept_geometry/fingerprint_tests.rs` tests it.
//!
//! The crates are not listed: they are what the manifest of this crate
//! names, and what those crates name. A new dependency counts by itself.
//! Listed is only what does not count, so forgetting something costs an
//! opening that computes, never a wrong shape.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// The crate whose update computes the geometry.
const TOP: &str = "kangal-model";

/// Crates of the program that no result of a feature comes from: studies, the
/// sheets of drawings, and what the program is called. What a crate that does
/// count names as well counts all the same.
pub const NO_GEOMETRY_CRATES: [&str; 3] = ["kangal-analysis", "kangal-drafting", "kangal-name"];

/// The entries of a manifest that say what the crate is and not what it is
/// built from.
const WORDS: [&str; 3] = ["description = ", "authors = ", "repository = "];

/// Modules of kangal-model that make no geometry of a part: they show, store
/// or place it. A name that ends in `_` stands for all that begin with it.
pub const NO_GEOMETRY: [&str; 24] = [
    "analysis",
    "analysis_",
    "asm_",
    "bill",
    "clash",
    "clash_mesh",
    "compass",
    "document_macros",
    "drawing_",
    "failed_faces",
    "format",
    "identity",
    "kinematics",
    "lib",
    "named_views",
    "organisation",
    "part_number",
    "product",
    "product_format",
    "shop_notes",
    "timings",
    "version",
    "view_settings",
    // Seams between the parts of a product: read from the solids, never in them.
    "welds",
];

/// Does `entry` of [`NO_GEOMETRY`] stand for `module`?
pub fn stands_for(entry: &str, module: &str) -> bool {
    entry == module || (entry.ends_with('_') && module.starts_with(entry))
}

/// A file that counts: its crate, its place in the crate, where it is.
pub struct Source {
    pub of: String,
    pub inside: String,
    pub path: PathBuf,
}

impl Source {
    /// What of the file counts.
    pub fn text(&self) -> String {
        let bytes = std::fs::read(&self.path).unwrap_or_default();
        let text = String::from_utf8_lossy(&bytes);
        let lines: Vec<&str> = match self.path.extension().and_then(|e| e.to_str()) {
            Some("rs") => code(&text),
            Some("toml") => text
                .lines()
                .filter(|l| !l.starts_with('#') && !WORDS.iter().any(|w| l.starts_with(w)))
                .collect(),
            _ => text.lines().collect(),
        };
        lines.join("\n")
    }

    /// The files this source takes into the program.
    fn included(&self) -> Vec<Source> {
        if self.path.extension().is_none_or(|e| e != "rs") {
            return Vec::new();
        }
        let text = self.text();
        let folder = self.path.parent().unwrap_or(&self.path);
        ["include_str!(", "include_bytes!("]
            .iter()
            .flat_map(|call| text.split(call).skip(1))
            .filter_map(|rest| rest.trim_start().strip_prefix('"')?.split('"').next())
            .map(|place| Source {
                of: self.of.clone(),
                inside: format!("{}: {place}", self.inside),
                path: plain(&folder.join(place)),
            })
            .collect()
    }
}

/// `path` with its `..` worked out.
fn plain(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

/// All that takes part in computing geometry.
#[derive(Default)]
pub struct Sources {
    pub files: Vec<Source>,
    /// Crates of others by name and version.
    pub others: BTreeSet<String>,
    /// What cargo has to look at: when any of it changes, the digest may.
    /// Of a folder it looks at everything below.
    pub watched: Vec<PathBuf>,
    /// Dependencies that are nowhere to be found.
    pub missing: Vec<String>,
}

impl Sources {
    /// Those of the workspace whose crates lie in the folder `crates`.
    pub fn of(crates: &Path) -> Sources {
        let mut out = Sources::default();
        let mut own = BTreeSet::new();
        let mut foreign = Vec::new();
        let mut next = vec![TOP.to_owned()];
        while let Some(name) = next.pop() {
            if NO_GEOMETRY_CRATES.contains(&name.as_str()) || own.contains(&name) {
                continue;
            }
            let Ok(manifest) = std::fs::read_to_string(crates.join(&name).join("Cargo.toml"))
            else {
                foreign.push(name);
                continue;
            };
            next.extend(dependencies(&manifest));
            own.insert(name);
        }
        for name in own {
            out.add_crate(&crates.join(&name), &name);
        }
        let lock = crates.parent().unwrap_or(crates).join("Cargo.lock");
        out.add_others(&std::fs::read_to_string(&lock).unwrap_or_default(), foreign);
        out.watched.push(lock);
        out
    }

    fn add_crate(&mut self, folder: &Path, name: &str) {
        let (manifest, src) = (folder.join("Cargo.toml"), folder.join("src"));
        let counts = |module: &str| {
            name != TOP || !NO_GEOMETRY.iter().any(|entry| stands_for(entry, module))
        };
        let mut paths = vec![manifest.clone()];
        find(&src, &counts, &mut paths);
        let mut files: Vec<Source> = paths
            .into_iter()
            .map(|path| {
                let inside = path.strip_prefix(folder).unwrap_or(&path);
                Source {
                    of: name.to_owned(),
                    inside: inside.to_string_lossy().replace('\\', "/"),
                    path,
                }
            })
            .collect();
        self.watched.extend([manifest, src.clone()]);
        // What a source takes in from elsewhere, such as a font.
        let taken: Vec<Source> = files.iter().flat_map(Source::included).collect();
        for file in taken.into_iter().filter(|f| !f.path.starts_with(&src)) {
            self.watched.push(file.path.clone());
            files.push(file);
        }
        files.sort_by(|a, b| a.inside.cmp(&b.inside));
        files.dedup_by(|a, b| a.inside == b.inside);
        self.files.extend(files);
    }

    /// The crates of others `names`, and all they need, as `lock` has them.
    fn add_others(&mut self, lock: &str, mut names: Vec<String>) {
        let packages: Vec<Locked> = lock
            .split("[[package]]")
            .skip(1)
            .map(Locked::read)
            .collect();
        let mut met = BTreeSet::new();
        while let Some(name) = names.pop() {
            if !met.insert(name.clone()) {
                continue;
            }
            let before = self.others.len();
            for p in packages.iter().filter(|p| p.name == name) {
                self.others.insert(format!("{} {}", p.name, p.version));
                names.extend(p.needs.iter().map(|n| (*n).to_owned()));
            }
            if self.others.len() == before {
                self.missing.push(name);
            }
        }
    }

    /// 128 bits as hexadecimal digits.
    pub fn digest(&self) -> String {
        // Two digests with other beginnings.
        let mut digests = [Digest(0xcbf2_9ce4_8422_2325), Digest(0x9e37_79b9_7f4a_7c15)];
        let mut add = |text: &str| digests.iter_mut().for_each(|d| d.add(text));
        self.others.iter().for_each(|o| add(o));
        for file in &self.files {
            add(&file.of);
            add(&file.inside);
            add(&file.text());
        }
        let [a, b] = digests;
        format!("{:016x}{:016x}", a.0, b.0)
    }
}

/// A package of Cargo.lock.
struct Locked<'a> {
    name: &'a str,
    version: &'a str,
    needs: Vec<&'a str>,
}

impl<'a> Locked<'a> {
    fn read(package: &'a str) -> Locked<'a> {
        let value = |key: &str| {
            let mut lines = package.lines();
            lines
                .find_map(|l| l.strip_prefix(key)?.strip_prefix(" = "))
                .map_or("", |v| v.trim_matches('"'))
        };
        // `"name",` or `"name version",`
        let need = |l: &'a str| l.trim().strip_prefix('"')?.split([' ', '"']).next();
        Locked {
            name: value("name"),
            version: value("version"),
            needs: package.lines().filter_map(need).collect(),
        }
    }
}

/// The names of the packages a manifest depends on, for any target; not
/// those of its tests.
fn dependencies(manifest: &str) -> Vec<String> {
    let of_dependencies = |table: &str| table == "dependencies" || table.ends_with(".dependencies");
    let mut out = Vec::new();
    let mut inside = false;
    for line in manifest.lines().map(str::trim) {
        if let Some(table) = line.strip_prefix('[') {
            let table = table.trim_end_matches(']');
            inside = of_dependencies(table);
            // [dependencies.name]
            if let Some((_, name)) = table.rsplit_once('.').filter(|(t, _)| of_dependencies(t)) {
                out.push(name.to_owned());
            }
        } else if let Some((key, value)) = line.split_once('=').filter(|_| inside) {
            if key.starts_with('#') {
                continue;
            }
            let renamed = value.split_once("package = \"");
            let name = match renamed.and_then(|(_, rest)| rest.split('"').next()) {
                Some(package) => package,
                None => key.split('.').next().unwrap_or(key).trim(),
            };
            out.push(name.to_owned());
        }
    }
    out
}

fn is_test(name: &str) -> bool {
    name.starts_with("test") || name.ends_with("_tests")
}

/// The files below `dir` but tests, `top` saying which of its entries
/// count.
fn find(dir: &Path, top: &dyn Fn(&str) -> bool, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for path in entries.filter_map(|e| Some(e.ok()?.path())) {
        let name = path.file_stem().unwrap_or_default().to_string_lossy();
        if is_test(&name) || !top(&name) {
            continue;
        }
        if path.is_dir() {
            find(&path, &|_| true, out);
        } else {
            out.push(path);
        }
    }
}

/// The lines of a source that count: no comments, no blank lines, no module
/// of tests (up to the brace that closes it).
fn code(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut lines = text.lines().peekable();
    while let Some(line) = lines.next() {
        let line = line.trim();
        let tests = lines
            .next_if(|l| line == "#[cfg(test)]" && l.trim() == "mod tests {")
            .map(|l| &l[..l.len() - l.trim_start().len()]);
        if let Some(indent) = tests {
            lines.by_ref().find(|l| l.strip_prefix(indent) == Some("}"));
        } else if !line.is_empty() && !line.starts_with("//") {
            out.push(line);
        }
    }
    out
}

/// FNV-1a, 64 bits.
struct Digest(u64);

impl Digest {
    fn add(&mut self, text: &str) {
        for b in text.bytes().chain([b'\n']) {
            self.0 = (self.0 ^ u64::from(b)).wrapping_mul(0x0000_0100_0000_01b3);
        }
    }
}
