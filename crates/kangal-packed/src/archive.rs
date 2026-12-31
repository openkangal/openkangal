// SPDX-License-Identifier: AGPL-3.0-or-later
//! The package as a file: a zip, stored or deflated. It comes from elsewhere,
//! so its list is looked through before anything of it is unpacked: names that
//! lead out of the folder, links, two files that are one on some systems, and
//! sizes no model has are refused.
//!
//! The layout is that of the published format of zip files; of it only what
//! the exchange standard allows is read.

use crate::PackedError;
use std::io::{Read, Write};

/// Bytes all files of a package may have together.
pub const MOST: u64 = 2 << 30;
/// How many times larger than packed. Below [`SMALL`] it does not matter.
const SWELLS: u64 = 200;
const SMALL: u64 = 16 << 20;

const LOCAL: u32 = 0x0403_4b50;
const CENTRAL: u32 = 0x0201_4b50;
const END: u32 = 0x0605_4b50;
/// The last record without its comment, and the longest comment.
const END_SIZE: usize = 22;
const COMMENT: usize = 0xffff;
/// The record before the contents of a file, without its name.
const HEAD_SIZE: usize = 30;
/// What marks a number that stands in the larger format.
const ELSEWHERE: u32 = 0xffff_ffff;

/// A file of the package.
#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub name: String,
    pub size: u64,
    packed: usize,
    at: usize,
    deflated: bool,
    crc: u32,
}

/// A package that was looked through.
pub struct Archive {
    bytes: Vec<u8>,
    entries: Vec<Entry>,
}

fn bad(why: impl Into<String>) -> PackedError {
    PackedError::Archive(why.into())
}

fn u16_at(b: &[u8], at: usize) -> Result<usize, PackedError> {
    let own = b.get(at..at + 2).ok_or_else(|| bad("it ends too early"))?;
    Ok(usize::from(u16::from_le_bytes([own[0], own[1]])))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, PackedError> {
    let own = b.get(at..at + 4).ok_or_else(|| bad("it ends too early"))?;
    Ok(u32::from_le_bytes([own[0], own[1], own[2], own[3]]))
}

/// Names that are a device on one system, whatever ending they have: writing there
/// would hang or go elsewhere.
fn is_device(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or_default().trim_end();
    let stem = stem.to_ascii_uppercase();
    let numbered = |of: &str| {
        let rest = stem.strip_prefix(of).map(|r| r.chars().collect::<Vec<_>>());
        rest.is_some_and(|r| matches!(r[..], ['0'..='9' | '¹' | '²' | '³']))
    };
    ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"].contains(&stem.as_str())
        || numbered("COM")
        || numbered("LPT")
}

/// Does `name` stay within the folder it is unpacked into, on every system? A dot or a
/// space at the end of a part is cut off on one, so two names could be one file.
pub fn is_safe(name: &str) -> bool {
    let odd = |c: char| matches!(c, '\\' | ':' | '\0') || c.is_control();
    !name.is_empty()
        && !name.starts_with('/')
        && !name.contains(odd)
        && name
            .trim_end_matches('/')
            .split('/')
            .all(|p| !p.is_empty() && !p.ends_with(['.', ' ']) && !is_device(p))
}

impl Archive {
    pub fn read(bytes: Vec<u8>) -> Result<Archive, PackedError> {
        let from = bytes.len().saturating_sub(END_SIZE + COMMENT);
        let last = bytes.len().checked_sub(END_SIZE);
        let last = last.ok_or_else(|| bad("it is too short"))?;
        let is_end = |at: &usize| u32_at(&bytes, *at) == Ok(END);
        let end = (from..=last).rev().find(is_end);
        let end = end.ok_or_else(|| bad("it is no zip file"))?;
        if u16_at(&bytes, end + 4)? != 0 || u16_at(&bytes, end + 6)? != 0 {
            return Err(bad("it is split into several files"));
        }
        let count = u16_at(&bytes, end + 10)?;
        let list = u32_at(&bytes, end + 16)?;
        if count == 0xffff || list == ELSEWHERE {
            return Err(bad("it is of the format for very large files"));
        }
        if list as usize > bytes.len() {
            return Err(bad("its list of files is damaged"));
        }
        let mut entries = Vec::with_capacity(count);
        let mut at = list as usize;
        for _ in 0..count {
            let (entry, next) = entry(&bytes, at)?;
            entries.push(entry);
            at = next;
        }
        let out = Archive { bytes, entries };
        out.check()?;
        Ok(out)
    }

    fn check(&self) -> Result<(), PackedError> {
        let mut names = std::collections::BTreeSet::new();
        let mut all = 0u64;
        for e in &self.entries {
            if !is_safe(&e.name) {
                return Err(bad(format!("the name '{}' leads elsewhere", e.name)));
            }
            if !names.insert(e.name.to_lowercase()) {
                return Err(bad(format!("two files are called '{}'", e.name)));
            }
            if e.at > self.bytes.len() || e.packed > self.bytes.len() {
                return Err(bad(format!("'{}' ends too early", e.name)));
            }
            all = all.saturating_add(e.size);
        }
        // Entries that share their bytes would make a small file swell without end.
        let mut spans: Vec<(usize, usize)> = (self.entries.iter())
            .map(|e| (e.at, HEAD_SIZE + e.name.len() + e.packed))
            .collect();
        spans.sort_unstable();
        if spans.windows(2).any(|w| w[1].0 - w[0].0 < w[0].1) {
            return Err(bad("two of its files lie in the same place"));
        }
        // Held against the bytes there are, not against what the list says.
        if all > MOST || (all > SMALL && all / SWELLS > self.bytes.len() as u64) {
            return Err(bad(format!("unpacked it would be {all} bytes")));
        }
        Ok(())
    }

    /// Its files; folders are left out.
    pub fn files(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().filter(|e| !e.name.ends_with('/'))
    }

    pub fn has(&self, name: &str) -> bool {
        self.files().any(|e| e.name == name)
    }

    /// The contents of file `name`, which may have `most` bytes.
    pub fn content(&self, name: &str, most: u64) -> Result<Vec<u8>, PackedError> {
        let entry = self.files().find(|e| e.name == name);
        let entry = entry.ok_or_else(|| bad(format!("there is no '{name}'")))?;
        if entry.size > most {
            return Err(bad(format!("'{name}' would be {} bytes", entry.size)));
        }
        let mut out = Vec::new();
        self.pour(entry, &mut out)?;
        Ok(out)
    }

    /// Writes the contents of `e` to `to` piece by piece: a file can be larger than
    /// the memory that should be spent on it.
    fn pour(&self, e: &Entry, to: &mut dyn Write) -> Result<(), PackedError> {
        let b = &self.bytes;
        if u32_at(b, e.at)? != LOCAL {
            return Err(bad(format!("'{}' is not where it should be", e.name)));
        }
        // The names before the contents can be longer here than in the list.
        let start = e.at + HEAD_SIZE + u16_at(b, e.at + 26)? + u16_at(b, e.at + 28)?;
        let own = start.checked_add(e.packed).and_then(|to| b.get(start..to));
        let own = own.ok_or_else(|| bad(format!("'{}' ends too early", e.name)))?;
        let mut from: Box<dyn Read + '_> = match e.deflated {
            true => Box::new(flate2::read::DeflateDecoder::new(own)),
            false => Box::new(own),
        };
        let (mut sum, mut count) = (flate2::Crc::new(), 0u64);
        let mut piece = vec![0u8; 1 << 16];
        loop {
            let read = from.read(&mut piece);
            let n = read.map_err(|why| bad(format!("'{}': {why}", e.name)))?;
            count += n as u64;
            // Never more than it says it has.
            if n == 0 || count > e.size {
                break;
            }
            sum.update(&piece[..n]);
            let written = to.write_all(&piece[..n]);
            written.map_err(|why| PackedError::Files(why.to_string()))?;
        }
        if count != e.size || sum.sum() != e.crc {
            return Err(bad(format!("'{}' is damaged", e.name)));
        }
        Ok(())
    }

    /// Writes the files `wanted` takes into `folder`, which is there.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn unpack(
        &self,
        folder: &std::path::Path,
        wanted: impl Fn(&str) -> bool,
    ) -> Result<(), PackedError> {
        let failed = |e: std::io::Error| PackedError::Files(e.to_string());
        for e in self.files().filter(|e| wanted(&e.name)) {
            let place = folder.join(&e.name);
            if let Some(above) = place.parent() {
                std::fs::create_dir_all(above).map_err(failed)?;
            }
            let mut file = std::fs::File::create(place).map_err(failed)?;
            self.pour(e, &mut file)?;
        }
        Ok(())
    }
}

/// The entry at `at` of the list, and where the next one stands.
fn entry(b: &[u8], at: usize) -> Result<(Entry, usize), PackedError> {
    if u32_at(b, at)? != CENTRAL {
        return Err(bad("its list of files is damaged"));
    }
    let [name, extra, comment] = [28, 30, 32].map(|o| u16_at(b, at + o));
    let (name, extra, comment) = (name?, extra?, comment?);
    let start = at + 46;
    let own = b.get(start..start + name);
    let own = own.ok_or_else(|| bad("it ends too early"))?;
    let name_read = std::str::from_utf8(own).map_err(|_| bad("a name is no text"))?;
    let refuse = |why: &str| Err(bad(format!("'{name_read}' {why}")));
    if u16_at(b, at + 8)? & 1 != 0 {
        return refuse("is encrypted");
    }
    let deflated = match u16_at(b, at + 10)? {
        0 => false,
        8 => true,
        _ => return refuse("is packed in a way the standard does not have"),
    };
    // Made on a system with links: the upper half has the sort of file.
    let made_on = u16_at(b, at + 4)? >> 8;
    let sort = (u32_at(b, at + 38)? >> 16) & 0xf000;
    if made_on == 3 && !matches!(sort, 0 | 0x8000 | 0x4000) {
        return refuse("is a link, not a file");
    }
    let [packed, size, place] = [20, 24, 42].map(|o| u32_at(b, at + o));
    let (packed, size, place) = (packed?, size?, place?);
    if [packed, size, place].contains(&ELSEWHERE) {
        return refuse("is of the format for very large files");
    }
    let entry = Entry {
        name: name_read.to_owned(),
        size: u64::from(size),
        packed: packed as usize,
        at: place as usize,
        deflated,
        crc: u32_at(b, at + 16)?,
    };
    Ok((entry, start + name + extra + comment))
}

fn crc(data: &[u8]) -> u32 {
    let mut own = flate2::Crc::new();
    own.update(data);
    own.sum()
}

/// A package of `files`, names and contents: deflated where that makes them
/// smaller, without a date, so that the same files give the same bytes.
pub fn write(files: &[(String, Vec<u8>)]) -> Result<Vec<u8>, PackedError> {
    let size = |n: usize| {
        let own = u32::try_from(n).ok().filter(|n| *n != ELSEWHERE);
        own.ok_or_else(|| bad("it would be too large"))
    };
    let (mut out, mut list) = (Vec::new(), Vec::new());
    for (name, content) in files {
        if !is_safe(name) || name.ends_with('/') || name.len() > 0xffff {
            return Err(bad(format!("'{name}' is no name for a file")));
        }
        let packed = deflated(content);
        let (way, body) = match packed.len() < content.len() {
            true => (8u16, &packed),
            false => (0, content),
        };
        let at = size(out.len())?;
        // What both records have: version 2.0, UTF-8 names, way, 1 January
        // 1980, checksum, sizes, lengths.
        let mut same = Vec::new();
        for v in [20u16, 0x0800, way, 0, 0x21] {
            same.extend(v.to_le_bytes());
        }
        for v in [crc(content), size(body.len())?, size(content.len())?] {
            same.extend(v.to_le_bytes());
        }
        same.extend((name.len() as u16).to_le_bytes());
        same.extend(0u16.to_le_bytes());
        out.extend(LOCAL.to_le_bytes());
        out.extend(&same);
        out.extend(name.as_bytes());
        out.extend(body);
        list.extend(CENTRAL.to_le_bytes());
        list.extend(20u16.to_le_bytes());
        list.extend(&same);
        // Comment, disk, inner and outer marks.
        list.extend([0u8; 10]);
        list.extend(at.to_le_bytes());
        list.extend(name.as_bytes());
    }
    let count = u16::try_from(files.len()).ok().filter(|n| *n != 0xffff);
    let count = count.ok_or_else(|| bad("too many files"))?;
    let at = size(out.len())?;
    out.extend(&list);
    out.extend(END.to_le_bytes());
    out.extend([0u8; 4]);
    out.extend(count.to_le_bytes());
    out.extend(count.to_le_bytes());
    out.extend(size(list.len())?.to_le_bytes());
    out.extend(at.to_le_bytes());
    out.extend([0u8; 2]);
    Ok(out)
}

fn deflated(content: &[u8]) -> Vec<u8> {
    let mut read = flate2::read::DeflateEncoder::new(content, flate2::Compression::default());
    let mut out = Vec::new();
    match read.read_to_end(&mut out) {
        Ok(_) => out,
        // It is stored as it is then.
        Err(_) => content.to_vec(),
    }
}

#[cfg(test)]
#[path = "archive_tests.rs"]
mod tests;
