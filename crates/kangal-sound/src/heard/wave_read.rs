// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reads sound files (RIFF WAVE) of recorders. Design:
//! `docs/design/heard-sound.md`, "Files".

use crate::SoundError;

const WHOLE: u16 = 1;
const BROKEN: u16 = 3;
/// The true kind stands further behind.
const EXTENDED: u16 = 0xFFFE;
/// More than so many of the highest value in a row: the recorder was
/// overloaded.
const IN_A_ROW: usize = 3;

/// What a file holds; 1 is the highest value it could hold.
#[derive(Clone, Debug, PartialEq)]
pub struct Recorded {
    /// Values a second.
    pub rate: f64,
    pub channels: Vec<Vec<f64>>,
}

/// How the values stand in the file.
struct Head {
    kind: u16,
    channels: usize,
    rate: u32,
    /// Bytes of one moment.
    moment: usize,
}

fn bad(what: impl Into<String>) -> SoundError {
    SoundError::BadValue(what.into())
}

fn short(b: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(b.get(at..at + 2)?.try_into().ok()?))
}

fn long(b: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(b.get(at..at + 4)?.try_into().ok()?))
}

fn head(b: &[u8]) -> Option<Head> {
    let kind = match short(b, 0)? {
        EXTENDED => short(b, 24)?,
        kind => kind,
    };
    Some(Head {
        kind,
        channels: short(b, 2)?.into(),
        rate: long(b, 4)?,
        moment: short(b, 12)?.into(),
    })
}

/// One value of its own bytes.
fn value(b: &[u8], kind: u16) -> f64 {
    match (kind, b) {
        (BROKEN, &[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]).into(),
        (BROKEN, _) => b.try_into().map_or(0.0, f64::from_le_bytes),
        // Only one byte has no sign.
        (_, &[v]) => (f64::from(v) - 128.0) / 128.0,
        _ => {
            // Moved to the top of four bytes, so that the sign is right.
            let own = b.iter().rev().zip([24, 16, 8, 0]);
            let all = own.fold(0u32, |sum, (v, shift)| sum | u32::from(*v) << shift);
            f64::from(all as i32) / 2f64.powi(31)
        }
    }
}

pub fn read_wave(bytes: &[u8]) -> Result<Recorded, SoundError> {
    if bytes.starts_with(b"RF64") {
        return Err(bad("a sound file made for more than 4 GB (RF64)"));
    }
    if !bytes.starts_with(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(bad("a file that is no WAV file"));
    }
    let mut at = 12;
    let mut own: Option<Head> = None;
    while let (Some(name), Some(size)) = (bytes.get(at..at + 4), long(bytes, at + 4)) {
        let rest = &bytes[at + 8..];
        let size = size as usize;
        match name {
            b"fmt " => {
                let cut = &rest[..size.min(rest.len())];
                own = Some(head(cut).ok_or_else(|| bad("a WAV file whose head is cut off"))?);
            }
            b"data" => {
                let own = own.ok_or_else(|| bad("a WAV file without a head"))?;
                // A recorder that lost its power did not write the size.
                let size = match size {
                    0 => rest.len(),
                    size => size.min(rest.len()),
                };
                return values(&own, &rest[..size]);
            }
            _ if size > rest.len() => break,
            _ => {}
        }
        // An odd piece has an empty byte behind it.
        at += 8 + size.min(rest.len()) + size % 2;
    }
    Err(bad("a WAV file without values"))
}

fn values(own: &Head, data: &[u8]) -> Result<Recorded, SoundError> {
    let Head { kind, moment, .. } = *own;
    if own.channels == 0 || own.rate == 0 || moment == 0 || moment % own.channels != 0 {
        return Err(bad("a WAV file whose head makes no sense"));
    }
    let width = moment / own.channels;
    match (kind, width) {
        (WHOLE, 1..=4) | (BROKEN, 4 | 8) => {}
        (WHOLE | BROKEN, _) => {
            return Err(bad(format!("a WAV file with {} bits a value", 8 * width)));
        }
        _ => {
            let what = format!("a WAV file with packed values (kind {kind}, not plain PCM)");
            return Err(bad(what));
        }
    }
    let count = data.len() / moment;
    if count == 0 {
        return Err(bad("a WAV file without values"));
    }
    let mut channels = vec![Vec::with_capacity(count); own.channels];
    for one in data.chunks_exact(moment) {
        for (channel, b) in channels.iter_mut().zip(one.chunks_exact(width)) {
            let v = value(b, kind);
            if !v.is_finite() {
                return Err(bad("a WAV file with a value that is no number"));
            }
            channel.push(v);
        }
    }
    Ok(Recorded {
        rate: own.rate.into(),
        channels,
    })
}

/// Do several values in a row stand at the highest a file can hold? Then
/// the true ones were higher.
pub fn is_overloaded(values: &[f64]) -> bool {
    // One step under 1 at 8 bits is the highest value there; with more bits
    // a value there is as good as full.
    let full = |v: f64| match v {
        v if v >= 0.992 => 1i8,
        v if v <= -0.992 => -1,
        _ => 0,
    };
    let same = |w: &[f64]| full(w[0]) != 0 && w.iter().all(|v| *v == w[0]);
    values.windows(IN_A_ROW + 1).any(same)
}

#[cfg(test)]
mod tests {
    use super::*;

    const X: [[f64; 2]; 3] = [[0.0, 0.5], [-1.0, 0.25], [0.999, -0.125]];

    fn piece(name: &[u8], own: &[u8]) -> Vec<u8> {
        let mut out = name.to_vec();
        out.extend((own.len() as u32).to_le_bytes());
        out.extend(own);
        out.extend(vec![0; own.len() % 2]);
        out
    }

    fn file(kind: u16, bits: u16, is_extended: bool) -> Vec<u8> {
        let mut data = Vec::new();
        for v in X.into_iter().flatten() {
            let most = 2f64.powi(i32::from(bits) - 1);
            let whole = (v * most).round().min(most - 1.0) as i64;
            match (kind, bits) {
                (3, 32) => data.extend((v as f32).to_le_bytes()),
                (3, _) => data.extend(v.to_le_bytes()),
                (_, 8) => data.push((whole + 128) as u8),
                _ => data.extend(&whole.to_le_bytes()[..usize::from(bits / 8)]),
            }
        }
        let mut head = Vec::new();
        let first = if is_extended { 0xFFFE } else { kind };
        head.extend(u16::to_le_bytes(first));
        head.extend(2u16.to_le_bytes());
        head.extend(48_000u32.to_le_bytes());
        head.extend((48_000 * u32::from(bits) / 4).to_le_bytes());
        head.extend((bits / 4).to_le_bytes());
        head.extend(bits.to_le_bytes());
        if is_extended {
            head.extend([22, 0, bits as u8, 0, 3, 0, 0, 0]);
            head.extend(kind.to_le_bytes());
            head.extend([0; 14]);
        }
        let mut own = b"WAVE".to_vec();
        own.extend(piece(b"fmt ", &head));
        own.extend(piece(b"LIST", b"abc"));
        own.extend(piece(b"data", &data));
        piece(b"RIFF", &own)
    }

    #[test]
    fn all_plain_kinds_come_back() {
        let kinds = [
            (1, 8, false, 0.0069),
            (1, 16, false, 1e-5),
            (1, 24, true, 1e-7),
            (1, 32, false, 1e-9),
            (3, 32, true, 1e-7),
            (3, 64, false, 0.0),
        ];
        for (kind, bits, is_extended, allowed) in kinds {
            let got = read_wave(&file(kind, bits, is_extended)).unwrap();
            assert_eq!((got.rate, got.channels.len()), (48_000.0, 2));
            for (i, known) in X.iter().enumerate() {
                for (c, known) in known.iter().enumerate() {
                    let v = got.channels[c][i];
                    assert!((v - known).abs() <= allowed, "{kind} {bits}: {v} {known}");
                }
            }
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_says_why() {
        let why = |b: &[u8]| read_wave(b).unwrap_err().to_string();
        assert!(why(b"RF64").contains("4 GB"));
        assert!(why(b"OggS and more").contains("no WAV"));
        assert!(why(&file(2, 16, false)).contains("kind 2"));
        let whole = file(1, 16, false);
        assert!(why(&whole[..30]).contains("cut off"));
        // The size is not said, or the end is missing: what is there counts.
        let data = whole.len() - 12;
        let mut unsaid = whole.clone();
        unsaid[data - 4..data].fill(0);
        assert_eq!(read_wave(&unsaid), read_wave(&whole));
        let cut = read_wave(&whole[..whole.len() - 4]).unwrap();
        assert_eq!(cut.channels[0].len(), 2);
    }

    #[test]
    fn values_that_stay_at_the_top_were_cut() {
        assert!(is_overloaded(&[0.0, 1.0, 1.0, 1.0, 1.0, 0.0]));
        assert!(!is_overloaded(&[0.0, 1.0, 1.0, 1.0, 0.0]));
        assert!(!is_overloaded(&[0.5; 9]));
    }
}
