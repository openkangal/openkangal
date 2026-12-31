// SPDX-License-Identifier: AGPL-3.0-or-later
//! Long inputs and outputs cross the line in pieces, each with its hash: a
//! line that breaks loses no more than one, and one that arrives damaged is
//! asked for again.

use crate::{hash, Hash};

/// Bytes of a piece; the last one may be shorter.
pub(crate) const PIECE: usize = 4 << 20;

/// How many pieces `length` bytes make.
pub(crate) fn count(length: u64) -> u64 {
    length.div_ceil(PIECE as u64)
}

/// The bytes of piece `number` of `length` bytes.
pub(crate) fn size(length: u64, number: usize) -> usize {
    let from = number as u64 * PIECE as u64;
    length.saturating_sub(from).min(PIECE as u64) as usize
}

pub(crate) fn hashes(bytes: &[u8]) -> Vec<Hash> {
    bytes.chunks(PIECE).map(hash).collect()
}

pub(crate) fn piece(bytes: &[u8], number: usize) -> Option<&[u8]> {
    bytes.chunks(PIECE).nth(number)
}

/// Something that arrives.
#[derive(Debug)]
pub(crate) struct Coming {
    bytes: Vec<u8>,
    length: u64,
    wanted: Vec<Hash>,
    has: Vec<bool>,
}

impl Coming {
    /// `None`: the list does not fit the length. Memory is taken as the
    /// pieces come, not for what somebody says will come.
    pub fn new(length: u64, wanted: Vec<Hash>) -> Option<Coming> {
        let fits = count(length) == wanted.len() as u64 && usize::try_from(length).is_ok();
        fits.then(|| Coming {
            bytes: Vec::new(),
            length,
            has: vec![false; wanted.len()],
            wanted,
        })
    }

    pub fn length(&self) -> u64 {
        self.length
    }

    pub fn is(&self, length: u64, wanted: &[Hash]) -> bool {
        self.length == length && self.wanted == wanted
    }

    /// Those that are not here yet.
    pub fn lacks(&self) -> Vec<u32> {
        let own = self.has.iter().enumerate().filter(|(_, has)| !**has);
        own.map(|(i, _)| i as u32).collect()
    }

    /// Takes piece `number`; false: it is not what it should be.
    pub fn take(&mut self, number: u32, bytes: &[u8]) -> bool {
        let at = number as usize;
        let Some(wanted) = self.wanted.get(at) else {
            return false;
        };
        if bytes.len() != size(self.length, at) || hash(bytes) != *wanted {
            return false;
        }
        let from = at * PIECE;
        let end = from + bytes.len();
        if self.bytes.len() < end {
            self.bytes.resize(end, 0);
        }
        self.bytes[from..end].copy_from_slice(bytes);
        self.has[at] = true;
        true
    }

    /// All of it, once everything is here.
    pub fn whole(self) -> Option<Vec<u8>> {
        let all = self.has.iter().all(|h| *h) && self.bytes.len() as u64 == self.length;
        all.then_some(self.bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The case of `P124_split.py`: 37 000 000 bytes in nine pieces, one of
    /// them damaged once.
    #[test]
    fn a_file_arrives_whole_whatever_happens_on_the_way() {
        let sent: Vec<u8> = (0..37_000_000u32).map(|i| (i ^ i >> 9) as u8).collect();
        let list = hashes(&sent);
        assert_eq!(list.len(), 9);
        let mut coming = Coming::new(sent.len() as u64, list).unwrap();
        let mut damaged = piece(&sent, 5).unwrap().to_vec();
        damaged[1234] ^= 8;
        assert!(!coming.take(5, &damaged));
        // In any order, and one twice.
        for number in [8, 0, 3, 3, 5, 1, 7, 2, 4] {
            assert!(coming.take(number, piece(&sent, number as usize).unwrap()));
        }
        assert_eq!(coming.lacks(), [6]);
        assert!(coming.take(6, piece(&sent, 6).unwrap()));
        assert!(!coming.take(9, &[]));
        assert!(coming.whole().unwrap() == sent);
    }

    #[test]
    fn what_does_not_fit_is_not_begun() {
        assert!(Coming::new(PIECE as u64 + 1, vec![[0; 32]]).is_none());
        assert!(Coming::new(u64::MAX, vec![[0; 32]]).is_none());
        let nothing = Coming::new(0, Vec::new()).unwrap();
        assert_eq!(nothing.whole(), Some(Vec::new()));
        let mut short = Coming::new(3, vec![hash(b"abc")]).unwrap();
        assert!(!short.take(0, b"ab"));
        assert_eq!(short.whole(), None);
    }
}
