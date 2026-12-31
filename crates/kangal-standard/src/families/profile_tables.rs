// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sections of steel profiles.

/// The dimensions of a section; mm.
pub(super) enum Section {
    Beam {
        h: f64,
        b: f64,
        tw: f64,
        tf: f64,
        r: f64,
    },
    Channel {
        h: f64,
        b: f64,
        tw: f64,
        tf: f64,
    },
    Angle {
        a: f64,
        t: f64,
        r: f64,
    },
    /// `a` high, `b` wide.
    Unequal {
        a: f64,
        b: f64,
        t: f64,
        r: f64,
    },
    Tee {
        a: f64,
        t: f64,
        r: f64,
    },
    Box {
        h: f64,
        b: f64,
        t: f64,
    },
    Tube {
        d: f64,
        t: f64,
    },
    Round {
        d: f64,
    },
    Flat {
        b: f64,
        t: f64,
    },
    Square {
        s: f64,
    },
    /// `s` across the flats.
    Hexagon {
        s: f64,
    },
}

pub(super) struct Row {
    pub size: &'static str,
    pub section: Section,
}

const fn beam(size: &'static str, [h, b, tw, tf, r]: [f64; 5]) -> Row {
    let section = Section::Beam { h, b, tw, tf, r };
    Row { size, section }
}

const fn channel(size: &'static str, [h, b, tw, tf]: [f64; 4]) -> Row {
    let section = Section::Channel { h, b, tw, tf };
    Row { size, section }
}

const fn angle(size: &'static str, a: f64, t: f64, r: f64) -> Row {
    let section = Section::Angle { a, t, r };
    Row { size, section }
}

/// The radius of a tee is its thickness.
const fn tee(size: &'static str, a: f64, t: f64) -> Row {
    let section = Section::Tee { a, t, r: t };
    Row { size, section }
}

const fn hollow(size: &'static str, h: f64, b: f64, t: f64) -> Row {
    let section = Section::Box { h, b, t };
    Row { size, section }
}

const fn tube(size: &'static str, d: f64, t: f64) -> Row {
    let section = Section::Tube { d, t };
    Row { size, section }
}

const fn round(size: &'static str, d: f64) -> Row {
    let section = Section::Round { d };
    Row { size, section }
}

const fn flat(size: &'static str, b: f64, t: f64) -> Row {
    let section = Section::Flat { b, t };
    Row { size, section }
}

pub(super) const IPE: &[Row] = &[
    // h, b, tw, tf, r
    beam("80", [80.0, 46.0, 3.8, 5.2, 5.0]),
    beam("100", [100.0, 55.0, 4.1, 5.7, 7.0]),
    beam("120", [120.0, 64.0, 4.4, 6.3, 7.0]),
    beam("140", [140.0, 73.0, 4.7, 6.9, 7.0]),
    beam("160", [160.0, 82.0, 5.0, 7.4, 9.0]),
    beam("180", [180.0, 91.0, 5.3, 8.0, 9.0]),
    beam("200", [200.0, 100.0, 5.6, 8.5, 12.0]),
    beam("220", [220.0, 110.0, 5.9, 9.2, 12.0]),
    beam("240", [240.0, 120.0, 6.2, 9.8, 15.0]),
    beam("270", [270.0, 135.0, 6.6, 10.2, 15.0]),
    beam("300", [300.0, 150.0, 7.1, 10.7, 15.0]),
    beam("330", [330.0, 160.0, 7.5, 11.5, 18.0]),
    beam("360", [360.0, 170.0, 8.0, 12.7, 18.0]),
    beam("400", [400.0, 180.0, 8.6, 13.5, 21.0]),
];

pub(super) const HEA: &[Row] = &[
    // h, b, tw, tf, r
    beam("100", [96.0, 100.0, 5.0, 8.0, 12.0]),
    beam("120", [114.0, 120.0, 5.0, 8.0, 12.0]),
    beam("140", [133.0, 140.0, 5.5, 8.5, 12.0]),
    beam("160", [152.0, 160.0, 6.0, 9.0, 15.0]),
    beam("180", [171.0, 180.0, 6.0, 9.5, 15.0]),
    beam("200", [190.0, 200.0, 6.5, 10.0, 18.0]),
    beam("220", [210.0, 220.0, 7.0, 11.0, 18.0]),
    beam("240", [230.0, 240.0, 7.5, 12.0, 21.0]),
    beam("260", [250.0, 260.0, 7.5, 12.5, 24.0]),
    beam("280", [270.0, 280.0, 8.0, 13.0, 24.0]),
    beam("300", [290.0, 300.0, 8.5, 14.0, 27.0]),
    beam("320", [310.0, 300.0, 9.0, 15.5, 27.0]),
    beam("340", [330.0, 300.0, 9.5, 16.5, 27.0]),
    beam("360", [350.0, 300.0, 10.0, 17.5, 27.0]),
    beam("400", [390.0, 300.0, 11.0, 19.0, 27.0]),
];

pub(super) const HEB: &[Row] = &[
    // h, b, tw, tf, r
    beam("100", [100.0, 100.0, 6.0, 10.0, 12.0]),
    beam("120", [120.0, 120.0, 6.5, 11.0, 12.0]),
    beam("140", [140.0, 140.0, 7.0, 12.0, 12.0]),
    beam("160", [160.0, 160.0, 8.0, 13.0, 15.0]),
    beam("180", [180.0, 180.0, 8.5, 14.0, 15.0]),
    beam("200", [200.0, 200.0, 9.0, 15.0, 18.0]),
    beam("220", [220.0, 220.0, 9.5, 16.0, 18.0]),
    beam("240", [240.0, 240.0, 10.0, 17.0, 21.0]),
    beam("260", [260.0, 260.0, 10.0, 17.5, 24.0]),
    beam("280", [280.0, 280.0, 10.5, 18.0, 24.0]),
    beam("300", [300.0, 300.0, 11.0, 19.0, 27.0]),
    beam("320", [320.0, 300.0, 11.5, 20.5, 27.0]),
    beam("340", [340.0, 300.0, 12.0, 21.5, 27.0]),
    beam("360", [360.0, 300.0, 12.5, 22.5, 27.0]),
    beam("400", [400.0, 300.0, 13.5, 24.0, 27.0]),
];

pub(super) const UPN: &[Row] = &[
    // h, b, tw, tf
    channel("80", [80.0, 45.0, 6.0, 8.0]),
    channel("100", [100.0, 50.0, 6.0, 8.5]),
    channel("120", [120.0, 55.0, 7.0, 9.0]),
    channel("140", [140.0, 60.0, 7.0, 10.0]),
    channel("160", [160.0, 65.0, 7.5, 10.5]),
    channel("180", [180.0, 70.0, 8.0, 11.0]),
    channel("200", [200.0, 75.0, 8.5, 11.5]),
    channel("220", [220.0, 80.0, 9.0, 12.5]),
    channel("240", [240.0, 85.0, 9.5, 13.0]),
    channel("260", [260.0, 90.0, 10.0, 14.0]),
    channel("280", [280.0, 95.0, 10.0, 15.0]),
    channel("300", [300.0, 100.0, 10.0, 16.0]),
    channel("320", [320.0, 100.0, 14.0, 17.5]),
    channel("350", [350.0, 100.0, 14.0, 16.0]),
    channel("380", [380.0, 102.0, 13.5, 16.0]),
    channel("400", [400.0, 110.0, 14.0, 18.0]),
];

pub(super) const ANGLES: &[Row] = &[
    // a, t, r1
    angle("20x20x3", 20.0, 3.0, 3.5),
    angle("25x25x3", 25.0, 3.0, 3.5),
    angle("25x25x4", 25.0, 4.0, 3.5),
    angle("30x30x3", 30.0, 3.0, 5.0),
    angle("30x30x4", 30.0, 4.0, 5.0),
    angle("35x35x4", 35.0, 4.0, 5.0),
    angle("40x40x4", 40.0, 4.0, 6.0),
    angle("40x40x5", 40.0, 5.0, 6.0),
    angle("45x45x5", 45.0, 5.0, 7.0),
    angle("50x50x4", 50.0, 4.0, 7.0),
    angle("50x50x5", 50.0, 5.0, 7.0),
    angle("50x50x6", 50.0, 6.0, 7.0),
    angle("60x60x5", 60.0, 5.0, 8.0),
    angle("60x60x6", 60.0, 6.0, 8.0),
    angle("60x60x8", 60.0, 8.0, 8.0),
    angle("65x65x7", 65.0, 7.0, 9.0),
    angle("70x70x6", 70.0, 6.0, 9.0),
    angle("70x70x7", 70.0, 7.0, 9.0),
    angle("75x75x6", 75.0, 6.0, 9.0),
    angle("75x75x8", 75.0, 8.0, 9.0),
    angle("80x80x8", 80.0, 8.0, 10.0),
    angle("80x80x10", 80.0, 10.0, 10.0),
    angle("90x90x8", 90.0, 8.0, 11.0),
    angle("90x90x9", 90.0, 9.0, 11.0),
    angle("90x90x10", 90.0, 10.0, 11.0),
    angle("100x100x8", 100.0, 8.0, 12.0),
    angle("100x100x10", 100.0, 10.0, 12.0),
    angle("100x100x12", 100.0, 12.0, 12.0),
    angle("120x120x10", 120.0, 10.0, 13.0),
    angle("120x120x12", 120.0, 12.0, 13.0),
    angle("150x150x10", 150.0, 10.0, 16.0),
    angle("150x150x12", 150.0, 12.0, 16.0),
    angle("150x150x15", 150.0, 15.0, 16.0),
    angle("200x200x16", 200.0, 16.0, 18.0),
    angle("200x200x18", 200.0, 18.0, 18.0),
    angle("200x200x20", 200.0, 20.0, 18.0),
    angle("200x200x24", 200.0, 24.0, 18.0),
];

pub(super) const TEES: &[Row] = &[
    tee("30", 30.0, 4.0),
    tee("35", 35.0, 4.5),
    tee("40", 40.0, 5.0),
    tee("50", 50.0, 6.0),
    tee("60", 60.0, 7.0),
    tee("70", 70.0, 8.0),
    tee("80", 80.0, 9.0),
    tee("100", 100.0, 11.0),
    tee("120", 120.0, 13.0),
    tee("140", 140.0, 15.0),
];

pub(super) const SQUARE: &[Row] = &[
    hollow("50x50x2", 50.0, 50.0, 2.0),
    hollow("50x50x2.5", 50.0, 50.0, 2.5),
    hollow("50x50x3", 50.0, 50.0, 3.0),
    hollow("50x50x4", 50.0, 50.0, 4.0),
    hollow("50x50x5", 50.0, 50.0, 5.0),
    hollow("80x80x3", 80.0, 80.0, 3.0),
    hollow("80x80x4", 80.0, 80.0, 4.0),
    hollow("80x80x5", 80.0, 80.0, 5.0),
    hollow("80x80x6", 80.0, 80.0, 6.0),
    hollow("100x100x3", 100.0, 100.0, 3.0),
    hollow("100x100x4", 100.0, 100.0, 4.0),
    hollow("100x100x5", 100.0, 100.0, 5.0),
    hollow("100x100x6", 100.0, 100.0, 6.0),
    hollow("150x150x4", 150.0, 150.0, 4.0),
    hollow("150x150x5", 150.0, 150.0, 5.0),
    hollow("150x150x6", 150.0, 150.0, 6.0),
    hollow("200x200x5", 200.0, 200.0, 5.0),
    hollow("200x200x6", 200.0, 200.0, 6.0),
];

pub(super) const RECTANGULAR: &[Row] = &[
    hollow("60x40x2", 60.0, 40.0, 2.0),
    hollow("60x40x2.5", 60.0, 40.0, 2.5),
    hollow("60x40x3", 60.0, 40.0, 3.0),
    hollow("60x40x4", 60.0, 40.0, 4.0),
    hollow("75x50x2.5", 75.0, 50.0, 2.5),
    hollow("75x50x3", 75.0, 50.0, 3.0),
    hollow("75x50x4", 75.0, 50.0, 4.0),
    hollow("75x50x5", 75.0, 50.0, 5.0),
    hollow("100x50x2.5", 100.0, 50.0, 2.5),
    hollow("100x50x3", 100.0, 50.0, 3.0),
    hollow("100x50x4", 100.0, 50.0, 4.0),
    hollow("100x50x5", 100.0, 50.0, 5.0),
    hollow("100x50x6", 100.0, 50.0, 6.0),
    hollow("150x100x4", 150.0, 100.0, 4.0),
    hollow("150x100x5", 150.0, 100.0, 5.0),
    hollow("150x100x6", 150.0, 100.0, 6.0),
    hollow("200x100x4", 200.0, 100.0, 4.0),
    hollow("200x100x5", 200.0, 100.0, 5.0),
    hollow("200x100x6", 200.0, 100.0, 6.0),
];

pub(super) const ROUND_TUBES: &[Row] = &[
    tube("21.3x2.6", 21.3, 2.6),
    tube("26.9x2.6", 26.9, 2.6),
    tube("33.7x2.6", 33.7, 2.6),
    tube("33.7x3.2", 33.7, 3.2),
    tube("42.4x2.6", 42.4, 2.6),
    tube("42.4x3.2", 42.4, 3.2),
    tube("48.3x2.6", 48.3, 2.6),
    tube("48.3x3.2", 48.3, 3.2),
    tube("60.3x2.9", 60.3, 2.9),
    tube("60.3x4", 60.3, 4.0),
    tube("76.1x2.9", 76.1, 2.9),
    tube("76.1x4", 76.1, 4.0),
    tube("88.9x3.2", 88.9, 3.2),
    tube("88.9x5", 88.9, 5.0),
    tube("114.3x3.6", 114.3, 3.6),
    tube("114.3x5", 114.3, 5.0),
    tube("139.7x4", 139.7, 4.0),
    tube("168.3x4.5", 168.3, 4.5),
    tube("219.1x6.3", 219.1, 6.3),
];

pub(super) const ROUND_BARS: &[Row] = &[
    round("8", 8.0),
    round("10", 10.0),
    round("12", 12.0),
    round("14", 14.0),
    round("16", 16.0),
    round("18", 18.0),
    round("20", 20.0),
    round("22", 22.0),
    round("25", 25.0),
    round("28", 28.0),
    round("30", 30.0),
    round("32", 32.0),
    round("35", 35.0),
    round("40", 40.0),
    round("45", 45.0),
    round("50", 50.0),
    round("55", 55.0),
    round("60", 60.0),
    round("65", 65.0),
    round("70", 70.0),
    round("80", 80.0),
    round("90", 90.0),
    round("100", 100.0),
    round("110", 110.0),
    round("120", 120.0),
    round("150", 150.0),
    round("200", 200.0),
];

pub(super) const FLAT_BARS: &[Row] = &[
    flat("20x5", 20.0, 5.0),
    flat("25x5", 25.0, 5.0),
    flat("30x5", 30.0, 5.0),
    flat("30x8", 30.0, 8.0),
    flat("40x5", 40.0, 5.0),
    flat("40x8", 40.0, 8.0),
    flat("40x10", 40.0, 10.0),
    flat("50x5", 50.0, 5.0),
    flat("50x8", 50.0, 8.0),
    flat("50x10", 50.0, 10.0),
    flat("50x12", 50.0, 12.0),
    flat("60x6", 60.0, 6.0),
    flat("60x8", 60.0, 8.0),
    flat("60x10", 60.0, 10.0),
    flat("80x8", 80.0, 8.0),
    flat("80x10", 80.0, 10.0),
    flat("80x12", 80.0, 12.0),
    flat("100x8", 100.0, 8.0),
    flat("100x10", 100.0, 10.0),
    flat("100x12", 100.0, 12.0),
    flat("100x15", 100.0, 15.0),
    flat("100x20", 100.0, 20.0),
    flat("120x10", 120.0, 10.0),
    flat("120x15", 120.0, 15.0),
    flat("150x10", 150.0, 10.0),
    flat("150x15", 150.0, 15.0),
    flat("150x20", 150.0, 20.0),
];

const fn unequal(size: &'static str, [a, b, t, r]: [f64; 4]) -> Row {
    let section = Section::Unequal { a, b, t, r };
    Row { size, section }
}

/// Those whose published area and middle the drawn section was compared with.
pub(super) const UNEQUAL_ANGLES: &[Row] = &[
    unequal("80x40x6", [80.0, 40.0, 6.0, 7.0]),
    unequal("100x50x8", [100.0, 50.0, 8.0, 9.0]),
    unequal("100x50x10", [100.0, 50.0, 10.0, 9.0]),
];

/// Schedule 40, by outside and wall; nominal sizes 1/2, 1, 2 and 4 inches.
pub(super) const PIPES: &[Row] = &[
    tube("21.3x2.77", 21.3, 2.77),
    tube("33.4x3.38", 33.4, 3.38),
    tube("60.3x3.91", 60.3, 3.91),
    tube("114.3x6.02", 114.3, 6.02),
];

const fn square(size: &'static str, s: f64) -> Row {
    let section = Section::Square { s };
    Row { size, section }
}

const fn hexagon(size: &'static str, s: f64) -> Row {
    let section = Section::Hexagon { s };
    Row { size, section }
}

pub(super) const SQUARE_BARS: &[Row] = &[
    square("8", 8.0),
    square("10", 10.0),
    square("12", 12.0),
    square("14", 14.0),
    square("16", 16.0),
    square("18", 18.0),
    square("20", 20.0),
    square("22", 22.0),
    square("25", 25.0),
    square("30", 30.0),
    square("35", 35.0),
    square("40", 40.0),
    square("45", 45.0),
    square("50", 50.0),
    square("60", 60.0),
    square("70", 70.0),
    square("80", 80.0),
    square("100", 100.0),
];

pub(super) const HEXAGON_BARS: &[Row] = &[
    hexagon("8", 8.0),
    hexagon("10", 10.0),
    hexagon("13", 13.0),
    hexagon("16", 16.0),
    hexagon("17", 17.0),
    hexagon("18", 18.0),
    hexagon("19", 19.0),
    hexagon("21", 21.0),
    hexagon("24", 24.0),
    hexagon("27", 27.0),
    hexagon("30", 30.0),
    hexagon("32", 32.0),
    hexagon("36", 36.0),
    hexagon("41", 41.0),
    hexagon("46", 46.0),
    hexagon("50", 50.0),
    hexagon("55", 55.0),
    hexagon("60", 60.0),
];
