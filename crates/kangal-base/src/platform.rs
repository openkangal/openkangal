// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the core needs from the platform and cannot get itself: a clock and
//! some entropy. The core has no platform code (`SystemTime` panics in a
//! browser), so the front end installs two plain functions at start-up. Without
//! them the core still works: files carry no timestamps, and document ids come
//! from std's randomly keyed hasher plus a counter and an address.

use std::collections::hash_map::RandomState;
use std::hash::{BuildHasher, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::OnceLock;

static CLOCK: OnceLock<fn() -> Option<u64>> = OnceLock::new();
static TIMER: OnceLock<fn() -> f64> = OnceLock::new();
static ENTROPY: OnceLock<fn() -> u64> = OnceLock::new();
static COUNTER: AtomicU64 = AtomicU64::new(0);

/// Installs the clock: seconds since 1970-01-01 UTC. Only the first call counts.
pub fn set_clock(clock: fn() -> Option<u64>) {
    let _ = CLOCK.set(clock);
}

/// Installs a source of platform entropy (any 64 bits that differ between
/// users and runs, such as a browser's `Math.random`). Only the first call counts.
pub fn set_entropy(entropy: fn() -> u64) {
    let _ = ENTROPY.set(entropy);
}

/// A desktop build's clock and entropy, from the operating system.
#[cfg(not(target_arch = "wasm32"))]
pub fn use_system_clock() {
    use std::time::{SystemTime, UNIX_EPOCH};
    fn secs() -> Option<u64> {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .ok()
            .map(|d| d.as_secs())
    }
    fn nanos() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos() as u64)
    }
    set_clock(secs);
    set_entropy(nanos);
}

/// Installs a monotonic timer in milliseconds from any fixed start (a
/// browser's `performance.now()` or `Date.now()`), for the update timings
/// (docs/design/diagnostics.md). A desktop build needs none: [`now_ms`]
/// uses `std::time::Instant` there. Only the first call counts.
pub fn set_timer(timer: fn() -> f64) {
    let _ = TIMER.set(timer);
}

/// Milliseconds on a monotonic timer, for measuring how long something
/// took: the installed timer, else on the desktop `Instant` since the first
/// call. `None` in a browser without an installed timer (`Instant` panics
/// there), so timings are left out rather than wrong.
pub fn now_ms() -> Option<f64> {
    if let Some(timer) = TIMER.get() {
        return Some(timer());
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        static START: OnceLock<std::time::Instant> = OnceLock::new();
        let start = START.get_or_init(std::time::Instant::now);
        Some(start.elapsed().as_secs_f64() * 1000.0)
    }
    #[cfg(target_arch = "wasm32")]
    None
}

/// Now as seconds since 1970-01-01 UTC, if a clock is installed.
pub fn now_secs() -> Option<u64> {
    CLOCK.get().and_then(|clock| clock())
}

static FILE_BACKUP: AtomicBool = AtomicBool::new(true);

/// Whether this platform overwrites files in place (a desktop), so that a
/// backup copy on save makes sense. A browser build says no at start-up: its
/// saves are downloads. Tools > Options hides the row then.
pub fn set_file_backup(supported: bool) {
    FILE_BACKUP.store(supported, Ordering::Relaxed);
}

/// See [`set_file_backup`].
pub fn file_backup() -> bool {
    FILE_BACKUP.load(Ordering::Relaxed)
}

/// Now as an RFC 3339 UTC time (`2026-11-17T12:00:00Z`), if a clock is installed.
pub fn now_utc() -> Option<String> {
    Some(rfc3339(now_secs()?))
}

/// Seconds since 1970-01-01 UTC as `YYYY-MM-DDTHH:MM:SSZ`.
pub fn rfc3339(secs: u64) -> String {
    let (days, rest) = (secs / 86_400, secs % 86_400);
    // Civil date from a day count (Howard Hinnant's algorithm).
    let z = days as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        rest / 3600,
        rest % 3600 / 60,
        rest % 60
    )
}

/// 128 random-looking bits. Each call mixes a process-wide counter (so two
/// calls never agree), the address of a local (ASLR), the platform's entropy
/// if installed, and two lanes of std's `RandomState`, whose keys the operating
/// system seeds per thread (128 bits on a desktop; constant in a browser, where
/// the installed entropy has to carry the weight).
pub fn random_u128() -> u128 {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let hook = ENTROPY.get().map_or(0, |entropy| entropy());
    let local = 0u8;
    let address = std::ptr::addr_of!(local) as usize as u64;
    let mut out = 0u128;
    for lane in 0..2u64 {
        let mut hasher = RandomState::new().build_hasher();
        for part in [n, hook, address, lane] {
            hasher.write_u64(part);
        }
        out = out << 64 | u128::from(hasher.finish());
    }
    out
}

/// A new random (version 4) UUID in its text form.
pub fn new_uuid() -> String {
    let mut bits = random_u128();
    // Version 4 in the high nibble of the third group; variant 10xx in the fourth.
    bits = bits & !(0xf << 76) | (0x4 << 76);
    bits = bits & !(0x3 << 62) | (0x2 << 62);
    let h = format!("{bits:032x}");
    format!(
        "{}-{}-{}-{}-{}",
        &h[0..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..32]
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn times_are_written_as_rfc3339() {
        assert_eq!(rfc3339(0), "1970-01-01T00:00:00Z");
        assert_eq!(rfc3339(1_700_000_000), "2023-11-14T22:13:20Z");
        assert_eq!(rfc3339(951_782_400), "2000-02-29T00:00:00Z");
        assert_eq!(rfc3339(4_102_444_799), "2099-12-31T23:59:59Z");
    }

    #[test]
    fn uuids_have_the_version_4_shape_and_do_not_repeat() {
        let mut seen = HashSet::new();
        for _ in 0..10_000 {
            let id = new_uuid();
            let parts: Vec<&str> = id.split('-').collect();
            let lens: Vec<usize> = parts.iter().map(|p| p.len()).collect();
            assert_eq!(lens, [8, 4, 4, 4, 12], "{id}");
            assert!(parts[2].starts_with('4'), "{id}");
            assert!("89ab".contains(&parts[3][..1]), "{id}");
            assert!(id.chars().all(|c| c == '-' || c.is_ascii_hexdigit()));
            assert!(seen.insert(id));
        }
    }
}
