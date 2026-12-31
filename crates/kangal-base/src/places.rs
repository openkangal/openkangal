// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names of files on other computers of a network. Only to look whether such a file is
//! there makes the system call that computer and offer it the person's sign-in. So a name
//! out of somebody else's file is judged by its text, before anything asks the disk.

fn is_slash(c: u8) -> bool {
    c == b'/' || c == b'\\'
}

/// Is `file` a place in a network (`\\server\folder\a.csv`)? A path of
/// Windows beginning like one but naming a drive (`\\?\C:\a.csv`) is not.
pub fn in_network(file: &str) -> bool {
    match file.as_bytes() {
        [a, b, b'?' | b'.', c, drive, b':', ..] if [*a, *b, *c].into_iter().all(is_slash) => {
            !drive.is_ascii_alphabetic()
        }
        // The name the system itself uses for such a place.
        [a, b'?', b'?', c, ..] if is_slash(*a) && is_slash(*c) => !matches!(
            file.as_bytes()[4..],
            [drive, b':', ..] if drive.is_ascii_alphabetic()
        ),
        [a, b, ..] => is_slash(*a) && is_slash(*b),
        _ => false,
    }
}

/// The computer a place in a network is on.
fn server(file: &str) -> Option<String> {
    let name = file.get(2..).filter(|_| in_network(file))?;
    let name = name.split(['/', '\\']).next().unwrap_or(name);
    (!matches!(name, "" | "?" | ".")).then(|| name.to_lowercase())
}

/// Is `file` on another computer of a network than the document at
/// `document` was opened from? The parts of a product that lies on a server
/// are found there without a question.
pub fn on_another_server(file: &str, document: Option<&str>) -> bool {
    in_network(file) && (server(file).is_none() || server(file) != document.and_then(server))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_in_a_network_are_known() {
        for file in [
            "//server/a.csv",
            r"\\server\share\a.csv",
            r"\/server/a.csv",
            r"\\?\UNC\server\a.csv",
            r"\\.\pipe\a",
            r"//?/UNC/server/a.csv",
            r"\\?\GLOBALROOT\Device\Mup\server\a",
            r"\??\UNC\server\a.csv",
        ] {
            assert!(in_network(file), "{file}");
        }
        for file in [
            "C:/a.csv",
            r"\\?\C:\a.csv",
            r"\??\C:\a.csv",
            "/home/a.csv",
            "a.csv",
            "/",
            "",
        ] {
            assert!(!in_network(file), "{file}");
        }
    }

    #[test]
    fn the_server_of_the_document_is_no_other() {
        let at = Some(r"\\Cad\jobs\pump.kproduct");
        assert!(!on_another_server("//cad/std/bolt.kpart", at));
        assert!(on_another_server("//else/std/bolt.kpart", at));
        assert!(on_another_server(
            "//cad/bolt.kpart",
            Some("C:/pump.kproduct")
        ));
        assert!(on_another_server(
            r"\\?\UNC\x\b.kpart",
            Some(r"\\?\UNC\y\a.kproduct")
        ));
        assert!(!on_another_server("D:/bolt.kpart", at));
    }
}
