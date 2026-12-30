//! The small icons of the sites scenes link to. The server asks each site once, and only when the settings allow it:
//! the browser never goes there itself.
use crate::api::{S, blocking};
use crate::auth::Who;
use crate::problem::{Problem, Query, R};
use crate::{App, index::Viewer};
use anyhow::{Context, Result, ensure};
use axum::{extract::State, http::header, response::{IntoResponse, Response}};
use serde::Deserialize;
use std::{io::Read, path::PathBuf, sync::{Arc, Mutex}, time::{Duration, SystemTime}};
use utoipa_axum::{router::OpenApiRouter, routes};

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(icon)) }

#[derive(Deserialize, utoipa::IntoParams)]
#[into_params(parameter_in = Query)]
struct Site { /** As in a link of a scene, such as `www.example.com` */ host: String }
/// The icon of a site that a scene links to, 32 by 32. Only when the server's settings allow loading them
#[utoipa::path(get, path = "/link-icon", tag = "Scenes", params(Site), responses((status = 200, description = "The icon", content_type = "image/png"), (status = 404, description = "There is none, or they aren't loaded")))]
async fn icon(State(a): S, who: Who, Query(q): Query<Site>) -> R<Response> {
    Ok(match blocking(move || Ok(of(&a, &who.viewer, &q.host)?.map(std::fs::read).transpose()?)).await? {
        Some(b) => ([(header::CONTENT_TYPE, "image/png"), (header::CACHE_CONTROL, "private, max-age=604800")], b).into_response(),
        // The browser keeps this answer too: a performer can link to dozens of sites without one, and each was asked for at every visit.
        None => ([(header::CACHE_CONTROL, "private, max-age=86400")], Problem::not_found()).into_response(),
    })
}

/// A name, not a number: nobody makes the server ask a computer on its own network this way.
fn fine(host: &str) -> bool {
    if cfg!(test) && host.starts_with("127.0.0.1:") { return true; }
    host.len() < 254 && host.contains('.') && host.parse::<std::net::IpAddr>().is_err() && !host.ends_with(".local") && !host.starts_with('.')
        && host.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '-')
}
static ASKING: Mutex<()> = Mutex::new(());
const AGAIN: Duration = Duration::from_secs(7 * 86400);

pub fn of(a: &App, who: &Viewer, host: &str) -> Result<Option<PathBuf>> {
    if !a.work.settings().link_icons || !fine(host) { return Ok(None); }
    // Only for sites that something this person can see links to.
    // Addresses that start with it, as ranges, so the index finds them: '0' comes right after '/'.
    let items: Vec<i64> = a.db.read(|c| Ok(c.prepare_cached("SELECT item FROM links WHERE kind='scene' AND (url>=?1 AND url<?2 OR url>=?3 AND url<?4 OR url IN (?5,?6))")?
        .query_map([format!("https://{host}/"), format!("https://{host}0"), format!("http://{host}/"), format!("http://{host}0"), format!("https://{host}"), format!("http://{host}")], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    if !items.iter().any(|i| a.index.can_see(who, *i)) { return Ok(None); }
    let dir = a.data.join("cache/icons");
    let (to, none) = (dir.join(format!("{host}.png")), dir.join(format!("{host}.none")));
    // One that is here already doesn't wait for a slow site.
    if to.exists() { return Ok(Some(to)); }
    let recent = || none.metadata().and_then(|m| m.modified()).is_ok_and(|t| SystemTime::now().duration_since(t).unwrap_or_default() < AGAIN);
    if recent() { return Ok(None); }
    let _one = ASKING.lock().unwrap();
    // Someone else may have asked meanwhile.
    if to.exists() { return Ok(Some(to)); }
    if recent() { return Ok(None); }
    std::fs::create_dir_all(&dir)?;
    match load(host) {
        Ok(png) => { std::fs::write(&to, png)?; let _ = std::fs::remove_file(&none); Ok(Some(to)) }
        Err(e) => { tracing::debug!("no icon for {host}: {e:#}"); std::fs::write(&none, b"")?; Ok(None) }
    }
}

fn get(http: &ureq::Agent, at: &str, most: u64) -> Result<Vec<u8>> {
    let mut b = vec![];
    http.get(at).call()?.body_mut().as_reader().take(most).read_to_end(&mut b)?;
    Ok(b)
}
fn load(host: &str) -> Result<Vec<u8>> {
    let scheme = if cfg!(test) { "http" } else { "https" };
    let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).https_only(!cfg!(test)).max_redirects(3).user_agent(format!("alcova/{}", env!("CARGO_PKG_VERSION"))).build().new_agent();
    let home = format!("{scheme}://{host}/");
    let picture = get(&http, &format!("{home}favicon.ico"), 1_000_000).ok().and_then(|b| image::load_from_memory(&b).ok());
    let picture = match picture { Some(p) => p, None => {
        // Then the icon the front page names.
        let page = String::from_utf8_lossy(&get(&http, &home, 500_000)?).into_owned();
        let at = named(&page).context("the page names no icon")?;
        let at = url::Url::parse(&home)?.join(&at)?;
        ensure!(at.scheme() == scheme, "an odd address for an icon");
        image::load_from_memory(&get(&http, at.as_str(), 1_000_000)?)?
    } };
    let mut out = std::io::Cursor::new(vec![]);
    picture.resize_exact(32, 32, image::imageops::FilterType::Lanczos3).write_to(&mut out, image::ImageFormat::Png)?;
    Ok(out.into_inner())
}
/// Where `<link rel="icon" href="…">` points, in a page. SVG can't be drawn here, so it is passed over.
fn named(page: &str) -> Option<String> {
    let low = page.to_ascii_lowercase();
    let attr = |tag: &str, name: &str| -> Option<String> {
        let i = tag.find(&format!("{name}="))? + name.len() + 1;
        let rest = &tag[i..];
        let q = rest.chars().next()?;
        if q == '"' || q == '\'' { Some(rest[1..].split(q).next()?.to_string()) } else { Some(rest.split(|c: char| c.is_whitespace() || c == '>').next()?.to_string()) }
    };
    low.match_indices("<link").filter_map(|(i, _)| {
        let end = i + low[i..].find('>')?;
        let tag = &low[i..end];
        let rel = attr(tag, "rel")?;
        if !rel.split_whitespace().any(|r| r == "icon") || tag.contains("image/svg") { return None; }
        let href = attr(&page[i..end], "href").or_else(|| attr(tag, "href"))?;
        (!href.ends_with(".svg")).then_some(href)
    }).next()
}

#[cfg(test)]
mod tests {
    #[test]
    fn which_sites_and_icons() {
        assert!(super::fine("www.example.com") && !super::fine("192.168.1.2") && !super::fine("printer.local") && !super::fine("localhost") && !super::fine("Ex ample.com"));
        assert_eq!(super::named(r#"<head><link rel="stylesheet" href="a.css"><link rel="shortcut icon" href="/Fav.png"></head>"#).as_deref(), Some("/Fav.png"));
        assert_eq!(super::named(r#"<link rel=icon type="image/svg+xml" href="/a.svg"><link href='/b.png' rel='icon'>"#).as_deref(), Some("/b.png"));
        assert_eq!(super::named("<link rel=apple-touch-icon href=/t.png>"), None);
    }
}
