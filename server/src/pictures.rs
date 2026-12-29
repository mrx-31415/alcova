//! Covers and photos in the few widths the pages use. They are made the first time someone looks, then kept.
use crate::App;
use crate::folders::Kind;
use anyhow::{Context, Result};
use image::{DynamicImage, ImageDecoder, ImageReader, imageops::FilterType};
use std::{collections::HashSet, path::{Path, PathBuf}};

pub const WIDTHS: [u32; 3] = [480, 960, 1440];
/// For one picture that fills a large window. Making a copy costs fine detail, so a file that is fit for it is sent as it is.
pub const LARGE: u32 = 2560;
const LARGE_BYTES: u64 = 2 << 20;

pub struct Picture { pub path: PathBuf, pub kind: &'static str }

fn small_file(app: &App, hash: &str, width: u32) -> PathBuf { app.folders.path("cache/pictures").join(&hash[..2]).join(format!("{hash}-{width}.webp")) }
/// The one that was made before, if it was. It needs no turn: those that are ready don't wait for those that are being made.
pub fn ready(app: &App, hash: &str, width: u32) -> Option<Picture> {
    if width == LARGE && let Some(p) = original(app, hash).filter(|p| fits(p)).and_then(|p| as_it_is(p).ok()) { return Some(p); }
    Some(small_file(app, hash, width)).filter(|p| p.exists()).map(|path| Picture { path, kind: "image/webp" })
}
/// The picture at most this wide, as WebP. One that can't be read as a picture, such as a drawing, is sent as it is.
pub fn get(app: &App, hash: &str, width: u32) -> Result<Option<Picture>> {
    if let Some(p) = ready(app, hash, width) { return Ok(Some(p)); }
    let small = small_file(app, hash, width);
    let Some(original) = original(app, hash) else { return Ok(None) };
    // Its disk is off, or it is being moved: a picture too large is better than none.
    let Some(_writing) = app.folders.try_hold(Kind::Small) else { return Ok(Some(as_it_is(original)?)) };
    match make(&original, &small, width) {
        Ok(()) => Ok(Some(Picture { path: small, kind: "image/webp" })),
        Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => Ok(Some(as_it_is(original)?)),
        Err(e) => Err(e),
    }
}
fn fits(file: &Path) -> bool {
    std::fs::metadata(file).is_ok_and(|m| m.len() <= LARGE_BYTES) && ImageReader::open(file).and_then(|r| r.with_guessed_format()).is_ok_and(|r| {
        matches!(r.format(), Some(image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::WebP)) && r.into_dimensions().is_ok_and(|(w, h)| w.max(h) <= LARGE)
    })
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
    if let Some(p) = sized_ready(app, from, width)? { return Ok(p); }
    let small = sized_file(app, from, width)?;
    let Some(_writing) = app.folders.try_hold(Kind::Small) else { return Ok(Picture { path: from.to_path_buf(), kind: "image/jpeg" }) };
    match make(from, &small, width) {
        Ok(()) => Ok(Picture { path: small, kind: "image/webp" }),
        Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => Ok(Picture { path: from.to_path_buf(), kind: "image/jpeg" }),
        Err(e) => Err(e),
    }
}

pub fn sized_ready(app: &App, from: &Path, width: u32) -> Result<Option<Picture>> { Ok(Some(sized_file(app, from, width)?).filter(|p| p.exists()).map(|path| Picture { path, kind: "image/webp" })) }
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
pub fn make_card_sizes(app: &App, from: &Path) -> Result<bool> { make_all(app, from, CARD.iter().map(|w| Ok((*w, sized_file(app, from, *w)?))).collect::<Result<_>>()?) }
fn make_all(app: &App, from: &Path, mut want: Vec<(u32, PathBuf)>) -> Result<bool> {
    want.retain(|(_, p)| !p.exists());
    if want.is_empty() { return Ok(false); }
    let im = match read(ImageReader::open(from)?) { Ok(im) => im, Err(e) if e.chain().any(|c| c.is::<image::ImageError>()) => return Ok(false), Err(e) => return Err(e) };
    let _writing = app.folders.hold(Kind::Small)?;
    for (w, p) in want { shrink(im.clone(), &p, w)?; }
    Ok(true)
}
/// The file a cover or photo came as, if it is there.
pub fn original(app: &App, hash: &str) -> Option<PathBuf> { crate::stash_pictures::original(app, hash) }
/// The same for a cover or photo.
pub fn make_cover_sizes(app: &App, hash: &str) -> Result<bool> {
    let Some(from) = original(app, hash) else { return Ok(false) };
    make_all(app, &from, CARD.iter().map(|w| (*w, small_file(app, hash, *w))).collect())
}
/// Covers and photos in use that lack a width cards ask for, scenes first and the newest of them, and how many are in use.
pub fn covers_without(app: &App) -> Result<(Vec<String>, usize)> {
    let all: Vec<String> = app.db.read(|c| {
        let mut l = vec![];
        for (table, column) in [("scenes", "cover"), ("performers", "picture"), ("studios", "picture"), ("tags", "picture")] {
            l.extend(c.prepare_cached(&format!("SELECT {column} FROM {table} WHERE length({column})=32 ORDER BY id DESC"))?.query_map([], |r| r.get::<_, String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?);
        }
        Ok(l)
    })?;
    // Looking through the folders is much quicker than asking for each file, above all on a network disk.
    let mut there = HashSet::new();
    for d in std::fs::read_dir(app.folders.path("cache/pictures")).into_iter().flatten().flatten() {
        for f in std::fs::read_dir(d.path()).into_iter().flatten().flatten() { if let Ok(n) = f.file_name().into_string() { there.insert(n); } }
    }
    let mut seen = HashSet::new();
    let all: Vec<String> = all.into_iter().filter(|h| h.bytes().all(|b| b.is_ascii_hexdigit()) && seen.insert(h.clone())).collect();
    let n = all.len();
    Ok((all.into_iter().filter(|h| CARD.iter().any(|w| !there.contains(&format!("{h}-{w}.webp")))).collect(), n))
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
// A recorded zero means the original was tried and its size couldn't be read.
const UNMEASURED: &str = "FROM pictures p JOIN (SELECT cover AS hash FROM scenes WHERE cover IS NOT NULL
    UNION SELECT picture FROM performers WHERE picture IS NOT NULL) used USING(hash) WHERE p.width IS NULL OR p.height IS NULL";

pub fn unmeasured(a: &App) -> Result<i64> {
    a.db.read(|c| Ok(c.query_row(&format!("SELECT count(*) {UNMEASURED}"), [], |r| r.get(0))?))
}

/// A finite pass over originals, outside the database write lock.
pub fn fill_sizes(a: &App) -> Result<usize> {
    use std::io::Read;
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = ONE.lock().unwrap();
    let todo: Vec<String> = a.db.read(|c| Ok(c.prepare(&format!("SELECT p.hash {UNMEASURED}"))?
        .query_map([], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    let size = |h: &str| -> Result<(u32, u32)> {
        anyhow::ensure!(h.len() == 32 && h.bytes().all(|b| b.is_ascii_hexdigit()), "invalid picture hash");
        let p = original(a, h).context("original picture is missing")?;
        let mut file = std::fs::File::open(p)?;
        let mut start = Vec::new();
        // shortcut: headers beyond 256 KiB stay unknown, revisit if common formats need longer headers.
        for limit in [4096, 32768, 262144] {
            (&mut file).take((limit - start.len()) as u64).read_to_end(&mut start)?;
            let format = image::guess_format(&start)?;
            let reader = ImageReader::with_format(std::io::Cursor::new(&start), format);
            match reader.into_dimensions() {
                Ok(size) => return Ok(size),
                Err(e) if start.len() < limit => return Err(e.into()),
                Err(_) => {}
            }
        }
        anyhow::bail!("picture size is outside the header limit")
    };
    let mut found = 0;
    let result = todo.chunks(256).try_for_each(|part| -> Result<()> {
        let sizes: Vec<_> = part.iter().map(|h| size(h).unwrap_or_default()).collect();
        found += a.db.write(|c| {
            let mut q = c.prepare_cached("UPDATE pictures SET width=?2,height=?3 WHERE hash=?1 AND (width IS NULL OR height IS NULL)")?;
            let mut n = 0;
            for (h, (w, height)) in part.iter().zip(sizes) {
                let changed = q.execute(rusqlite::params![h, w, height])?;
                if w > 0 && height > 0 { n += changed; }
            }
            Ok(n)
        })?;
        Ok(())
    });
    if found > 0 { a.names_changed()?; }
    result?;
    Ok(found)
}

/// Runs on the startup thread or as a step of an import.
pub fn fill_sizes_logged(a: &App, job: Option<i64>) {
    let at = std::time::Instant::now();
    match fill_sizes(a) {
        Ok(n) => {
            if let Some(job) = job { crate::work::step(a, job, "measuring pictures", Some(at.elapsed().as_secs_f64()), Some(&format!("{n} sizes found"))); }
            else if n > 0 { tracing::info!("Found {n} original picture sizes in {:.2}s", at.elapsed().as_secs_f64()); }
        }
        Err(e) => tracing::warn!("measuring pictures: {e:#}"),
    }
}

/// Its size as it is shown, from the start of the file only.
pub fn measure(p: &Path) -> Result<(u32, u32)> {
    use image::metadata::Orientation::*;
    let mut d = ImageReader::open(p)?.with_guessed_format()?.into_decoder()?;
    let (w, h) = d.dimensions();
    Ok(if matches!(d.orientation()?, Rotate90 | Rotate270 | Rotate90FlipH | Rotate270FlipH) { (h, w) } else { (w, h) })
}
/// Reads all of a picture someone else made: its size, and its type if a page can show it.
pub fn look(b: &[u8]) -> Result<(u32, u32, &'static str)> {
    use image::ImageFormat::*;
    let kind = match image::guess_format(b)? { WebP => "image/webp", Jpeg => "image/jpeg", Png => "image/png", _ => anyhow::bail!("it isn't WebP, JPEG or PNG") };
    let im = read(ImageReader::new(std::io::Cursor::new(b)))?;
    Ok((im.width(), im.height(), kind))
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
    Ok(webp::Encoder::from_image(&im).map_err(|e| anyhow::anyhow!("{e}"))?.encode(if width == LARGE { 92.0 } else { 82.0 }).to_vec())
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
