// SPDX-License-Identifier: AGPL-3.0-or-later
//! Numbers and lists as bytes, little endian. Counts and indices are
//! written with seven bits to a byte (small ones take one). The reader
//! holds every length against what is left before it makes anything of it.

use glam::{DVec2, DVec3};

/// The bytes are not what a writer made; says what is wrong.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Damaged(pub &'static str);

/// Bytes being written.
#[derive(Clone, Default)]
pub struct Writer {
    bytes: Vec<u8>,
    /// A value that cannot be kept (not finite) was given.
    spoilt: bool,
}

impl Writer {
    /// The bytes, or `None` when a value could not be kept.
    pub fn finish(self) -> Option<Vec<u8>> {
        (!self.spoilt).then_some(self.bytes)
    }

    /// Says that what is written cannot be kept.
    pub fn spoil(&mut self) {
        self.spoilt = true;
    }

    pub fn u8(&mut self, x: u8) {
        self.bytes.push(x);
    }

    pub fn flag(&mut self, x: bool) {
        self.u8(u8::from(x));
    }

    pub fn u32(&mut self, x: u32) {
        self.bytes.extend(x.to_le_bytes());
    }

    pub fn u64(&mut self, x: u64) {
        self.bytes.extend(x.to_le_bytes());
    }

    pub fn u128(&mut self, x: u128) {
        self.bytes.extend(x.to_le_bytes());
    }

    /// A count or an index.
    pub fn index(&mut self, x: usize) {
        self.number(x as u64);
    }

    /// The place of something in a pool; `None`: it could not be kept.
    pub fn place(&mut self, at: Option<usize>) {
        match at {
            Some(at) => self.index(at),
            None => self.spoil(),
        }
    }

    /// A whole number, mostly a small one.
    pub fn number(&mut self, mut x: u64) {
        while x >= 0x80 {
            self.u8((x & 0x7f) as u8 | 0x80);
            x >>= 7;
        }
        self.u8(x as u8);
    }

    pub fn f64(&mut self, x: f64) {
        self.spoilt |= !x.is_finite();
        self.u64(x.to_bits());
    }

    pub fn floats(&mut self, xs: &[f64]) {
        self.index(xs.len());
        xs.iter().for_each(|x| self.f64(*x));
    }

    pub fn vec3(&mut self, p: DVec3) {
        p.to_array().iter().for_each(|x| self.f64(*x));
    }

    pub fn vec2(&mut self, p: DVec2) {
        p.to_array().iter().for_each(|x| self.f64(*x));
    }

    pub fn raw(&mut self, bytes: &[u8]) {
        self.bytes.extend_from_slice(bytes);
    }

    pub fn text(&mut self, text: &str) {
        self.index(text.len());
        self.raw(text.as_bytes());
    }

    /// Records that can be read apart: their number, their lengths, then
    /// the records.
    pub fn records<'a>(&mut self, records: impl ExactSizeIterator<Item = &'a [u8]> + Clone) {
        self.index(records.len());
        for r in records.clone() {
            self.index(r.len());
        }
        for r in records {
            self.raw(r);
        }
    }
}

/// Bytes being read.
#[derive(Clone, Copy)]
pub struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    pub fn new(bytes: &'a [u8]) -> Reader<'a> {
        Reader(bytes)
    }

    /// Fails unless everything was read.
    pub fn end(&self) -> Result<(), Damaged> {
        if self.0.is_empty() {
            Ok(())
        } else {
            Err(Damaged("bytes left over"))
        }
    }

    /// Passes over all that is left.
    pub fn skip(&mut self) {
        self.0 = &[];
    }

    pub fn raw(&mut self, count: usize) -> Result<&'a [u8], Damaged> {
        if count > self.0.len() {
            return Err(Damaged("too short"));
        }
        let (head, rest) = self.0.split_at(count);
        self.0 = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], Damaged> {
        let mut out = [0; N];
        out.copy_from_slice(self.raw(N)?);
        Ok(out)
    }

    pub fn u8(&mut self) -> Result<u8, Damaged> {
        Ok(self.array::<1>()?[0])
    }

    pub fn flag(&mut self) -> Result<bool, Damaged> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            _ => Err(Damaged("not a flag")),
        }
    }

    pub fn u32(&mut self) -> Result<u32, Damaged> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64, Damaged> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub fn u128(&mut self) -> Result<u128, Damaged> {
        Ok(u128::from_le_bytes(self.array()?))
    }

    /// A number of [`Writer::number`].
    pub fn number(&mut self) -> Result<u64, Damaged> {
        let mut x = 0;
        for shift in (0..64).step_by(7) {
            let b = self.u8()?;
            x |= u64::from(b & 0x7f) << shift;
            if b & 0x80 == 0 {
                return Ok(x);
            }
        }
        Err(Damaged("a number too long"))
    }

    fn size(&mut self) -> Result<usize, Damaged> {
        usize::try_from(self.number()?).map_err(|_| Damaged("a number too large"))
    }

    /// An index into a list of `len`.
    pub fn index(&mut self, len: usize) -> Result<usize, Damaged> {
        let x = self.size()?;
        if x < len {
            Ok(x)
        } else {
            Err(Damaged("an index out of range"))
        }
    }

    /// The length of a list whose items take at least `size` bytes each.
    pub fn count(&mut self, size: usize) -> Result<usize, Damaged> {
        let n = self.size()?;
        match n.checked_mul(size.max(1)) {
            Some(bytes) if bytes <= self.0.len() => Ok(n),
            _ => Err(Damaged("a list longer than the file")),
        }
    }

    pub fn list<T>(
        &mut self,
        size: usize,
        mut item: impl FnMut(&mut Self) -> Result<T, Damaged>,
    ) -> Result<Vec<T>, Damaged> {
        let n = self.count(size)?;
        (0..n).map(|_| item(self)).collect()
    }

    pub fn f64(&mut self) -> Result<f64, Damaged> {
        let x = f64::from_bits(self.u64()?);
        if x.is_finite() {
            Ok(x)
        } else {
            Err(Damaged("a number that is not finite"))
        }
    }

    pub fn floats(&mut self) -> Result<Vec<f64>, Damaged> {
        self.list(8, Self::f64)
    }

    pub fn vec3(&mut self) -> Result<DVec3, Damaged> {
        Ok(DVec3::new(self.f64()?, self.f64()?, self.f64()?))
    }

    pub fn vec2(&mut self) -> Result<DVec2, Damaged> {
        Ok(DVec2::new(self.f64()?, self.f64()?))
    }

    pub fn text(&mut self) -> Result<&'a str, Damaged> {
        let n = self.count(1)?;
        std::str::from_utf8(self.raw(n)?).map_err(|_| Damaged("not a text"))
    }

    /// The records of [`Writer::records`].
    pub fn records(&mut self) -> Result<Vec<&'a [u8]>, Damaged> {
        let lengths = self.list(1, Self::size)?;
        lengths.into_iter().map(|n| self.raw(n)).collect()
    }
}

/// FNV-1a over 64-bit words, the last one filled up with zeros and the
/// length added: enough to notice a file cut short or changed.
pub fn checksum(bytes: &[u8]) -> u64 {
    let mut sum: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |word: u64| sum = (sum ^ word).wrapping_mul(0x0000_0100_0000_01b3);
    let mut words = bytes.chunks_exact(8);
    for w in &mut words {
        add(u64::from_le_bytes([
            w[0], w[1], w[2], w[3], w[4], w[5], w[6], w[7],
        ]));
    }
    let rest = words.remainder();
    if !rest.is_empty() {
        let mut word = [0; 8];
        word[..rest.len()].copy_from_slice(rest);
        add(u64::from_le_bytes(word));
    }
    add(bytes.len() as u64);
    sum
}
