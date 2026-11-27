//! Bild laden und für Lithophane aufbereiten: Ausrichtung, Zuschnitt,
//! Tonwerte, Kontrast, Gamma, Histogrammausgleich, Schärfen, Weichzeichnen.

use crate::params::{FitMode, ImageAdjust, Rotation};
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageBuffer, Luma};
use std::path::Path;

/// Graustufenbild mit Werten 0 (schwarz) .. 1 (weiß).
pub type GrayF = ImageBuffer<Luma<f32>, Vec<f32>>;

/// Größte Kantenlänge, auf die geladene Bilder reduziert werden.
pub const MAX_SOURCE_EDGE: u32 = 4096;

/// Ein geladenes Bild: Graustufen zur Verarbeitung und eine kleine
/// Farbvorschau für die Oberfläche.
#[derive(Clone)]
pub struct LoadedImage {
    pub gray: GrayF,
    pub thumb_rgba: Vec<u8>,
    pub thumb_size: [usize; 2],
    pub original_size: [u32; 2],
}

pub fn load_image(path: &Path) -> Result<LoadedImage, String> {
    let img = image::open(path).map_err(|e| format!("Bild konnte nicht geladen werden: {e}"))?;
    Ok(prepare_image(img))
}

pub fn load_image_from_memory(bytes: &[u8]) -> Result<LoadedImage, String> {
    let img = image::load_from_memory(bytes)
        .map_err(|e| format!("Bild konnte nicht geladen werden: {e}"))?;
    Ok(prepare_image(img))
}

pub fn prepare_image(img: DynamicImage) -> LoadedImage {
    let original_size = [img.width(), img.height()];
    let img = if img.width().max(img.height()) > MAX_SOURCE_EDGE {
        img.resize(MAX_SOURCE_EDGE, MAX_SOURCE_EDGE, FilterType::Triangle)
    } else {
        img
    };
    // Transparente Bereiche werden auf Weiß gesetzt.
    let la = img.to_luma_alpha32f();
    let (w, h) = la.dimensions();
    let mut gray = GrayF::new(w, h);
    for (dst, src) in gray.pixels_mut().zip(la.pixels()) {
        let v = src.0[0];
        let a = src.0[1];
        dst.0[0] = (v * a + (1.0 - a)).clamp(0.0, 1.0);
    }
    let thumb = img.thumbnail(768, 768).to_rgba8();
    let thumb_size = [thumb.width() as usize, thumb.height() as usize];
    LoadedImage { gray, thumb_rgba: thumb.into_raw(), thumb_size, original_size }
}

/// Dreht und spiegelt das Bild.
pub fn orient(src: &GrayF, rot: Rotation, mirror_h: bool, mirror_v: bool) -> GrayF {
    let mut img = match rot {
        Rotation::R0 => src.clone(),
        Rotation::R90 => imageops::rotate90(src),
        Rotation::R180 => imageops::rotate180(src),
        Rotation::R270 => imageops::rotate270(src),
    };
    if mirror_h {
        imageops::flip_horizontal_in_place(&mut img);
    }
    if mirror_v {
        imageops::flip_vertical_in_place(&mut img);
    }
    img
}

/// Ergebnis des Zuschnitts: Bild in Zielgröße und Maske (true = Bildinhalt).
#[derive(Clone)]
pub struct Framed {
    pub img: GrayF,
    pub mask: Vec<bool>,
}

/// Schneidet das (bereits ausgerichtete) Bild gemäß Einpassmodus, Zoom
/// und Versatz zu und skaliert es auf `tw` x `th` Pixel.
pub fn frame(src: &GrayF, adj: &ImageAdjust, tw: u32, th: u32) -> Framed {
    let (w, h) = (src.width() as f32, src.height() as f32);
    let (twf, thf) = (tw as f32, th as f32);
    let zoom = adj.zoom.max(0.05);
    // Quellpixel pro Zielpixel
    let (sx, sy) = match adj.fit {
        FitMode::Stretch => (w / twf / zoom, h / thf / zoom),
        FitMode::Cover => {
            let s = (w / twf).min(h / thf) / zoom;
            (s, s)
        }
        FitMode::Contain => {
            let s = (w / twf).max(h / thf) / zoom;
            (s, s)
        }
    };
    let span_x = twf * sx;
    let span_y = thf * sy;
    let cx = w * 0.5 + adj.offset_x.clamp(-1.0, 1.0) * (w - span_x) * 0.5;
    let cy = h * 0.5 + adj.offset_y.clamp(-1.0, 1.0) * (h - span_y) * 0.5;
    let x0 = cx - span_x * 0.5;
    let y0 = cy - span_y * 0.5;

    // sichtbarer Bereich in Quellkoordinaten
    let fx0 = x0.max(0.0);
    let fy0 = y0.max(0.0);
    let fx1 = (x0 + span_x).min(w);
    let fy1 = (y0 + span_y).min(h);

    let pad = if adj.pad_light { 1.0 } else { 0.0 };
    let mut out = GrayF::from_pixel(tw, th, Luma([pad]));
    let mut mask = vec![false; (tw * th) as usize];
    if fx1 <= fx0 || fy1 <= fy0 {
        return Framed { img: out, mask };
    }
    // zugehöriger Bereich im Ziel
    let tx0 = ((fx0 - x0) / sx).round().clamp(0.0, twf) as u32;
    let ty0 = ((fy0 - y0) / sy).round().clamp(0.0, thf) as u32;
    let tx1 = ((fx1 - x0) / sx).round().clamp(0.0, twf) as u32;
    let ty1 = ((fy1 - y0) / sy).round().clamp(0.0, thf) as u32;
    if tx1 <= tx0 || ty1 <= ty0 {
        return Framed { img: out, mask };
    }
    let cx0 = fx0.floor() as u32;
    let cy0 = fy0.floor() as u32;
    let cw = ((fx1.ceil() as u32).min(src.width()) - cx0).max(1);
    let ch = ((fy1.ceil() as u32).min(src.height()) - cy0).max(1);
    let view = imageops::crop_imm(src, cx0, cy0, cw, ch);
    let filter = if cw > (tx1 - tx0) * 2 { FilterType::Triangle } else { FilterType::CatmullRom };
    let scaled = imageops::resize(&*view, tx1 - tx0, ty1 - ty0, filter);
    for (x, y, p) in scaled.enumerate_pixels() {
        let (ox, oy) = (tx0 + x, ty0 + y);
        out.put_pixel(ox, oy, Luma([p.0[0].clamp(0.0, 1.0)]));
        mask[(oy * tw + ox) as usize] = true;
    }
    Framed { img: out, mask }
}

/// Tonwert- und Schärfe-Bearbeitung. `px_mm` = Pixelgröße in mm (für Radien).
pub fn adjust(framed: &Framed, adj: &ImageAdjust, px_mm: f32) -> GrayF {
    let (w, h) = framed.img.dimensions();
    let (wu, hu) = (w as usize, h as usize);
    let mut v: Vec<f32> = framed.img.as_raw().clone();
    let mask = &framed.mask;
    let px_mm = px_mm.max(1e-3);

    // 1. Weichzeichnen / Entrauschen
    if adj.blur_mm > 0.0 {
        let sigma = adj.blur_mm / px_mm;
        if sigma > 0.15 {
            v = gaussian_blur(&v, wu, hu, sigma);
        }
    }

    // 2. Automatische Tonwertspreizung
    if adj.auto_levels {
        let (lo, hi) = percentiles(&v, mask, 0.005, 0.995);
        if hi - lo > 1e-3 {
            for x in &mut v {
                *x = (*x - lo) / (hi - lo);
            }
        }
    }

    // 3. Manuelle Tonwertkorrektur, Helligkeit, Kontrast, Gamma
    let bp = adj.black_point.clamp(0.0, 0.99);
    let wp = adj.white_point.clamp(bp + 0.01, 1.0);
    let contrast = 2f32.powf(adj.contrast.clamp(-1.0, 1.0) * 2.0);
    let inv_gamma = 1.0 / adj.gamma.clamp(0.1, 10.0);
    for x in &mut v {
        let mut y = (*x - bp) / (wp - bp);
        y += adj.brightness * 0.5;
        y = (y - 0.5) * contrast + 0.5;
        y = y.clamp(0.0, 1.0).powf(inv_gamma);
        *x = y;
    }

    // 4. Histogrammausgleich
    if adj.equalize > 0.0 {
        let eq = equalize(&v, mask);
        let s = adj.equalize.clamp(0.0, 1.0);
        for (x, e) in v.iter_mut().zip(eq) {
            *x = *x * (1.0 - s) + e * s;
        }
    }

    // 5. Schärfen (Unscharf maskieren)
    if adj.sharpen > 0.0 {
        let sigma = (adj.sharpen_radius_mm / px_mm).max(0.5);
        let blurred = gaussian_blur(&v, wu, hu, sigma);
        for (x, b) in v.iter_mut().zip(blurred) {
            *x = (*x + adj.sharpen * (*x - b)).clamp(0.0, 1.0);
        }
    }

    // 6. Negativ
    if adj.invert {
        for x in &mut v {
            *x = 1.0 - *x;
        }
    }

    // Hintergrund (außerhalb des Bildes) bleibt unverändert
    let pad = framed.img.as_raw();
    for (i, x) in v.iter_mut().enumerate() {
        if !mask[i] {
            *x = pad[i];
        } else {
            *x = x.clamp(0.0, 1.0);
        }
    }
    GrayF::from_raw(w, h, v).expect("Bildgröße")
}

/// Kachelt ein Bild `repeats`-mal nebeneinander.
pub fn tile_horizontal(tile: &GrayF, repeats: u32) -> GrayF {
    let repeats = repeats.max(1);
    if repeats == 1 {
        return tile.clone();
    }
    let (tw, th) = tile.dimensions();
    let mut out = GrayF::new(tw * repeats, th);
    for r in 0..repeats {
        imageops::replace(&mut out, tile, (r * tw) as i64, 0);
    }
    out
}

/// Kompletter Ablauf: ausrichten (bereits erledigt), zuschneiden, bearbeiten.
pub fn process(oriented: &GrayF, adj: &ImageAdjust, tw: u32, th: u32, px_mm: f32) -> GrayF {
    let framed = frame(oriented, adj, tw.max(1), th.max(1));
    adjust(&framed, adj, px_mm)
}

/// Platzhalter, solange kein Bild geladen ist: weiche Wellen und Kreise.
pub fn placeholder(w: u32, h: u32) -> GrayF {
    let mut img = GrayF::new(w, h);
    let (wf, hf) = (w as f32, h as f32);
    for (x, y, p) in img.enumerate_pixels_mut() {
        let u = x as f32 / wf;
        let v = y as f32 / hf;
        let waves = (u * std::f32::consts::TAU * 6.0 + v * 9.0).sin() * 0.5 + 0.5;
        let dx = (u - 0.5) * wf / hf;
        let dy = v - 0.45;
        let r = (dx * dx + dy * dy).sqrt();
        let sun = (1.0 - (r / 0.32)).clamp(0.0, 1.0);
        let rings = ((r * 40.0).sin() * 0.5 + 0.5) * (1.0 - sun);
        p.0[0] = (0.15 + 0.35 * waves * (1.0 - v) + 0.6 * sun.powf(0.6) + 0.15 * rings).clamp(0.0, 1.0);
    }
    img
}

pub fn uniform(w: u32, h: u32, value: f32) -> GrayF {
    GrayF::from_pixel(w, h, Luma([value]))
}

/// Separierbarer Gauß-Filter (Ränder werden fortgesetzt).
pub fn gaussian_blur(v: &[f32], w: usize, h: usize, sigma: f32) -> Vec<f32> {
    let radius = (sigma * 3.0).ceil() as isize;
    let mut kernel: Vec<f32> = (-radius..=radius)
        .map(|i| (-(i * i) as f32 / (2.0 * sigma * sigma)).exp())
        .collect();
    let sum: f32 = kernel.iter().sum();
    for k in &mut kernel {
        *k /= sum;
    }
    let mut tmp = vec![0.0f32; v.len()];
    for y in 0..h {
        let row = &v[y * w..(y + 1) * w];
        for x in 0..w {
            let mut acc = 0.0;
            for (ki, k) in kernel.iter().enumerate() {
                let xi = (x as isize + ki as isize - radius).clamp(0, w as isize - 1) as usize;
                acc += row[xi] * k;
            }
            tmp[y * w + x] = acc;
        }
    }
    let mut out = vec![0.0f32; v.len()];
    for y in 0..h {
        for x in 0..w {
            let mut acc = 0.0;
            for (ki, k) in kernel.iter().enumerate() {
                let yi = (y as isize + ki as isize - radius).clamp(0, h as isize - 1) as usize;
                acc += tmp[yi * w + x] * k;
            }
            out[y * w + x] = acc;
        }
    }
    out
}

fn percentiles(v: &[f32], mask: &[bool], lo: f32, hi: f32) -> (f32, f32) {
    const BINS: usize = 1024;
    let mut hist = [0u32; BINS];
    let mut n = 0u32;
    for (x, &m) in v.iter().zip(mask) {
        if m {
            hist[((x.clamp(0.0, 1.0)) * (BINS - 1) as f32) as usize] += 1;
            n += 1;
        }
    }
    if n == 0 {
        return (0.0, 1.0);
    }
    let find = |q: f32| {
        let target = (q * n as f32) as u32;
        let mut acc = 0;
        for (i, &c) in hist.iter().enumerate() {
            acc += c;
            if acc > target {
                return i as f32 / (BINS - 1) as f32;
            }
        }
        1.0
    };
    (find(lo), find(hi))
}

fn equalize(v: &[f32], mask: &[bool]) -> Vec<f32> {
    const BINS: usize = 1024;
    let mut hist = vec![0u32; BINS];
    let mut n = 0u32;
    let bin = |x: f32| (x.clamp(0.0, 1.0) * (BINS - 1) as f32) as usize;
    for (x, &m) in v.iter().zip(mask) {
        if m {
            hist[bin(*x)] += 1;
            n += 1;
        }
    }
    if n == 0 {
        return v.to_vec();
    }
    let mut cdf = vec![0f32; BINS];
    let mut acc = 0u32;
    for i in 0..BINS {
        acc += hist[i];
        cdf[i] = acc as f32 / n as f32;
    }
    let first = cdf.iter().copied().find(|&c| c > 0.0).unwrap_or(0.0);
    v.iter()
        .map(|&x| ((cdf[bin(x)] - first) / (1.0 - first).max(1e-6)).clamp(0.0, 1.0))
        .collect()
}

/// Bilineares Abtasten (u, v in 0..1, u optional periodisch).
pub fn sample_bilinear(img: &GrayF, u: f32, v: f32, wrap_u: bool) -> f32 {
    let (w, h) = img.dimensions();
    let fx = u * w as f32 - 0.5;
    let fy = (v * h as f32 - 0.5).clamp(0.0, (h - 1) as f32);
    let x0 = fx.floor();
    let tx = fx - x0;
    let y0 = fy.floor();
    let ty = fy - y0;
    let xi = |x: f32| -> u32 {
        let x = x as i64;
        if wrap_u {
            x.rem_euclid(w as i64) as u32
        } else {
            x.clamp(0, w as i64 - 1) as u32
        }
    };
    let (xa, xb) = (xi(x0), xi(x0 + 1.0));
    let ya = y0 as u32;
    let yb = (ya + 1).min(h - 1);
    let p = |x, y| img.get_pixel(x, y).0[0];
    let top = p(xa, ya) * (1.0 - tx) + p(xb, ya) * tx;
    let bot = p(xa, yb) * (1.0 - tx) + p(xb, yb) * tx;
    top * (1.0 - ty) + bot * ty
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient(w: u32, h: u32) -> GrayF {
        GrayF::from_fn(w, h, |x, _| Luma([x as f32 / (w - 1) as f32]))
    }

    #[test]
    fn frame_cover_keeps_size() {
        let src = gradient(400, 100);
        let adj = ImageAdjust::default();
        let f = frame(&src, &adj, 50, 50);
        assert_eq!(f.img.dimensions(), (50, 50));
        assert!(f.mask.iter().all(|&m| m));
        // Mittelausschnitt: Werte zwischen 0.35 und 0.65
        let mid = f.img.get_pixel(25, 25).0[0];
        assert!((mid - 0.5).abs() < 0.05, "{mid}");
    }

    #[test]
    fn frame_contain_pads() {
        let src = gradient(400, 100);
        let adj = ImageAdjust { fit: FitMode::Contain, ..Default::default() };
        let f = frame(&src, &adj, 50, 50);
        assert!(f.mask.iter().any(|&m| !m));
        assert!(f.mask.iter().any(|&m| m));
        assert_eq!(f.img.get_pixel(25, 0).0[0], 1.0);
    }

    #[test]
    fn invert_and_levels() {
        let src = gradient(64, 8);
        let adj = ImageAdjust { invert: true, ..Default::default() };
        let out = process(&src, &adj, 64, 8, 0.25);
        assert!(out.get_pixel(0, 0).0[0] > 0.95);
        assert!(out.get_pixel(63, 0).0[0] < 0.05);
    }

    #[test]
    fn adjustments_stay_in_range() {
        let src = gradient(64, 64);
        let adj = ImageAdjust {
            brightness: 0.4,
            contrast: 0.8,
            gamma: 2.2,
            equalize: 1.0,
            sharpen: 3.0,
            blur_mm: 0.5,
            auto_levels: true,
            ..Default::default()
        };
        let out = process(&src, &adj, 64, 64, 0.25);
        assert!(out.as_raw().iter().all(|v| (0.0..=1.0).contains(v)));
    }

    #[test]
    fn tiling_repeats() {
        let src = gradient(10, 4);
        let t = tile_horizontal(&src, 3);
        assert_eq!(t.dimensions(), (30, 4));
        assert_eq!(t.get_pixel(0, 0), t.get_pixel(10, 0));
    }
}
