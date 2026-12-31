// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a computation must offer to be run by a [`crate::Runner`].
//! See `docs/design/simulation-jobs.md`.

use crate::{CodecError, Decoder, Encoder, Watch};

/// A computation with everything it needs as its fields: it may run in
/// another process and sees nothing else of the program.
///
/// `encode` and `decode` are the two sides of one format, as are the two for
/// the output. Both ends are the same version of the program, so the formats
/// may change freely; they are not for files that are kept.
pub trait Job: Sized + Send + 'static {
    /// Names the job in the worker's [`crate::Registry`]; unique there.
    const NAME: &'static str;

    /// What the job gives. A failure the caller wants to tell apart in code
    /// belongs in here as a `Result`; [`JobFailure::Refused`] only carries
    /// a text.
    type Output: Send + 'static;

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError>;
    fn decode(from: &mut Decoder<'_>) -> Result<Self, CodecError>;

    /// Computes. Tells `watch` where it stands and asks it often whether to
    /// go on. It must not write to the standard output, which carries the
    /// messages of the worker; the standard error becomes log lines.
    fn run(self, watch: &Watch<'_>) -> Result<Self::Output, JobFailure>;

    fn encode_output(output: &Self::Output, to: &mut Encoder) -> Result<(), CodecError>;
    fn decode_output(from: &mut Decoder<'_>) -> Result<Self::Output, CodecError>;
}

/// Why a job ended without its output.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JobFailure {
    /// It was asked to stop and did.
    Stopped,
    /// It cannot give a trustworthy result; the text says why.
    Refused(String),
}
