// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the pages of a drawing go for File > Print...: a file for the
//! system's viewer (docs/design/drafting.md, §5).

/// Where the pages of the drawing `name` go to be printed.
pub fn file(name: &str) -> std::path::PathBuf {
    let plain = |c: char| {
        if c.is_alphanumeric() || "-_".contains(c) {
            c
        } else {
            '_'
        }
    };
    let name: String = name.chars().map(plain).collect();
    let folder = std::env::temp_dir().join(concat!(kangal_core::name::word!(), "-print"));
    folder.join(format!("{name}.pdf"))
}

/// The address of the file at `path`.
pub fn address(path: &str) -> String {
    let mut out = String::from("file://");
    if !path.starts_with(['/', '\\']) {
        out.push('/');
    }
    for b in path.bytes() {
        match b {
            b'\\' => out.push('/'),
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' => out.push(b as char),
            b'/' | b':' | b'-' | b'_' | b'.' | b'~' => out.push(b as char),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_address_of_a_file_holds_no_space_or_letter_a_browser_changes() {
        assert_eq!(
            address("C:\\Users\\J \u{f6}\\a#1.pdf"),
            "file:///C:/Users/J%20%C3%B6/a%231.pdf"
        );
        assert_eq!(address("/tmp/a-b.pdf"), "file:///tmp/a-b.pdf");
        let file = file("Gear: 2/3");
        assert_eq!(file.file_name().unwrap(), "Gear__2_3.pdf");
    }
}
