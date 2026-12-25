//! Captions: files beside a video with the same name, such as `film.srt` or `film.en.vtt`. They are looked for when someone
//! plays it, so there is nothing to scan, and a file put there later is simply there.
use crate::App;
use crate::api::{S, blocking, found};
use crate::auth::Who;
use crate::problem::{Json, Path, R};
use crate::scenes;
use anyhow::Result;
use axum::extract::State;
use axum::http::header;
use axum::response::IntoResponse;
use rusqlite::OptionalExtension;
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path as File, PathBuf};
use std::sync::Arc;
use std::sync::LazyLock;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(list)).routes(routes!(one)) }

const KINDS: [&str; 2] = ["srt", "vtt"];
/// Far more than any film has.
const LARGEST: u64 = 8 << 20;

#[derive(Serialize, ToSchema, Debug, PartialEq)]
pub struct Captions {
    #[schema(example = "film.en.srt")] pub file: String,
    /// As in the file's name, if it says so
    #[schema(example = "en")] pub language: Option<String>,
    /// What else the name says, such as `forced`
    pub note: Option<String>,
}
fn is_language(s: &str) -> bool {
    let mut p = s.split(['-', '_']);
    p.next().is_some_and(|l| (2..=3).contains(&l.len()) && l.bytes().all(|b| b.is_ascii_alphabetic())) && p.all(|x| (2..=4).contains(&x.len()) && x.bytes().all(|b| b.is_ascii_alphanumeric()))
}
/// Which of the names in its folder are captions of this video. `film.part.srt` is of `film.part.mp4` if that is there, not of `film.mp4`.
fn of(video: &str, names: &[String]) -> Vec<Captions> {
    let split = |n: &str| n.rsplit_once('.').map(|(s, e)| (s.to_lowercase(), e.to_lowercase()));
    let Some((stem, _)) = split(video) else { return vec![] };
    let others: Vec<String> = names.iter().filter_map(|n| split(n)).filter(|(s, e)| crate::media::VIDEO.contains(&e.as_str()) && s.len() > stem.len() && s.starts_with(&format!("{stem}."))).map(|x| x.0).collect();
    let mut out: Vec<Captions> = names.iter().filter_map(|n| {
        let (s, e) = split(n)?;
        if !KINDS.contains(&e.as_str()) { return None; }
        let rest = s.strip_prefix(&stem)?;
        if !rest.is_empty() && !rest.starts_with('.') || others.iter().any(|o| s == *o || s.starts_with(&format!("{o}."))) { return None; }
        let mut said: Vec<&str> = rest.split('.').filter(|p| !p.is_empty()).collect();
        let language = said.iter().position(|p| is_language(p)).map(|i| said.remove(i).replace('_', "-"));
        Some(Captions { file: n.clone(), language, note: (!said.is_empty()).then(|| said.join(" ")) })
    }).collect();
    out.sort_by(|a, b| (&a.language, &a.note, &a.file).cmp(&(&b.language, &b.note, &b.file)));
    out
}
/// The names, without their ending and in lower case, of the videos in a folder that have captions: as `of` says, for all of them at once.
pub fn captioned<'a>(names: impl Iterator<Item = &'a str>) -> HashSet<String> {
    let (mut videos, mut captions) = (HashSet::new(), vec![]);
    for (s, e) in names.filter_map(|n| n.rsplit_once('.')) {
        if crate::media::VIDEO.iter().any(|v| e.eq_ignore_ascii_case(v)) { videos.insert(s.to_lowercase()); } else if KINDS.iter().any(|k| e.eq_ignore_ascii_case(k)) { captions.push(s.to_lowercase()); }
    }
    // The video with the longest name it can belong to.
    captions.iter().filter_map(|c| { let mut s = &c[..]; loop { if videos.contains(s) { return Some(s.to_string()); } s = s.rsplit_once('.')?.0; } }).collect()
}
/// Bytes as text: what they say they are, else UTF-8, else the old Western one that such files often have.
fn text(b: &[u8]) -> String {
    let wide = |b: &[u8], f: fn([u8; 2]) -> u16| String::from_utf16_lossy(&b.chunks_exact(2).map(|x| f([x[0], x[1]])).collect::<Vec<_>>());
    match b {
        [0xFF, 0xFE, r @ ..] => wide(r, u16::from_le_bytes),
        [0xFE, 0xFF, r @ ..] => wide(r, u16::from_be_bytes),
        [0xEF, 0xBB, 0xBF, r @ ..] => String::from_utf8_lossy(r).into_owned(),
        _ => match std::str::from_utf8(b) {
            Ok(s) => s.into(),
            Err(_) => { let high: Vec<char> = "€\u{81}‚ƒ„…†‡ˆ‰Š‹Œ\u{8d}Ž\u{8f}\u{90}‘’“”•–—˜™š›œ\u{9d}žŸ".chars().collect(); b.iter().map(|&x| if (0x80..0xA0).contains(&x) { high[x as usize - 0x80] } else { x as char }).collect() }
        },
    }
}
/// The form browsers read. They know only a few marks, so the rest go.
fn vtt(t: &str) -> String {
    use regex::Regex;
    static TIMES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\s*(?:(\d+):)?(\d{1,2}):(\d{1,2})[,.](\d{1,3})\s*-->\s*(?:(\d+):)?(\d{1,2}):(\d{1,2})[,.](\d{1,3})").unwrap());
    static MARKS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\{\\[^}]*\}|</?(?:font|span|c|s)\b[^>]*>").unwrap());
    let t = t.replace("\r\n", "\n").replace('\r', "\n");
    if t.trim_start().starts_with("WEBVTT") { return t.trim_start().into(); }
    let mut out = String::from("WEBVTT\n\n");
    for l in t.lines() {
        if let Some(m) = TIMES.captures(l) {
            let at = |i: usize| { let n = |k: usize| m.get(i + k).map_or("0", |x| x.as_str()); format!("{:0>2}:{:0>2}:{:0>2}.{:0<3}", n(0), n(1), n(2), n(3)) };
            out += &format!("{} --> {}\n", at(1), at(5));
        } else { out += MARKS.replace_all(l, "").trim_end(); out.push('\n'); }
    }
    out
}

fn beside(a: &App, who: &Who, id: i64) -> Result<Option<(PathBuf, Vec<Captions>)>> {
    if !a.index.can_see(&who.viewer, id) { return Ok(None); }
    let path: Option<String> = a.db.read(|c| Ok(c.prepare_cached(&format!("SELECT {} {}", scenes::PATH, scenes::FILE))?.query_row([id], |r| r.get(0)).optional()?))?;
    let Some(path) = path else { return Ok(Some((PathBuf::new(), vec![]))) };
    let (Some(folder), Some(name)) = (File::new(&path).parent(), File::new(&path).file_name().and_then(|n| n.to_str())) else { return Ok(Some((PathBuf::new(), vec![]))) };
    let names: Vec<String> = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|e| e.file_name().into_string().ok()).collect();
    Ok(Some((folder.into(), of(name, &names))))
}
/// The captions beside a scene's file. Its folder is read, so ask when it is played
#[utoipa::path(get, path = "/scenes/{id}/captions", tag = "Playing", params(("id" = i64, Path)), responses((status = 200, body = Vec<Captions>)))]
async fn list(State(a): S, who: Who, Path(id): Path<i64>) -> R<Json<Vec<Captions>>> { blocking(move || Ok(Json(found(beside(&a, &who, id)?)?.1))).await }
/// One of them, always as WebVTT
#[utoipa::path(get, path = "/scenes/{id}/captions/{file}", tag = "Playing", params(("id" = i64, Path), ("file" = String, Path, description = "`file` from the list")), responses((status = 200, description = "The captions", content_type = "text/vtt")))]
async fn one(State(a): S, who: Who, Path((id, file)): Path<(i64, String)>) -> R<impl IntoResponse> {
    blocking(move || {
        let (folder, all) = found(beside(&a, &who, id)?)?;
        // Only a name from the list is ever opened.
        let c = found(all.into_iter().find(|c| c.file == file))?;
        let path = folder.join(&c.file);
        found(std::fs::metadata(&path).ok().filter(|m| m.is_file() && m.len() <= LARGEST))?;
        Ok(([(header::CONTENT_TYPE, "text/vtt; charset=utf-8"), (header::CACHE_CONTROL, "private, no-cache"), (header::X_CONTENT_TYPE_OPTIONS, "nosniff")], vtt(&text(&std::fs::read(&path).map_err(anyhow::Error::from)?))))
    }).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn which_files_belong_to_a_video() {
        let names: Vec<String> = ["Film.mp4", "film.srt", "Film.en.srt", "Film.pt_BR.forced.vtt", "Film.commentary.srt", "Film.part.mkv", "Film.part.srt", "Film.part.de.srt", "Films.srt", "Film 2.srt", "Film.en.txt", "other.srt"].map(String::from).into();
        let got = |v: &str| of(v, &names).into_iter().map(|c| (c.file, c.language.unwrap_or_default(), c.note.unwrap_or_default())).collect::<Vec<_>>();
        let x = |a: &str, b: &str, c: &str| (a.to_string(), b.to_string(), c.to_string());
        assert_eq!(got("Film.mp4"), [x("film.srt", "", ""), x("Film.commentary.srt", "", "commentary"), x("Film.en.srt", "en", ""), x("Film.pt_BR.forced.vtt", "pt-br", "forced")]);
        assert_eq!(got("Film.part.mkv"), [x("Film.part.srt", "", ""), x("Film.part.de.srt", "de", "")]);
        assert_eq!(of("none", &names), []);
        // All of a folder at once says the same.
        let mut more = names.clone(); more.extend(["Quiet.mp4", "FILMS.MOV", "a.b.c.mp4", "a.b.c.d.e.srt", "a.b.mp4"].map(String::from));
        let some = captioned(more.iter().map(String::as_str));
        for v in ["Film.mp4", "Film.part.mkv", "Quiet.mp4", "FILMS.MOV", "a.b.c.mp4", "a.b.mp4"] { assert_eq!(some.contains(&v.rsplit_once('.').unwrap().0.to_lowercase()), !of(v, &more).is_empty(), "{v}"); }
    }
    #[test]
    fn any_file_becomes_what_browsers_read() {
        let s = "1\r\n0:00:01,5 --> 00:00:03,000 X1:5\r\n{\\an8}<font color=\"red\">Hello</font> <i>there</i>\r\n\r\n2\r\n01:02,250 --> 01:04.000\r\nB\r\n";
        assert_eq!(vtt(s), "WEBVTT\n\n1\n00:00:01.500 --> 00:00:03.000\nHello <i>there</i>\n\n2\n00:01:02.250 --> 00:01:04.000\nB\n");
        assert_eq!(vtt("\nWEBVTT\n\n00:01.000 --> 00:02.000 line:0\n<c.x>A</c>"), "WEBVTT\n\n00:01.000 --> 00:02.000 line:0\n<c.x>A</c>");
        assert_eq!([text(b"\xEF\xBB\xBFna\xC3\xAFve"), text(b"na\xEFve \x93x\x94"), text(b"\xFF\xFEa\0b\0"), text(b"\xFE\xFF\0a\0b")], ["naïve", "naïve “x”", "ab", "ab"]);
    }
}
