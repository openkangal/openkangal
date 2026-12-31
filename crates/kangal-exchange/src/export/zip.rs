// SPDX-License-Identifier: AGPL-3.0-or-later
//! A minimal ZIP writer: the *stored* method (no compression) and CRC-32,
//! which is all a 3MF package needs. No dependencies; every entry is a plain
//! local header followed by its bytes, then the central directory.

/// CRC-32 (IEEE 802.3, the one ZIP uses).
pub fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = if crc & 1 != 0 {
                (crc >> 1) ^ 0xEDB8_8320
            } else {
                crc >> 1
            };
        }
    }
    !crc
}

/// DOS date of 1980-01-01 (a fixed time stamp keeps packages reproducible).
const DOS_DATE: u16 = 0x0021;
const DOS_TIME: u16 = 0;

fn u16le(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

fn u32le(out: &mut Vec<u8>, v: u32) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A ZIP archive of `(name, bytes)` entries, in the given order. A name
/// that is not ASCII is marked as UTF-8 (flag bit 11); entries must be smaller than 4 GiB (no ZIP64).
pub fn write_stored(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in entries {
        let flags = if name.is_ascii() { 0 } else { 0x0800 };
        let offset = out.len() as u32;
        let crc = crc32(data);
        // Local file header.
        u32le(&mut out, 0x0403_4B50);
        u16le(&mut out, 20); // version needed
        u16le(&mut out, flags);
        u16le(&mut out, 0); // method: stored
        u16le(&mut out, DOS_TIME);
        u16le(&mut out, DOS_DATE);
        u32le(&mut out, crc);
        u32le(&mut out, data.len() as u32);
        u32le(&mut out, data.len() as u32);
        u16le(&mut out, name.len() as u16);
        u16le(&mut out, 0); // extra length
        out.extend_from_slice(name.as_bytes());
        out.extend_from_slice(data);
        // Central directory header.
        u32le(&mut central, 0x0201_4B50);
        u16le(&mut central, 20); // version made by
        u16le(&mut central, 20); // version needed
        u16le(&mut central, flags);
        u16le(&mut central, 0);
        u16le(&mut central, DOS_TIME);
        u16le(&mut central, DOS_DATE);
        u32le(&mut central, crc);
        u32le(&mut central, data.len() as u32);
        u32le(&mut central, data.len() as u32);
        u16le(&mut central, name.len() as u16);
        u16le(&mut central, 0); // extra
        u16le(&mut central, 0); // comment
        u16le(&mut central, 0); // disk
        u16le(&mut central, 0); // internal attributes
        u32le(&mut central, 0); // external attributes
        u32le(&mut central, offset);
        central.extend_from_slice(name.as_bytes());
    }
    let central_offset = out.len() as u32;
    let central_size = central.len() as u32;
    out.extend_from_slice(&central);
    // End of central directory.
    u32le(&mut out, 0x0605_4B50);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, entries.len() as u16);
    u16le(&mut out, entries.len() as u16);
    u32le(&mut out, central_size);
    u32le(&mut out, central_offset);
    u16le(&mut out, 0);
    out
}

/// A stored entry read back by [`read_stored`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub name: String,
    pub data: Vec<u8>,
}

/// Reads an archive made by [`write_stored`] through its central directory,
/// checking every signature, size and CRC. Lets the tests (and anything that
/// wants to verify a package) parse the bytes back.
pub fn read_stored(zip: &[u8]) -> Result<Vec<Entry>, String> {
    let u16_at = |at: usize| -> Result<u16, String> {
        zip.get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
            .ok_or_else(|| format!("truncated at {at}"))
    };
    let u32_at = |at: usize| -> Result<u32, String> {
        zip.get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| format!("truncated at {at}"))
    };
    if zip.len() < 22 {
        return Err("too short".into());
    }
    let eocd = zip.len() - 22;
    if u32_at(eocd)? != 0x0605_4B50 {
        return Err("no end of central directory".into());
    }
    let count = usize::from(u16_at(eocd + 10)?);
    let mut at = u32_at(eocd + 16)? as usize;
    if at + u32_at(eocd + 12)? as usize != eocd {
        return Err("central directory does not end at the end record".into());
    }
    let mut out = Vec::new();
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4B50 {
            return Err("bad central directory signature".into());
        }
        if u16_at(at + 10)? != 0 {
            return Err("not stored".into());
        }
        let crc = u32_at(at + 16)?;
        let (csize, size) = (u32_at(at + 20)?, u32_at(at + 24)?);
        if csize != size {
            return Err("sizes differ".into());
        }
        let name_len = usize::from(u16_at(at + 28)?);
        let (extra, comment) = (usize::from(u16_at(at + 30)?), usize::from(u16_at(at + 32)?));
        let local = u32_at(at + 42)? as usize;
        let name = zip
            .get(at + 46..at + 46 + name_len)
            .ok_or("truncated name")?;
        let name = String::from_utf8(name.to_vec()).map_err(|e| e.to_string())?;
        // The local header must agree with the central one.
        if u32_at(local)? != 0x0403_4B50 || u32_at(local + 14)? != crc {
            return Err(format!("{name}: bad local header"));
        }
        let (lname, lextra) = (
            usize::from(u16_at(local + 26)?),
            usize::from(u16_at(local + 28)?),
        );
        if zip.get(local + 30..local + 30 + lname) != Some(name.as_bytes()) {
            return Err(format!("{name}: local name differs"));
        }
        let start = local + 30 + lname + lextra;
        let data = zip
            .get(start..start + size as usize)
            .ok_or_else(|| format!("{name}: truncated data"))?
            .to_vec();
        if crc32(&data) != crc {
            return Err(format!("{name}: CRC mismatch"));
        }
        out.push(Entry { name, data });
        at += 46 + name_len + extra + comment;
    }
    Ok(out)
}
