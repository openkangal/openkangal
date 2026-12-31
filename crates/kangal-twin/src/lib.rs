// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models beside measured values (docs/design/equation-models.md, "Measured
//! values"). No documents, no files, no window.
//!
//! * [`correct`]: a model that runs beside a machine; what is measured corrects
//!   its hidden values (Kalman 1960; Welch and Bishop, TR 95-041).
//! * [`found`]: a linear system from its input and output (Ljung).

pub mod correct;
pub mod found;
mod turned;

pub use correct::{Motion, Twin, Verdict};
pub use found::{find, Found};
