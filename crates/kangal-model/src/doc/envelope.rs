// SPDX-License-Identifier: AGPL-3.0-or-later
//! What every file of ours begins with: the word of its format and its
//! version. One place decides whether a text is a file this program reads.

use super::{LoadError, Problem};
use serde_json::Value;

/// Parses `text` as a file of `format` in exactly `version`; else what to say:
/// of another version, which program made it.
pub(crate) fn open(text: &str, format: &str, version: u32) -> Result<Value, LoadError> {
    let file: Value =
        serde_json::from_str(crate::format::without_bom(text)).map_err(|_| "err_file_format")?;
    if file["format"] != format {
        return Err("err_file_format".into());
    }
    match file["version"].as_u64() {
        Some(v) if v == u64::from(version) => Ok(file),
        Some(_) => Err(of_another_version(&file)),
        None => Err("err_file_format".into()),
    }
}

fn of_another_version(file: &Value) -> LoadError {
    const KEY: &str = "err_file_version";
    LoadError {
        key: KEY,
        problem: Some(Problem::Product {
            key: KEY,
            detail: crate::identity::maker(&file["written_by"]),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::{open, Problem};

    #[test]
    fn only_the_format_in_its_version_is_read() {
        let file = |version: &str| format!(r#"{{"format": "kept", "version": {version}}}"#);
        let read = |version: &str| {
            let read = open(&file(version), "kept", 2);
            read.map(|_| ()).map_err(|e| e.key)
        };
        assert_eq!(read("2"), Ok(()));
        for other in ["0", "1", "3", "99"] {
            assert_eq!(read(other), Err("err_file_version"), "{other}");
        }
        for odd in ["-1", "2.5", "\"2\"", "null"] {
            assert_eq!(read(odd), Err("err_file_format"), "{odd}");
        }
        let refused = |text: &str, format: &str| open(text, format, 2).unwrap_err().key;
        assert_eq!(refused(&file("2"), "other"), "err_file_format");
        assert_eq!(refused("no JSON", "kept"), "err_file_format");
    }

    #[test]
    fn another_version_is_named_by_the_program_that_made_it() {
        let maker = |by: &str| {
            let file = format!(r#"{{"format": "kept", "version": 3{by}}}"#);
            match open(&file, "kept", 2).unwrap_err().problem {
                Some(Problem::Product { detail, .. }) => detail,
                other => panic!("{other:?}"),
            }
        };
        let by = r#", "written_by": {"application": "Kept", "version": "4.5.6"}"#;
        assert_eq!(maker(by), "Kept 4.5.6");
        for none in [
            "",
            r#", "written_by": 7"#,
            r#", "written_by": {"version": " \n"}"#,
        ] {
            assert!(maker(none).starts_with("another version of "), "{none}");
        }
    }
}
