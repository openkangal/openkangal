// SPDX-License-Identifier: AGPL-3.0-or-later
//! What dialogs and commands say to the document model and it says to them:
//! `selection` selection items and filters, `field` the rows of dialogs,
//! `display` view settings and overlays, `model_cx` what the model reads of
//! a command's context. The commands themselves are above
//! (`kangal_core::command`, which passes all of this on).

mod display;
mod field;
mod model_cx;
mod selection;

pub use display::{
    BodiesInSketch, Display, GridSettings, Hint, Legend, Overlay, Scene, Shaded, Symbol,
    SymbolKind, ViewMode,
};
pub use field::{more_heading, split_more, MORE};
pub use field::{
    number_text, DialogPages, Field, FieldValue, ListRow, LiveField, Pick, Request, RowNote,
    ToolSettings, Unit, FIELD_DECIMALS, READING_DECIMALS,
};
pub use kangal_base::numbers::readable;
pub use model_cx::ModelCx;
pub use selection::{SelFilter, SelItem, SelectionFilter, TrapMode};
