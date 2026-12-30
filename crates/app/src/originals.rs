//! Meme cards made on this computer: original frog art plus a caption. Needs neither internet nor anyone's permission.
use ab_glyph::{Font, FontRef, PxScale, ScaleFont, point};
use anyhow::{Context, Result, anyhow};
use image::{DynamicImage, GrayImage, Luma, Rgb, RgbImage};
use rand::seq::IndexedRandom;

/// Art, fonts and stickers that ship inside the program.
#[derive(rust_embed::Embed)]
#[folder = "$CARGO_MANIFEST_DIR/../../assets"]
pub struct Assets;

/// Where the caption goes on a 1080 pixel card: left, top, width, height.
const AREA: (f32, f32, f32, f32) = (60.0, 48.0, 960.0, 350.0);

fn width<F: Font>(font: &F, px: f32, s: &str) -> f32 {
    let f = font.as_scaled(PxScale::from(px));
    let mut last = None;
    s.chars()
        .map(|c| {
            let g = f.glyph_id(c);
            let k = last.map_or(0.0, |l| f.kern(l, g));
            last = Some(g);
            k + f.h_advance(g)
        })
        .sum()
}

/// Breaks at spaces. Keeps the caption's own line breaks, they carry the joke.
fn wrap<F: Font>(font: &F, px: f32, s: &str, max: f32) -> Vec<String> {
    let mut out = vec![];
    for line in s.lines() {
        let mut cur = String::new();
        for w in line.split_whitespace() {
            let next = if cur.is_empty() { w.to_string() } else { format!("{cur} {w}") };
            if width(font, px, &next) > max && !cur.is_empty() {
                out.push(std::mem::replace(&mut cur, w.into()));
            } else {
                cur = next;
            }
        }
        out.push(cur);
    }
    out
}

fn stamp<F: Font>(mask: &mut GrayImage, font: &F, px: f32, s: &str, x: f32, base: f32) {
    let f = font.as_scaled(PxScale::from(px));
    let (mut x, mut last) = (x, None);
    for c in s.chars() {
        let id = f.glyph_id(c);
        x += last.map_or(0.0, |l| f.kern(l, id));
        if let Some(o) = font.outline_glyph(id.with_scale_and_position(PxScale::from(px), point(x, base))) {
            let b = o.px_bounds();
            o.draw(|gx, gy, v| {
                let (px, py) = (gx as i32 + b.min.x as i32, gy as i32 + b.min.y as i32);
                if px >= 0 && py >= 0 && (px as u32) < mask.width() && (py as u32) < mask.height() {
                    let p = mask.get_pixel_mut(px as u32, py as u32);
                    p[0] = p[0].max((v * 255.0) as u8);
                }
            });
        }
        x += f.h_advance(id);
        last = Some(id);
    }
}

fn blend(img: &mut RgbImage, mask: &GrayImage, color: Rgb<u8>) {
    for (p, Luma([a])) in img.pixels_mut().zip(mask.pixels()) {
        for i in 0..3 {
            p[i] = ((p[i] as u32 * (255 - *a as u32) + color[i] as u32 * *a as u32) / 255) as u8;
        }
    }
}

/// Draws the caption on a random piece of art and returns a PNG.
pub fn card(caption: &str) -> Result<Vec<u8>> {
    let arts: Vec<_> = Assets::iter().filter(|f| f.starts_with("cards/")).collect();
    let art = arts.choose(&mut rand::rng()).ok_or_else(|| anyhow!("no card art in this build"))?;
    let art = Assets::get(art).context("card art is missing")?;
    let img = crate::media::decode(&art.data)?.resize_exact(1080, 1080, image::imageops::FilterType::Triangle);
    let font = Assets::get("fonts/Anton-Regular.ttf").context("the font is missing")?;
    draw(img.to_rgb8(), &FontRef::try_from_slice(&font.data)?, caption)
}

fn draw<F: Font>(mut img: RgbImage, font: &F, caption: &str) -> Result<Vec<u8>> {
    let caption = caption.to_uppercase();
    let (left, top, w, h) = AREA;
    let mut px = 118.0;
    let lines = loop {
        let l = wrap(font, px, &caption, w);
        if l.len() as f32 * px * 1.12 <= h && l.iter().all(|l| width(font, px, l) <= w) || px < 34.0 {
            break l;
        }
        px -= 4.0;
    };
    let (iw, ih) = img.dimensions();
    let (mut face, mut edge) = (GrayImage::new(iw, ih), GrayImage::new(iw, ih));
    let start = top + (h - lines.len() as f32 * px * 1.12) / 2.0;
    for (i, l) in lines.iter().enumerate() {
        let x = left + (w - width(font, px, l)) / 2.0;
        let base = start + (i as f32 + 0.88) * px * 1.12;
        stamp(&mut face, font, px, l, x, base);
        for k in 0..16 {
            let a = k as f32 / 16.0 * std::f32::consts::TAU;
            stamp(&mut edge, font, px, l, x + a.cos() * px * 0.055, base + a.sin() * px * 0.055);
        }
    }
    blend(&mut img, &edge, Rgb([10, 9, 16]));
    blend(&mut img, &face, Rgb([255, 255, 255]));
    let mut out = vec![];
    DynamicImage::ImageRgb8(img).write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn long_captions_stay_inside_the_card() {
        let f = Assets::get("fonts/Anton-Regular.ttf").unwrap();
        let font = FontRef::try_from_slice(&f.data).unwrap();
        for c in [
            "lag\nofficial sponsor of my losses",
            "me explaining the entire lore of a game nobody here has ever played\nto somebody who only asked what time it is right now",
        ] {
            let png = draw(RgbImage::from_pixel(1080, 1080, Rgb([90, 60, 160])), &font, c).unwrap();
            let img = image::load_from_memory(&png).unwrap().to_rgb8();
            let touched: Vec<_> = img.enumerate_pixels().filter(|(_, _, p)| **p != Rgb([90, 60, 160])).map(|(x, y, _)| (x, y)).collect();
            assert!(touched.len() > 5000);
            assert!(touched.iter().all(|(x, y)| (40..1040).contains(x) && (30..420).contains(y)), "{c}");
        }
    }
}
