// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the fingerprint of the kernel takes in: a source that is left out
//! would show old geometry after an update of the program.

#[path = "../../fingerprint.rs"]
mod fingerprint;

use fingerprint::{stands_for, Source, Sources, NO_GEOMETRY, NO_GEOMETRY_CRATES};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

fn crates() -> PathBuf {
    let here = Path::new(env!("CARGO_MANIFEST_DIR"));
    here.parent().unwrap().to_owned()
}

#[test]
fn the_crates_a_part_is_computed_with_count() {
    let all = Sources::of(&crates());
    assert!(all.missing.is_empty(), "{:?}", all.missing);
    let counted: BTreeSet<&str> = all.files.iter().map(|f| f.of.as_str()).collect();
    for name in [
        "kangal-artisan",
        "kangal-base",
        "kangal-composite",
        "kangal-exchange",
        "kangal-geom",
        "kangal-implicit",
        "kangal-kernel",
        "kangal-layup",
        "kangal-mesh",
        "kangal-model",
        "kangal-sketch",
        "kangal-solve",
        "kangal-standard",
        "kangal-turbo",
        "kangal-voxel",
    ] {
        assert!(counted.contains(name), "{name}");
        assert!(all.watched.contains(&crates().join(name).join("src")));
    }
    for name in NO_GEOMETRY_CRATES {
        assert!(!counted.contains(name), "{name}");
    }
    for name in ["glam ", "manifold-rust "] {
        assert!(all.others.iter().any(|o| o.starts_with(name)), "{name}");
    }
    let has = |of: &str, inside: &str| all.files.iter().any(|f| f.of == of && f.inside == inside);
    assert!(
        has("kangal-geom", "src/bspline/surf/project.rs"),
        "in folders"
    );
    assert!(has("kangal-model", "src/update.rs"));
    assert!(!has("kangal-model", "src/asm_flexible.rs"));
    let font = |f: &Source| f.of == "kangal-sketch" && f.path.ends_with("Roboto-Regular.ttf");
    assert!(all.files.iter().any(font), "the font of texts in sketches");
    assert_eq!(all.digest(), super::FINGERPRINT, "as the build had it");
}

/// The lists of what does not count name what there is.
#[test]
fn nothing_is_left_out_that_is_not_there() {
    let src = crates().join("kangal-model/src");
    let modules: Vec<String> = std::fs::read_dir(src)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| p.file_stem().unwrap().to_string_lossy().into_owned())
        .collect();
    for entry in NO_GEOMETRY {
        assert!(modules.iter().any(|m| stands_for(entry, m)), "{entry}");
    }
    assert!(stands_for("asm_", "asm_mirror") && stands_for("product", "product"));
    assert!(!stands_for("product", "product_shape"), "a new one counts");
    for name in NO_GEOMETRY_CRATES {
        assert!(crates().join(name).join("Cargo.toml").is_file(), "{name}");
    }
}

/// A crate that is left out is used by nothing that makes geometry. If this
/// fails: either the crate counts from now on (take it from
/// `NO_GEOMETRY_CRATES`), or the use makes no geometry and is named here.
#[test]
fn the_crates_left_out_make_no_geometry() {
    let known = [
        // The content of documents that are no parts.
        "src/doc/file_io.rs",
        "src/doc/mod.rs",
        // Notes handed to a drawing.
        "src/part_notes/hand_over.rs",
        // Plies handed to a study.
        "src/layup/on_cells.rs",
        // The bend lines of a drawing.
        "src/sheet_metal/flat_drawing.rs",
        // The words beside the bends in the file of a cut piece, which is
        // written from a finished part.
        "src/sheet_metal/cut_file.rs",
    ];
    let names = ["kangal_analysis", "kangal_drafting", "crate::drawing"];
    for file in Sources::of(&crates()).files {
        let text = file.text();
        for name in names.iter().filter(|n| text.contains(**n)) {
            let known = file.of == "kangal-model" && known.contains(&file.inside.as_str());
            assert!(known, "{} {} uses {name}", file.of, file.inside);
        }
    }
}

/// A small workspace in a folder of its own.
struct Tree(PathBuf);

impl Tree {
    fn new() -> Tree {
        let name = format!("kangal-fingerprint-{}", crate::platform::new_uuid());
        let tree = Tree(std::env::temp_dir().join(name));
        tree.write(
            "crates/kangal-model/Cargo.toml",
            "[dependencies]\n# Wheels.\nkangal-wheel = { path = \"../kangal-wheel\" }\n\
             kangal-analysis = { path = \"../kangal-analysis\" }\n\
             [dev-dependencies]\nonly-tests = \"1\"\n",
        );
        tree.write("crates/kangal-model/src/update.rs", "fn update() {}\n");
        tree.write("crates/kangal-model/src/bill.rs", "fn bill() {}\n");
        tree.write(
            "crates/kangal-wheel/Cargo.toml",
            "[dependencies]\nnumbers.workspace = true\n\
             [target.'cfg(windows)'.dependencies]\nfast = \"2\"\n",
        );
        tree.write("crates/kangal-wheel/src/lib.rs", "mod blade;\n");
        tree.write(
            "crates/kangal-wheel/src/blade/mean/line.rs",
            "fn line() {}\n",
        );
        tree.write("crates/kangal-wheel/src/table.csv", "1;2\n");
        tree.write("crates/kangal-analysis/Cargo.toml", "[dependencies]\n");
        tree.write("crates/kangal-analysis/src/lib.rs", "fn study() {}\n");
        tree.write("Cargo.lock", LOCK);
        tree
    }

    fn write(&self, place: &str, text: &str) {
        let path = self.0.join(place);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn sources(&self) -> Sources {
        Sources::of(&self.0.join("crates"))
    }

    /// Whether the digest is another one with `text` at `place`; what was
    /// there comes back.
    fn differs(&self, place: &str, text: &str) -> bool {
        let before = self.sources().digest();
        let path = self.0.join(place);
        let was = std::fs::read_to_string(&path).ok();
        self.write(place, text);
        let now = self.sources().digest();
        match was {
            Some(was) => self.write(place, &was),
            None => std::fs::remove_file(path).unwrap(),
        }
        assert_eq!(self.sources().digest(), before);
        now != before
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const LOCK: &str = r#"version = 4

[[package]]
name = "fast"
version = "2.1.0"

[[package]]
name = "numbers"
version = "1.0.0"
source = "registry"
dependencies = [
 "deep 3.0.0",
]

[[package]]
name = "deep"
version = "3.0.0"

[[package]]
name = "only-tests"
version = "1.0.0"
"#;

#[test]
fn whatever_may_change_geometry_changes_the_fingerprint() {
    let tree = Tree::new();
    let all = tree.sources();
    let others: Vec<&str> = all.others.iter().map(String::as_str).collect();
    assert_eq!(others, ["deep 3.0.0", "fast 2.1.0", "numbers 1.0.0"]);
    assert!(all.missing.is_empty(), "{:?}", all.missing);
    let line = "crates/kangal-wheel/src/blade/mean/line.rs";
    for (place, text) in [
        (line, "fn line() { bent() }\n"),
        ("crates/kangal-wheel/src/blade/new.rs", "fn new() {}\n"),
        ("crates/kangal-wheel/src/table.csv", "1;3\n"),
        (
            "crates/kangal-model/src/update.rs",
            "fn update() { more() }\n",
        ),
        (
            "crates/kangal-model/src/bill_of_shapes.rs",
            "fn shape() {}\n",
        ),
        ("Cargo.lock", LOCK.replace("3.0.0", "3.0.1").as_str()),
        // What follows a module of tests.
        (
            line,
            "fn line() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\nfn after() {}\n",
        ),
    ] {
        assert!(tree.differs(place, text), "{place}: {text}");
    }
    for (place, text) in [
        (line, "// A note.\n\n    fn line() {}\n"),
        (
            line,
            "fn line() {}\n#[cfg(test)]\nmod tests {\n    fn t() {}\n}\n",
        ),
        (
            "crates/kangal-wheel/src/blade/mean/line_tests.rs",
            "fn t() {}\n",
        ),
        ("crates/kangal-model/src/bill.rs", "fn bill() { more() }\n"),
        (
            "crates/kangal-analysis/src/lib.rs",
            "fn study() { more() }\n",
        ),
        (
            "Cargo.lock",
            LOCK.replace("only-tests\"\nversion = \"1", "only-tests\"\nversion = \"2")
                .as_str(),
        ),
        (
            "crates/kangal-analysis/Cargo.toml",
            "description = \"Studies.\"\n[dependencies]\n",
        ),
    ] {
        assert!(!tree.differs(place, text), "{place}: {text}");
    }
}

#[test]
fn a_new_dependency_counts_by_itself() {
    let tree = Tree::new();
    let before = tree.sources().digest();
    tree.write(
        "crates/kangal-new/src/lib.rs",
        "include_bytes!(\"../../../font.ttf\");\n",
    );
    tree.write(
        "crates/kangal-new/Cargo.toml",
        "[dependencies.odd]\nversion = \"1\"\n",
    );
    tree.write("font.ttf", "A");
    assert_eq!(tree.sources().digest(), before, "nothing names it yet");
    tree.write(
        "crates/kangal-wheel/Cargo.toml",
        "[dependencies]\nshort = { package = \"kangal-new\", path = \"../kangal-new\" }\n",
    );
    let all = tree.sources();
    assert!(all.files.iter().any(|f| f.of == "kangal-new"));
    assert!(all.watched.contains(&tree.0.join("font.ttf")));
    assert_eq!(all.missing, ["odd"], "in no lock file");
    assert!(tree.differs("font.ttf", "B"), "taken in from elsewhere");
}
