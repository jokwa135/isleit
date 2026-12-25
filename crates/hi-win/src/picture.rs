//! The desktop picture's main color, and smaller copies of pictures.

use std::path::{Path, PathBuf};

use image::{GenericImageView, ImageReader};

fn wallpaper_file() -> Option<PathBuf> {
    // Windows keeps the picture it is showing here, whatever format the original has
    let p = dirs::config_dir()?.join(r"Microsoft\Windows\Themes\TranscodedWallpaper");
    p.is_file().then_some(p)
}

/// Changes whenever the desktop picture does.
pub fn wallpaper_stamp() -> Option<std::time::SystemTime> {
    std::fs::metadata(wallpaper_file()?).ok()?.modified().ok()
}

pub fn wallpaper_color() -> Option<[f32; 3]> {
    let img = ImageReader::open(wallpaper_file()?).ok()?.with_guessed_format().ok()?.decode().ok()?;
    Some(main_color(img.thumbnail(96, 96).to_rgb8().pixels().map(|p| p.0.map(|v| v as f32 / 255.0))))
}

/// The hue that covers the most ground, with vivid pixels counting more than gray ones.
fn main_color(pixels: impl Iterator<Item = [f32; 3]>) -> [f32; 3] {
    const HUES: usize = 24;
    let mut bins = [([0.0f32; 3], 0.0f32); HUES];
    let (mut gray, mut n) = ([0.0f32; 3], 0.0f32);
    for p in pixels {
        let (hi, lo) = (p[0].max(p[1]).max(p[2]), p[0].min(p[1]).min(p[2]));
        let d = hi - lo;
        for (g, v) in gray.iter_mut().zip(p) {
            *g += v;
        }
        n += 1.0;
        // Near black or gray says nothing about hue
        if d < 0.08 || hi < 0.12 {
            continue;
        }
        let h = if hi == p[0] { ((p[1] - p[2]) / d).rem_euclid(6.0) } else if hi == p[1] { (p[2] - p[0]) / d + 2.0 } else { (p[0] - p[1]) / d + 4.0 };
        let w = d / hi * (0.3 + hi);
        let bin = &mut bins[(h / 6.0 * HUES as f32) as usize % HUES];
        for (s, v) in bin.0.iter_mut().zip(p) {
            *s += v * w;
        }
        bin.1 += w;
    }
    let near = |i: usize| bins[i].1 + 0.5 * (bins[(i + 1) % HUES].1 + bins[(i + HUES - 1) % HUES].1);
    let best = (0..HUES).max_by(|&a, &b| near(a).total_cmp(&near(b))).unwrap_or(0);
    if bins[best].1 > n * 0.01 { bins[best].0.map(|v| v / bins[best].1) } else { gray.map(|v| v / n.max(1.0)) }
}

/// Saves a smaller JPEG next to a picture and returns it. The original is never touched.
pub fn shrink(path: &Path) -> Option<PathBuf> {
    const LONGEST: u32 = 1600;
    let img = ImageReader::open(path).ok()?.with_guessed_format().ok()?.decode().ok()?;
    let (w, h) = img.dimensions();
    let small = if w.max(h) > LONGEST { img.resize(LONGEST, LONGEST, image::imageops::FilterType::Lanczos3) } else { img };
    let stem = path.file_stem()?.to_string_lossy().into_owned();
    let out = (1..100)
        .map(|i| path.with_file_name(if i == 1 { format!("{stem} small.jpg") } else { format!("{stem} small {i}.jpg") }))
        .find(|p| !p.exists())?;
    let file = std::fs::OpenOptions::new().write(true).create_new(true).open(&out).ok()?;
    let enc = image::codecs::jpeg::JpegEncoder::new_with_quality(std::io::BufWriter::new(file), 82);
    small.to_rgb8().write_with_encoder(enc).ok()?;
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_main_color_is_the_vivid_one_that_covers_most() {
        let blue = std::iter::repeat_n([0.1, 0.3, 0.8], 300);
        let red = std::iter::repeat_n([0.9, 0.1, 0.1], 60);
        let gray = std::iter::repeat_n([0.5, 0.5, 0.5], 600);
        let c = main_color(blue.chain(red).chain(gray));
        assert!(c[2] > c[0] && c[2] > c[1], "{c:?}");
        let c = main_color(std::iter::repeat_n([0.4, 0.4, 0.4], 50));
        assert!((c[0] - 0.4).abs() < 0.01);
    }

    #[test]
    fn shrinking_keeps_the_original() {
        let dir = std::env::temp_dir().join(format!("isleit-shrink-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let src = dir.join("photo.png");
        image::RgbImage::from_fn(2400, 1200, |x, y| image::Rgb([(x % 255) as u8, (y % 255) as u8, 90])).save(&src).unwrap();
        let before = std::fs::read(&src).unwrap();
        let (a, b) = (shrink(&src).unwrap(), shrink(&src).unwrap());
        assert_ne!(a, b);
        assert_eq!(image::image_dimensions(&a).unwrap(), (1600, 800));
        assert_eq!(std::fs::read(&src).unwrap(), before);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
