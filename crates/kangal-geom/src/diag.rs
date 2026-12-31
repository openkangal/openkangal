// SPDX-License-Identifier: AGPL-3.0-or-later
//! Refusals at debug level (docs/design/diagnostics.md): the kernel's
//! public operations write why they refused through the `log` facade, so
//! a developer sees which operation said no, and why, behind a failed
//! feature (`OPENKANGAL_LOG=kangal_geom=debug,kangal_kernel=debug`). The kernel installs no
//! backend; the front end does. A disabled level costs one comparison.

/// Passes `result` on; an error is logged at debug level under `target`
/// (the operation's module) as `<op> refused: <error>`.
pub fn refused<T, E: std::fmt::Display>(
    target: &'static str,
    op: &'static str,
    result: Result<T, E>,
) -> Result<T, E> {
    if let Err(e) = &result {
        log::debug!(target: target, "{op} refused: {e}");
    }
    result
}
