// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sound files (RIFF WAVE), as every player reads them. Design:
//! `docs/design/heard-sound.md`, "Files".

use super::Signal;
use crate::SoundError;

/// The highest value of a file, as a part of what it can hold.
const FULL: f64 = 0.9;
const PCM: u16 = 1;

/// `sound` with 16 bits a value, and the pressure in Pa that a full value
/// stands for: by it a player can be set to the true level.
pub fn write_wave(sound: &Signal) -> Result<(Vec<u8>, f64), SoundError> {
    sound.check()?;
    let largest = sound.values.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
    let full = if largest > 0.0 { largest / FULL } else { 1.0 };
    let rate = sound.rate.round();
    let bytes = 2 * sound.values.len();
    if !(1.0..=1e6).contains(&rate) || bytes > 1 << 30 {
        return Err(SoundError::BadValue("a sound file so large".into()));
    }
    let rate = rate as u32;
    let mut out = Vec::with_capacity(44 + bytes);
    out.extend(b"RIFF");
    out.extend((36 + bytes as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend(PCM.to_le_bytes());
    out.extend(1u16.to_le_bytes());
    out.extend(rate.to_le_bytes());
    out.extend((2 * rate).to_le_bytes());
    out.extend(2u16.to_le_bytes());
    out.extend(16u16.to_le_bytes());
    out.extend(b"data");
    out.extend((bytes as u32).to_le_bytes());
    for v in &sound.values {
        let v = (v / full * f64::from(i16::MAX)).round() as i16;
        out.extend(v.to_le_bytes());
    }
    Ok((out, full))
}
