use base64::Engine;
use image::codecs::jpeg::JpegEncoder;
use image::codecs::png::PngEncoder;
use image::imageops::FilterType;
use image::metadata::Orientation;
use image::{DynamicImage, GenericImageView, ImageDecoder, ImageEncoder, ImageReader, Rgba, RgbaImage};
use std::fs;
use std::io::Cursor;
use std::path::Path;

const SUPPORTED_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "bmp", "tif", "tiff", "webp", "gif"];

pub fn is_supported_image_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|ext| SUPPORTED_EXTENSIONS.iter().any(|s| s.eq_ignore_ascii_case(ext)))
        .unwrap_or(false)
}

pub struct DecodedImage {
    pub image: DynamicImage,
    pub preview_bytes: Vec<u8>,
    pub preview_mime: String,
    pub had_exif_orientation: bool,
}

/// Lädt ein Bild vollständig in den Speicher (sperrt die Datei auf der Festplatte nie!)
/// und berücksichtigt EXIF-Orientierung.
pub fn load_full_resolution(path: &Path) -> Result<DecodedImage, String> {
    let raw_bytes = fs::read(path).map_err(|e| format!("Datei konnte nicht gelesen werden: {e}"))?;
    decode_image_bytes(raw_bytes, path.extension().and_then(|s| s.to_str()))
}

pub fn decode_image_bytes(raw_bytes: Vec<u8>, ext_hint: Option<&str>) -> Result<DecodedImage, String> {
    let reader = ImageReader::new(Cursor::new(&raw_bytes))
        .with_guessed_format()
        .map_err(|e| format!("Bildformat konnte nicht erkannt werden: {e}"))?;

    let mut decoder = reader
        .into_decoder()
        .map_err(|e| format!("Bild-Decoder-Fehler: {e}"))?;

    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let had_exif_orientation = orientation != Orientation::NoTransforms;

    let mut img = DynamicImage::from_decoder(decoder)
        .map_err(|e| format!("Bild konnte nicht dekodiert werden: {e}"))?;

    if had_exif_orientation {
        img.apply_orientation(orientation);
    }

    // Für WebView2-Vorschau: Originalbytes direkt weitergeben wenn browsernativ & ungedreht (0ms Overhead!)
    let browser_mime = match ext_hint.map(|s| s.to_ascii_lowercase()).as_deref() {
        Some("png") => Some("image/png"),
        Some("jpg") | Some("jpeg") => Some("image/jpeg"),
        Some("webp") => Some("image/webp"),
        Some("bmp") => Some("image/bmp"),
        Some("gif") => Some("image/gif"),
        _ => None,
    };

    let (preview_bytes, preview_mime) = if !had_exif_orientation {
        if let Some(mime) = browser_mime {
            (raw_bytes, mime.to_string())
        } else {
            (encode_fast_png(&img)?, "image/png".to_string())
        }
    } else {
        (encode_fast_png(&img)?, "image/png".to_string())
    };

    Ok(DecodedImage {
        image: img,
        preview_bytes,
        preview_mime,
        had_exif_orientation,
    })
}

fn encode_fast_png(img: &DynamicImage) -> Result<Vec<u8>, String> {
    let rgba = img.to_rgba8();
    let mut out = Vec::new();
    let enc = PngEncoder::new(&mut out);
    enc.write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG-Vorschau-Fehler: {e}"))?;
    Ok(out)
}

/// Schnelle PNG-Kodierung für die Vorschau des bereinigten Bildes (verlustfrei).
pub fn encode_preview_png(img: &RgbaImage) -> Result<Vec<u8>, String> {
    use image::codecs::png::{CompressionType, FilterType as PngFilter};
    let mut out = Vec::new();
    let enc = PngEncoder::new_with_quality(&mut out, CompressionType::Fast, PngFilter::Adaptive);
    enc.write_image(img.as_raw(), img.width(), img.height(), image::ExtendedColorType::Rgba8)
        .map_err(|e| format!("PNG-Vorschau-Fehler: {e}"))?;
    Ok(out)
}

/// Legt eine Ebene (z. B. platzierte Logos und Texte) mit normalem Alpha-Blending über das
/// Grundbild. Pixel, an denen die Ebene völlig transparent ist, bleiben bitgenau erhalten.
pub fn composite_over(base: &RgbaImage, overlay: &RgbaImage) -> RgbaImage {
    let mut out = base.clone();
    for (dst, src) in out.pixels_mut().zip(overlay.pixels()) {
        let sa = src.0[3] as u32;
        if sa == 0 {
            continue;
        }
        if sa == 255 {
            *dst = *src;
            continue;
        }
        let da = dst.0[3] as u32;
        // Alles in 1/255-Schritten, gerundet: out_a = sa + da * (1 - sa)
        let inv = 255 - sa;
        let out_a_x255 = sa * 255 + da * inv; // skaliert mit 255
        if out_a_x255 == 0 {
            dst.0 = [0, 0, 0, 0];
            continue;
        }
        for c in 0..3 {
            let num = src.0[c] as u32 * sa * 255 + dst.0[c] as u32 * da * inv;
            dst.0[c] = ((num + out_a_x255 / 2) / out_a_x255).min(255) as u8;
        }
        dst.0[3] = ((out_a_x255 + 127) / 255).min(255) as u8;
    }
    out
}

/// Legt eine schwarze Ebene mit Deckkraft `darkness_opacity` (0.0 = Original, 1.0 = Schwarz)
/// pixelgenau über das Quellbild in voller Originalauflösung.
pub fn darken_image(source: &DynamicImage, darkness_opacity: f64) -> RgbaImage {
    let alpha_overlay = darkness_opacity.clamp(0.0, 1.0);
    let keep = 1.0 - alpha_overlay;
    let mut rgba = source.to_rgba8();

    if alpha_overlay <= 0.0 {
        return rgba;
    }

    for px in rgba.pixels_mut() {
        let [r, g, b, a] = px.0;
        if a == 255 {
            px.0[0] = (r as f64 * keep).round().clamp(0.0, 255.0) as u8;
            px.0[1] = (g as f64 * keep).round().clamp(0.0, 255.0) as u8;
            px.0[2] = (b as f64 * keep).round().clamp(0.0, 255.0) as u8;
        } else {
            let dst_a = a as f64 / 255.0;
            let out_a = alpha_overlay + dst_a * keep;
            if out_a <= 0.0 {
                px.0 = [0, 0, 0, 0];
            } else {
                let factor = (dst_a * keep) / out_a;
                px.0[0] = (r as f64 * factor).round().clamp(0.0, 255.0) as u8;
                px.0[1] = (g as f64 * factor).round().clamp(0.0, 255.0) as u8;
                px.0[2] = (b as f64 * factor).round().clamp(0.0, 255.0) as u8;
                px.0[3] = (out_a * 255.0).round().clamp(0.0, 255.0) as u8;
            }
        }
    }

    rgba
}

/// Passt ein Bild hochwertig (Lanczos3, Seitenverhältnis erhalten auf schwarzem Hintergrund)
/// auf eine feste Zielauflösung an (z. B. 1920x1080 für ATEM).
pub fn fit_to_resolution(source: &DynamicImage, target_w: u32, target_h: u32) -> RgbaImage {
    let (src_w, src_h) = source.dimensions();
    if src_w == target_w && src_h == target_h {
        return source.to_rgba8();
    }

    let scale = (target_w as f64 / src_w as f64).min(target_h as f64 / src_h as f64);
    let draw_w = ((src_w as f64 * scale).round() as u32).clamp(1, target_w);
    let draw_h = ((src_h as f64 * scale).round() as u32).clamp(1, target_h);

    let resized = source.resize_exact(draw_w, draw_h, FilterType::Lanczos3).to_rgba8();
    if draw_w == target_w && draw_h == target_h {
        return resized;
    }

    let mut canvas = RgbaImage::from_pixel(target_w, target_h, Rgba([0, 0, 0, 255]));
    let off_x = (target_w - draw_w) / 2;
    let off_y = (target_h - draw_h) / 2;
    image::imageops::overlay(&mut canvas, &resized, off_x as i64, off_y as i64);
    canvas
}

/// Speichert ein Bild atomar (über temporäre Datei) im gewünschten Format.
pub fn save_image_atomic(img: &DynamicImage, output_path: &Path, jpeg_quality: u8) -> Result<(), String> {
    if let Some(parent) = output_path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("Zielordner-Fehler: {e}"))?;
    }

    let ext = output_path
        .extension()
        .and_then(|e| e.to_str())
        .unwrap_or("png")
        .to_ascii_lowercase();

    let tmp_name = format!(
        "{}.tmp_{}",
        output_path.file_name().and_then(|n| n.to_str()).unwrap_or("out"),
        rand::random::<u32>()
    );
    let tmp_path = output_path.with_file_name(tmp_name);

    let write_result = (|| -> Result<(), String> {
        match ext.as_str() {
            "jpg" | "jpeg" => {
                let rgb = img.to_rgb8();
                let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
                let mut enc = JpegEncoder::new_with_quality(&mut file, jpeg_quality.clamp(70, 100));
                enc.encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8)
                    .map_err(|e| e.to_string())?;
            }
            "bmp" => {
                img.to_rgb8().save_with_format(&tmp_path, image::ImageFormat::Bmp).map_err(|e| e.to_string())?;
            }
            "tif" | "tiff" => {
                img.to_rgba8().save_with_format(&tmp_path, image::ImageFormat::Tiff).map_err(|e| e.to_string())?;
            }
            _ => {
                let rgba = img.to_rgba8();
                let mut file = fs::File::create(&tmp_path).map_err(|e| e.to_string())?;
                let enc = PngEncoder::new(&mut file);
                enc.write_image(rgba.as_raw(), rgba.width(), rgba.height(), image::ExtendedColorType::Rgba8)
                    .map_err(|e| e.to_string())?;
            }
        }
        Ok(())
    })();

    if let Err(err) = write_result {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Speicherfehler: {err}"));
    }

    // Windows: vorhandene Zieldatei sauber ersetzen
    if output_path.exists() {
        let _ = fs::remove_file(output_path);
    }
    if let Err(e) = fs::rename(&tmp_path, output_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!("Datei konnte nicht finalisiert werden: {e}"));
    }

    Ok(())
}

/// Erzeugt ein kompaktes Thumbnail als Data-URL ohne Datei-Lock.
pub fn load_thumbnail_data_url(path: &Path, max_width: u32) -> Option<(String, u32, u32)> {
    let decoded = load_full_resolution(path).ok()?;
    let (orig_w, orig_h) = decoded.image.dimensions();

    let thumb = if orig_w > max_width {
        let new_h = ((orig_h as f64 * (max_width as f64 / orig_w as f64)).round() as u32).max(1);
        decoded.image.resize_exact(max_width, new_h, FilterType::Triangle)
    } else {
        decoded.image
    };

    let rgb = thumb.to_rgb8();
    let mut buf = Vec::new();
    let mut enc = JpegEncoder::new_with_quality(&mut buf, 86);
    enc.encode(rgb.as_raw(), rgb.width(), rgb.height(), image::ExtendedColorType::Rgb8).ok()?;

    let b64 = base64::engine::general_purpose::STANDARD.encode(&buf);
    Some((format!("data:image/jpeg;base64,{b64}"), orig_w, orig_h))
}

pub fn format_aspect_ratio(width: u32, height: u32) -> String {
    if width == 0 || height == 0 {
        return String::new();
    }
    let ratio = width as f64 / height as f64;
    if (ratio - 16.0 / 9.0).abs() < 0.02 { return "16:9".to_string(); }
    if (ratio - 16.0 / 10.0).abs() < 0.02 { return "16:10".to_string(); }
    if (ratio - 4.0 / 3.0).abs() < 0.02 { return "4:3".to_string(); }
    if (ratio - 21.0 / 9.0).abs() < 0.03 { return "21:9".to_string(); }
    if (ratio - 1.0).abs() < 0.01 { return "1:1".to_string(); }

    let g = gcd(width, height);
    let rw = width / g;
    let rh = height / g;
    if rw <= 32 && rh <= 32 {
        format!("{rw}:{rh}")
    } else {
        format!("{ratio:.2}:1")
    }
}

fn gcd(mut a: u32, mut b: u32) -> u32 {
    while b != 0 {
        let t = b;
        b = a % b;
        a = t;
    }
    a
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_composite_over_keeps_transparent_areas_bit_exact() {
        let mut base = RgbaImage::new(4, 1);
        base.put_pixel(0, 0, Rgba([10, 20, 30, 255]));
        base.put_pixel(1, 0, Rgba([200, 100, 50, 255]));
        base.put_pixel(2, 0, Rgba([0, 0, 0, 255]));
        base.put_pixel(3, 0, Rgba([7, 8, 9, 0]));
        let mut ov = RgbaImage::new(4, 1);
        ov.put_pixel(0, 0, Rgba([255, 255, 255, 0]));
        ov.put_pixel(1, 0, Rgba([1, 2, 3, 255]));
        ov.put_pixel(2, 0, Rgba([255, 255, 255, 128]));
        ov.put_pixel(3, 0, Rgba([100, 100, 100, 128]));
        let out = composite_over(&base, &ov);
        assert_eq!(out.get_pixel(0, 0).0, [10, 20, 30, 255]);
        assert_eq!(out.get_pixel(1, 0).0, [1, 2, 3, 255]);
        assert_eq!(out.get_pixel(2, 0).0, [128, 128, 128, 255]);
        assert_eq!(out.get_pixel(3, 0).0, [100, 100, 100, 128]);
    }
}
