//! In a browser: an SVG's size, read off its root element. The browser draws
//! it, so nothing else of it is read; off the web, where Blitz reads an SVG
//! with usvg, so is its size (`media.rs`).

use std::io::Read;

use svgtypes::{Length, LengthUnit, ViewBox};

/// What an SVG is wide and high if it says neither, nor has a `viewBox`:
/// what a browser takes one to be.
const UNSAID: (f64, f64) = (300.0, 150.0);

/// Pixels to the inch, and the size an `em` is of, as usvg has them.
const DPI: f64 = 96.0;
const FONT_SIZE: f64 = 12.0;

/// The size of the SVG in `data`, plain or gzipped, in pixels: usvg's, but
/// that of one that names no size at all, which usvg measures by what is
/// drawn in it. `None` if it is no SVG.
pub fn svg_size(data: &[u8]) -> Option<(f32, f32)> {
    let mut unzipped = Vec::new();
    let data = if data.starts_with(&[0x1f, 0x8b]) {
        flate2::read::GzDecoder::new(data)
            .read_to_end(&mut unzipped)
            .ok()?;
        &unzipped
    } else {
        data
    };
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let text = std::str::from_utf8(data).ok()?;
    let document = roxmltree::Document::parse_with_options(text, options).ok()?;
    let root = document.root_element();
    if root.tag_name().name() != "svg" {
        return None;
    }

    let said = |name| root.attribute(name)?.parse::<Length>().ok();
    let view_box = root
        .attribute("viewBox")
        .and_then(|v| v.parse::<ViewBox>().ok())
        .filter(|v| v.w > 0.0 && v.h > 0.0);
    let font_size = said("font-size").map_or(FONT_SIZE, |l| pixels(l, FONT_SIZE, FONT_SIZE));
    let whole = Length::new(100.0, LengthUnit::Percent);
    let of = view_box.map_or(UNSAID, |v| (v.w, v.h));
    let side = |length, of| pixels(length, of, font_size);
    // One side and a `viewBox` give the other, in its shape.
    let (w, h) = match (said("width"), said("height"), view_box) {
        (Some(w), None, Some(v)) => (side(w, of.0), side(w, of.0) * v.h / v.w),
        (None, Some(h), Some(v)) => (side(h, of.1) * v.w / v.h, side(h, of.1)),
        (w, h, _) => (
            side(w.unwrap_or(whole), of.0),
            side(h.unwrap_or(whole), of.1),
        ),
    };
    let (w, h) = (w as f32, h as f32);
    (w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()).then_some((w, h))
}

/// `length` in pixels, where 100% is `whole`.
fn pixels(length: Length, whole: f64, font_size: f64) -> f64 {
    let n = length.number;
    match length.unit {
        LengthUnit::None | LengthUnit::Px => n,
        LengthUnit::Em => n * font_size,
        LengthUnit::Ex => n * font_size / 2.0,
        LengthUnit::In => n * DPI,
        LengthUnit::Cm => n * DPI / 2.54,
        LengthUnit::Mm => n * DPI / 25.4,
        LengthUnit::Pt => n * DPI / 72.0,
        LengthUnit::Pc => n * DPI / 6.0,
        LengthUnit::Percent => n * whole / 100.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_svgs_size_is_usvgs() {
        for attrs in [
            r#"width="40" height="30""#,
            r#"width="40px" height="3in""#,
            r#"width="2cm" height="15mm" viewBox="0 0 7 9""#,
            r#"width="36pt" height="2pc""#,
            r#"width="2em" height="3ex""#,
            r#"width="2em" height="3ex" font-size="20""#,
            r#"viewBox="0 0 120 80""#,
            r#"viewBox="-5 -5 120.5 80.25" width="50%""#,
            r#"viewBox="0 0 120 80" width="60""#,
            r#"viewBox="0 0 120 80" height="2in""#,
            r#"width="0" height="10""#,
            r#"width="-4" height="10""#,
            r#"viewBox="0 0 0 80" width="10" height="20""#,
        ] {
            let svg = format!(
                r#"<?xml version="1.0"?><svg xmlns="http://www.w3.org/2000/svg" {attrs}><path d="M0 0h5v5z"/></svg>"#
            );
            let theirs = usvg::Tree::from_data(svg.as_bytes(), &Default::default())
                .ok()
                .map(|t| (t.size().width(), t.size().height()));
            match (svg_size(svg.as_bytes()), theirs) {
                (Some(a), Some(b)) => assert!(
                    (a.0 - b.0).abs() < 0.01 && (a.1 - b.1).abs() < 0.01,
                    "{attrs}: {a:?} {b:?}"
                ),
                (ours, theirs) => assert_eq!(ours, theirs, "{attrs}"),
            }
        }
    }

    #[test]
    fn what_is_no_svg_has_no_size() {
        assert_eq!(svg_size(b"no"), None);
        assert_eq!(svg_size(b"<html/>"), None);
        assert_eq!(svg_size(b"\xff\xfe"), None);
        let unsaid = br#"<svg xmlns="http://www.w3.org/2000/svg"/>"#;
        assert_eq!(svg_size(unsaid), Some((300.0, 150.0)));
    }
}
