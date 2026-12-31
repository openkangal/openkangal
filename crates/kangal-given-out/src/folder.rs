// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! Where the data is: 2.0 tells the folder as an address of the web, 3.0 as a
//! path.
#![cfg_attr(target_arch = "wasm32", allow(dead_code))]

use crate::network::{Network, Running};
use crate::{token, DATA};
use std::path::{Path, PathBuf};

/// The folder an address names; none: it is no folder of this computer.
pub(crate) fn of_address(address: &str) -> Option<PathBuf> {
    let Some(rest) = address.strip_prefix("file:") else {
        // Some hand over a path all the same.
        return (!address.is_empty() && !address.contains("://")).then(|| address.into());
    };
    let path = match rest.strip_prefix("//") {
        None => rest,
        Some(rest) => rest.strip_prefix("localhost").unwrap_or(rest),
    };
    let text = plain(path)?;
    let bytes = text.as_bytes();
    let is_drive = |b: &[u8]| b.len() > 1 && b[0].is_ascii_alphabetic() && b[1] == b':';
    match bytes.first()? {
        // `/C:/x`: the drive stands behind the first sign.
        b'/' if is_drive(&bytes[1..]) => Some(text[1..].into()),
        b'/' => Some(text.into()),
        _ if is_drive(bytes) => Some(text.into()),
        _ => None,
    }
}

/// `%20` and its like as what they stand for.
fn plain(text: &str) -> Option<String> {
    let mut out = Vec::with_capacity(text.len());
    let mut bytes = text.bytes();
    while let Some(b) = bytes.next() {
        if b != b'%' {
            out.push(b);
            continue;
        }
        let mut digit = || char::from(bytes.next()?).to_digit(16);
        out.push((16 * digit()? + digit()?) as u8);
    }
    String::from_utf8(out).ok()
}

/// The model of the data in `folder`, or why there is none.
pub(crate) fn open(folder: &Path, asked: &str) -> Result<Running, &'static str> {
    let bytes = std::fs::read(folder.join(DATA)).map_err(|_| "its data cannot be read")?;
    if token(&bytes) != asked {
        return Err("its data is not that of the description");
    }
    let text = String::from_utf8(bytes).map_err(|_| "its data is no text")?;
    let network = Network::from_text(&text).ok_or("its data is of another form")?;
    Running::new(network).ok_or("its data holds no model")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn addresses_become_folders() {
        let is = |address: &str, path: &str| assert_eq!(of_address(address), Some(path.into()));
        is("file:///C:/a%20b/%C5%9F", "C:/a b/\u{15f}");
        is("file:///tmp/x", "/tmp/x");
        is("file://localhost/tmp/x", "/tmp/x");
        is("file:/tmp/x", "/tmp/x");
        is("file://C:/x", "C:/x");
        is("C:/x", "C:/x");
        for none in [
            "",
            "file:",
            "file://elsewhere/x",
            "http://a/b",
            "file:///%2",
        ] {
            assert_eq!(of_address(none), None, "{none}");
        }
    }

    #[test]
    fn data_that_was_changed_is_not_run() {
        let folder = std::env::temp_dir().join(format!("given-out-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let own = Network {
            start: 0.0,
            resistance: vec![1.0],
            time: vec![1.0],
        };
        let text = own.to_text();
        std::fs::write(folder.join(DATA), &text).unwrap();
        let of = token(text.as_bytes());
        assert_eq!(open(&folder, &of), Ok(Running::new(own).unwrap()));
        std::fs::write(folder.join(DATA), text.replace("1.0]", "2.0]")).unwrap();
        assert!(open(&folder, &of).is_err());
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(open(&folder, &of).is_err());
    }
}
