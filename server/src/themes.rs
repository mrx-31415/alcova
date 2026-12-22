//! Themes people share, from one public list. The server asks for it, only when someone opens it; the browser never goes there itself.
//! A theme is a small text file, which the app checks before using any of it.
use crate::App;
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::R;
use anyhow::{Context, Result, ensure};
use axum::{Json, extract::State};
use serde::{Deserialize, Serialize};
use std::{io::Read, path::Path, sync::{Arc, Mutex}, time::{Duration, SystemTime}};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(shared)) }

const LIST: &str = if cfg!(test) { "http://127.0.0.1:1/index.json" } else { "https://raw.githubusercontent.com/mrx-31415/alcova-themes/main/index.json" };
const FRESH: Duration = Duration::from_secs(600);

#[derive(Serialize, Deserialize, utoipa::ToSchema, Clone, Debug, PartialEq)]
pub struct SharedTheme {
    pub id: String,
    pub name: String,
    /// Who shared it
    pub by: String,
    /// Whether some of its text is hard to read
    #[serde(default)]
    pub hard: bool,
    /// The theme's file, as text
    pub file: String,
}
#[derive(Serialize, Deserialize, utoipa::ToSchema)]
struct SharedThemes { version: u32, themes: Vec<SharedTheme> }

/// Themes people made and shared. The server asks the public list for them, at most every ten minutes
#[utoipa::path(get, path = "/shared-themes", tag = "Server", responses((status = 200, body = Vec<SharedTheme>)))]
async fn shared(State(a): S, _: Who) -> R<Json<Vec<SharedTheme>>> { Ok(Json(blocking(move || list(&a.data.join("cache"), LIST)).await?)) }

fn read(b: &[u8]) -> Result<Vec<SharedTheme>> {
    let all: SharedThemes = serde_json::from_slice(b).context("the list of themes makes no sense")?;
    ensure!(all.version == 1, "the list of themes is for a newer Alcova");
    let fine = |t: &SharedTheme| t.id.len() <= 40 && !t.id.is_empty() && t.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-') && t.name.chars().count() <= 40 && t.by.len() <= 40 && t.file.len() <= 20_000;
    Ok(all.themes.into_iter().filter(fine).take(2000).collect())
}
static ASKING: Mutex<()> = Mutex::new(());
fn list(dir: &Path, at: &str) -> Result<Vec<SharedTheme>> {
    let _one = ASKING.lock().unwrap();
    let kept = dir.join("shared-themes.json");
    let age = kept.metadata().and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok());
    let old = || std::fs::read(&kept).ok().and_then(|b| read(&b).ok());
    if age.is_some_and(|a| a < FRESH) && let Some(l) = old() { return Ok(l); }
    let ask = || -> Result<Vec<SharedTheme>> {
        let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).https_only(!cfg!(test)).max_redirects(0).user_agent(format!("alcova/{}", env!("CARGO_PKG_VERSION"))).build().new_agent();
        let mut b = vec![];
        http.get(at).call()?.body_mut().as_reader().take(20_000_000).read_to_end(&mut b)?;
        let l = read(&b)?;
        std::fs::create_dir_all(dir)?; std::fs::write(&kept, &b)?;
        Ok(l)
    };
    // An old list is better than none.
    ask().or_else(|e| { tracing::debug!("no new list of themes: {e:#}"); old().ok_or(e) }).context("The list of themes can't be reached right now")
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn answering(body: &'static str, times: usize) -> String {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap(); let at = format!("http://{}/index.json", l.local_addr().unwrap());
        std::thread::spawn(move || for _ in 0..times { let (mut s, _) = l.accept().unwrap(); let _ = s.read(&mut [0; 2000]); let _ = write!(s, "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()); });
        at
    }
    const TWO: &str = r##"{"version":1,"themes":[{"id":"calm-sea","name":"Calm Sea","by":"ada","added":"2026-01-02","file":"alcova-theme = 1"},{"id":"../x","name":"x","by":"eve","file":""},{"id":"faint","name":"Faint","by":"bea","hard":true,"file":""}]}"##;
    #[test]
    fn the_list_is_asked_for_once_kept_and_survives_being_away() {
        let d = tempfile::tempdir().unwrap(); let dir = d.path().join("cache");
        let l = list(&dir, &answering(TWO, 1)).unwrap();
        assert_eq!(l.iter().map(|t| (t.id.as_str(), t.hard)).collect::<Vec<_>>(), [("calm-sea", false), ("faint", true)], "a name that is no name is left out");
        // Fresh: nobody is asked. Old, and nobody there: the one kept.
        assert_eq!(list(&dir, "http://127.0.0.1:1/").unwrap(), l);
        let kept = std::fs::File::options().write(true).open(dir.join("shared-themes.json")).unwrap(); kept.set_modified(SystemTime::now() - FRESH * 2).unwrap();
        assert_eq!(list(&dir, "http://127.0.0.1:1/").unwrap(), l);
        assert_eq!(list(&dir, &answering(r#"{"version":2,"themes":[]}"#, 1)).unwrap(), l, "one it can't read changes nothing");
        assert!(list(&d.path().join("empty"), "http://127.0.0.1:1/").is_err());
    }
}
