//! Covers and photos in the few widths the pages use. They are made the first time someone looks, then kept.
use crate::App;
use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::path::{Path, PathBuf};

pub const WIDTHS: [u32; 3] = [480, 960, 1440];

pub struct Picture { pub path: PathBuf, pub kind: &'static str }

/// The picture at most this wide, as WebP. One that can't be read as a picture, such as a drawing, is sent as it is.
pub fn get(app: &App, hash: &str, width: u32) -> Result<Option<Picture>> {
    let original = crate::stash::picture(&app.data.join("pictures"), hash);
    let small = app.data.join("cache/pictures").join(&hash[..2]).join(format!("{hash}-{width}.webp"));
    if small.exists() { return Ok(Some(Picture { path: small, kind: "image/webp" })); }
    if !original.exists() { return Ok(None); }
    match make(&original, &small, width) {
        Ok(()) => Ok(Some(Picture { path: small, kind: "image/webp" })),
        Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => {
            let start = std::fs::read(&original)?;
            let text = String::from_utf8_lossy(&start[..start.len().min(1000)]).to_lowercase();
            Ok(Some(Picture { path: original, kind: if text.contains("<svg") { "image/svg+xml" } else if start.get(4..12) == Some(b"ftypavif") { "image/avif" } else { "application/octet-stream" } }))
        }
        Err(e) => Err(e),
    }
}

fn make(from: &Path, to: &Path, width: u32) -> Result<()> {
    let mut r = ImageReader::open(from)?.with_guessed_format()?;
    // A small file can claim to be an enormous picture.
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(20_000), Some(20_000), Some(1 << 30));
    r.limits(limits);
    let mut d = r.into_decoder()?;
    let turn = d.orientation()?;
    let mut im = DynamicImage::from_decoder(d)?;
    im.apply_orientation(turn);
    // Never made larger than it is.
    let k = (width as f64 / im.width() as f64).min(width as f64 * 2.0 / im.height() as f64).min(1.0);
    if k < 1.0 {
        let (w, h) = (((im.width() as f64 * k).round() as u32).max(1), ((im.height() as f64 * k).round() as u32).max(1));
        // Halving first is much faster for large ones and looks the same.
        if im.width() > w * 4 { im = im.thumbnail_exact(w * 2, h * 2); }
        im = im.resize_exact(w, h, FilterType::Lanczos3);
    }
    let see_through = im.color().has_alpha();
    let im = if see_through { DynamicImage::ImageRgba8(im.into_rgba8()) } else { DynamicImage::ImageRgb8(im.into_rgb8()) };
    let out = webp::Encoder::from_image(&im).map_err(|e| anyhow::anyhow!("{e}"))?.encode(82.0);
    let dir = to.parent().context("no folder")?;
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{:x}.part", rand::random::<u64>()));
    std::fs::write(&part, &*out)?;
    Ok(std::fs::rename(part, to)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smaller_but_never_larger() {
        let t = tempfile::tempdir().unwrap();
        let (a, b) = (t.path().join("a"), t.path().join("x/b.webp"));
        for (w, h, want) in [(2000u32, 1000u32, (480, 240)), (300, 200, (300, 200)), (500, 5000, (96, 960))] {
            DynamicImage::new_rgb8(w, h).save_with_format(&a, image::ImageFormat::Png).unwrap();
            make(&a, &b, 480).unwrap();
            assert_eq!(image::image_dimensions(&b).unwrap(), want);
        }
        std::fs::write(&a, "<svg xmlns='http://www.w3.org/2000/svg'/>").unwrap();
        assert!(make(&a, &b, 480).unwrap_err().chain().any(|c| c.is::<image::ImageError>()));
    }
}
