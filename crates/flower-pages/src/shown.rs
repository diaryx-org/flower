//! A picture as the views draw it: no larger than the screen needs, and
//! upright.
//!
//! A piece of a page is an SVG with its pictures inside it, as Typst's SVG
//! writes them: the file's own bytes. A photo from a phone's camera is
//! twelve megapixels or more, some 48 MB once decoded, which the window
//! decodes and keeps on the GPU for as long as its piece is on show, and
//! carries, base64'd twice, in the piece's `data:` URL. A few of them fill
//! the renderer's image atlas. So the views set a picture larger than
//! [`LONGEST`] from a copy scaled down to it, made once on the worker that
//! sets the pages. The copy is drawn the way up the original's EXIF
//! orientation says, as Typst sizes it, and keeps the original's size on
//! the page. A PDF is set from the originals.
//!
//! In a browser it is the browser that decodes, scales and encodes a copy,
//! which it does while other things happen: so the copies are
//! made and waited for before a setting (`prepare`), and there to be
//! [`shown`].

use std::collections::HashMap;
use std::io::Cursor;
use std::sync::{Arc, Mutex, OnceLock, Weak};

use image::ImageFormat;
#[cfg(not(target_arch = "wasm32"))]
use image::{DynamicImage, ImageDecoder};

/// The longest side, in pixels, of a picture as the views draw it: the
/// width of the widest column a desktop's window reflows to, at twice its
/// points, with room for the page view's zoom.
pub const LONGEST: u32 = 2048;

/// The copies made, by the address of the original's bytes. An entry's
/// `Weak` holds its bytes' allocation, so the address is not another's while
/// the entry is kept.
type Scaled = HashMap<usize, (Weak<[u8]>, Arc<[u8]>)>;
static SCALED: OnceLock<Mutex<Scaled>> = OnceLock::new();

fn address(bytes: &Arc<[u8]>) -> usize {
    Arc::as_ptr(bytes).cast::<u8>() as usize
}

/// The copy made of `bytes`, which are their own if they needed none.
fn kept(bytes: &Arc<[u8]>) -> Option<Arc<[u8]>> {
    let scaled = SCALED.get_or_init(Mutex::default).lock().ok()?;
    scaled.get(&address(bytes)).map(|(_, copy)| copy.clone())
}

/// `made` of `bytes`, kept; or the bytes themselves, if nothing was.
fn keep(bytes: &Arc<[u8]>, made: Option<Vec<u8>>) -> Arc<[u8]> {
    let copy: Arc<[u8]> = made.map_or_else(|| Arc::clone(bytes), Arc::from);
    if let Ok(mut s) = SCALED.get_or_init(Mutex::default).lock() {
        s.retain(|_, (original, _)| original.strong_count() > 0);
        s.insert(address(bytes), (Arc::downgrade(bytes), Arc::clone(&copy)));
    }
    copy
}

/// `bytes` as the views draw them: a copy no longer than [`LONGEST`] on
/// either side, or the bytes themselves if they are no larger, or not a
/// JPEG, PNG or WebP. The same bytes, in the same `Arc`, are scaled once.
#[cfg(not(target_arch = "wasm32"))]
pub fn shown(bytes: &Arc<[u8]>) -> Arc<[u8]> {
    kept(bytes).unwrap_or_else(|| keep(bytes, scale(bytes)))
}

/// `bytes` as the views draw them: the copy [`prepare`] made, or the bytes
/// themselves.
#[cfg(target_arch = "wasm32")]
pub fn shown(bytes: &Arc<[u8]>) -> Arc<[u8]> {
    kept(bytes).unwrap_or_else(|| Arc::clone(bytes))
}

/// Make the copy of each picture in `supply` that wants one, before it is
/// asked for ([`shown`]).
#[cfg(target_arch = "wasm32")]
pub(crate) async fn prepare(supply: &crate::typeset::Supply) {
    for found in supply.pictures.values() {
        if let crate::typeset::Found::Bytes(bytes) = found
            && kept(bytes).is_none()
        {
            let made = browser::scale(bytes).await;
            keep(bytes, made);
        }
    }
}

/// A copy of the picture in `bytes` no longer than [`LONGEST`], upright, if
/// it is a JPEG, PNG or WebP longer than that: a PNG as a PNG, and any
/// other as a JPEG unless it is transparent. Its density is the original's
/// scaled with it, so Typst gives it the original's natural size.
#[cfg(not(target_arch = "wasm32"))]
fn scale(bytes: &[u8]) -> Option<Vec<u8>> {
    let format = image::guess_format(bytes).ok()?;
    if !matches!(
        format,
        ImageFormat::Jpeg | ImageFormat::Png | ImageFormat::WebP
    ) {
        return None;
    }
    let mut decoder = image::ImageReader::with_format(Cursor::new(bytes), format)
        .into_decoder()
        .ok()?;
    let (w, h) = decoder.dimensions();
    if w.max(h) <= LONGEST {
        return None;
    }
    let orientation = decoder.orientation().ok();
    let mut picture = DynamicImage::from_decoder(decoder).ok()?;
    if let Some(o) = orientation {
        picture.apply_orientation(o);
    }
    let picture = picture.thumbnail(LONGEST, LONGEST);
    // Typst's own default, for a picture that names no density.
    let dpi = density(bytes).unwrap_or(72.0) * f64::from(picture.width().max(picture.height()))
        / f64::from(w.max(h));
    let mut out = Vec::new();
    if format == ImageFormat::Png || picture.color().has_alpha() {
        let rgba = picture.to_rgba8();
        let mut png = png::Encoder::new(&mut out, rgba.width(), rgba.height());
        png.set_color(png::ColorType::Rgba);
        png.set_depth(png::BitDepth::Eight);
        let ppm = (dpi / 0.0254).round() as u32;
        png.set_pixel_dims(Some(png::PixelDimensions {
            xppu: ppm,
            yppu: ppm,
            unit: png::Unit::Meter,
        }));
        png.write_header().ok()?.write_image_data(&rgba).ok()?;
    } else {
        let mut jpeg = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut out, 88);
        jpeg.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(
            dpi.round().clamp(1.0, f64::from(u16::MAX)) as u16,
        ));
        picture.to_rgb8().write_with_encoder(jpeg).ok()?;
    }
    Some(out)
}

/// The density of the picture in `bytes`, in dots an inch, where Typst
/// finds it: its EXIF, its JPEG's JFIF header, or its PNG's `pHYs`.
fn density(bytes: &[u8]) -> Option<f64> {
    exif_density(bytes)
        .or_else(|| jfif_density(bytes))
        .or_else(|| png_density(bytes))
        .filter(|&d| d > 0.0)
}

fn exif_density(bytes: &[u8]) -> Option<f64> {
    let exif = exif::Reader::new()
        .read_from_container(&mut Cursor::new(bytes))
        .ok()?;
    let axis = |tag| match &exif.get_field(tag, exif::In::PRIMARY)?.value {
        exif::Value::Rational(r) => Some(r.first()?.to_f64()),
        _ => None,
    };
    [axis(exif::Tag::XResolution), axis(exif::Tag::YResolution)]
        .into_iter()
        .flatten()
        .reduce(f64::max)
}

fn jfif_density(bytes: &[u8]) -> Option<f64> {
    if !bytes.starts_with(b"\xFF\xD8\xFF\xE0") || bytes.get(6..12)? != b"JFIF\0\x01" {
        return None;
    }
    let u16_at = |i: usize| Some(u16::from_be_bytes(bytes.get(i..i + 2)?.try_into().ok()?));
    if u16_at(4)? < 16 {
        return None;
    }
    let dpu = f64::from(u16_at(14)?.max(u16_at(16)?));
    match bytes.get(13)? {
        1 => Some(dpu),
        2 => Some(dpu * 2.54),
        _ => None,
    }
}

fn png_density(bytes: &[u8]) -> Option<f64> {
    let decoder = png::Decoder::new(Cursor::new(bytes)).read_info().ok()?;
    let dims = decoder.info().pixel_dims?;
    match dims.unit {
        png::Unit::Meter => Some(f64::from(dims.xppu.max(dims.yppu)) * 0.0254),
        png::Unit::Unspecified => None,
    }
}

/// The JPEG or PNG in `bytes`, as a browser encodes a canvas, given a
/// density of `dpi`: a JPEG's JFIF header, in place of what it has and of any
/// EXIF, which Typst would read first; a PNG's `pHYs`. `None` if it is
/// neither.
#[cfg(any(test, target_arch = "wasm32"))]
fn with_density(bytes: &[u8], dpi: f64) -> Option<Vec<u8>> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    let mut out = Vec::with_capacity(bytes.len() + 32);
    if let Some(mut rest) = bytes.strip_prefix(b"\xFF\xD8") {
        let dpi = (dpi.round().clamp(1.0, f64::from(u16::MAX)) as u16).to_be_bytes();
        out.extend(b"\xFF\xD8\xFF\xE0\0\x10JFIF\0\x01\x01\x01");
        out.extend(dpi);
        out.extend(dpi);
        out.extend([0, 0]);
        // The headers it came with, but its own JFIF (APP0) and EXIF (APP1).
        while let [0xFF, 0xE0 | 0xE1, hi, lo, ..] = *rest {
            rest = rest.get(2 + usize::from(u16::from_be_bytes([hi, lo]))..)?;
        }
        out.extend(rest);
        return Some(out);
    }
    // Its header is the first chunk, always of 13 bytes, and a density goes
    // after it.
    let (header, mut rest) = bytes.strip_prefix(PNG)?.split_at_checked(25)?;
    out.extend(PNG);
    out.extend(header);
    let ppm = ((dpi / 0.0254).round() as u32).to_be_bytes();
    let chunk = [b"pHYs".as_slice(), &ppm, &ppm, &[1]].concat();
    out.extend(9u32.to_be_bytes());
    out.extend(&chunk);
    out.extend(crc32(&chunk).to_be_bytes());
    while let Some((len, kind)) = rest.get(..8).map(|c| c.split_at(4)) {
        let len = u32::from_be_bytes(len.try_into().ok()?) as usize;
        let (chunk, after) = rest.split_at_checked(len.checked_add(12)?)?;
        if kind != b"pHYs" && kind != b"eXIf" {
            out.extend(chunk);
        }
        rest = after;
    }
    rest.is_empty().then_some(out)
}

/// A PNG chunk's checksum.
#[cfg(any(test, target_arch = "wasm32"))]
fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(!0, |crc, &b| {
        (0..8).fold(crc ^ u32::from(b), |c, _| {
            (c >> 1) ^ (0xEDB8_8320 & (c & 1).wrapping_neg())
        })
    })
}

/// Whether a WebP may be transparent: it is lossless, or says so.
#[cfg(any(test, target_arch = "wasm32"))]
fn webp_has_alpha(bytes: &[u8]) -> bool {
    match bytes.get(12..16) {
        Some(b"VP8L") => true,
        Some(b"VP8X") => bytes.get(20).is_some_and(|flags| flags & 0x10 != 0),
        _ => false,
    }
}

#[cfg(target_arch = "wasm32")]
mod browser {
    use super::*;
    use js_sys::{Array, Promise, Uint8Array};
    use wasm_bindgen::prelude::Closure;
    use wasm_bindgen::{JsCast, JsValue};
    use wasm_bindgen_futures::JsFuture;
    use web_sys::{Blob, CanvasRenderingContext2d, HtmlCanvasElement, HtmlImageElement, Url};

    /// What [`shown`](super::shown) says of a copy, made by the browser: it
    /// decodes the picture the way up its EXIF says and draws it smaller.
    pub async fn scale(bytes: &[u8]) -> Option<Vec<u8>> {
        let format = image::guess_format(bytes).ok()?;
        let jpeg = match format {
            ImageFormat::Jpeg => true,
            ImageFormat::Png => false,
            ImageFormat::WebP => !webp_has_alpha(bytes),
            _ => return None,
        };
        let (w, h) = flower_doc_editor::picture_size(bytes)?;
        let scale = f64::from(LONGEST) / f64::from(w.max(h));
        if scale >= 1.0 {
            return None;
        }
        let side = |s: f32| (f64::from(s) * scale).round().max(1.0);
        let (w, h) = (side(w), side(h));

        let parts = Array::of1(&Uint8Array::from(bytes));
        let url = Url::create_object_url_with_blob(&Blob::new_with_u8_array_sequence(&parts).ok()?);
        let url = url.ok()?;
        let picture = HtmlImageElement::new().ok()?;
        picture.set_src(&url);
        let decoded = JsFuture::from(picture.decode()).await;
        let _ = Url::revoke_object_url(&url);
        decoded.ok()?;

        let document = web_sys::window()?.document()?;
        let canvas: HtmlCanvasElement = document.create_element("canvas").ok()?.dyn_into().ok()?;
        canvas.set_width(w as u32);
        canvas.set_height(h as u32);
        let context = canvas.get_context("2d").ok()??;
        let context: CanvasRenderingContext2d = context.dyn_into().ok()?;
        context
            .draw_image_with_html_image_element_and_dw_and_dh(&picture, 0.0, 0.0, w, h)
            .ok()?;
        let mime = if jpeg { "image/jpeg" } else { "image/png" };
        let blob = Promise::new(&mut |resolve, reject| {
            let made = Closure::once_into_js(move |blob: JsValue| {
                let _ = resolve.call1(&JsValue::NULL, &blob);
            });
            if canvas
                .to_blob_with_type_and_encoder_options(made.unchecked_ref(), mime, &0.88.into())
                .is_err()
            {
                let _ = reject.call0(&JsValue::NULL);
            }
        });
        let blob: Blob = JsFuture::from(blob).await.ok()?.dyn_into().ok()?;
        let made = JsFuture::from(blob.array_buffer()).await.ok()?;
        // Typst's own default, for a picture that names no density.
        let dpi = density(bytes).unwrap_or(72.0) * scale;
        with_density(&Uint8Array::new(&made).to_vec(), dpi)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A JPEG of `w` by `h`, red on its left half and blue on its right,
    /// with an EXIF orientation of `orientation`, as a phone's camera writes
    /// one held upright: its sensor's pixels, and the way up.
    pub(crate) fn jpeg_turned(w: u32, h: u32, orientation: u16) -> Vec<u8> {
        let img = image::RgbImage::from_fn(w, h, |x, _| {
            if x < w / 2 {
                image::Rgb([255, 0, 0])
            } else {
                image::Rgb([0, 0, 255])
            }
        });
        let mut jpeg = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut Cursor::new(&mut jpeg), ImageFormat::Jpeg)
            .unwrap();
        // APP1: "Exif", a little-endian TIFF header, and one IFD of one
        // entry, the orientation (0x0112), a SHORT.
        let mut tiff = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        tiff.extend_from_slice(&orientation.to_le_bytes());
        tiff.extend_from_slice(&[0, 0, 0, 0, 0, 0]);
        let mut app1 = b"Exif\0\0".to_vec();
        app1.extend_from_slice(&tiff);
        let len = (app1.len() + 2) as u16;
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        out.extend_from_slice(&len.to_be_bytes());
        out.extend_from_slice(&app1);
        out.extend_from_slice(&jpeg[2..]);
        out
    }

    #[test]
    fn a_large_photo_is_scaled_down_and_turned_upright() {
        // A phone held upright: a sensor's 4032 by 3024, turned a quarter.
        let original: Arc<[u8]> = jpeg_turned(4032, 3024, 6).into();
        let copy = shown(&original);
        let picture = image::load_from_memory(&copy).unwrap().into_rgb8();
        assert_eq!(picture.dimensions(), (1536, 2048));
        let (top, bottom) = (picture.get_pixel(768, 100), picture.get_pixel(768, 1948));
        assert!(
            top[0] > 200 && top[2] < 60,
            "the top is the red half: {top:?}"
        );
        assert!(
            bottom[2] > 200 && bottom[0] < 60,
            "the bottom is the blue half: {bottom:?}"
        );
        // No orientation left for anything to turn it by again.
        let mut decoder = image::ImageReader::new(Cursor::new(&*copy))
            .with_guessed_format()
            .unwrap()
            .into_decoder()
            .unwrap();
        assert_eq!(
            decoder.orientation().unwrap(),
            image::metadata::Orientation::NoTransforms
        );
    }

    #[test]
    fn a_copy_keeps_the_originals_size_on_the_page() {
        // No density named: Typst's 72 dpi, so 4032 pixels are 56 inches;
        // the copy's 2048 at 36.6 dpi are the same.
        let original: Arc<[u8]> = jpeg_turned(4032, 3024, 1).into();
        let dpi = density(&shown(&original)).unwrap();
        assert!((dpi - 72.0 * 2048.0 / 4032.0).abs() < 0.5, "{dpi}");
    }

    #[test]
    fn a_browsers_copy_is_given_a_density() {
        // A JPEG with EXIF ahead of its JFIF header, and one with neither.
        let turned = jpeg_turned(40, 30, 6);
        let plain = [&turned[..2], &with_density(&turned, 50.0).unwrap()[20..]].concat();
        for jpeg in [&turned, &plain] {
            let copy = with_density(jpeg, 36.6).unwrap();
            assert_eq!(density(&copy), Some(37.0));
            assert!(!copy.windows(4).any(|w| w == b"Exif"));
            let picture = image::load_from_memory(&copy).unwrap();
            assert_eq!((picture.width(), picture.height()), (40, 30));
        }

        let mut png = Vec::new();
        image::RgbaImage::from_pixel(30, 10, image::Rgba([1, 2, 3, 4]))
            .write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        // Twice, so the second replaces the first's.
        let copy = with_density(&with_density(&png, 300.0).unwrap(), 36.6).unwrap();
        assert!((density(&copy).unwrap() - 36.6).abs() < 0.05);
        assert_eq!(copy.windows(4).filter(|w| w == b"pHYs").count(), 1);
        let picture = image::load_from_memory(&copy).unwrap().into_rgba8();
        assert_eq!(picture.get_pixel(29, 9), &image::Rgba([1, 2, 3, 4]));

        assert_eq!(with_density(b"GIF89a", 72.0), None);
        assert_eq!(with_density(&png[..40], 72.0), None);
    }

    #[test]
    fn a_webp_that_may_be_transparent_is_told() {
        let webp = |chunk: &[u8]| [b"RIFF\0\0\0\0WEBP", chunk].concat();
        assert!(webp_has_alpha(&webp(b"VP8L\0\0\0\0")));
        assert!(webp_has_alpha(&webp(b"VP8X\x0A\0\0\0\x10")));
        assert!(!webp_has_alpha(&webp(b"VP8X\x0A\0\0\0\x08")));
        assert!(!webp_has_alpha(&webp(b"VP8 \0\0\0\0")));
    }

    #[test]
    fn a_picture_the_screen_can_draw_is_its_own() {
        let original: Arc<[u8]> = jpeg_turned(800, 600, 6).into();
        assert!(Arc::ptr_eq(&shown(&original), &original));
    }

    #[test]
    fn the_same_bytes_are_scaled_once() {
        let original: Arc<[u8]> = jpeg_turned(3000, 1000, 1).into();
        let first = shown(&original);
        assert!(!Arc::ptr_eq(&first, &original));
        assert!(Arc::ptr_eq(&shown(&original), &first));
    }

    #[test]
    fn a_large_transparent_png_stays_a_png() {
        let img = image::RgbaImage::from_pixel(3000, 100, image::Rgba([0, 0, 0, 0]));
        let mut png = Vec::new();
        img.write_to(&mut Cursor::new(&mut png), ImageFormat::Png)
            .unwrap();
        let copy = shown(&Arc::from(png));
        assert_eq!(image::guess_format(&copy).unwrap(), ImageFormat::Png);
        let picture = image::load_from_memory(&copy).unwrap();
        assert_eq!((picture.width(), picture.height()), (2048, 68));
        assert!(picture.color().has_alpha());
    }
}
