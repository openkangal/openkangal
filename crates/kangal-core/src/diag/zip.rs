// SPDX-License-Identifier: AGPL-3.0-or-later
//! A zip archive of stored (uncompressed) files: what a bug report is
//! (docs/design/diagnostics.md). Written and read here, without a
//! dependency: the members are small texts, so compression would buy
//! little, and every unzip tool reads method 0 ("stored").

/// The CRC-32 (IEEE) of `bytes`, as zip needs it.
pub fn crc32(bytes: &[u8]) -> u32 {
    const TABLE: [u32; 256] = {
        let mut table = [0u32; 256];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 {
                c = if c & 1 != 0 {
                    0xEDB8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                };
                k += 1;
            }
            table[i] = c;
            i += 1;
        }
        table
    };
    !bytes.iter().fold(!0u32, |c, &b| {
        TABLE[((c ^ u32::from(b)) & 0xFF) as usize] ^ (c >> 8)
    })
}

/// The MS-DOS date and time of `secs` since 1970 (UTC), as zip stores
/// them; before 1980 is 1980-01-01.
fn dos_time(secs: Option<u64>) -> (u16, u16) {
    let Some(text) = secs.map(crate::platform::rfc3339) else {
        return (0, (1 << 5) | 1);
    };
    // YYYY-MM-DDTHH:MM:SSZ
    let n = |r: std::ops::Range<usize>| text.get(r).and_then(|t| t.parse::<u16>().ok());
    match (n(0..4), n(5..7), n(8..10), n(11..13), n(14..16), n(17..19)) {
        (Some(y), Some(mo), Some(d), Some(h), Some(mi), Some(s)) if y >= 1980 => (
            (h << 11) | (mi << 5) | (s / 2),
            ((y - 1980) << 9) | (mo << 5) | d,
        ),
        _ => (0, (1 << 5) | 1),
    }
}

/// An archive of `files` (name, bytes), in order, dated `secs` since 1970.
/// Names are paths with `/`; they are stored as UTF-8.
pub fn write(files: &[(String, Vec<u8>)], secs: Option<u64>) -> Vec<u8> {
    let (time, date) = dos_time(secs);
    let mut out = Vec::new();
    let mut central = Vec::new();
    let u16le = |v: &mut Vec<u8>, x: u16| v.extend_from_slice(&x.to_le_bytes());
    let u32le = |v: &mut Vec<u8>, x: u32| v.extend_from_slice(&x.to_le_bytes());
    for (name, bytes) in files {
        let offset = out.len() as u32;
        let crc = crc32(bytes);
        let size = bytes.len() as u32;
        let name = name.as_bytes();
        // Local file header.
        u32le(&mut out, 0x0403_4B50);
        u16le(&mut out, 20); // version needed: 2.0
        u16le(&mut out, 1 << 11); // flags: UTF-8 names
        u16le(&mut out, 0); // method: stored
        u16le(&mut out, time);
        u16le(&mut out, date);
        u32le(&mut out, crc);
        u32le(&mut out, size);
        u32le(&mut out, size);
        u16le(&mut out, name.len() as u16);
        u16le(&mut out, 0); // extra field
        out.extend_from_slice(name);
        out.extend_from_slice(bytes);
        // Central directory entry.
        u32le(&mut central, 0x0201_4B50);
        u16le(&mut central, 20); // made by: 2.0
        u16le(&mut central, 20);
        u16le(&mut central, 1 << 11);
        u16le(&mut central, 0);
        u16le(&mut central, time);
        u16le(&mut central, date);
        u32le(&mut central, crc);
        u32le(&mut central, size);
        u32le(&mut central, size);
        u16le(&mut central, name.len() as u16);
        u16le(&mut central, 0); // extra
        u16le(&mut central, 0); // comment
        u16le(&mut central, 0); // disk
        u16le(&mut central, 0); // internal attributes
        u32le(&mut central, 0); // external attributes
        u32le(&mut central, offset);
        central.extend_from_slice(name);
    }
    let at = out.len() as u32;
    let count = files.len() as u16;
    out.extend_from_slice(&central);
    // End of central directory.
    u32le(&mut out, 0x0605_4B50);
    u16le(&mut out, 0);
    u16le(&mut out, 0);
    u16le(&mut out, count);
    u16le(&mut out, count);
    u32le(&mut out, central.len() as u32);
    u32le(&mut out, at);
    u16le(&mut out, 0);
    out
}

/// The files of an archive [`write`] made (stored members only), in
/// order; `Err` names what is wrong.
pub fn read(bytes: &[u8]) -> Result<Vec<(String, Vec<u8>)>, &'static str> {
    let u16_at = |at: usize| -> Result<usize, &'static str> {
        bytes
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]) as usize)
            .ok_or("the archive is cut short")
    };
    let u32_at = |at: usize| -> Result<usize, &'static str> {
        bytes
            .get(at..at + 4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
            .ok_or("the archive is cut short")
    };
    let end = (0..bytes.len().saturating_sub(21))
        .rev()
        .find(|&i| bytes[i..i + 4] == [0x50, 0x4B, 0x05, 0x06])
        .ok_or("not a zip archive")?;
    let count = u16_at(end + 10)?;
    let mut at = u32_at(end + 16)?;
    let mut files = Vec::new();
    // Members lie one after the other: together they are no more than the
    // archive, however often one is named.
    let mut left = bytes.len();
    for _ in 0..count {
        if u32_at(at)? != 0x0201_4B50 {
            return Err("a damaged central directory");
        }
        if u16_at(at + 10)? != 0 {
            return Err("a compressed member (only stored members are read)");
        }
        let crc = u32_at(at + 16)? as u32;
        let size = u32_at(at + 24)?;
        let (name_len, extra, comment) = (u16_at(at + 28)?, u16_at(at + 30)?, u16_at(at + 32)?);
        let local = u32_at(at + 42)?;
        let name = bytes
            .get(at + 46..at + 46 + name_len)
            .ok_or("the archive is cut short")?;
        let name = String::from_utf8_lossy(name).into_owned();
        let data_at = local + 30 + u16_at(local + 26)? + u16_at(local + 28)?;
        let data = bytes
            .get(data_at..data_at + size)
            .ok_or("the archive is cut short")?;
        left = (left.checked_sub(size)).ok_or("members that lie on each other")?;
        let data = data.to_vec();
        if crc32(&data) != crc {
            return Err("a member whose checksum does not match");
        }
        files.push((name, data));
        at += 46 + name_len + extra + comment;
    }
    Ok(files)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc32_is_the_ieee_one() {
        assert_eq!(crc32(b""), 0);
        assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    }

    #[test]
    fn an_archive_reads_back_with_its_names_and_bytes() {
        let files = vec![
            ("part.kpart".to_owned(), b"{\"a\": 1}".to_vec()),
            ("empty.txt".to_owned(), Vec::new()),
            ("log/openkangal.log".to_owned(), vec![0u8, 1, 2, 255]),
        ];
        let zip = write(&files, Some(1_765_000_000));
        assert_eq!(&zip[..4], b"PK\x03\x04");
        assert_eq!(read(&zip).unwrap(), files);
        let mut broken = zip.clone();
        broken[30 + "part.kpart".len()] ^= 1;
        assert!(read(&broken).is_err());
        assert!(read(b"not a zip").is_err());
        // Two entries of the directory that name one member.
        let first = [0x50, 0x4B, 0x01, 0x02];
        let mut large = write(
            &[("a".to_owned(), vec![7; 5000]), ("b".to_owned(), vec![])],
            None,
        );
        let at: Vec<usize> = (0..large.len() - 46)
            .filter(|&i| large[i..i + 4] == first)
            .collect();
        let entry = large[at[0]..at[0] + 46].to_vec();
        large[at[1]..at[1] + 46].copy_from_slice(&entry);
        assert!(read(&large).is_err());
    }

    #[test]
    fn dates_are_dos_dates() {
        // 2023-11-14T22:13:20Z
        let (time, date) = dos_time(Some(1_700_000_000));
        assert_eq!(date, ((2023 - 1980) << 9) | (11 << 5) | 14);
        assert_eq!(time, (22 << 11) | (13 << 5) | 10);
        assert_eq!(dos_time(None), (0, 33));
    }
}
