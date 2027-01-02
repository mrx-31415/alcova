//! Who is asking. Every request passes `gate`, which refuses by default: an address is only open to strangers if it is
//! listed here.
use crate::{App, db, index::Viewer, problem::{Problem, R}};
use anyhow::Result;
use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use axum::extract::{ConnectInfo, FromRequestParts, Request, State};
use axum::http::{HeaderMap, Method, StatusCode, header, request::Parts};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use base64::Engine;
use rusqlite::{Connection, OptionalExtension};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, atomic::Ordering::Relaxed};
use std::time::{Duration, Instant};
use utoipa::ToSchema;

pub const COOKIE: &str = "alcova_session";
/// How the token of an app begins. It is a session, sent as a key.
const APP: &str = "als_";
/// How an app without a sign-in gets one.
const APPS: &[&str] = &["/api/v1/sessions/app", "/api/v1/pairings", "/api/v1/pairings/claim"];
const SESSION: i64 = 90 * 86400;
const OPEN: &[&str] = &["/api/v1/status", "/api/v1/setup", "/api/v1/openapi.json"];
/// With a key that only reads, these are the POSTs that change nothing.
const READING: &[&str] = &["/query", "/facets", "/names", "/playback", "/scenes/folders", "/moments/folders", "/filter-lists", "/visual/search", "/visual/vectors", "/me/pairs/from", "/me/pairs/show"];

#[derive(Serialize, Deserialize, ToSchema, Clone, Copy, PartialEq, PartialOrd, Debug)]
#[serde(rename_all = "lowercase")]
pub enum Scope { Read, Edit, Admin }

/// The person asking, and how they came in.
#[derive(Clone, Debug)]
pub struct Who { /** The person, for what has to do with signing in, libraries and what they may do */ pub id: i64, /** The one of their profiles that is in use. Everything personal goes by this */ pub profile: i64, pub admin: bool, pub can_edit: bool, pub viewer: Viewer, pub scope: Scope, pub session: Option<Vec<u8>>, /** Whether it has no limit and may change things. Only there are the account and its profiles looked after: else one could get out of a limit */ pub main: bool, /** What its limit says. It is on the viewer already */ pub limit: Option<(String, bool)>, /** The one this device is in, which isn't applied to every request */ pub mood: Option<crate::moods::In> }
impl Who {
    pub fn must_administer(&self) -> R<()> {
        if self.admin && self.scope == Scope::Admin { Ok(()) } else { Err(Problem::forbidden("Only an administrator can do this")) }
    }
}
impl Who {
    pub fn must_be_main(&self) -> R<()> { if self.main { Ok(()) } else { Err(Problem::forbidden("This can't be done in this profile")) } }
    pub fn must_edit(&self) -> R<()> {
        if (self.admin || self.can_edit) && self.scope >= Scope::Edit { Ok(()) } else { Err(Problem::forbidden("You can look at this library, not change it")) }
    }
    pub fn sees_library(&self, id: i64) -> bool { self.viewer.libraries.as_ref().is_none_or(|l| l.contains(&id)) }
}
impl<S: Send + Sync> FromRequestParts<S> for Who {
    type Rejection = Problem;
    async fn from_request_parts(p: &mut Parts, _: &S) -> R<Self> { p.extensions.get::<Who>().cloned().ok_or_else(stranger) }
}
fn stranger() -> Problem { Problem::new(StatusCode::UNAUTHORIZED, "sign_in", "Sign in first") }

pub fn secret() -> String { base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>()) }
pub fn hash(secret: &str) -> Vec<u8> { Sha256::digest(secret.as_bytes()).to_vec() }
pub fn same(a: &[u8], b: &[u8]) -> bool { a.len() == b.len() && a.iter().zip(b).fold(0, |x, (a, b)| x | (a ^ b)) == 0 }

pub fn password_hash(password: &str) -> Result<String> {
    Ok(Argon2::default().hash_password(password.as_bytes()).map_err(|e| anyhow::anyhow!("the password couldn't be stored: {e}"))?.to_string())
}
/// Takes as long for a name that doesn't exist, so the time doesn't tell which names do.
pub fn password_fits(password: &str, stored: Option<&str>) -> bool {
    static NOBODY: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| password_hash("nobody").unwrap());
    let ok = argon2::PasswordHash::new(stored.unwrap_or(&NOBODY)).is_ok_and(|h| Argon2::default().verify_password(password.as_bytes(), &h).is_ok());
    ok && stored.is_some()
}

/// Someone in their first profile without a limit.
pub(crate) fn person(c: &Connection, id: i64, scope: Scope, session: Option<Vec<u8>>) -> Result<Option<Who>> { who(c, id, None, scope, session) }
/// The person a profile is of, in that profile: for work in the background that began with it.
pub(crate) fn of_profile(a: &App, profile: i64, scope: Scope) -> Result<Option<Who>> {
    a.db.read(|c| {
        let Some(id) = c.prepare_cached("SELECT person_id FROM profiles WHERE id=?1")?.query_row([profile], |r| r.get(0)).optional()? else { return Ok(None) };
        who(c, id, Some(profile), scope, None)
    })?.map(|w| limited(a, w)).transpose()
}
/// Puts the limit of the profile on the viewer. One that no longer works, such as after a field it uses went, lets nothing through.
fn limited(a: &App, mut who: Who) -> Result<Who> {
    if let Some((f, guesses)) = &who.limit {
        who.viewer.within = Some(crate::moods::within(a, &who.viewer, &serde_json::from_str(f)?, *guesses).unwrap_or_else(|e| { tracing::warn!("the limit of a profile doesn't work, so nothing is shown in it: {e:#}"); Arc::new(crate::index::Within::new([])) }));
    }
    Ok(who)
}
fn who(c: &Connection, id: i64, profile: Option<i64>, scope: Scope, session: Option<Vec<u8>>) -> Result<Option<Who>> {
    let Some((admin, can_edit)) = c.prepare_cached("SELECT role='admin',can_edit FROM people WHERE id=?1")?.query_row([id], |r| Ok((r.get(0)?, r.get(1)?))).optional()? else { return Ok(None) };
    // Never one of somebody else, whatever was asked for.
    type Row = (i64, Option<String>, bool, bool);
    let (profile, filter, guesses, edits): Row = c.prepare_cached("SELECT id,filter,guesses,edits FROM profiles WHERE person_id=?1 ORDER BY id IS ?2 DESC,filter IS NULL AND edits DESC,id LIMIT 1")?.query_row((id, profile), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))?;
    let main = filter.is_none() && edits;
    let (admin, can_edit) = (admin && main, (admin || can_edit) && edits);
    // Administrators too: a library that isn't for them stays out of sight until they are added to it.
    let seen: Vec<i64> = c.prepare_cached("SELECT id FROM libraries l WHERE everyone OR EXISTS(SELECT 1 FROM library_people WHERE library_id=l.id AND person_id=?1)")?.query_map([id], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
    let all: i64 = c.prepare_cached("SELECT count(*) FROM libraries")?.query_row([], |r| r.get(0))?;
    Ok(Some(Who { id, profile, admin, can_edit, viewer: Viewer { profile, libraries: (seen.len() as i64 != all).then_some(seen), edits: (admin || can_edit) && scope >= Scope::Edit, within: None }, scope, session, main, limit: filter.map(|f| (f, guesses)), mood: None }))
}

fn identify(app: &App, h: &HeaderMap) -> Result<Option<Who>> {
    let now = db::now();
    if let Some(v) = h.get(header::AUTHORIZATION) {
        // A wrong key never falls back to something else: the caller should hear about it.
        let Some(key) = v.to_str().ok().and_then(|v| v.strip_prefix("Bearer ")) else { return Ok(None) };
        if key.starts_with(APP) { return of_session(app, key, now); }
        let found: Option<(i64, i64, String, Option<i64>)> = app.db.read(|c| Ok(c.prepare_cached("SELECT id,person_id,scope,used_at FROM api_keys WHERE hash=?1 AND (expires_at IS NULL OR expires_at>?2)")?.query_row((hash(key), now), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?))).optional()?))?;
        let Some((id, owner, scope, used)) = found else { return Ok(None) };
        if used.is_none_or(|u| now - u > 3600) { app.db.write(|c| Ok(c.execute("UPDATE api_keys SET used_at=?2 WHERE id=?1", [id, now])?))?; }
        let scope = match scope.as_str() { "admin" => Scope::Admin, "edit" => Scope::Edit, _ => Scope::Read };
        return app.db.read(|c| person(c, owner, scope, None));
    }
    if let Some(token) = cookie(h) && let Some(who) = of_session(app, &token, now)? { return Ok(Some(who)); }
    if app.sign_in.load(Relaxed) { return Ok(None); }
    let who = app.db.read(|c| { let one: i64 = c.query_row("SELECT id FROM people ORDER BY role='admin' DESC,id LIMIT 1", [], |r| r.get(0))?; who(c, one, in_cookie(h, PROFILE).and_then(|p| p.parse().ok()), Scope::Admin, None) })?;
    Ok(who.map(|w| Who { mood: in_cookie(h, MOOD).and_then(|m| crate::moods::In::read(&m)), ..w }))
}
fn of_session(app: &App, token: &str, now: i64) -> Result<Option<Who>> {
    let token = hash(token);
    type Row = (i64, i64, Option<i64>, Option<i64>, Option<i64>);
    let found: Option<Row> = app.db.read(|c| Ok(c.prepare_cached("SELECT person_id,used_at,mood_id,mood_until,profile_id FROM sessions WHERE hash=?1 AND expires_at>?2")?.query_row((&token, now), |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?))).optional()?))?;
    let Some((id, used, mood, until, profile)) = found else { return Ok(None) };
    if now - used > 3600 { app.db.write(|c| Ok(c.execute("UPDATE sessions SET used_at=?2,expires_at=?3 WHERE hash=?1", (&token, now, now + SESSION))?))?; }
    Ok(app.db.read(|c| who(c, id, profile, Scope::Admin, Some(token)))?.map(|w| Who { mood: crate::moods::In::new(mood, until), ..w }))
}
fn cookie(h: &HeaderMap) -> Option<String> { in_cookie(h, COOKIE) }
/// The mood of a browser while sign-in is off, as it has no session then.
const MOOD: &str = "alcova_mood";
/// And its profile.
const PROFILE: &str = "alcova_profile";
pub fn profile_cookie(id: i64, secure: bool) -> String { format!("{PROFILE}={id}; HttpOnly; SameSite=Lax; Path=/; Max-Age={SESSION}{}", if secure { "; Secure" } else { "" }) }
pub fn mood_cookie(mood: Option<crate::moods::In>, secure: bool) -> String {
    let (value, age) = mood.map_or((String::new(), 0), |m| (m.write(), m.until.map_or(SESSION, |u| u - db::now())));
    format!("{MOOD}={value}; HttpOnly; SameSite=Lax; Path=/; Max-Age={age}{}", if secure { "; Secure" } else { "" })
}
fn in_cookie(h: &HeaderMap, name: &str) -> Option<String> {
    h.get_all(header::COOKIE).iter().filter_map(|v| v.to_str().ok()).flat_map(|v| v.split(';')).find_map(|c| c.trim().strip_prefix(name)?.strip_prefix('=').map(Into::into))
}

/// Another website can make a browser believe its name belongs to this computer. It can't do that with a bare address,
/// so those are fine, and names have to be listed in the settings.
fn known_host(app: &App, host: &str) -> bool {
    let name = host.strip_prefix('[').and_then(|h| h.split(']').next()).unwrap_or_else(|| host.rsplit_once(':').map_or(host, |x| x.0));
    name.parse::<IpAddr>().is_ok() || name.eq_ignore_ascii_case("localhost") || app.config.hosts.iter().any(|h| h.eq_ignore_ascii_case(name))
}

pub async fn gate(State(app): State<Arc<App>>, req: Request, next: Next) -> Response {
    let (path, h) = (req.uri().path().to_string(), req.headers());
    let host = h.get(header::HOST).and_then(|h| h.to_str().ok()).map(String::from).or_else(|| req.uri().authority().map(|a| a.to_string())).unwrap_or_default();
    if !known_host(&app, &host) {
        return Problem::new(StatusCode::MISDIRECTED_REQUEST, "unknown_host", "This server doesn't know that name. Add it to hosts in config.toml").into_response();
    }
    // A video address carries its own proof, so that players outside the browser work.
    if !path.starts_with("/api/v1/") || path.starts_with("/api/v1/media/") { return next.run(req).await; }
    // A worker on another computer shows its own key, which is good for its plugin's jobs and nothing else.
    if path.starts_with("/api/v1/work/") { return next.run(req).await; }
    let reads = matches!(*req.method(), Method::GET | Method::HEAD);
    if !reads && h.get(header::AUTHORIZATION).is_none() {
        // A browser always says where a change comes from, so without that it is an app. It gets a token in the answer, never a cookie.
        let app_signs_in = APPS.contains(&path.as_str()) && h.get(header::ORIGIN).is_none();
        let from = h.get(header::ORIGIN).and_then(|o| o.to_str().ok()).and_then(|o| o.split_once("://")).map(|o| o.1);
        if !app_signs_in && from != Some(host.as_str()) { return Problem::forbidden("Changes have to come from Alcova's own pages, or with an API key").into_response(); }
    }
    let open = OPEN.contains(&path.as_str()) || APPS.contains(&path.as_str()) || path == "/api/v1/sessions" && req.method() == Method::POST;
    let (a, headers) = (app.clone(), h.clone());
    let who = match crate::timing::blocking(move || identify(&a, &headers)?.map(|w| limited(&a, w)).transpose()).await.map_err(Into::into).and_then(|r| r) { Ok(w) => w, Err(e) => return Problem::from(e).into_response() };
    match who {
        None if !open => return stranger().into_response(),
        // Which of a plugin's requests change nothing is known where they are answered.
        Some(w) if w.scope == Scope::Read && !reads && !READING.iter().any(|p| path.ends_with(p)) && !(path.starts_with("/api/v1/plugins/") && path.contains("/api/") && path.matches('/').count() == 6) => return Problem::forbidden("This key can only read").into_response(),
        Some(w) => return in_mood(app, w, path, req, next).await,
        None => {}
    }
    crate::timing::for_person(next.run(req)).await
}
/// Lists follow the mood the device is in. One thing that was asked for is shown anyway if it doesn't fit, and the answer says so.
async fn in_mood(app: Arc<App>, mut who: Who, path: String, mut req: Request, next: Next) -> Response {
    use crate::moods::{self, Reach};
    // A page that makes moods has to find what the current one leaves out. That is fine, as a mood is a choice and not a lock.
    let without = req.headers().get(moods::HEADER).is_some_and(|v| v == "none");
    let reach = if who.mood.is_some() && !without { moods::reach(req.method(), &path["/api/v1/".len()..]) } else { Reach::Whole };
    let whole = who.viewer.clone();
    let mut in_it = false;
    if reach != Reach::Whole {
        let w = who.clone();
        match crate::timing::blocking(move || moods::of(&app, &w)).await.map_err(Into::into).and_then(|r| r) { Ok(Some(w)) => { who.viewer.within = Some(w); in_it = true }, Ok(None) => {}, Err(e) => return Problem::from(e).into_response() }
    }
    if reach != Reach::One || !in_it { req.extensions_mut().insert(who); return crate::timing::for_person(next.run(req)).await }
    let mut again = Request::new(axum::body::Body::empty());
    (*again.method_mut(), *again.uri_mut(), *again.headers_mut(), *again.extensions_mut()) = (req.method().clone(), req.uri().clone(), req.headers().clone(), req.extensions().clone());
    again.extensions_mut().insert(Who { viewer: whole, ..who.clone() });
    req.extensions_mut().insert(who);
    let first = crate::timing::for_person(next.clone().run(req)).await;
    if first.status() != StatusCode::NOT_FOUND { return first }
    let mut r = crate::timing::for_person(next.run(again)).await;
    if r.status() != StatusCode::NOT_FOUND { r.headers_mut().insert(moods::HEADER, header::HeaderValue::from_static("outside")); }
    r
}

/// Slows down guessing: after five wrong passwords, each further try for that name from that address waits longer.
#[derive(Default)]
pub struct Guesses(std::sync::Mutex<std::collections::HashMap<(IpAddr, String), (u32, Instant)>>);
impl Guesses {
    pub fn check(&self, from: IpAddr, name: &str) -> R<()> {
        let mut g = self.0.lock().unwrap();
        g.retain(|_, (_, at)| at.elapsed() < Duration::from_secs(3600));
        let Some((n, at)) = g.get(&(from, name.to_lowercase())) else { return Ok(()) };
        let wait = Duration::from_secs(if *n < 5 { 0 } else { 1 << (*n - 3).min(9) });
        let left = wait.saturating_sub(at.elapsed()).as_secs();
        if left > 0 { return Err(Problem::new(StatusCode::TOO_MANY_REQUESTS, "wait", format!("Too many wrong tries. Wait {} seconds", left + 1))); }
        Ok(())
    }
    pub fn wrong(&self, from: IpAddr, name: &str) {
        let mut g = self.0.lock().unwrap();
        if g.len() < 10_000 { let e = g.entry((from, name.to_lowercase())).or_insert((0, Instant::now())); *e = (e.0 + 1, Instant::now()); }
    }
    pub fn right(&self, from: IpAddr, name: &str) { self.0.lock().unwrap().remove(&(from, name.to_lowercase())); }
}
pub struct From(pub IpAddr);
impl<S: Send + Sync> FromRequestParts<S> for From {
    type Rejection = Problem;
    async fn from_request_parts(p: &mut Parts, _: &S) -> R<Self> { Ok(Self(p.extensions.get::<ConnectInfo<SocketAddr>>().map_or(IpAddr::from([0, 0, 0, 0]), |c| c.0.ip()))) }
}

/// Starts a session and answers the cookie for it.
pub fn start_session(c: &Connection, person: i64, device: &str, secure: bool) -> Result<String> {
    let token = secret();
    keep(c, &token, person, device)?;
    Ok(format!("{COOKIE}={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={SESSION}{}", if secure { "; Secure" } else { "" }))
}
/// Starts a session for an app and answers its token.
pub fn app_session(c: &Connection, person: i64, device: &str) -> Result<String> {
    let token = format!("{APP}{}", secret());
    keep(c, &token, person, device)?;
    Ok(token)
}
fn keep(c: &Connection, token: &str, person: i64, device: &str) -> Result<()> {
    let now = db::now();
    c.execute("DELETE FROM sessions WHERE expires_at<?1", [now])?;
    c.execute("INSERT INTO sessions(hash,person_id,device,created_at,used_at,expires_at) VALUES(?1,?2,?3,?4,?4,?5)", (hash(token), person, device.chars().take(80).collect::<String>(), now, now + SESSION))?;
    Ok(())
}
/// "Firefox on Android", from what the browser says about itself.
pub fn device(h: &HeaderMap) -> String {
    let ua = h.get(header::USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
    let first = |l: &[(&str, &'static str)]| l.iter().find(|(k, _)| ua.contains(k)).map(|x| x.1);
    let browser = first(&[("Firefox", "Firefox"), ("Edg", "Edge"), ("OPR", "Opera"), ("Chrome", "Chrome"), ("Safari", "Safari")]);
    let system = first(&[("Android", "Android"), ("iPhone", "iPhone"), ("iPad", "iPad"), ("Windows", "Windows"), ("Mac OS", "Mac"), ("Linux", "Linux")]);
    match (browser, system) { (Some(b), Some(s)) => format!("{b} on {s}"), (Some(x), _) | (_, Some(x)) => x.into(), _ => "Unknown device".into() }
}
pub fn secure(h: &HeaderMap) -> bool { h.get("x-forwarded-proto").is_some_and(|p| p == "https") }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn passwords_and_guesses() {
        let h = password_hash("correct horse").unwrap();
        assert!(h.starts_with("$argon2id$") && password_fits("correct horse", Some(&h)));
        assert!(!password_fits("wrong", Some(&h)) && !password_fits("nobody", None));
        let (g, ip) = (Guesses::default(), IpAddr::from([1, 2, 3, 4]));
        for _ in 0..5 { assert!(g.check(ip, "a").is_ok()); g.wrong(ip, "A"); }
        assert_eq!(g.check(ip, "a").unwrap_err().code, "wait");
        assert!(g.check(ip, "b").is_ok() && g.check(IpAddr::from([1, 2, 3, 5]), "a").is_ok(), "others aren't held up");
        g.right(ip, "a");
        assert!(g.check(ip, "a").is_ok());
    }
}
