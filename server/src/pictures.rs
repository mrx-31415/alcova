//! Covers and photos in the few widths the pages use. They are made the first time someone looks, then kept.
use crate::App;
use crate::folders::Kind;
use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::path::{Path, PathBuf};

pub const WIDTHS: [u32; 3] = [480, 960, 1440];

pub struct Picture { pub path: PathBuf, pub kind: &'static str }

/// The picture at most this wide, as WebP. One that can't be read as a picture, such as a drawing, is sent as it is.
pub fn get(app: &App, hash: &str, width: u32) -> Result<Option<Picture>> {
    let original = crate::stash::picture(&app.folders.path("pictures"), hash);
    let small = app.folders.path("cache/pictures").join(&hash[..2]).join(format!("{hash}-{width}.webp"));
    if small.exists() { return Ok(Some(Picture { path: small, kind: "image/webp" })); }
    if !original.exists() { return Ok(None); }
    // Its disk is off, or it is being moved: a picture too large is better than none.
    let Some(_writing) = app.folders.try_hold(Kind::Small) else { return Ok(Some(as_it_is(original)?)) };
    match make(&original, &small, width) {
        Ok(()) => Ok(Some(Picture { path: small, kind: "image/webp" })),
        Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => Ok(Some(as_it_is(original)?)),
        Err(e) => Err(e),
    }
}
fn as_it_is(original: PathBuf) -> Result<Picture> {
    let start = std::fs::read(&original)?;
    let text = String::from_utf8_lossy(&start[..start.len().min(1000)]).to_lowercase();
    let kind = if text.contains("<svg") { "image/svg+xml" } else if start.get(4..12) == Some(b"ftypavif") { "image/avif" } else { image::guess_format(&start).map_or("application/octet-stream", |f| f.to_mime_type()) };
    Ok(Picture { path: original, kind })
}

/// A picture that is a file of its own, such as a moment's, at most this wide, as WebP. It is made the first time and
/// kept under the file's place, size and time, so a file made again is made small again. One that can't be read is sent as it is.
pub fn sized(app: &App, from: &Path, width: u32) -> Result<Picture> {
    let small = sized_file(app, from, width)?;
    if small.exists() { return Ok(Picture { path: small, kind: "image/webp" }); }
    let Some(_writing) = app.folders.try_hold(Kind::Small) else { return Ok(Picture { path: from.to_path_buf(), kind: "image/jpeg" }) };
    match make(from, &small, width) {
        Ok(()) => Ok(Picture { path: small, kind: "image/webp" }),
        Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => Ok(Picture { path: from.to_path_buf(), kind: "image/jpeg" }),
        Err(e) => Err(e),
    }
}

fn sized_file(app: &App, from: &Path, width: u32) -> Result<PathBuf> {
    use md5::Digest;
    let m = std::fs::metadata(from)?;
    let when = m.modified().ok().and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    let key: String = md5::Md5::digest(format!("{}\0{}\0{when}", app.folders.at_home(from).display(), m.len())).iter().map(|b| format!("{b:02x}")).collect();
    Ok(app.folders.path("cache/sized").join(&key[..2]).join(format!("{key}-{width}.webp")))
}
/// The widths cards ask for most, made ahead so the first look is quick. Phones with sharp screens may ask for more.
pub const CARD: [u32; 2] = [480, 960];
/// Whether a file of its own still lacks the widths cards ask for.
pub fn lacks_card_sizes(app: &App, from: &Path) -> bool { CARD.iter().any(|w| sized_file(app, from, *w).is_ok_and(|p| !p.exists())) }
/// Makes the widths cards ask for, from one reading of the file. One that can't be read as a picture is left as it is.
pub fn make_card_sizes(app: &App, from: &Path) -> Result<bool> {
    let want: Vec<(u32, PathBuf)> = CARD.iter().map(|w| Ok((*w, sized_file(app, from, *w)?))).collect::<Result<_>>()?;
    if want.iter().all(|(_, p)| p.exists()) { return Ok(false); }
    let im = match read(ImageReader::open(from)?) { Ok(im) => im, Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => return Ok(false), Err(e) => return Err(e) };
    let _writing = app.folders.hold(Kind::Small)?;
    for (w, p) in want { if !p.exists() { shrink(im.clone(), &p, w)?; } }
    Ok(true)
}

/// A picture that was given to us, kept under its hash.
pub struct Kept { pub hash: String, width: u32, height: u32, bytes: i64 }
impl Kept {
    /// Only what can be read as a picture is kept.
    pub fn new(app: &App, b: &[u8]) -> Result<Self> {
        use md5::Digest;
        let im = read(ImageReader::new(std::io::Cursor::new(b)))?;
        let hash: String = md5::Md5::digest(b).iter().map(|b| format!("{b:02x}")).collect();
        let _writing = app.folders.hold(Kind::Pictures)?;
        let to = crate::stash::picture(&app.folders.path("pictures"), &hash);
        std::fs::create_dir_all(to.parent().context("no folder")?)?;
        let part = to.with_extension("part");
        std::fs::write(&part, b)?;
        std::fs::rename(part, &to)?;
        Ok(Self { hash, width: im.width(), height: im.height(), bytes: b.len() as i64 })
    }
    pub fn note(&self, c: &rusqlite::Connection) -> Result<()> { c.execute("INSERT OR IGNORE INTO pictures VALUES(?1,?2,?3,?4)", rusqlite::params![self.hash, self.width, self.height, self.bytes])?; Ok(()) }
}
fn read<T: std::io::BufRead + std::io::Seek>(r: ImageReader<T>) -> Result<DynamicImage> {
    let mut r = r.with_guessed_format()?;
    // A small file can claim to be an enormous picture.
    let mut limits = image::Limits::default();
    (limits.max_image_width, limits.max_image_height, limits.max_alloc) = (Some(20_000), Some(20_000), Some(1 << 30));
    r.limits(limits);
    let mut d = r.into_decoder()?;
    let turn = d.orientation()?;
    let mut im = DynamicImage::from_decoder(d)?;
    im.apply_orientation(turn);
    Ok(im)
}
fn make(from: &Path, to: &Path, width: u32) -> Result<()> { shrink(read(ImageReader::open(from)?)?, to, width) }
/// One from elsewhere, only to look at: made small, and not part of the library.
pub fn preview(b: &[u8], to: &Path) -> Result<()> { shrink(read(ImageReader::new(std::io::Cursor::new(b)))?, to, WIDTHS[0]) }
/// A picture a plugin showed of its progress: at most 320 pixels wide, as WebP, never written to disk.
pub fn glimpse(b: &[u8]) -> Result<Vec<u8>> { small(read(ImageReader::new(std::io::Cursor::new(b)))?, 320) }
fn shrink(im: DynamicImage, to: &Path, width: u32) -> Result<()> {
    let out = small(im, width)?;
    let dir = to.parent().context("no folder")?;
    std::fs::create_dir_all(dir)?;
    let part = dir.join(format!("{:x}.part", rand::random::<u64>()));
    std::fs::write(&part, &out)?;
    Ok(std::fs::rename(part, to)?)
}
fn small(mut im: DynamicImage, width: u32) -> Result<Vec<u8>> {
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
    Ok(webp::Encoder::from_image(&im).map_err(|e| anyhow::anyhow!("{e}"))?.encode(82.0).to_vec())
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
