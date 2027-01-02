//! Signing in apps. One with a keyboard sends a name and password. A TV shows a short code, which someone who is signed in
//! types on their phone. Either way the app gets a token of its own, and is listed and signed out like any other device.
use crate::api::{S, blocking, found};
use crate::auth::{self, From, Scope, Who};
use crate::problem::{Problem, R};
use axum::Json;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

/// How long a code works.
const LASTS: Duration = Duration::from_secs(600);
/// Anyone can ask for a code, so there is an end to how many are kept.
const EACH: usize = 10;
const ALL: usize = 500;
/// Without vowels, and without what looks alike on a TV across the room.
const LETTERS: &[u8] = b"CDFGHJKMNPQRTVWXY34679";

struct Pairing { code: String, secret: Vec<u8>, device: String, from: IpAddr, at: Instant, person: Option<i64> }
/// The codes that are being shown. They are gone after a restart, and the app asks for a new one.
#[derive(Default)]
pub struct Pairings(Mutex<Vec<Pairing>>);
impl Pairings {
    fn with<T>(&self, f: impl FnOnce(&mut Vec<Pairing>) -> T) -> T {
        let mut all = self.0.lock().unwrap();
        all.retain(|p| p.at.elapsed() < LASTS);
        f(&mut all)
    }
    fn begin(&self, device: String, from: IpAddr) -> R<(String, String)> {
        self.with(|all| {
            // Whoever asks again and again loses their own oldest code, not someone else's.
            if all.iter().filter(|p| p.from == from).count() >= EACH && let Some(i) = all.iter().position(|p| p.from == from) { all.remove(i); }
            if all.len() >= ALL { return Err(Problem::new(StatusCode::TOO_MANY_REQUESTS, "wait", "Too many devices are signing in. Try again in ten minutes")); }
            let code = loop {
                let c: String = (0..6).map(|_| LETTERS[(rand::random::<u64>() % LETTERS.len() as u64) as usize] as char).collect();
                if all.iter().all(|p| p.code != c) { break c; }
            };
            let secret = auth::secret();
            all.push(Pairing { code: code.clone(), secret: auth::hash(&secret), device, from, at: Instant::now(), person: None });
            Ok((code, secret))
        })
    }
    /// The device behind a code that nobody has confirmed yet.
    fn device(&self, code: &str) -> Option<String> { let code = plain(code); self.with(|all| all.iter().find(|p| p.code == code && p.person.is_none()).map(|p| p.device.clone())) }
    fn confirm(&self, code: &str, person: i64) -> Option<()> { let code = plain(code); self.with(|all| all.iter_mut().find(|p| p.code == code && p.person.is_none()).map(|p| p.person = Some(person))) }
    /// Nothing if there is no such pairing, or it is over. Once confirmed it answers who and which device, one time.
    fn claim(&self, secret: &str) -> Option<Option<(i64, String)>> {
        let secret = auth::hash(secret);
        self.with(|all| {
            let i = all.iter().position(|p| auth::same(&p.secret, &secret))?;
            Some(all[i].person.map(|who| (who, all.remove(i).device)))
        })
    }
}
/// A code as people type it: small letters, with a space or a dash.
fn plain(code: &str) -> String { code.chars().filter(char::is_ascii_alphanumeric).map(|c| c.to_ascii_uppercase()).collect() }
/// What a device calls itself is shown to whoever confirms it, so it has to be one short line.
fn named(device: &str) -> R<String> {
    let d = device.trim();
    if d.is_empty() || d.chars().count() > 60 || d.chars().any(char::is_control) { Err(Problem::field("device", "A device's name has 1 to 60 characters")) } else { Ok(d.into()) }
}

pub fn routes() -> OpenApiRouter<std::sync::Arc<crate::App>> {
    OpenApiRouter::new().routes(routes!(sign_in_app)).routes(routes!(pair)).routes(routes!(claim)).routes(routes!(pairing)).routes(routes!(confirm))
}

#[derive(Serialize, ToSchema)]
struct Token {
    /// Send it as `Authorization: Bearer als_…`. It works until the device is signed out, or isn't used for 90 days
    token: String,
}
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct SignInApp { #[schema(example = "Alex")] name: String, password: String, /** What the device is called in the list of signed-in devices */ #[schema(example = "Alcova on Pixel 8")] device: String }
/// Sign in an app
///
/// For apps, which have no use for a cookie. `DELETE /sessions/current` signs it out.
#[utoipa::path(post, path = "/sessions/app", tag = "Start", security(()), request_body = SignInApp, responses((status = 200, body = Token)))]
async fn sign_in_app(State(a): S, from: From, Json(b): Json<SignInApp>) -> R<Json<Token>> {
    let device = named(&b.device)?;
    crate::api::with_password(a, from.0, b.name, b.password, move |c, person| Ok(Json(Token { token: auth::app_session(c, person, &device)? }))).await
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct PairDevice { /** What the device is called, for whoever confirms it */ #[schema(example = "Living room TV")] device: String }
#[derive(Serialize, ToSchema)]
struct Paired {
    /// Show this, and where to type it: Settings, Account, Sign in a device
    #[schema(example = "CDF347")] code: String,
    /// The same as a link, to draw as a QR code. It goes after the server's address
    #[schema(example = "/#/settings/account/pair/CDF347")] link: String,
    /// Keep this to yourself: it gets the token
    secret: String,
    /// Seconds until the code stops working
    expires_in: u64,
}
/// Ask for a code to sign in with
///
/// For a TV, where typing a password is no fun. Show the code, and ask `/pairings/claim` every few seconds whether someone confirmed it.
#[utoipa::path(post, path = "/pairings", tag = "Start", security(()), request_body = PairDevice, responses((status = 200, body = Paired)))]
async fn pair(State(a): S, from: From, Json(b): Json<PairDevice>) -> R<Json<Paired>> {
    let (code, secret) = a.pairings.begin(named(&b.device)?, from.0)?;
    Ok(Json(Paired { link: format!("/#/settings/account/pair/{code}"), code, secret, expires_in: LASTS.as_secs() }))
}

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
struct Claim { /** From `POST /pairings` */ secret: String }
#[derive(Serialize, ToSchema)]
struct Claimed { /** `null` while nobody has confirmed the code. Once it is here it isn't given again. Use it as the one from `/sessions/app` */ token: Option<String> }
/// Was the code confirmed?
///
/// Answers `not_found` once the code is too old: ask for a new one.
#[utoipa::path(post, path = "/pairings/claim", tag = "Start", security(()), request_body = Claim, responses((status = 200, body = Claimed)))]
async fn claim(State(a): S, Json(b): Json<Claim>) -> R<Json<Claimed>> {
    blocking(move || Ok(Json(Claimed { token: match found(a.pairings.claim(&b.secret))? { None => None, Some((person, device)) => Some(a.db.write(|c| auth::app_session(c, person, &device))?) } }))).await
}

#[derive(Serialize, ToSchema)]
struct PairingDevice { #[schema(example = "Living room TV")] device: String }
/// Which device shows this code?
#[utoipa::path(get, path = "/pairings/{code}", tag = "Me", params(("code" = String, Path, description = "As shown on the device")), responses((status = 200, body = PairingDevice)))]
async fn pairing(State(a): S, _: Who, Path(code): Path<String>) -> R<Json<PairingDevice>> { a.pairings.device(&code).map(|device| Json(PairingDevice { device })).ok_or_else(Problem::not_found) }
/// Sign in the device that shows this code, as me
#[utoipa::path(post, path = "/pairings/{code}/confirm", tag = "Me", params(("code" = String, Path, description = "As shown on the device")), responses((status = 204, description = "The device is signed in as soon as it asks")))]
async fn confirm(State(a): S, who: Who, Path(code): Path<String>) -> R<StatusCode> {
    // The device can do all this person can, so a key that can do less may not hand that out.
    if who.scope != Scope::Admin { return Err(Problem::forbidden("This key can't sign in a device")); }
    // It opens in a profile without a limit.
    who.must_be_main()?;
    a.pairings.confirm(&code, who.id).map(|()| StatusCode::NO_CONTENT).ok_or_else(Problem::not_found)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn codes_run_out_and_nobody_can_fill_the_list() {
        let (p, me, other) = (Pairings::default(), IpAddr::from([1, 2, 3, 4]), IpAddr::from([1, 2, 3, 5]));
        let (theirs, _) = p.begin("TV".into(), other).unwrap();
        let (first, _) = p.begin("TV".into(), me).unwrap();
        assert!(first.len() == 6 && first.bytes().all(|b| LETTERS.contains(&b)));
        for _ in 0..EACH { p.begin("TV".into(), me).unwrap(); }
        assert!(p.device(&first).is_none() && p.device(&theirs).is_some(), "only one's own oldest code makes room");
        for i in 0..ALL { let _ = p.begin("TV".into(), IpAddr::from([10, 0, (i / 250) as u8, (i % 250) as u8])); }
        assert_eq!(p.begin("TV".into(), IpAddr::from([9, 9, 9, 9])).unwrap_err().code, "wait");
        let Some(old) = Instant::now().checked_sub(LASTS) else { return };
        p.0.lock().unwrap().iter_mut().for_each(|x| x.at = old);
        assert!(p.device(&theirs).is_none() && p.begin("TV".into(), me).is_ok(), "old ones are gone");
    }
}
