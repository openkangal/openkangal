// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::shop::{Limit, Shop, ShopError, Source};
use kangal_base::price::{Per, Price, Unknown};

#[test]
fn every_value_has_a_name_of_its_own_and_a_default_it_may_have() {
    for (i, l) in Limit::ALL.iter().enumerate() {
        let about = l.about();
        let [lo, hi] = about.range;
        assert!((lo..=hi).contains(&about.default), "{}", about.key);
        let same = Limit::ALL[..i].iter().any(|o| o.about().key == about.key);
        assert!(!same, "{} twice", about.key);
        if let Source::Read(page) = about.source {
            assert!(page.starts_with("https://"), "{}", about.key);
        }
    }
}

#[test]
fn a_shop_keeps_what_it_changed_and_what_a_later_version_wrote() {
    let named = r#"{"kshop":1,"name":"Hall 2","values":{}}"#;
    let mut shop = Shop::from_text(named).unwrap();
    shop.set(Limit::MillSmallest, 6.0).unwrap();
    let text = shop.to_text();
    assert!(!text.contains("mill_depth"), "defaults are not written");
    assert_eq!(Shop::from_text(&text), Ok(shop.clone()));
    let later = text.replace("\"mill_smallest\"", "\"laser_beam\":7.5,\"mill_smallest\"");
    let read = Shop::from_text(&later).unwrap();
    assert_eq!(read.get(Limit::MillSmallest), 6.0);
    assert!(read.to_text().contains("laser_beam"));
    // Back to the default is no change.
    let usual = Limit::MillSmallest.about().default;
    shop.set(Limit::MillSmallest, usual).unwrap();
    assert!(!shop.is_changed(Limit::MillSmallest));
}

#[test]
fn a_value_that_cannot_be_is_refused_by_name() {
    let mut shop = Shop::default();
    assert_eq!(
        shop.set(Limit::MillSmallest, -1.0),
        Err(ShopError::Range("mill_smallest"))
    );
    assert!(shop.set(Limit::MillSmallest, f64::NAN).is_err());
    let text = r#"{"kshop":1,"name":"","values":{"wall_metal":"thin"}}"#;
    assert_eq!(Shop::from_text(text), Err(ShopError::Range("wall_metal")));
    assert_eq!(Shop::from_text("{}"), Err(ShopError::NotAShop));
    assert_eq!(Shop::from_text("a,b"), Err(ShopError::NotAShop));
    let text = r#"{"kshop":2,"name":"","values":{},"prices":{"mill_rate":{"amount":-1}}}"#;
    assert_eq!(Shop::from_text(text), Err(ShopError::Range("prices")));
}

#[test]
fn no_price_is_known_before_the_user_gives_it() {
    let shop = Shop::default();
    for l in Limit::ALL.iter().filter(|l| l.is_price()) {
        assert!(shop.get(*l).is_nan(), "{}", l.about().key);
        assert_eq!(shop.amount(*l), Err(Unknown::NotGiven));
        assert_eq!(l.about().source, Source::Asked);
    }
}

#[test]
fn a_price_keeps_its_date_and_source_until_its_amount_changes() {
    // An amount alone is a price too.
    let plain = r#"{"kshop":1,"name":"","values":{"mill_rate":70}}"#;
    let mut shop = Shop::from_text(plain).unwrap();
    assert_eq!(shop.get(Limit::MillRate), 70.0);
    let asked = Price {
        currency: "USD".into(),
        date: "2026-12-27".into(),
        source: "an offer".into(),
        ..Price::new(4.0, Per::Metre)
    };
    assert!(shop.set_price(Limit::PriceSteel, asked.clone()));
    assert!(
        !shop.set_price(Limit::MillRate, asked.clone()),
        "for an hour"
    );
    shop.materials.insert("Steel 1".into(), asked.clone());
    shop.currency = "EUR".into();
    let back = Shop::from_text(&shop.to_text()).unwrap();
    assert_eq!(back, shop);
    assert_eq!(back.price(Limit::PriceSteel), asked);
    let rate = Unknown::Rate("USD".into());
    assert_eq!(back.amount(Limit::PriceSteel), Err(rate));
    shop.set(Limit::PriceSteel, 5.0).unwrap();
    let new = shop.price(Limit::PriceSteel);
    assert_eq!((new.amount, new.per), (Some(5.0), Per::Metre));
    assert!(new.date.is_empty() && new.source.is_empty());
    shop.forget(Limit::PriceSteel);
    assert!(!shop.is_changed(Limit::PriceSteel));
    // The material itself goes before its kind.
    let own = shop.for_material("Steel 1");
    assert_eq!(own.price(Limit::PriceSteel), asked);
}
