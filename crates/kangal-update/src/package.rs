// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a package may hold, and in which order it is put in place. The signature
//! says that the owner made it; this keeps a slip in making one from writing
//! anywhere else.

use crate::Why;
use kangal_name::WORD;
use kangal_packed::archive::Archive;

/// All files together, unpacked.
pub(crate) const MOST: u64 = 1 << 30;
const TEXTS: [&str; 5] = [
    "LICENSE",
    "LICENSE-Roboto.txt",
    "THIRD-PARTY.md",
    "README.md",
    "CHANGELOG.md",
];
/// The libraries that run a model given out to others, one folder for each system
/// and one for their notices.
const GIVEN_OUT: &str = "given-out/";

/// The program. It is exchanged last: until then it is still there to be started.
pub fn program(ending: &str) -> String {
    format!("{WORD}{ending}")
}

/// The ending of programs on `system`.
pub fn ending(system: &str) -> &'static str {
    match system.starts_with("windows") {
        true => ".exe",
        false => "",
    }
}

fn is_expected(name: &str, ending: &str) -> bool {
    let plain = |part: &str| {
        let good = |b: u8| b.is_ascii_alphanumeric() || b"._-".contains(&b);
        !part.is_empty() && part.bytes().all(good) && !part.starts_with('.') && !part.ends_with('.')
    };
    let library = || {
        let rest = name.strip_prefix(GIVEN_OUT)?;
        let (folder, file) = rest.split_once('/')?;
        Some(plain(folder) && plain(file))
    };
    program(ending) == name || TEXTS.contains(&name) || library().unwrap_or(false)
}

/// The package in `bytes` for a system whose programs end with `ending`: the
/// program, and nothing that is not expected. Its names in the order in which they
/// are put in place.
pub fn open(bytes: Vec<u8>, ending: &str) -> Result<(Archive, Vec<String>), Why> {
    let archive = Archive::read(bytes).map_err(|e| Why::Package(e.to_string()))?;
    let odd = archive.files().find(|e| !is_expected(&e.name, ending));
    if let Some(odd) = odd {
        return Err(Why::Package(format!("{} does not belong in it", odd.name)));
    }
    let size: u64 = archive.files().map(|e| e.size).sum();
    if size > MOST {
        return Err(Why::Package(format!("unpacked it would be {size} bytes")));
    }
    let program = program(ending);
    if !archive.has(&program) {
        return Err(Why::Package(format!("{program} is not in it")));
    }
    let names = archive.files().map(|e| e.name.clone());
    let mut names: Vec<String> = names.filter(|n| *n != program).collect();
    names.push(program);
    Ok((archive, names))
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use kangal_packed::archive::write;

    /// A package of files whose contents are their name and `mark`.
    pub(crate) fn package(names: &[&str], mark: &str) -> Vec<u8> {
        let files = names
            .iter()
            .map(|n| ((*n).to_owned(), format!("{n} {mark}").into_bytes()));
        write(&files.collect::<Vec<_>>()).unwrap()
    }

    const WHOLE: [&str; 3] = [
        "openkangal.exe",
        "given-out/x86_64-windows/kangal_given_out.dll",
        "LICENSE",
    ];

    #[test]
    fn the_program_comes_last() {
        let (_, names) = open(package(&WHOLE, ""), ".exe").unwrap();
        assert_eq!(names[2..], ["openkangal.exe"]);
        assert!(open(package(&["openkangal"], ""), "").is_ok());
    }

    #[test]
    fn what_is_not_expected_is_refused_whole() {
        for odd in [
            "helper.exe",
            "openkangal-mcp.exe",
            "version.dll",
            "sub/openkangal.exe",
            "given-out/x.dll",
            "given-out/a/b/c.dll",
            "given-out/a/.hidden",
            "license",
        ] {
            let mut names = WHOLE.to_vec();
            names.retain(|n| !n.eq_ignore_ascii_case(odd));
            names.push(odd);
            let why = open(package(&names, ""), ".exe").err();
            assert!(matches!(why, Some(Why::Package(_))), "{odd}");
        }
        // For another system, without the program, and no package at all.
        assert!(open(package(&WHOLE, ""), "").is_err());
        assert!(open(package(&["LICENSE"], ""), ".exe").is_err());
        assert!(open(b"<html>".to_vec(), ".exe").is_err());
    }

    /// The writer refuses such names, so they are put into the finished file.
    #[test]
    fn no_file_leads_out_of_the_folder_or_has_a_name_that_changes() {
        // Windows drops a dot at the end of a name.
        for (from, to) in [
            ("xx-LICENSE", "../LICENSE"),
            ("given-out/a/xy", "given-out/a/x."),
        ] {
            let bytes = package(&["openkangal.exe", from], "");
            let (from, to) = (from.as_bytes(), to.as_bytes());
            let mut out = bytes.clone();
            for at in 0..bytes.len() - from.len() {
                if bytes[at..].starts_with(from) {
                    out[at..at + to.len()].copy_from_slice(to);
                }
            }
            assert_ne!(out, bytes);
            assert!(open(out, ".exe").is_err());
        }
    }
}
