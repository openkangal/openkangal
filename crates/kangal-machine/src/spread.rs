// SPDX-License-Identifier: AGPL-3.0-or-later
//! Many small computations at the same time. The pieces are the same on every
//! computer, so the numbers are too.

use crate::MachineError;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};
use std::sync::Mutex;

/// `run` of every piece, in their order. Ends soon after the first error or
/// after `stopped` said so.
pub(crate) fn spread<T: Sync, R: Send>(
    pieces: &[T],
    stopped: &(dyn Fn() -> bool + Sync),
    run: impl Fn(&T, &dyn Fn() -> bool) -> Result<R, MachineError> + Sync,
) -> Result<Vec<R>, MachineError> {
    let threads = kangal_limits::threads().min(pieces.len());
    if threads < 2 {
        return pieces.iter().map(|p| run(p, stopped)).collect();
    }
    let (next, failed) = (AtomicUsize::new(0), AtomicBool::new(false));
    let done: Mutex<Vec<(usize, Result<R, MachineError>)>> = Mutex::new(Vec::new());
    let work = || {
        let ends = || failed.load(Relaxed) || stopped();
        while !failed.load(Relaxed) {
            let i = next.fetch_add(1, Relaxed);
            let Some(piece) = pieces.get(i) else { break };
            let own = run(piece, &ends);
            if own.is_err() {
                failed.store(true, Relaxed);
            }
            done.lock().expect("no thread broke down").push((i, own));
        }
    };
    std::thread::scope(|s| {
        for _ in 1..threads {
            s.spawn(work);
        }
        work();
    });
    let mut done = done.into_inner().expect("no thread broke down");
    done.sort_by_key(|(i, _)| *i);
    // One that was stopped because another failed is not the reason.
    let real = |r: &Result<R, MachineError>| matches!(r, Err(e) if *e != MachineError::Stopped);
    if let Some(at) = done.iter().position(|(_, r)| real(r)) {
        done.swap(0, at);
    }
    done.into_iter().map(|(_, r)| r).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_stays_and_the_reason_is_told() {
        let pieces: Vec<usize> = (0..50).collect();
        let all = spread(&pieces, &|| false, |i, _| Ok(2 * i)).unwrap();
        assert_eq!(all[49], 98);
        let bad = spread(&pieces, &|| false, |i, ends| match i {
            7 => MachineError::refuse::<()>("seven"),
            _ if ends() => Err(MachineError::Stopped),
            _ => Ok(()),
        });
        assert_eq!(bad.unwrap_err(), MachineError::Refused("seven".into()));
    }
}
