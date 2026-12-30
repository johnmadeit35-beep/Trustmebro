//! Recognizing the same picture, video or joke after a resize, recompression or light edit.
use image::{DynamicImage, imageops::FilterType};
use std::f32::consts::PI;

/// 64-bit perceptual hash from the low frequencies of a 32x32 greyscale version.
pub fn phash(img: &DynamicImage) -> u64 {
    const N: usize = 32;
    let small = img.resize_exact(N as u32, N as u32, FilterType::Triangle).to_luma32f();
    let px = |x: usize, y: usize| small.get_pixel(x as u32, y as u32)[0];
    let cos: Vec<Vec<f32>> = (0..8).map(|k| (0..N).map(|n| (PI / N as f32 * (n as f32 + 0.5) * k as f32).cos()).collect()).collect();
    let mut f = [0f32; 64];
    for (u, cu) in cos.iter().enumerate() {
        for (v, cv) in cos.iter().enumerate() {
            f[v * 8 + u] = (0..N).map(|y| cv[y] * (0..N).map(|x| px(x, y) * cu[x]).sum::<f32>()).sum();
        }
    }
    let mut sorted = f[1..].to_vec();
    sorted.sort_by(f32::total_cmp);
    let median = sorted[sorted.len() / 2];
    // The first coefficient is plain brightness, so it carries no shape.
    f.iter().enumerate().skip(1).fold(0, |h, (i, v)| if *v > median { h | 1 << i } else { h })
}

/// Hashes are stored as comma-separated hex: one for a picture, one per sampled frame for a video.
pub fn encode(h: &[u64]) -> String {
    h.iter().map(|x| format!("{x:016x}")).collect::<Vec<_>>().join(",")
}
pub fn decode(s: &str) -> Vec<u64> {
    s.split(',').filter_map(|x| u64::from_str_radix(x, 16).ok()).collect()
}

/// Average distance from each frame of the shorter clip to its closest frame in the other. Pictures have one frame.
pub fn distance(a: &[u64], b: &[u64]) -> Option<u32> {
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    let sum: u32 = short.iter().map(|x| long.iter().map(|y| (x ^ y).count_ones()).min()).sum::<Option<u32>>()?;
    (!short.is_empty()).then(|| sum / short.len() as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{Rgb, RgbImage};

    fn picture(seed: u32) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(320, 240, |x, y| {
            let blob = |cx: u32, cy: u32, r: f32| ((x as f32 - cx as f32).hypot(y as f32 - cy as f32) < r) as u8 * 160;
            Rgb([
                blob(80 + seed * 37 % 160, 60 + seed * 53 % 120, 40.0 + (seed % 3) as f32 * 14.0),
                blob(200 - seed * 29 % 120, 170 - seed * 17 % 90, 55.0),
                (x * (seed % 4 + 1) / 4) as u8,
            ])
        }))
    }

    #[test]
    fn survives_resize_and_recompression() {
        for s in 0..6 {
            let a = picture(s);
            let mut jpg = std::io::Cursor::new(vec![]);
            a.resize(200, 150, FilterType::Lanczos3).to_rgb8().write_to(&mut jpg, image::ImageFormat::Jpeg).unwrap();
            let b = image::load_from_memory(jpg.get_ref()).unwrap();
            assert!((phash(&a) ^ phash(&b)).count_ones() <= 4, "same picture {s}");
        }
        let far = (phash(&picture(1)) ^ phash(&picture(5))).count_ones();
        assert!(far > 12, "different pictures were {far} apart");
    }

    #[test]
    fn video_distance() {
        let v = [1u64, 0xff00, 0xffff_0000];
        assert_eq!(distance(&v, &v), Some(0));
        assert_eq!(distance(&v[..2], &v), Some(0), "a trimmed copy still matches");
        assert_eq!(distance(&[], &v), None);
        assert_eq!(decode(&encode(&v)), v);
    }
}
