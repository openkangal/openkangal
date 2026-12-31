// SPDX-License-Identifier: AGPL-3.0-or-later
//! A picture on one A4 page, for printing a view of the model.

use std::fmt::Write;

/// A4, points.
const PAPER: [f64; 2] = [595.276, 841.89];
/// 10 mm, points.
const MARGIN: f64 = 28.346;

/// The PDF of a picture of `size` pixels, `rgb` its bytes row by row from the
/// top: as large as the page takes with a margin, the page turned to the
/// shape of the picture. `None` when the bytes do not fit the size.
pub fn write(rgb: &[u8], size: [usize; 2]) -> Option<Vec<u8>> {
    let [w, h] = size;
    if w == 0 || h == 0 || rgb.len() != w * h * 3 {
        return None;
    }
    let (w, h) = (w as f64, h as f64);
    let [short, long] = PAPER;
    let page = if w >= h { [long, short] } else { [short, long] };
    let free = page.map(|p| p - 2.0 * MARGIN);
    let scale = (free[0] / w).min(free[1] / h);
    let (dw, dh) = (w * scale, h * scale);
    let (x, y) = ((page[0] - dw) / 2.0, (page[1] - dh) / 2.0);
    let draw = format!("q {dw:.3} 0 0 {dh:.3} {x:.3} {y:.3} cm /P Do Q");
    let objects = [
        b"<< /Type /Catalog /Pages 2 0 R >>".to_vec(),
        b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>".to_vec(),
        format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {:.3} {:.3}] \
             /Resources << /XObject << /P 5 0 R >> >> /Contents 4 0 R >>",
            page[0], page[1]
        )
        .into_bytes(),
        stream("", draw.as_bytes()),
        stream(
            &format!(
                " /Type /XObject /Subtype /Image /Width {w} /Height {h} \
                 /ColorSpace /DeviceRGB /BitsPerComponent 8"
            ),
            rgb,
        ),
    ];
    let mut out = b"%PDF-1.4\n%\xE2\xE3\xCF\xD3\n".to_vec();
    let mut places = Vec::new();
    for (i, object) in objects.iter().enumerate() {
        places.push(out.len());
        out.extend(format!("{} 0 obj\n", i + 1).into_bytes());
        out.extend_from_slice(object);
        out.extend_from_slice(b"\nendobj\n");
    }
    let table = out.len();
    let count = objects.len() + 1;
    let mut end = format!("xref\n0 {count}\n0000000000 65535 f \n");
    for at in places {
        let _ = write!(end, "{at:010} 00000 n \n");
    }
    let _ = write!(
        end,
        "trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{table}\n%%EOF\n"
    );
    out.extend(end.into_bytes());
    Some(out)
}

fn stream(entries: &str, data: &[u8]) -> Vec<u8> {
    let mut out = format!("<< /Length {}{entries} >>\nstream\n", data.len()).into_bytes();
    out.extend_from_slice(data);
    out.extend_from_slice(b"\nendstream");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_wide_picture_takes_the_page_lying_down() {
        let rgb = vec![200u8; 40 * 20 * 3];
        let pdf = write(&rgb, [40, 20]).unwrap();
        let text = String::from_utf8_lossy(&pdf);
        assert!(text.contains("/MediaBox [0 0 841.890 595.276]"));
        assert!(text.contains("/Width 40 /Height 20"));
        // Every object stands where the table says.
        let at = text.rfind("startxref\n").unwrap() + 10;
        let table: usize = text[at..].lines().next().unwrap().parse().unwrap();
        assert!(pdf[table..].starts_with(b"xref"));
        let rows = String::from_utf8_lossy(&pdf[table..]).into_owned();
        for (i, row) in rows.lines().skip(3).take(5).enumerate() {
            let place: usize = row[..10].parse().unwrap();
            assert!(pdf[place..].starts_with(format!("{} 0 obj", i + 1).as_bytes()));
        }
        assert!(write(&rgb, [40, 21]).is_none());
    }
}
