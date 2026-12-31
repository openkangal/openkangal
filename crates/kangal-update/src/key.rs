// SPDX-License-Identifier: AGPL-3.0-or-later
//! The key every list is checked with.

/// The public half of the owner's key (Ed25519), 64 hexadecimal signs. The
/// private half is with the owner alone, never in the repository, on the site or on
/// a server that builds: whoever holds it can make every program take a file
/// (docs/DEVELOPING.md, "The key of the updates").
///
/// Empty: the program has no update of its own, and Download opens the page.
pub const PUBLIC: &str = "f05b32c550380bd3b5696bed4ce725fa8b85f03136ef53d05da0ce62255f2b81";

/// The key of this build; none while [`PUBLIC`] is empty or no key.
pub fn of_the_project() -> Option<[u8; 32]> {
    bytes(PUBLIC)
}

/// 64 hexadecimal signs as 32 bytes.
pub fn bytes<const N: usize>(text: &str) -> Option<[u8; N]> {
    if text.len() != 2 * N || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let mut out = [0; N];
    for (n, b) in out.iter_mut().enumerate() {
        *b = u8::from_str_radix(&text[2 * n..2 * n + 2], 16).ok()?;
    }
    Some(out)
}

pub fn text(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_key_is_empty_or_whole() {
        assert!(PUBLIC.is_empty() || of_the_project().is_some());
    }

    #[test]
    fn bytes_are_written_and_read() {
        let own = [0u8, 1, 0xab, 0xff];
        assert_eq!(text(&own), "0001abff");
        assert_eq!(bytes("0001abff"), Some(own));
        for bad in [
            "",
            "0001abf",
            "0001abfff",
            "0001abfg",
            "+101abff",
            "é001abf",
        ] {
            assert_eq!(bytes::<4>(bad), None, "{bad}");
        }
    }
}
