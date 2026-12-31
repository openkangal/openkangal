// SPDX-License-Identifier: AGPL-3.0-or-later
//! `f64::max` steps over what is no number, so a residual or a used strength
//! found with it looks like 0 when the numbers broke down. The packages that
//! compute take `kangal_field::largest` or `kangal_field::larger` instead, which
//! keep it. The same is lost in a loop with `worst = worst.max(value)`, so that
//! is counted as well, by the names such a number goes by. What is left of both
//! are sizes and scales, or values looked at beside it; their number may fall and
//! not rise.

use std::path::Path;

/// The form that is not wanted.
const FORM: &str = "fold(0.0, f64::max)";

/// The names of a largest change, a rest or an error in a loop.
const NAMES: &[&str] = &[
    "change",
    "changed",
    "error",
    "fastest",
    "highest",
    "largest",
    "left",
    "most",
    "moved",
    "off",
    "residual",
    "rest",
    "strongest",
    "used",
    "worst",
];

/// The packages that compute or judge, and how often the form and the loop are
/// left in each (without its test files). Lower a number when some are gone.
/// Those of `kangal-linsolve` and `kangal-optimize`, which stand on no other
/// package, are scales that what is small is held against.
const LEFT: &[(&str, [usize; 2])] = &[
    ("kangal-additive", [0, 2]),
    ("kangal-analysis", [19, 0]),
    ("kangal-battery", [0, 0]),
    ("kangal-bearing", [0, 0]),
    ("kangal-blocks", [3, 0]),
    ("kangal-boards", [0, 0]),
    ("kangal-burn", [0, 1]),
    ("kangal-cable", [0, 0]),
    ("kangal-calibrate", [3, 0]),
    ("kangal-cmd-analysis", [12, 1]),
    ("kangal-composite", [0, 0]),
    ("kangal-condensed", [0, 0]),
    ("kangal-connect", [9, 0]),
    ("kangal-cooling", [0, 0]),
    ("kangal-coupled", [0, 0]),
    ("kangal-crack", [4, 0]),
    ("kangal-dies", [0, 0]),
    ("kangal-electro", [0, 0]),
    ("kangal-fasten", [0, 0]),
    ("kangal-fatigue", [0, 0]),
    ("kangal-fe", [23, 1]),
    ("kangal-float", [0, 0]),
    ("kangal-flow", [5, 0]),
    ("kangal-form", [0, 0]),
    ("kangal-forming", [0, 0]),
    ("kangal-given-out", [0, 0]),
    ("kangal-handcalc", [0, 0]),
    ("kangal-heat", [6, 1]),
    ("kangal-ice", [0, 0]),
    ("kangal-impact", [3, 0]),
    ("kangal-laws", [1, 0]),
    // The tenth, in `supernodal/general.rs`, is the size below which a pivot counts as
    // nothing, as in `factor.rs`. What is no number stays in the matrix, and refining
    // refuses the solution by what it leaves of the right side.
    ("kangal-linsolve", [10, 0]),
    ("kangal-loop", [0, 0]),
    ("kangal-machine", [0, 0]),
    ("kangal-motion", [7, 0]),
    ("kangal-mould", [0, 0]),
    ("kangal-network", [0, 1]),
    ("kangal-optics", [1, 0]),
    ("kangal-optimize", [4, 0]),
    ("kangal-particles", [0, 0]),
    ("kangal-pipe", [0, 0]),
    ("kangal-pulse", [0, 0]),
    ("kangal-response", [1, 0]),
    ("kangal-rotor", [2, 0]),
    ("kangal-sheet", [0, 0]),
    ("kangal-shell", [0, 0]),
    ("kangal-sound", [2, 2]),
    ("kangal-surface-waves", [0, 0]),
    ("kangal-topology", [3, 0]),
    ("kangal-volmesh", [6, 1]),
    ("kangal-walls", [0, 0]),
    ("kangal-waves", [0, 0]),
    ("kangal-wound", [0, 0]),
];

/// How often a line of `text` is `name = name.max(...)` with one of [`NAMES`].
fn loops(text: &str) -> usize {
    let is_loop = |line: &str| {
        let line = line.trim_start().trim_start_matches('*');
        let Some((name, rest)) = line.split_once(" = ") else {
            return false;
        };
        let own = rest.trim_start_matches('*').strip_prefix(name);
        NAMES.contains(&name) && own.is_some_and(|r| r.starts_with(".max("))
    };
    text.lines().filter(|l| is_loop(l)).count()
}

/// The files under `dir` with what `count` counts in them, and how often.
fn with_form(dir: &Path, count: fn(&str) -> usize, out: &mut Vec<(String, usize)>) {
    for entry in std::fs::read_dir(dir).expect("a readable directory") {
        let path = entry.expect("a readable entry").path();
        let name = path.file_name().expect("a name").to_string_lossy();
        if path.is_dir() {
            if name != "tests" {
                with_form(&path, count, out);
            }
        } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
            let text = std::fs::read_to_string(&path).expect("a UTF-8 source file");
            let found = count(&text);
            if found > 0 {
                out.push((path.display().to_string(), found));
            }
        }
    }
}

#[test]
fn no_solver_steps_over_what_is_no_number() {
    let crates = crate::repo_root().join("crates");
    let mut problems = Vec::new();
    let forms: [(&str, fn(&str) -> usize); 2] = [
        (FORM, |text| text.matches(FORM).count()),
        ("worst = worst.max(..)", loops),
    ];
    for (package, left) in LEFT {
        for ((form, count), left) in forms.iter().zip(left) {
            let mut files = Vec::new();
            with_form(&crates.join(package).join("src"), *count, &mut files);
            let found: usize = files.iter().map(|f| f.1).sum();
            if found > *left {
                files.sort();
                let files: Vec<String> =
                    files.iter().map(|(f, n)| format!("  {n} in {f}")).collect();
                problems.push(format!(
                    "{package}: `{form}` {found} times, {left} are known\n{}",
                    files.join("\n")
                ));
            }
        }
    }
    assert!(
        problems.is_empty(),
        "a value that is no number is lost; take `kangal_field::largest(values)` or \
         `kangal_field::larger(worst, value)`:\n{}",
        problems.join("\n")
    );
}

#[test]
fn a_loop_is_known_by_its_name() {
    assert_eq!(
        loops("  worst = worst.max(a);\n*most = most.max(b);\nside = side.max(c);"),
        2
    );
    assert_eq!(
        loops("worst = kangal_field::larger(worst, a);\nlet most = 1.0;"),
        0
    );
}
