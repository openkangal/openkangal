// SPDX-License-Identifier: AGPL-3.0-or-later
//! The program as the worker of a computation (docs/design/
//! simulation-jobs.md): it is started again with a hidden argument and
//! computes one job.

use std::path::Path;
use std::process::ExitCode;

/// Computes a job and gives the exit code for `main` when the program was
/// started as a worker. Else `None`, and computations may be done in workers
/// from now on. A program with a `main` of its own calls it after
/// [`crate::install`], before a window, a log or a line on the standard
/// output. `prepare` is called in a worker alone, before its job: what the
/// program does at its start that a computation can depend on, such as reading
/// the plugins, whose blocks a design may have.
pub fn serve_if_asked(prepare: impl FnOnce()) -> Option<ExitCode> {
    #[cfg(feature = "analysis")]
    {
        // Not for others: the plugins here are no concern of theirs.
        if kangal_cmd_analysis::apart::is_worker() && !kangal_cmd_analysis::apart::is_for_others() {
            prepare();
        }
        kangal_cmd_analysis::apart::serve_if_asked()
    }
    #[cfg(not(feature = "analysis"))]
    {
        let _ = prepare;
        None
    }
}

/// Where the program keeps its key and the list of the computers it knows
/// (docs/design/other-computers.md), and the hash of the source it is built
/// from. A program that never calls it reaches no other computer. Nothing is
/// opened or made by it.
pub fn keep_computers_in(folder: &Path, source: &str) {
    #[cfg(feature = "analysis")]
    kangal_cmd_analysis::apart::keep_computers_in(folder, source);
    #[cfg(not(feature = "analysis"))]
    let _ = (folder, source);
}

/// The names of the computers whose computations run or wait here.
pub fn computed_for() -> Vec<String> {
    #[cfg(feature = "analysis")]
    return kangal_cmd_analysis::apart::computed_for();
    #[cfg(not(feature = "analysis"))]
    Vec::new()
}

/// Ends what is computed for others and takes nothing more.
pub fn stop_computing_for_others() {
    #[cfg(feature = "analysis")]
    kangal_cmd_analysis::apart::stop_computing_for_others();
}
