// SPDX-License-Identifier: AGPL-3.0-or-later
//! The user's shop among the preferences. It is edited in the Shop Values
//! window, not on a page of Tools > Options.

use crate::command::Cx;
pub use kangal_cmd_base::shop::SHOP;
use kangal_core::options::{Row, RowValue};
use kangal_make::Shop;

pub const ROWS: &[Row] = &[SHOP];

pub fn shop(cx: &Cx) -> Shop {
    match cx.options.value(&SHOP) {
        RowValue::Text(t) => Shop::from_text(&t).unwrap_or_default(),
        _ => Shop::default(),
    }
}

/// Keeps `shop` for this and later parts.
pub fn keep(cx: &mut Cx, shop: &Shop) -> Result<(), &'static str> {
    if *shop == self::shop(cx) {
        return Ok(());
    }
    let text = match *shop == Shop::default() {
        true => String::new(),
        false => shop.to_text(),
    };
    let kept = cx.options.set(&SHOP, &RowValue::Text(text));
    kept.map_err(|why| why.key())
}
