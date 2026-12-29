//! Looks for a Stash nearby, so nobody has to know its address. Stash doesn't announce itself, but it answers on a port of
//! its own, and tells itself apart also when it wants a key. Only private addresses are tried, with one harmless question.
use crate::App;
use crate::api::blocking;
use crate::stash_pictures::Go;
use crate::auth::{From as Asking, Who};
use crate::problem::{Json, R};
use futures_util::StreamExt;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::net::{IpAddr, Ipv4Addr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use utoipa::ToSchema;
use utoipa_axum::{router::OpenApiRouter, routes};

const PORT: u16 = 9999;
/// What Stash is often called where containers run, and the computer they run on.
const NAMES: [&str; 3] = ["stash", "host.docker.internal", "stash.local"];
/// Each part has 254 addresses. A computer remembers only about a thousand neighbours, so a large network isn't tried whole.
const PARTS: usize = 8;
const AT_ONCE: usize = 128;

pub fn routes() -> OpenApiRouter<Arc<App>> { OpenApiRouter::new().routes(routes!(find)).routes(routes!(files)) }

#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
#[schema(example = json!({"network": false}))]
struct FindStash { /** Also try the addresses around those this server knows. Takes some seconds */ #[serde(default)] network: bool }
#[derive(Serialize, ToSchema, Debug, PartialEq)]
struct StashFound { /** For `PUT /stash` */ address: String, /** It wants an API key */ needs_key: bool, /** It runs on the same computer as Alcova */ here: bool }

/// Look for a Stash on this computer and nearby, on Stash's usual port
#[utoipa::path(post, path = "/stash/find", tag = "Server", request_body = FindStash, responses((status = 200, body = Vec<StashFound>)))]
async fn find(who: Who, Asking(client): Asking, Json(b): Json<FindStash>) -> R<Json<Vec<StashFound>>> {
    who.must_administer()?;
    let mut names = BTreeMap::new();
    for n in NAMES {
        if let Ok(Ok(l)) = tokio::time::timeout(Duration::from_secs(1), tokio::net::lookup_host((n, PORT))).await {
            for ip in l.filter_map(|x| near(x.ip())) { names.entry(ip).or_insert(n); }
        }
    }
    let read = |p: &str| std::fs::read_to_string(p).unwrap_or_default();
    let mut known: BTreeSet<Ipv4Addr> = gateways(&read("/proc/net/route")).into_iter().chain(neighbours(&read("/proc/net/arp"))).chain(near(client)).collect();
    // The first is one of the addresses kept for examples: the way to anywhere else.
    let own: BTreeSet<Ipv4Addr> = std::iter::once(Ipv4Addr::new(192, 0, 2, 1)).chain(known.iter().copied()).filter_map(own_towards).collect();
    if b.network { known = around(known.iter().chain(&own)); }
    known.retain(|ip| !own.contains(ip) && !names.contains_key(ip));
    let mut all = vec![("127.0.0.1".to_string(), true)];
    all.extend(names.values().map(|n| (n.to_string(), false)));
    all.extend(known.iter().map(|ip| (ip.to_string(), false)));
    Ok(Json(look(all, PORT).await))
}

#[derive(Serialize, ToSchema, Debug, PartialEq)]
struct StashFile {
    /** For `PUT /stash` */ #[schema(example = "/srv/stash/stash-go.sqlite")] path: String,
    scenes: i64,
    /** When it was changed last */ changed_at: i64,
    /** Its Stash is too old: it has to be updated and started once first */ too_old: bool,
}
/// Look for Stash's database file where Stash and containers usually keep it, for when Stash doesn't run any more. The one used last comes first
#[utoipa::path(post, path = "/stash/files", tag = "Server", responses((status = 200, body = Vec<StashFile>)))]
async fn files(who: Who) -> R<Json<Vec<StashFile>>> {
    who.must_administer()?;
    blocking(move || {
        let home = std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from);
        let from: Vec<PathBuf> = home.into_iter().chain(["/root".into()]).map(|h| h.join(".stash")).chain(crate::stash_pictures::PLACES.map(PathBuf::from)).collect();
        Ok(Json(databases(&from, Duration::from_secs(4))))
    }).await
}
/// Whether a file's name is one of a database. Stash puts the date behind the name of a backup.
pub(crate) fn is_database(name: &str) -> bool {
    let n = name.to_lowercase();
    !["-wal", "-shm", "-journal"].iter().any(|e| n.ends_with(e)) && (n.contains(".sqlite") || n.ends_with(".db"))
}
fn databases(from: &[PathBuf], time: Duration) -> Vec<StashFile> {
    let mut all: Vec<StashFile> = vec![];
    crate::stash_pictures::around(from, time, &mut |p, name, folder| {
        if !folder && name.starts_with("stash") && name.ends_with(".sqlite") && all.len() < 20 && all.iter().all(|f| std::path::Path::new(&f.path) != p) { all.extend(database(p)); }
        // Thousands of folders that hold nothing but pictures.
        if folder && ["blobs", "generated", "cache"].contains(&name) { Go::Past } else { Go::On }
    });
    all.sort_by_key(|f| std::cmp::Reverse(f.changed_at));
    all
}
/// None if it isn't Stash's, or may not be read.
fn database(p: &std::path::Path) -> Option<StashFile> {
    let changed_at = std::fs::metadata(p).ok()?.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs() as i64;
    let c = crate::db::read_only(p).ok()?;
    let n = |sql: &str| c.query_row(sql, [], |r| r.get::<_, i64>(0)).ok();
    Some(StashFile { path: p.to_str()?.into(), changed_at, too_old: n("SELECT max(version) FROM schema_migrations")? < crate::stash::STASH_TABLES, scenes: n("SELECT count(*) FROM scenes")? })
}

/// Those that are a Stash, in the order given.
async fn look(all: Vec<(String, bool)>, port: u16) -> Vec<StashFound> {
    futures_util::stream::iter(all).map(|(host, here)| async move {
        let open = tokio::time::timeout(Duration::from_millis(500), tokio::net::TcpStream::connect((host.as_str(), port))).await;
        // Closed before the question, as something may answer only one at a time.
        drop(open.ok()?.ok()?);
        let address = format!("{host}:{port}");
        let asked = address.clone();
        let needs_key = tokio::task::spawn_blocking(move || is_stash(&asked)).await.ok()??;
        Some(StashFound { address, needs_key, here })
    }).buffered(AT_ONCE).filter_map(|x| async { x }).collect().await
}
/// Whether a Stash that is there wants a key. None if it is something else.
fn is_stash(address: &str) -> Option<bool> {
    let http = ureq::Agent::new_with_config(ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(3))).max_redirects(0).http_status_as_error(false).build());
    let mut r = http.post(format!("http://{address}/graphql")).header("content-type", "application/json").send(r#"{"query":"query AlcovaHello{version{version}}"}"#).ok()?;
    if r.status() == 401 { return r.headers().get("www-authenticate").is_some_and(|v| v == "FormBased").then_some(true); }
    let said = r.body_mut().with_config().limit(10_000).read_to_string().ok().filter(|_| r.status() == 200)?;
    let v: serde_json::Value = serde_json::from_str(&said).ok()?;
    v["data"]["version"].is_object().then_some(false)
}

fn near(ip: IpAddr) -> Option<Ipv4Addr> {
    match ip { IpAddr::V4(i) => Some(i), IpAddr::V6(i) => i.to_ipv4_mapped() }.filter(|i| i.is_private())
}
/// Everything in the same 254 as each of these.
fn around<'a>(known: impl Iterator<Item = &'a Ipv4Addr>) -> BTreeSet<Ipv4Addr> {
    let mut parts: Vec<[u8; 3]> = vec![];
    for ip in known { let o = ip.octets(); let p = [o[0], o[1], o[2]]; if !parts.contains(&p) { parts.push(p); } }
    parts.into_iter().take(PARTS).flat_map(|p| (1..=254).map(move |n| Ipv4Addr::new(p[0], p[1], p[2], n))).collect()
}
/// From the kernel's list of routes, where an address is in hex, turned around.
fn gateways(routes: &str) -> Vec<Ipv4Addr> {
    routes.lines().skip(1).filter_map(|l| u32::from_str_radix(l.split_whitespace().nth(2)?, 16).ok()).filter_map(|n| near(Ipv4Addr::from(n.to_le_bytes()).into())).collect()
}
/// Those this computer talked to lately and that answered.
fn neighbours(arp: &str) -> Vec<Ipv4Addr> {
    arp.lines().skip(1).filter_map(|l| { let mut w = l.split_whitespace(); let ip = w.next()?; (w.nth(2)? != "00:00:00:00:00:00").then(|| ip.parse().ok()).flatten() }).filter_map(|i: Ipv4Addr| near(i.into())).collect()
}
/// This computer's own address on the way to another. Nothing is sent: the system only picks it.
fn own_towards(to: Ipv4Addr) -> Option<Ipv4Addr> {
    let s = std::net::UdpSocket::bind((Ipv4Addr::UNSPECIFIED, 0)).ok()?;
    s.connect((to, PORT)).ok()?;
    near(s.local_addr().ok()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_database_is_found_where_programs_keep_their_data() {
        let t = tempfile::tempdir().unwrap();
        let make = |at: &str, version: i64, scenes: i64| {
            let p = t.path().join(at);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            let c = rusqlite::Connection::open(&p).unwrap();
            c.execute_batch(&format!("CREATE TABLE schema_migrations(version); INSERT INTO schema_migrations VALUES({version}); CREATE TABLE scenes(id INTEGER PRIMARY KEY)")).unwrap();
            for _ in 0..scenes { c.execute("INSERT INTO scenes DEFAULT VALUES", []).unwrap(); }
            p.display().to_string()
        };
        let old = make("docker/stash/config/stash-go.sqlite", crate::stash::STASH_TABLES - 1, 2);
        std::fs::File::options().write(true).open(&old).unwrap().set_modified(std::time::UNIX_EPOCH + Duration::from_secs(1000)).unwrap();
        let new = make("home/.stash/stash-go.sqlite", crate::stash::STASH_TABLES, 3);
        make("films/a/b/stash-go.sqlite", crate::stash::STASH_TABLES, 1);
        std::fs::write(t.path().join("docker/stash/stash-notes.sqlite"), "not a database").unwrap();
        let got = databases(&[t.path().into()], Duration::from_secs(5));
        assert_eq!(got.iter().map(|f| (f.path.as_str(), f.scenes, f.too_old)).collect::<Vec<_>>(), [(new.as_str(), 3, false), (old.as_str(), 2, true)]);
        assert!(is_database("stash-go.sqlite.86.20240101_120000") && is_database("My.DB") && !is_database("stash-go.sqlite-wal") && !is_database("a.mp4"));
    }

    #[test]
    fn addresses_come_from_what_the_computer_knows() {
        let ip = |s: &str| s.parse::<Ipv4Addr>().unwrap();
        assert_eq!(gateways("Iface\tDestination\tGateway\nens1\t00000000\t0100A8C0\t0003\nens1\t0000A8C0\t00000000\t0001\nens1\t00000000\t08080808\t0003\n"), [ip("192.168.0.1")]);
        assert_eq!(neighbours("IP address HW type Flags HW address Mask Device\n192.168.0.7 0x1 0x2 aa:bb:cc:dd:ee:ff * ens1\n192.168.0.8 0x1 0x0 00:00:00:00:00:00 * ens1\n8.8.8.8 0x1 0x2 aa:bb:cc:dd:ee:ff * ens1\n"), [ip("192.168.0.7")]);
        let all = around([ip("10.0.0.5"), ip("10.0.0.9"), ip("10.0.3.1")].iter());
        assert_eq!((all.len(), all.contains(&ip("10.0.3.254")), all.contains(&ip("10.0.1.1"))), (508, true, false));
        assert_eq!(around((0..20).map(|n| Ipv4Addr::new(10, 0, n, 1)).collect::<Vec<_>>().iter()).len(), PARTS * 254);
        assert_eq!((near("8.8.8.8".parse().unwrap()), near("::ffff:10.0.0.1".parse().unwrap())), (None, Some(ip("10.0.0.1"))));
    }

    /// Answers every question on a port of its own with this.
    fn answering(head: &'static str, body: &'static str) -> u16 {
        use std::io::{Read, Write};
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || for s in l.incoming() {
            let mut s = s.unwrap();
            let (mut said, mut b) = (vec![], [0; 4096]);
            // All of the question, as closing before it is read would cut the answer off.
            while !said.ends_with(b"}}\"}") { match s.read(&mut b) { Ok(n) if n > 0 => said.extend(&b[..n]), _ => break } }
            if !said.is_empty() { let _ = write!(s, "HTTP/1.1 {head}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()); }
        });
        port
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stash_is_told_from_something_else_also_when_it_wants_a_key() {
        let one = || vec![("127.0.0.1".to_string(), true)];
        for (head, body, key) in [("200 OK", r#"{"data":{"version":{"version":"v1"}}}"#, Some(false)), ("401 Unauthorized\r\nWWW-Authenticate: FormBased", "", Some(true)), ("401 Unauthorized\r\nWWW-Authenticate: Basic", "", None), ("200 OK", "<title>A printer</title>", None), ("200 OK", r#"{"data":null}"#, None), ("302 Found\r\nLocation: /", "", None)] {
            let port = answering(head, body);
            let want: Vec<StashFound> = key.map(|needs_key| StashFound { address: format!("127.0.0.1:{port}"), needs_key, here: true }).into_iter().collect();
            assert_eq!(look(one(), port).await, want, "{head}");
        }
        assert_eq!(look(one(), 1).await, []);
    }
    #[tokio::test(flavor = "multi_thread")]
    async fn an_administrator_can_look_and_gets_addresses_that_can_be_connected() {
        let t = tempfile::tempdir().unwrap();
        let a = crate::stash_copy_tests::fresh(t.path());
        let one = crate::tests::Client::signed_in(&a, "One").await;
        // The computer this runs on may have a Stash nearby or not.
        for network in [false, true] {
            let r = one.ask("POST", "/stash/find", Some(serde_json::json!({"network": network}))).await;
            assert_eq!(r.status, 200);
            assert!(r.json().as_array().unwrap().iter().all(|s| s["address"].as_str().is_some_and(|x| x.ends_with(":9999")) && s["needs_key"].is_boolean()));
        }
        assert_eq!(own_towards(Ipv4Addr::LOCALHOST), None, "only addresses others can reach");
    }
}
