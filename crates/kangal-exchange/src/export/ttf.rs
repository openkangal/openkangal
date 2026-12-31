// SPDX-License-Identifier: AGPL-3.0-or-later
//! A TrueType font read just far enough to embed it in a PDF
//! (docs/design/drafting.md §5): character to glyph, advance widths, the cap
//! height, and a subset holding only the glyphs a document uses.
//!
//! The subset keeps every glyph id where it was (unused glyphs are left
//! empty), so a PDF can use the glyph id as its character id
//! (`/CIDToGIDMap /Identity`) and composite glyphs keep pointing at their
//! parts. It holds the tables a PDF reader draws from: `glyf`, `loca`
//! (long offsets), `head`, `hhea`, `hmtx` and `maxp`.

use std::collections::BTreeSet;

fn u16_at(d: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes([*d.get(at)?, *d.get(at + 1)?]))
}

fn i16_at(d: &[u8], at: usize) -> Option<i16> {
    u16_at(d, at).map(|v| v as i16)
}

fn u32_at(d: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes([
        *d.get(at)?,
        *d.get(at + 1)?,
        *d.get(at + 2)?,
        *d.get(at + 3)?,
    ]))
}

/// A parsed TrueType font over its file's bytes.
pub struct Font<'a> {
    data: &'a [u8],
    head: &'a [u8],
    hhea: &'a [u8],
    hmtx: &'a [u8],
    maxp: &'a [u8],
    loca: &'a [u8],
    glyf: &'a [u8],
    os2: Option<&'a [u8]>,
    /// Where the chosen Unicode subtable of `cmap` starts, in `data`.
    cmap: usize,
    long_loca: bool,
    glyphs: u16,
    metrics: u16,
}

impl<'a> Font<'a> {
    /// The font of a TrueType file (`glyf` outlines); `None` for anything
    /// else or a file whose tables do not hold together.
    pub fn parse(data: &'a [u8]) -> Option<Font<'a>> {
        let version = u32_at(data, 0)?;
        if version != 0x0001_0000 && version != u32::from_be_bytes(*b"true") {
            return None;
        }
        let count = u16_at(data, 4)? as usize;
        let table = |tag: &[u8; 4]| -> Option<&'a [u8]> {
            (0..count).find_map(|i| {
                let rec = 12 + 16 * i;
                if data.get(rec..rec + 4)? != tag {
                    return None;
                }
                let at = u32_at(data, rec + 8)? as usize;
                let len = u32_at(data, rec + 12)? as usize;
                data.get(at..at.checked_add(len)?)
            })
        };
        let head = table(b"head")?;
        let hhea = table(b"hhea")?;
        let maxp = table(b"maxp")?;
        let cmap_table = table(b"cmap")?;
        let cmap_at = cmap_table.as_ptr() as usize - data.as_ptr() as usize;
        let font = Font {
            data,
            head,
            hhea,
            hmtx: table(b"hmtx")?,
            maxp,
            loca: table(b"loca")?,
            glyf: table(b"glyf")?,
            os2: table(b"OS/2"),
            cmap: Font::unicode_subtable(data, cmap_at)?,
            long_loca: i16_at(head, 50)? == 1,
            glyphs: u16_at(maxp, 4)?,
            metrics: u16_at(hhea, 34)?,
        };
        if font.metrics == 0 || font.head.len() < 54 {
            return None;
        }
        Some(font)
    }

    /// The best Unicode subtable of the `cmap` at `at`: format 12 (all of
    /// Unicode) before format 4 (the basic plane).
    fn unicode_subtable(d: &[u8], at: usize) -> Option<usize> {
        let n = u16_at(d, at + 2)? as usize;
        let mut best: Option<(u8, usize)> = None;
        for i in 0..n {
            let rec = at + 4 + 8 * i;
            let platform = u16_at(d, rec)?;
            let encoding = u16_at(d, rec + 2)?;
            let sub = at + u32_at(d, rec + 4)? as usize;
            let unicode = platform == 0 || (platform == 3 && (encoding == 1 || encoding == 10));
            let rank = match u16_at(d, sub)? {
                12 if unicode => 2,
                4 if unicode => 1,
                _ => continue,
            };
            if best.is_none_or(|(r, _)| rank > r) {
                best = Some((rank, sub));
            }
        }
        best.map(|(_, sub)| sub)
    }

    /// The glyph of `c`; 0 (the missing glyph) when the font has none.
    pub fn glyph(&self, c: char) -> u16 {
        self.lookup(c as u32).unwrap_or(0)
    }

    fn lookup(&self, c: u32) -> Option<u16> {
        let d = self.data;
        let at = self.cmap;
        let g = match u16_at(d, at)? {
            12 => {
                let groups = u32_at(d, at + 12)? as usize;
                (0..groups).find_map(|i| {
                    let g = at + 16 + 12 * i;
                    let (start, end) = (u32_at(d, g)?, u32_at(d, g + 4)?);
                    (start..=end)
                        .contains(&c)
                        .then(|| u32_at(d, g + 8).map(|first| first + (c - start)))
                        .flatten()
                })?
            }
            4 => {
                let c = u16::try_from(c).ok()?;
                let segs = u16_at(d, at + 6)? as usize / 2;
                let ends = at + 14;
                let starts = ends + 2 * segs + 2;
                let deltas = starts + 2 * segs;
                let ranges = deltas + 2 * segs;
                let i = (0..segs).find(|&i| u16_at(d, ends + 2 * i).is_some_and(|e| e >= c))?;
                let start = u16_at(d, starts + 2 * i)?;
                if c < start {
                    return None;
                }
                let delta = u16_at(d, deltas + 2 * i)?;
                let range = u16_at(d, ranges + 2 * i)? as usize;
                if range == 0 {
                    c.wrapping_add(delta) as u32
                } else {
                    let at = ranges + 2 * i + range + 2 * (c - start) as usize;
                    match u16_at(d, at)? {
                        0 => 0,
                        g => g.wrapping_add(delta) as u32,
                    }
                }
            }
            _ => return None,
        };
        u16::try_from(g).ok().filter(|&g| g != 0 && g < self.glyphs)
    }

    /// Font units per em.
    pub fn units_per_em(&self) -> u16 {
        u16_at(self.head, 18).filter(|&u| u > 0).unwrap_or(1000)
    }

    /// The advance width of glyph `g` in font units.
    pub fn advance(&self, g: u16) -> u16 {
        let i = g.min(self.metrics - 1) as usize;
        u16_at(self.hmtx, 4 * i).unwrap_or(0)
    }

    /// The height of the capitals in font units: from `OS/2` when it says,
    /// else the top of the letter H.
    pub fn cap_height(&self) -> i16 {
        let os2 = self
            .os2
            .filter(|t| u16_at(t, 0).is_some_and(|v| v >= 2))
            .and_then(|t| i16_at(t, 88))
            .filter(|&h| h > 0);
        os2.or_else(|| {
            let g = self.glyph('H');
            self.outline(g).and_then(|o| i16_at(o, 8))
        })
        .unwrap_or((self.units_per_em() as f64 * 0.7) as i16)
    }

    /// The ascender and descender (negative) from `hhea`, in font units.
    pub fn ascent_descent(&self) -> (i16, i16) {
        (
            i16_at(self.hhea, 4).unwrap_or(0),
            i16_at(self.hhea, 6).unwrap_or(0),
        )
    }

    /// The box around every glyph: x min, y min, x max, y max.
    pub fn bbox(&self) -> [i16; 4] {
        [36, 38, 40, 42].map(|at| i16_at(self.head, at).unwrap_or(0))
    }

    /// Whether the licence bits of `OS/2` allow embedding the font in a
    /// document (installable, editable or print and preview).
    pub fn embeddable(&self) -> bool {
        self.os2
            .and_then(|t| u16_at(t, 8))
            .is_none_or(|fs| fs & 0x000f != 0x0002)
    }

    fn offset(&self, g: u16) -> Option<usize> {
        let i = g as usize;
        if self.long_loca {
            u32_at(self.loca, 4 * i).map(|o| o as usize)
        } else {
            u16_at(self.loca, 2 * i).map(|o| 2 * o as usize)
        }
    }

    /// The outline data of glyph `g` (empty for a blank glyph).
    fn outline(&self, g: u16) -> Option<&'a [u8]> {
        if g >= self.glyphs {
            return None;
        }
        let (a, b) = (self.offset(g)?, self.offset(g + 1)?);
        if a > b {
            return None;
        }
        self.glyf.get(a..b)
    }

    /// The glyphs a composite glyph is built of.
    fn components(outline: &[u8]) -> Vec<u16> {
        let mut out = Vec::new();
        if i16_at(outline, 0).is_none_or(|n| n >= 0) {
            return out;
        }
        let mut at = 10;
        loop {
            let (Some(flags), Some(g)) = (u16_at(outline, at), u16_at(outline, at + 2)) else {
                break;
            };
            out.push(g);
            at += 4 + if flags & 0x0001 != 0 { 4 } else { 2 };
            at += if flags & 0x0008 != 0 {
                2
            } else if flags & 0x0040 != 0 {
                4
            } else if flags & 0x0080 != 0 {
                8
            } else {
                0
            };
            if flags & 0x0020 == 0 {
                break;
            }
        }
        out
    }

    /// A TrueType file holding the outlines of `used` (and the parts of
    /// composite ones, and the missing glyph) with every glyph id kept.
    pub fn subset(&self, used: &BTreeSet<u16>) -> Vec<u8> {
        let mut keep: BTreeSet<u16> = BTreeSet::from([0]);
        let mut todo: Vec<u16> = used.iter().copied().filter(|&g| g < self.glyphs).collect();
        while let Some(g) = todo.pop() {
            if keep.insert(g) || g == 0 {
                if let Some(o) = self.outline(g) {
                    todo.extend(
                        Font::components(o)
                            .into_iter()
                            .filter(|c| *c < self.glyphs && !keep.contains(c)),
                    );
                }
            }
        }
        let mut glyf = Vec::new();
        let mut loca = Vec::with_capacity(4 * (self.glyphs as usize + 1));
        for g in 0..self.glyphs {
            loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
            if keep.contains(&g) {
                glyf.extend_from_slice(self.outline(g).unwrap_or(&[]));
                while glyf.len() % 4 != 0 {
                    glyf.push(0);
                }
            }
        }
        loca.extend_from_slice(&(glyf.len() as u32).to_be_bytes());
        let mut head = self.head.to_vec();
        head[8..12].fill(0);
        head[50..52].copy_from_slice(&1i16.to_be_bytes());
        let tables: [(&[u8; 4], &[u8]); 6] = [
            (b"glyf", &glyf),
            (b"head", &head),
            (b"hhea", self.hhea),
            (b"hmtx", self.hmtx),
            (b"loca", &loca),
            (b"maxp", self.maxp),
        ];
        let mut out = file(&tables);
        // The whole file sums to 0xB1B0AFBA (with the adjustment in head).
        let adjust = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        let head_at = 12 + 16 * tables.len() + padded(glyf.len());
        out[head_at + 8..head_at + 12].copy_from_slice(&adjust.to_be_bytes());
        out
    }
}

fn padded(n: usize) -> usize {
    n.div_ceil(4) * 4
}

fn checksum(d: &[u8]) -> u32 {
    d.chunks(4).fold(0u32, |sum, c| {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        sum.wrapping_add(u32::from_be_bytes(w))
    })
}

/// A font file of `tables`, given sorted by tag, each padded to four bytes.
fn file(tables: &[(&[u8; 4], &[u8])]) -> Vec<u8> {
    let n = tables.len() as u16;
    let pow = 1u16 << (15 - n.leading_zeros() as u16);
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    for v in [n, pow * 16, pow.trailing_zeros() as u16, n * 16 - pow * 16] {
        out.extend_from_slice(&v.to_be_bytes());
    }
    let mut at = 12 + 16 * tables.len();
    for (tag, data) in tables {
        out.extend_from_slice(*tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(at as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        at += padded(data.len());
    }
    for (_, data) in tables {
        out.extend_from_slice(data);
        out.resize(padded(out.len()), 0);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::export::pdf::ROBOTO;

    #[test]
    fn roboto_maps_turkish_and_drafting_characters() {
        let f = Font::parse(ROBOTO).unwrap();
        assert!(f.embeddable());
        assert_eq!(f.units_per_em(), 2048);
        for c in "AaŞşĞğİıÇçÖöÜüØ±°µ²³".chars() {
            assert_ne!(f.glyph(c), 0, "{c}");
        }
        assert!(f.advance(f.glyph('W')) > f.advance(f.glyph('i')));
        let cap = f.cap_height() as f64 / f.units_per_em() as f64;
        assert!((0.65..0.75).contains(&cap), "{cap}");
    }

    #[test]
    fn a_subset_keeps_glyph_ids_and_reads_back() {
        let f = Font::parse(ROBOTO).unwrap();
        let used: BTreeSet<u16> = "Ğİ1".chars().map(|c| f.glyph(c)).collect();
        let sub = f.subset(&used);
        assert!(sub.len() < ROBOTO.len() / 4, "{}", sub.len());
        assert_eq!(checksum(&sub), 0xB1B0_AFBA);
        let back = Font::parse_outlines(&sub).unwrap();
        // Each glyph is copied as it is, then padded with zeros to four
        // bytes (the alignment the format recommends); the parts of a
        // composite glyph (Ğ is G and a breve) come along.
        let mut all: Vec<u16> = used.iter().copied().collect();
        for &g in &used {
            all.extend(Font::components(f.outline(g).unwrap()));
        }
        assert!(all.len() > used.len(), "Ğ or İ is composite");
        for g in all {
            let (old, new) = (f.outline(g).unwrap(), back.outline(g).unwrap());
            assert!(!old.is_empty());
            assert_eq!(new.len(), padded(old.len()), "{g}");
            assert_eq!(&new[..old.len()], old);
            assert!(new[old.len()..].iter().all(|&b| b == 0));
        }
        // A glyph not asked for is empty.
        assert_eq!(back.outline(f.glyph('Q')).unwrap().len(), 0);
    }

    impl<'a> Font<'a> {
        /// A subset has no `cmap`: read its outlines through a stand-in one.
        fn parse_outlines(data: &'a [u8]) -> Option<Font<'a>> {
            let count = u16_at(data, 4)? as usize;
            let table = |tag: &[u8; 4]| -> Option<&'a [u8]> {
                (0..count).find_map(|i| {
                    let rec = 12 + 16 * i;
                    (data.get(rec..rec + 4)? == tag).then_some(())?;
                    let at = u32_at(data, rec + 8)? as usize;
                    data.get(at..at + u32_at(data, rec + 12)? as usize)
                })
            };
            let head = table(b"head")?;
            Some(Font {
                data,
                head,
                hhea: table(b"hhea")?,
                hmtx: table(b"hmtx")?,
                maxp: table(b"maxp")?,
                loca: table(b"loca")?,
                glyf: table(b"glyf")?,
                os2: None,
                cmap: 0,
                long_loca: i16_at(head, 50)? == 1,
                glyphs: u16_at(table(b"maxp")?, 4)?,
                metrics: u16_at(table(b"hhea")?, 34)?,
            })
        }
    }
}
