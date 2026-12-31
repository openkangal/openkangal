// SPDX-License-Identifier: AGPL-3.0-or-later
//! The binary form of a job's input and output: plain values one after
//! another, little endian, lists with their length first. Reading never
//! trusts a length: it is checked against the bytes that are left before
//! anything is allocated. See `docs/design/simulation-jobs.md`.

use std::fmt;

use glam::DVec3;
use serde::{de::DeserializeOwned, Serialize};

/// Why data could not be written or read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CodecError(pub String);

impl fmt::Display for CodecError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CodecError {}

/// Collects the bytes of an input or output.
#[derive(Debug, Default)]
pub struct Encoder {
    bytes: Vec<u8>,
}

impl Encoder {
    pub fn new() -> Encoder {
        Encoder::default()
    }

    pub fn finish(self) -> Vec<u8> {
        self.bytes
    }

    pub fn u8(&mut self, v: u8) {
        self.bytes.push(v);
    }

    pub fn bool(&mut self, v: bool) {
        self.u8(u8::from(v));
    }

    pub fn u32(&mut self, v: u32) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn u64(&mut self, v: u64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    /// Every bit is kept, NaN and infinity too.
    pub fn f64(&mut self, v: f64) {
        self.bytes.extend_from_slice(&v.to_le_bytes());
    }

    pub fn bytes(&mut self, v: &[u8]) {
        self.u64(v.len() as u64);
        self.bytes.extend_from_slice(v);
    }

    pub fn str(&mut self, v: &str) {
        self.bytes(v.as_bytes());
    }

    pub fn u32s(&mut self, v: &[u32]) {
        self.u64(v.len() as u64);
        self.bytes.reserve(v.len() * 4);
        for x in v {
            self.u32(*x);
        }
    }

    pub fn f64s(&mut self, v: &[f64]) {
        self.u64(v.len() as u64);
        self.bytes.reserve(v.len() * 8);
        for x in v {
            self.f64(*x);
        }
    }

    pub fn vec3s(&mut self, v: &[DVec3]) {
        self.u64(v.len() as u64);
        self.bytes.reserve(v.len() * 24);
        for p in v {
            self.f64(p.x);
            self.f64(p.y);
            self.f64(p.z);
        }
    }

    /// Settings and other small structured data. Not for fields: it is slow
    /// for many numbers, and JSON has no NaN or infinity.
    pub fn json<T: Serialize>(&mut self, v: &T) -> Result<(), CodecError> {
        let text = serde_json::to_vec(v).map_err(|e| CodecError(e.to_string()))?;
        self.bytes(&text);
        Ok(())
    }
}

/// Reads what an [`Encoder`] wrote, in the same order.
#[derive(Debug)]
pub struct Decoder<'a> {
    rest: &'a [u8],
}

impl<'a> Decoder<'a> {
    pub fn new(bytes: &'a [u8]) -> Decoder<'a> {
        Decoder { rest: bytes }
    }

    /// Everything must have been read: left bytes mean that writer and
    /// reader do not agree.
    pub fn finish(self) -> Result<(), CodecError> {
        match self.rest.len() {
            0 => Ok(()),
            n => Err(CodecError(format!("{n} bytes left over"))),
        }
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8], CodecError> {
        if n > self.rest.len() {
            return Err(CodecError(format!(
                "{n} bytes expected, {} left",
                self.rest.len()
            )));
        }
        let (head, rest) = self.rest.split_at(n);
        self.rest = rest;
        Ok(head)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], CodecError> {
        let mut out = [0; N];
        out.copy_from_slice(self.take(N)?);
        Ok(out)
    }

    /// The bytes of a list whose items take `size` bytes each.
    fn list(&mut self, size: usize) -> Result<&'a [u8], CodecError> {
        let n = self.u64()?;
        let bytes = usize::try_from(n)
            .ok()
            .and_then(|n| n.checked_mul(size))
            .ok_or_else(|| CodecError(format!("a list of {n} items")))?;
        self.take(bytes)
    }

    pub fn u8(&mut self) -> Result<u8, CodecError> {
        Ok(self.array::<1>()?[0])
    }

    pub fn bool(&mut self) -> Result<bool, CodecError> {
        match self.u8()? {
            0 => Ok(false),
            1 => Ok(true),
            v => Err(CodecError(format!("{v} is neither true nor false"))),
        }
    }

    pub fn u32(&mut self) -> Result<u32, CodecError> {
        Ok(u32::from_le_bytes(self.array()?))
    }

    pub fn u64(&mut self) -> Result<u64, CodecError> {
        Ok(u64::from_le_bytes(self.array()?))
    }

    pub fn f64(&mut self) -> Result<f64, CodecError> {
        Ok(f64::from_le_bytes(self.array()?))
    }

    pub fn bytes(&mut self) -> Result<&'a [u8], CodecError> {
        self.list(1)
    }

    pub fn str(&mut self) -> Result<String, CodecError> {
        String::from_utf8(self.bytes()?.to_vec()).map_err(|e| CodecError(e.to_string()))
    }

    pub fn u32s(&mut self) -> Result<Vec<u32>, CodecError> {
        let mut d = Decoder::new(self.list(4)?);
        (0..d.rest.len() / 4).map(|_| d.u32()).collect()
    }

    pub fn f64s(&mut self) -> Result<Vec<f64>, CodecError> {
        let mut d = Decoder::new(self.list(8)?);
        (0..d.rest.len() / 8).map(|_| d.f64()).collect()
    }

    pub fn vec3s(&mut self) -> Result<Vec<DVec3>, CodecError> {
        let mut d = Decoder::new(self.list(24)?);
        (0..d.rest.len() / 24)
            .map(|_| Ok(DVec3::new(d.f64()?, d.f64()?, d.f64()?)))
            .collect()
    }

    pub fn json<T: DeserializeOwned>(&mut self) -> Result<T, CodecError> {
        serde_json::from_slice(self.bytes()?).map_err(|e| CodecError(e.to_string()))
    }
}

#[cfg(test)]
#[path = "codec_tests.rs"]
mod tests;
