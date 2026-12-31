// SPDX-License-Identifier: AGPL-3.0-or-later
//! The code that makes two programs friends: the first 120 bits of the hash
//! of the key of the computer that shows it, and 40 bits of chance, as 32
//! signs. Whoever types it knows from the first part that the right computer
//! answers; from the second that computer knows that the person was there.
//!
//! It is long because a short one that is only a hash can be met by trying
//! keys until one fits.

use crate::{chance, Hash, RemoteError};

pub(crate) const KEY: usize = 15;
pub(crate) const SECRET: usize = 5;
const SIGNS: usize = 32;
/// Without I, L, O and U, which are read as 1, 0 and V.
const ALL: &[u8; 32] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Code {
    pub(crate) key: [u8; KEY],
    pub(crate) secret: [u8; SECRET],
}

impl Code {
    /// A new one for the computer whose key has the hash `key`.
    pub(crate) fn new(key: &Hash) -> Result<Code, RemoteError> {
        let mut own = [0; KEY];
        own.copy_from_slice(&key[..KEY]);
        Ok(Code {
            key: own,
            secret: chance()?,
        })
    }

    /// Eight groups of four signs.
    pub fn text(&self) -> String {
        let bytes: Vec<u8> = self.key.iter().chain(&self.secret).copied().collect();
        let mut out = String::with_capacity(SIGNS + 7);
        for i in 0..SIGNS {
            let value = (0..5).fold(0, |v, k| {
                let bit = 5 * i + k;
                v << 1 | (bytes[bit / 8] >> (7 - bit % 8) & 1)
            });
            if i > 0 && i % 4 == 0 {
                out.push('-');
            }
            out.push(ALL[usize::from(value)] as char);
        }
        out
    }

    /// The code somebody typed: small letters, spaces and lines between the
    /// signs do not matter.
    pub fn read(text: &str) -> Option<Code> {
        let mut bytes = [0u8; KEY + SECRET];
        let mut count = 0;
        for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
            let c = match c.to_ascii_uppercase() {
                'I' | 'L' => '1',
                'O' => '0',
                'U' => 'V',
                c => c,
            };
            let value = ALL.iter().position(|s| char::from(*s) == c)?;
            if count == SIGNS {
                return None;
            }
            for k in 0..5 {
                let bit = 5 * count + k;
                bytes[bit / 8] |= ((value >> (4 - k) & 1) as u8) << (7 - bit % 8);
            }
            count += 1;
        }
        let mut out = Code {
            key: [0; KEY],
            secret: [0; SECRET],
        };
        out.key.copy_from_slice(&bytes[..KEY]);
        out.secret.copy_from_slice(&bytes[KEY..]);
        (count == SIGNS).then_some(out)
    }

    /// Does it belong to the computer whose key has the hash `key`?
    pub(crate) fn is_of(&self, key: &Hash) -> bool {
        self.key == key[..KEY]
    }
}

/// Are they the same? Takes as long for any two, so that nobody learns from
/// the time how much of a guess was right.
pub(crate) fn same(a: &[u8], b: &[u8]) -> bool {
    let differ = a.iter().zip(b).fold(0, |d, (a, b)| d | (a ^ b));
    a.len() == b.len() && std::hint::black_box(differ) == 0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_read_as_it_was_shown() {
        let key: Hash = std::array::from_fn(|i| (7 * i + 3) as u8);
        let code = Code::new(&key).unwrap();
        let text = code.text();
        assert_eq!(text.len(), 39);
        assert_eq!(Code::read(&text), Some(code.clone()));
        let sloppy = text.to_lowercase().replace('-', " \n").replace('0', "o");
        assert_eq!(Code::read(&sloppy), Some(code.clone()));
        assert!(code.is_of(&key));
        let mut other = key;
        other[14] ^= 1;
        assert!(!code.is_of(&other));
        assert_eq!(Code::read(&text[..38]), None);
        assert_eq!(Code::read(&format!("{text}2")), None);
        assert_eq!(Code::read(&text.replacen('-', "!", 1)), None);
    }

    #[test]
    fn known_signs() {
        let code = Code {
            key: [0xff; KEY],
            secret: [0, 0, 0, 0, 1],
        };
        assert_eq!(code.text(), "ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-ZZZZ-0000-0001");
    }

    #[test]
    fn the_same_is_the_same() {
        assert!(same(b"abc", b"abc") && !same(b"abc", b"abd") && !same(b"abc", b"ab"));
    }
}
