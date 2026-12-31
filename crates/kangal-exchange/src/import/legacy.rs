// SPDX-License-Identifier: AGPL-3.0-or-later
//! Names in files whose writers did not follow the standard: text that is no
//! UTF-8 is that of a Windows code page, Western European unless the file
//! names the Turkish one. No letter is lost: every byte gives a character.

/// The characters of code page 1252 for the bytes 80 to 9F; a control
/// character where it has none.
const FROM_80: [char; 32] = [
    '\u{20ac}', '\u{81}', '\u{201a}', '\u{192}', '\u{201e}', '\u{2026}', '\u{2020}', '\u{2021}',
    '\u{2c6}', '\u{2030}', '\u{160}', '\u{2039}', '\u{152}', '\u{8d}', '\u{17d}', '\u{8f}',
    '\u{90}', '\u{2018}', '\u{2019}', '\u{201c}', '\u{201d}', '\u{2022}', '\u{2013}', '\u{2014}',
    '\u{2dc}', '\u{2122}', '\u{161}', '\u{203a}', '\u{153}', '\u{9d}', '\u{17e}', '\u{178}',
];

/// Where code page 1254 (Turkish) differs from 1252.
const TURKISH: [(u8, char); 6] = [
    (0xd0, '\u{11e}'),
    (0xdd, '\u{130}'),
    (0xde, '\u{15e}'),
    (0xf0, '\u{11f}'),
    (0xfd, '\u{131}'),
    (0xfe, '\u{15f}'),
];

/// `bytes` as text: UTF-8 when they are, else code page 1252.
pub fn text(bytes: &[u8]) -> String {
    text_of(bytes, false)
}

/// [`text`] of a file that may name its code page as the Turkish one.
pub fn text_of(bytes: &[u8], turkish: bool) -> String {
    if let Ok(text) = std::str::from_utf8(bytes) {
        return text.to_owned();
    }
    let letter = |&b: &u8| match b {
        0x80..=0x9f => FROM_80[usize::from(b - 0x80)],
        _ => {
            let own = TURKISH.iter().find(|t| turkish && t.0 == b);
            own.map_or(char::from(b), |t| t.1)
        }
    };
    bytes.iter().map(letter).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_old_code_pages_keep_their_letters() {
        assert_eq!(text("Gehäuse".as_bytes()), "Gehäuse");
        assert_eq!(text(b"Geh\xe4use \x80 5"), "Gehäuse € 5");
        assert_eq!(text_of(b"Kapa\xf0\xfd \xdeaft", true), "Kapağı Şaft");
        assert_eq!(text_of(b"Kapa\xf0\xfd", false), "Kapaðý");
        for b in 0x80..=0xff {
            assert_eq!(text(&[b'a', b]).chars().count(), 2);
        }
    }
}
