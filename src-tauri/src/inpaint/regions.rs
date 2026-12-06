//! Reine Bildverarbeitung für "Logos und Text entfernen" (ohne KI-Abhängigkeit, voll testbar):
//! Maske lesen, markierte Bereiche finden, Ausschnitt mit Kontextrand wählen, auf die
//! Modellgröße (512 × 512) bringen und das Ergebnis mit weicher Kante zurücksetzen.
//!
//! Grundregel: Pixel außerhalb der Maske werden nie geschrieben und bleiben bit-genau erhalten.

use image::imageops::FilterType;
use image::{GrayImage, ImageReader, Luma, RgbImage, RgbaImage};
use std::io::Cursor;

/// Kantenlänge der Modell-Ein- und Ausgabe (LaMa ist fest auf 512 × 512 exportiert).
pub const TILE: u32 = 512;
/// Mindestrand (Pixel) um einen markierten Bereich, damit das Modell genug Umgebung sieht.
const MIN_CONTEXT: u32 = 32;

/// Rechteck mit exklusiven Endkoordinaten (`x1`, `y1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rect {
    pub x0: u32,
    pub y0: u32,
    pub x1: u32,
    pub y1: u32,
}

impl Rect {
    pub fn width(&self) -> u32 {
        self.x1 - self.x0
    }

    pub fn height(&self) -> u32 {
        self.y1 - self.y0
    }

    fn union(&self, o: &Rect) -> Rect {
        Rect {
            x0: self.x0.min(o.x0),
            y0: self.y0.min(o.y0),
            x1: self.x1.max(o.x1),
            y1: self.y1.max(o.y1),
        }
    }

    /// Größter Achsenabstand zwischen zwei Rechtecken (0 bei Überlappung oder Berührung).
    fn gap(&self, o: &Rect) -> u32 {
        let gx = o.x0.saturating_sub(self.x1).max(self.x0.saturating_sub(o.x1));
        let gy = o.y0.saturating_sub(self.y1).max(self.y0.saturating_sub(o.y1));
        gx.max(gy)
    }

    fn contains_rect(&self, o: &Rect) -> bool {
        self.x0 <= o.x0 && self.y0 <= o.y0 && self.x1 >= o.x1 && self.y1 >= o.y1
    }
}

/// Liest die vom Editor gezeichnete Maske (PNG, gleiche Größe wie das Bild).
/// Jedes Pixel mit Deckkraft > 0 zählt als zu entfernen (255), alles andere bleibt (0).
pub fn mask_from_png(bytes: &[u8], width: u32, height: u32) -> Result<GrayImage, String> {
    let img = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| format!("inpaint.err.mask|{e}"))?
        .decode()
        .map_err(|e| format!("inpaint.err.mask|{e}"))?;
    if img.width() != width || img.height() != height {
        return Err(format!(
            "inpaint.err.mask|{}×{} ≠ {width}×{height}",
            img.width(),
            img.height()
        ));
    }
    let has_alpha = img.color().has_alpha();
    let rgba = img.to_rgba8();
    let mut mask = GrayImage::new(width, height);
    for (m, px) in mask.pixels_mut().zip(rgba.pixels()) {
        let [r, g, b, a] = px.0;
        let hole = if has_alpha { a > 0 } else { r > 0 || g > 0 || b > 0 };
        m.0[0] = if hole { 255 } else { 0 };
    }
    Ok(mask)
}

/// Abstand, bis zu dem benachbarte Markierungen (z. B. einzelne Buchstaben) zu einem
/// gemeinsamen Bereich zusammengefasst werden.
pub fn merge_gap_for(width: u32, height: u32) -> u32 {
    (width.max(height) / 40).max(24)
}

/// Breite der weichen Kante (innerhalb der Maske) in Pixeln, skaliert mit der Bildgröße.
pub fn feather_for(width: u32, height: u32) -> f32 {
    (width.max(height) as f32 / 640.0).clamp(2.0, 8.0)
}

/// Findet zusammenhängende markierte Flächen (8er-Nachbarschaft) und fasst nahe beieinander
/// liegende zusammen. Die Ergebnis-Rechtecke überschneiden sich nie.
pub fn find_regions(mask: &GrayImage, merge_gap: u32) -> Vec<Rect> {
    let (w, h) = mask.dimensions();
    let mut visited = vec![false; (w as usize) * (h as usize)];
    let mut rects: Vec<Rect> = Vec::new();
    let mut stack: Vec<(u32, u32)> = Vec::new();
    let raw = mask.as_raw();

    for y in 0..h {
        for x in 0..w {
            let idx = (y * w + x) as usize;
            if raw[idx] == 0 || visited[idx] {
                continue;
            }
            visited[idx] = true;
            stack.push((x, y));
            let mut r = Rect { x0: x, y0: y, x1: x + 1, y1: y + 1 };
            while let Some((cx, cy)) = stack.pop() {
                r.x0 = r.x0.min(cx);
                r.y0 = r.y0.min(cy);
                r.x1 = r.x1.max(cx + 1);
                r.y1 = r.y1.max(cy + 1);
                for dy in -1i64..=1 {
                    for dx in -1i64..=1 {
                        let nx = cx as i64 + dx;
                        let ny = cy as i64 + dy;
                        if nx < 0 || ny < 0 || nx >= w as i64 || ny >= h as i64 {
                            continue;
                        }
                        let nidx = (ny as u32 * w + nx as u32) as usize;
                        if raw[nidx] != 0 && !visited[nidx] {
                            visited[nidx] = true;
                            stack.push((nx as u32, ny as u32));
                        }
                    }
                }
            }
            rects.push(r);
        }
    }

    // Nahe Bereiche zusammenfassen, bis sich nichts mehr ändert
    loop {
        let mut merged = false;
        'outer: for i in 0..rects.len() {
            for j in (i + 1)..rects.len() {
                if rects[i].gap(&rects[j]) <= merge_gap {
                    let u = rects[i].union(&rects[j]);
                    rects[i] = u;
                    rects.swap_remove(j);
                    merged = true;
                    break 'outer;
                }
            }
        }
        if !merged {
            break;
        }
    }

    rects.sort_by_key(|r| (r.y0, r.x0));
    rects
}

/// Wählt den Bildausschnitt für einen Bereich: möglichst quadratisch, mindestens 512 Pixel
/// (dann ohne Skalierung), mit großzügigem Kontextrand und vollständig innerhalb des Bildes.
pub fn crop_window(region: Rect, img_w: u32, img_h: u32) -> Rect {
    let longest = region.width().max(region.height());
    let margin = (longest / 2).max(MIN_CONTEXT);
    let side = (longest + 2 * margin).max(TILE);
    let cw = side.min(img_w);
    let ch = side.min(img_h);

    let place = |start: u32, end: u32, size: u32, limit: u32| -> u32 {
        let center = (start + end) / 2;
        center.saturating_sub(size / 2).min(limit - size)
    };
    let x0 = place(region.x0, region.x1, cw, img_w);
    let y0 = place(region.y0, region.y1, ch, img_h);
    Rect { x0, y0, x1: x0 + cw, y1: y0 + ch }
}

/// Eingabe für das Modell (immer 512 × 512) und die Lage des Bildinhalts darin.
pub struct Tile {
    pub rgb: RgbImage,
    pub mask: GrayImage,
    /// Fläche oben links, die echten Bildinhalt enthält (Rest ist Randauffüllung).
    pub content_w: u32,
    pub content_h: u32,
}

/// Schneidet `crop` aus, verkleinert bei Bedarf (nie vergrößern) und füllt auf 512 × 512 auf.
/// Die Maske wird dabei konservativ übertragen: jedes Zielpixel, das ein markiertes
/// Quellpixel überdeckt, gilt als Loch. Bei Verkleinerung kommt ein kleiner Sicherheitsrand
/// hinzu, damit Farbreste der Schrift nicht als Umgebung in die Füllung wandern.
pub fn prepare_tile(img: &RgbaImage, mask: &GrayImage, crop: Rect) -> Tile {
    let (cw, ch) = (crop.width(), crop.height());
    let scale = (TILE as f64 / cw as f64).min(TILE as f64 / ch as f64).min(1.0);
    let tw = ((cw as f64 * scale).round() as u32).clamp(1, TILE);
    let th = ((ch as f64 * scale).round() as u32).clamp(1, TILE);

    let mut crop_rgb = RgbImage::new(cw, ch);
    for y in 0..ch {
        for x in 0..cw {
            let p = img.get_pixel(crop.x0 + x, crop.y0 + y).0;
            crop_rgb.put_pixel(x, y, image::Rgb([p[0], p[1], p[2]]));
        }
    }
    let content = if tw == cw && th == ch {
        crop_rgb
    } else {
        image::imageops::resize(&crop_rgb, tw, th, FilterType::Lanczos3)
    };

    // Auf 512 × 512 auffüllen (Randpixel wiederholen), Maske dort 0
    let mut rgb = RgbImage::new(TILE, TILE);
    for y in 0..TILE {
        for x in 0..TILE {
            rgb.put_pixel(x, y, *content.get_pixel(x.min(tw - 1), y.min(th - 1)));
        }
    }

    let mut tile_mask = GrayImage::new(TILE, TILE);
    let sx = tw as f64 / cw as f64;
    let sy = th as f64 / ch as f64;
    for y in 0..ch {
        for x in 0..cw {
            if mask.get_pixel(crop.x0 + x, crop.y0 + y).0[0] != 0 {
                let tx = ((x as f64 * sx) as u32).min(tw - 1);
                let ty = ((y as f64 * sy) as u32).min(th - 1);
                tile_mask.put_pixel(tx, ty, Luma([255]));
            }
        }
    }
    if tw != cw || th != ch {
        tile_mask = dilate(&tile_mask, 2, tw, th);
    }

    Tile { rgb, mask: tile_mask, content_w: tw, content_h: th }
}

/// Quadratische Dilatation um `radius` Pixel, begrenzt auf die Inhaltsfläche.
fn dilate(mask: &GrayImage, radius: u32, limit_w: u32, limit_h: u32) -> GrayImage {
    let (w, h) = mask.dimensions();
    let mut out = GrayImage::new(w, h);
    for y in 0..limit_h {
        for x in 0..limit_w {
            if mask.get_pixel(x, y).0[0] == 0 {
                continue;
            }
            let ys = y.saturating_sub(radius);
            let ye = (y + radius).min(limit_h - 1);
            let xs = x.saturating_sub(radius);
            let xe = (x + radius).min(limit_w - 1);
            for yy in ys..=ye {
                for xx in xs..=xe {
                    out.put_pixel(xx, yy, Luma([255]));
                }
            }
        }
    }
    out
}

/// Abstand jedes markierten Pixels zum nächsten unmarkierten Pixel (Chamfer 3-4, in Pixeln)
/// innerhalb von `window`. Unmarkierte Pixel erhalten 0.
fn distance_inside(mask: &GrayImage, window: Rect) -> Vec<f32> {
    let (w, h) = (window.width() as usize, window.height() as usize);
    const FAR: u32 = u32::MAX / 4;
    let mut d = vec![FAR; w * h];
    for y in 0..h {
        for x in 0..w {
            if mask.get_pixel(window.x0 + x as u32, window.y0 + y as u32).0[0] == 0 {
                d[y * w + x] = 0;
            }
        }
    }
    let get = |d: &Vec<u32>, x: isize, y: isize| -> u32 {
        if x < 0 || y < 0 || x >= w as isize || y >= h as isize {
            FAR
        } else {
            d[y as usize * w + x as usize]
        }
    };
    for y in 0..h as isize {
        for x in 0..w as isize {
            let i = y as usize * w + x as usize;
            let mut v = d[i];
            v = v.min(get(&d, x - 1, y) + 3);
            v = v.min(get(&d, x, y - 1) + 3);
            v = v.min(get(&d, x - 1, y - 1) + 4);
            v = v.min(get(&d, x + 1, y - 1) + 4);
            d[i] = v;
        }
    }
    for y in (0..h as isize).rev() {
        for x in (0..w as isize).rev() {
            let i = y as usize * w + x as usize;
            let mut v = d[i];
            v = v.min(get(&d, x + 1, y) + 3);
            v = v.min(get(&d, x, y + 1) + 3);
            v = v.min(get(&d, x + 1, y + 1) + 4);
            v = v.min(get(&d, x - 1, y + 1) + 4);
            d[i] = v;
        }
    }
    d.into_iter().map(|v| v as f32 / 3.0).collect()
}

/// Setzt das Modellergebnis zurück ins Bild: nur markierte Pixel innerhalb von `region`,
/// mit weicher Kante (Gewicht steigt über `feather` Pixel von der Maskengrenze nach innen).
/// Alpha und alle unmarkierten Pixel bleiben unverändert.
pub fn paste_back(
    target: &mut RgbaImage,
    mask: &GrayImage,
    region: Rect,
    crop: Rect,
    tile: &Tile,
    model_out: &RgbImage,
    feather: f32,
) {
    let (cw, ch) = (crop.width(), crop.height());
    let content = image::imageops::crop_imm(model_out, 0, 0, tile.content_w, tile.content_h).to_image();
    let filled = if tile.content_w == cw && tile.content_h == ch {
        content
    } else {
        image::imageops::resize(&content, cw, ch, FilterType::Lanczos3)
    };

    // Fenster für die Abstandsberechnung: Bereich plus Kantenbreite (bis zum Bildrand)
    let pad = feather.ceil() as u32 + 1;
    let (img_w, img_h) = target.dimensions();
    let window = Rect {
        x0: region.x0.saturating_sub(pad),
        y0: region.y0.saturating_sub(pad),
        x1: (region.x1 + pad).min(img_w),
        y1: (region.y1 + pad).min(img_h),
    };
    let dist = distance_inside(mask, window);
    let ww = window.width() as usize;

    for y in region.y0..region.y1 {
        for x in region.x0..region.x1 {
            if mask.get_pixel(x, y).0[0] == 0 {
                continue;
            }
            let dv = dist[(y - window.y0) as usize * ww + (x - window.x0) as usize];
            let weight = (dv / feather).clamp(0.0, 1.0);
            let src = filled.get_pixel(x - crop.x0, y - crop.y0).0;
            let px = target.get_pixel_mut(x, y);
            for c in 0..3 {
                let blended = weight * src[c] as f32 + (1.0 - weight) * px.0[c] as f32;
                px.0[c] = blended.round().clamp(0.0, 255.0) as u8;
            }
        }
    }
}

/// Komplette Bereinigung: Bereiche nacheinander ausschneiden, mit `run_model` füllen und
/// zurücksetzen. `run_model` erhält immer 512 × 512 Pixel (RGB + Maske, 255 = Loch).
/// `progress(i, n)` meldet den Beginn von Bereich `i` (0-basiert) von `n`.
pub fn inpaint_regions<F, P>(
    base: &RgbaImage,
    mask: &GrayImage,
    mut run_model: F,
    mut progress: P,
) -> Result<RgbaImage, String>
where
    F: FnMut(&RgbImage, &GrayImage) -> Result<RgbImage, String>,
    P: FnMut(usize, usize),
{
    let (w, h) = base.dimensions();
    if mask.dimensions() != (w, h) {
        return Err("inpaint.err.mask|size".to_string());
    }
    let regions = find_regions(mask, merge_gap_for(w, h));
    if regions.is_empty() {
        return Err("inpaint.err.emptyMask".to_string());
    }
    let feather = feather_for(w, h);
    let mut out = base.clone();
    // Bereits gefüllte Bereiche dienen späteren Bereichen als sauberer Kontext
    let mut remaining = mask.clone();

    for (i, region) in regions.iter().enumerate() {
        progress(i, regions.len());
        let crop = crop_window(*region, w, h);
        debug_assert!(crop.contains_rect(region));
        let tile = prepare_tile(&out, &remaining, crop);
        let result = run_model(&tile.rgb, &tile.mask)?;
        if result.dimensions() != (TILE, TILE) {
            return Err("inpaint.err.model|output size".to_string());
        }
        paste_back(&mut out, mask, *region, crop, &tile, &result, feather);
        for y in region.y0..region.y1 {
            for x in region.x0..region.x1 {
                remaining.put_pixel(x, y, Luma([0]));
            }
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, Rgba};

    fn paint_rect(mask: &mut GrayImage, r: Rect) {
        for y in r.y0..r.y1 {
            for x in r.x0..r.x1 {
                mask.put_pixel(x, y, Luma([255]));
            }
        }
    }

    fn gradient(w: u32, h: u32) -> RgbaImage {
        RgbaImage::from_fn(w, h, |x, y| {
            Rgba([(x * 255 / w) as u8, (y * 255 / h) as u8, ((x + y) % 251) as u8, 255])
        })
    }

    #[test]
    fn test_find_regions_merges_letters_and_separates_far_areas() {
        let mut mask = GrayImage::new(1920, 1080);
        // Drei "Buchstaben" mit kleinen Lücken -> ein Bereich
        paint_rect(&mut mask, Rect { x0: 100, y0: 100, x1: 130, y1: 150 });
        paint_rect(&mut mask, Rect { x0: 140, y0: 100, x1: 170, y1: 150 });
        paint_rect(&mut mask, Rect { x0: 180, y0: 105, x1: 210, y1: 150 });
        // Logo weit entfernt -> eigener Bereich
        paint_rect(&mut mask, Rect { x0: 1500, y0: 800, x1: 1700, y1: 950 });

        let regions = find_regions(&mask, merge_gap_for(1920, 1080));
        assert_eq!(regions.len(), 2);
        assert_eq!(regions[0], Rect { x0: 100, y0: 100, x1: 210, y1: 150 });
        assert_eq!(regions[1], Rect { x0: 1500, y0: 800, x1: 1700, y1: 950 });
        assert!(find_regions(&GrayImage::new(64, 64), 24).is_empty());
    }

    #[test]
    fn test_crop_window_contains_region_and_stays_inside_image() {
        // Kleiner Bereich mitten im Bild: 512er-Ausschnitt ohne Skalierung
        let r = Rect { x0: 900, y0: 500, x1: 960, y1: 540 };
        let c = crop_window(r, 1920, 1080);
        assert_eq!((c.width(), c.height()), (512, 512));
        assert!(c.contains_rect(&r));

        // Bereich am Bildrand: Ausschnitt wird verschoben, nicht abgeschnitten
        let edge = Rect { x0: 0, y0: 1040, x1: 80, y1: 1080 };
        let c = crop_window(edge, 1920, 1080);
        assert!(c.contains_rect(&edge) && c.x1 <= 1920 && c.y1 <= 1080);

        // Großes Logo in 4K: Ausschnitt mit Kontextrand, quadratisch
        let big = Rect { x0: 2800, y0: 1500, x1: 3600, y1: 1900 };
        let c = crop_window(big, 3840, 2160);
        assert!(c.contains_rect(&big));
        assert_eq!(c.width(), c.height());
        assert!(c.width() >= 1600);

        // Bild kleiner als 512: ganzes Bild
        let tiny = Rect { x0: 10, y0: 10, x1: 20, y1: 20 };
        assert_eq!(crop_window(tiny, 300, 200), Rect { x0: 0, y0: 0, x1: 300, y1: 200 });
    }

    #[test]
    fn test_prepare_tile_scaling_and_conservative_mask() {
        let img = gradient(1600, 1000);
        let mut mask = GrayImage::new(1600, 1000);
        paint_rect(&mut mask, Rect { x0: 700, y0: 450, x1: 702, y1: 452 });

        // 1:1-Ausschnitt: Pixel exakt übernommen
        let crop = Rect { x0: 500, y0: 300, x1: 1012, y1: 812 };
        let t = prepare_tile(&img, &mask, crop);
        assert_eq!((t.content_w, t.content_h), (512, 512));
        assert_eq!(t.rgb.get_pixel(0, 0).0, [img.get_pixel(500, 300).0[0], img.get_pixel(500, 300).0[1], img.get_pixel(500, 300).0[2]]);
        assert_eq!(t.mask.get_pixel(200, 150).0[0], 255);
        assert_eq!(t.mask.pixels().filter(|p| p.0[0] != 0).count(), 4);

        // Verkleinerter, nicht quadratischer Ausschnitt: Inhalt oben links, Rest aufgefüllt
        let crop = Rect { x0: 0, y0: 0, x1: 1600, y1: 1000 };
        let t = prepare_tile(&img, &mask, crop);
        assert_eq!((t.content_w, t.content_h), (512, 320));
        assert_eq!(t.rgb.dimensions(), (TILE, TILE));
        // Winziges Loch geht beim Verkleinern nicht verloren (+ Sicherheitsrand)
        let tx = (700.0 * 512.0 / 1600.0) as u32;
        let ty = (450.0 * 320.0 / 1000.0) as u32;
        assert_eq!(t.mask.get_pixel(tx, ty).0[0], 255);
        assert_eq!(t.mask.get_pixel(tx + 2, ty + 2).0[0], 255);
        // Auffüllbereich ist nie Loch
        assert!((320..512).all(|y| t.mask.get_pixel(tx, y).0[0] == 0));
    }

    #[test]
    fn test_mask_from_png_alpha_and_size_check() {
        let mut rgba = RgbaImage::new(8, 4);
        rgba.put_pixel(2, 1, Rgba([255, 255, 255, 40]));
        rgba.put_pixel(5, 3, Rgba([255, 255, 255, 255]));
        let mut bytes = Vec::new();
        image::DynamicImage::ImageRgba8(rgba)
            .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
            .unwrap();
        let m = mask_from_png(&bytes, 8, 4).unwrap();
        assert_eq!(m.pixels().filter(|p| p.0[0] == 255).count(), 2);
        assert_eq!(m.get_pixel(2, 1).0[0], 255);
        assert!(mask_from_png(&bytes, 9, 4).is_err());
    }

    #[test]
    fn test_inpaint_4k_only_masked_pixels_change_with_soft_edge() {
        let (w, h) = (3840, 2160);
        let base = gradient(w, h);
        let mut mask = GrayImage::new(w, h);
        let logo = Rect { x0: 3300, y0: 1900, x1: 3700, y1: 2100 };
        let text = Rect { x0: 200, y0: 300, x1: 1400, y1: 420 };
        paint_rect(&mut mask, logo);
        paint_rect(&mut mask, text);

        let mut calls = 0;
        let mut progress_log = Vec::new();
        let out = inpaint_regions(
            &base,
            &mask,
            |rgb, m| {
                calls += 1;
                assert_eq!(rgb.dimensions(), (TILE, TILE));
                assert!(m.pixels().any(|p| p.0[0] != 0));
                Ok(RgbImage::from_pixel(TILE, TILE, Rgb([0, 200, 0])))
            },
            |i, n| progress_log.push((i, n)),
        )
        .unwrap();
        assert_eq!(calls, 2);
        assert_eq!(progress_log, vec![(0, 2), (1, 2)]);

        // Unmarkierte Pixel bit-genau unverändert
        for (x, y, px) in out.enumerate_pixels() {
            if mask.get_pixel(x, y).0[0] == 0 {
                assert_eq!(px, base.get_pixel(x, y), "Pixel {x},{y} verändert");
            }
        }
        // Innen voll ersetzt, Rand weich überblendet, Alpha erhalten
        assert_eq!(out.get_pixel(3500, 2000).0, [0, 200, 0, 255]);
        let edge = out.get_pixel(3300, 2000).0;
        let orig = base.get_pixel(3300, 2000).0;
        assert!(edge != [0, 200, 0, 255] && edge != orig);
        assert_eq!(edge[3], 255);
    }

    #[test]
    fn test_inpaint_empty_mask_is_error() {
        let base = gradient(64, 64);
        let mask = GrayImage::new(64, 64);
        let res = inpaint_regions(&base, &mask, |_, _| unreachable!(), |_, _| {});
        assert_eq!(res.unwrap_err(), "inpaint.err.emptyMask");
    }
}
