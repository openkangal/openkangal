// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the eyes of a study see, as one file every browser shows: the
//! pictures in it are PNG.

use super::rooms::Looks;
use image::ImageEncoder as _;
use kangal_optics::lamp::{Colouring, Seen};

/// The part of the pixels darker than white.
const WHITE: f64 = 0.98;
/// Between two pictures, and the height of a line of words.
const APART: usize = 28;

/// The brightness shown as white: a few pixels may be brighter.
fn white(all: &[Colouring]) -> f64 {
    let mut levels: Vec<f64> = all.iter().map(|c| c.xyz[1]).collect();
    levels.sort_unstable_by(f64::total_cmp);
    let at = (WHITE * levels.len() as f64) as usize;
    let own = levels.get(at.min(levels.len().saturating_sub(1)));
    let most = levels.last().copied().unwrap_or(0.0);
    own.copied().filter(|v| *v > 0.0).unwrap_or(most)
}

/// sRGB (IEC 61966-2-1) of a colour, `white` cd/m² as full white.
fn on_screen(c: &Colouring, white: f64) -> [u8; 3] {
    let [x, y, z] = c.xyz.map(|v| if white > 0.0 { v / white } else { 0.0 });
    let mix = [
        3.2406 * x - 1.5372 * y - 0.4986 * z,
        -0.9689 * x + 1.8758 * y + 0.0415 * z,
        0.0557 * x - 0.2040 * y + 1.0570 * z,
    ];
    mix.map(|v| {
        let v = v.clamp(0.0, 1.0);
        let bent = if v <= 0.003_130_8 {
            12.92 * v
        } else {
            1.055 * v.powf(1.0 / 2.4) - 0.055
        };
        (255.0 * bent).round() as u8
    })
}

fn png(all: &[Colouring], [wide, high]: [usize; 2]) -> Option<Vec<u8>> {
    let white = white(all);
    let bytes: Vec<u8> = all.iter().flat_map(|c| on_screen(c, white)).collect();
    let mut out = Vec::new();
    let made = image::codecs::png::PngEncoder::new(&mut out).write_image(
        &bytes,
        wide as u32,
        high as u32,
        image::ExtendedColorType::Rgb8,
    );
    made.ok().map(|()| out)
}

/// RFC 4648.
fn in_letters(bytes: &[u8]) -> String {
    const ALL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for three in bytes.chunks(3) {
        let at = |i: usize| u32::from(three.get(i).copied().unwrap_or(0));
        let all = at(0) << 16 | at(1) << 8 | at(2);
        for k in 0..4 {
            let letter = ALL[(all >> (18 - 6 * k) & 63) as usize] as char;
            out.push(if k > three.len() { '=' } else { letter });
        }
    }
    out
}

fn plain(text: &str) -> String {
    let text = text.replace('&', "&amp;").replace('<', "&lt;");
    text.replace('>', "&gt;")
}

/// The pictures one below the other; `None` without one.
pub(super) fn drawn(all: &[(&Looks, &Seen)]) -> Option<String> {
    let wide = all.iter().map(|(l, _)| l.view.pixels[0]).max()?;
    let (mut top, mut inside) = (0, String::new());
    for (looks, seen) in all {
        let [w, h] = looks.view.pixels;
        let data = in_letters(&png(&seen.picture, [w, h])?);
        let words = format!(
            "{}: white is {:.0} cd/m\u{b2}, {:.0} lx at the eye",
            looks.name,
            white(&seen.picture),
            seen.lux
        );
        inside += &format!(
            "<text x=\"4\" y=\"{}\" font-family=\"sans-serif\" font-size=\"14\">{}</text>\n\
             <image x=\"0\" y=\"{}\" width=\"{w}\" height=\"{h}\" \
             href=\"data:image/png;base64,{data}\"/>\n",
            top + APART - 9,
            plain(&words),
            top + APART,
        );
        top += APART + h;
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{wide}\" height=\"{top}\" \
         viewBox=\"0 0 {wide} {top}\">\n<rect width=\"100%\" height=\"100%\" fill=\"#fff\"/>\n\
         {inside}</svg>\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bytes_become_letters() {
        for (bytes, known) in [
            ("", ""),
            ("f", "Zg=="),
            ("fo", "Zm8="),
            ("foobar", "Zm9vYmFy"),
        ] {
            assert_eq!(in_letters(bytes.as_bytes()), known);
        }
    }

    #[test]
    fn the_brightest_places_are_white() {
        let one = |y: f64| Colouring {
            // The white of the screen.
            xyz: [0.9505 * y, y, 1.089 * y],
        };
        let mut all = vec![one(100.0); 99];
        all.push(one(5000.0));
        assert_eq!(white(&all), 100.0);
        assert_eq!(on_screen(&all[0], 100.0), [255; 3]);
        assert_eq!(on_screen(&one(0.0), 100.0), [0; 3]);
        // Half the light looks like 188 of 255.
        assert_eq!(on_screen(&one(50.0), 100.0), [188; 3]);
        assert!(png(&all, [10, 10]).unwrap().starts_with(b"\x89PNG"));
    }
}
