// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the binary form of inputs and outputs (`codec.rs`).

use super::*;

#[test]
fn every_kind_of_value_comes_back_as_written() {
    let mut e = Encoder::new();
    e.u8(7);
    e.bool(true);
    e.u32(u32::MAX);
    e.u64(1 << 40);
    e.f64(f64::NEG_INFINITY);
    e.str("Kelepçe Ø12");
    e.u32s(&[1, 2, 3]);
    e.f64s(&[0.1, -0.0, f64::MIN_POSITIVE]);
    e.vec3s(&[DVec3::new(1.0, 2.0, 3.0), DVec3::splat(0.5)]);
    e.json(&vec![("size", 2.5)]).unwrap();
    let bytes = e.finish();

    let mut d = Decoder::new(&bytes);
    assert_eq!(d.u8(), Ok(7));
    assert_eq!(d.bool(), Ok(true));
    assert_eq!(d.u32(), Ok(u32::MAX));
    assert_eq!(d.u64(), Ok(1 << 40));
    assert_eq!(d.f64(), Ok(f64::NEG_INFINITY));
    assert_eq!(d.str().unwrap(), "Kelepçe Ø12");
    assert_eq!(d.u32s().unwrap(), [1, 2, 3]);
    let numbers = d.f64s().unwrap();
    assert_eq!(numbers, [0.1, -0.0, f64::MIN_POSITIVE]);
    assert!(numbers[1].is_sign_negative());
    assert_eq!(
        d.vec3s().unwrap(),
        [DVec3::new(1.0, 2.0, 3.0), DVec3::splat(0.5)]
    );
    assert_eq!(
        d.json::<Vec<(String, f64)>>().unwrap(),
        [("size".to_owned(), 2.5)]
    );
    assert_eq!(d.finish(), Ok(()));
}

#[test]
fn a_length_beyond_the_data_is_refused_before_anything_is_allocated() {
    for n in [2, u64::from(u32::MAX), u64::MAX / 8, u64::MAX] {
        let mut e = Encoder::new();
        e.u64(n);
        e.f64(1.0);
        let bytes = e.finish();
        assert!(Decoder::new(&bytes).f64s().is_err(), "{n} numbers");
        assert!(Decoder::new(&bytes).vec3s().is_err(), "{n} points");
    }
}

#[test]
fn left_over_bytes_are_an_error() {
    let mut d = Decoder::new(&[1, 2]);
    d.u8().unwrap();
    assert!(d.finish().is_err());
}
