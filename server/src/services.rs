//! Databases on other computers that know scenes, such as StashDB. All of them speak the language of stash-box, and are
//! asked the same question Stash asks. Only questions are sent: fingerprints of a file, or the words someone looks for.
use crate::{App, system};
use anyhow::{Context, Result, anyhow, bail, ensure};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::io::Read;
use std::time::Duration;
use utoipa::ToSchema;

/// What a service says about a scene, as Alcova keeps it.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct SceneFound {
    pub id: String, pub title: Option<String>, pub code: Option<String>, pub details: Option<String>, pub director: Option<String>,
    pub date: Option<String>, pub production_date: Option<String>, pub duration: Option<f64>, pub links: Vec<String>, pub cover: Option<String>, /** All of them, the cover first */ pub pictures: Vec<Image>,
    pub studio: Option<Named>, pub tags: Vec<Named>, pub performers: Vec<PersonFound>,
    /// Only needed to judge, and far too many to keep.
    #[serde(skip)] pub prints: Vec<Print>,
}
#[derive(Clone, Debug, PartialEq)]
pub struct Category { pub id: String, pub name: String, pub group: Option<String>, pub description: Option<String> }
/// A tag as a service has it.
pub struct ServiceTag { pub id: String, pub description: Option<String>, pub name: String, pub aliases: Vec<String>, pub category: Option<Category> }
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
#[serde(default)]
pub struct Named { pub id: String, pub name: String, pub aliases: Vec<String>, pub parent: Option<Box<Named>> }
#[derive(Clone, Debug, PartialEq)]
pub struct Print { pub algorithm: String, pub hash: String, pub duration: Option<f64> }
/// Someone as a service knows them.
#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq, utoipa::ToSchema)]
#[serde(default)]
pub struct PersonFound {
    pub id: String, /** Ids that became this one */ pub merged: Vec<String>, pub name: String, /** The name in this scene */ pub credited: Option<String>, pub disambiguation: Option<String>, pub aliases: Vec<String>,
    pub gender: Option<String>, pub birthdate: Option<String>, pub death_date: Option<String>, pub career_start: Option<String>, pub career_end: Option<String>, pub country: Option<String>, pub ethnicity: Option<String>,
    pub eye_color: Option<String>, pub hair_color: Option<String>, pub height_cm: Option<i64>, pub measurements: Option<String>, pub breast_type: Option<String>,
    pub tattoos: Option<String>, pub piercings: Option<String>, pub links: Vec<String>, pub picture: Option<String>,
    /// All of them, `picture` first. Kept only for someone who was looked up themselves.
    #[serde(skip_serializing_if = "Vec::is_empty")] #[schema(ignore)] pub pictures: Vec<Image>,
}
/// A picture a service has, at its address there.
#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
pub struct Image { pub url: String, pub width: i64, pub height: i64 }
impl Image { pub fn id(&self) -> String { picture_id(&self.url) } }
/// What a picture is called here: made from its address, so it means the same one after another look.
pub fn picture_id(url: &str) -> String { use md5::Digest; md5::Md5::digest(url.as_bytes()).iter().map(|b| format!("{b:02x}")).collect() }
/// The address of the picture with this id, or of the best one if none is asked for.
pub fn chosen<'a>(all: &'a [Image], best: Option<&'a str>, id: Option<&str>) -> Option<&'a str> {
    let Some(id) = id else { return best };
    all.iter().map(|i| i.url.as_str()).chain(best).find(|u| picture_id(u) == id)
}

// What the services say, read --------------------------------------------------------------------

fn text(v: &Value) -> Option<String> { v.as_str().map(str::trim).filter(|s| !s.is_empty()).map(Into::into) }
fn list<'a>(v: &'a Value) -> impl Iterator<Item = &'a Value> { v.as_array().into_iter().flatten() }
/// `MIDDLE_EASTERN` as people write it.
fn word(v: &Value) -> Option<String> {
    let t = text(v).filter(|t| t != "NA")?;
    Some(t.split('_').map(|w| { let w = w.to_lowercase(); w[..1].to_uppercase() + &w[1..] }).collect::<Vec<_>>().join(" "))
}
/// As much of a date as is known. Some services fill the rest with 00.
fn date(v: &Value) -> Option<String> {
    let t = text(v)?;
    let t = t.trim_end_matches("-00").to_string();
    (matches!(t.len(), 4 | 7 | 10) && t.bytes().enumerate().all(|(i, b)| if i == 4 || i == 7 { b == b'-' } else { b.is_ascii_digit() })).then_some(t)
}
fn named(v: &Value) -> Option<Named> { Some(Named { id: text(&v["id"])?, name: text(&v["name"])?, aliases: list(&v["aliases"]).filter_map(text).collect(), parent: named(&v["parent"]).map(Box::new) }) }
fn links(v: &Value) -> Vec<String> { list(&v["urls"]).filter_map(|u| text(&u["url"])).filter(|u| u.starts_with("https://") || u.starts_with("http://")).collect() }
/// Every picture, the best first: the widest that isn't upright, or an upright one for a person. The rest stay in the service's order.
fn pictures(v: &Value, upright: bool) -> Vec<Image> {
    let n = |i: &Value, k: &str| i[k].as_i64().unwrap_or(0);
    let mut all: Vec<Image> = vec![];
    for i in list(&v["images"]) { if let Some(url) = text(&i["url"]).filter(|u| !all.iter().any(|x| x.url == *u)) { all.push(Image { url, width: n(i, "width"), height: n(i, "height") }); } }
    let best = all.iter().enumerate().max_by_key(|(_, i)| (if upright { i.height >= i.width } else { i.width >= i.height }, if upright { 0 } else { i.width })).map(|x| x.0);
    if let Some(b) = best { all[..=b].rotate_right(1); }
    all
}
fn marks(v: &Value) -> Option<String> {
    let all: Vec<String> = list(v).filter_map(|m| Some(match text(&m["description"]) { Some(d) => format!("{}, {d}", text(&m["location"])?), None => text(&m["location"])? })).collect();
    (!all.is_empty()).then(|| all.join("; "))
}
pub fn read_person(v: &Value) -> Option<PersonFound> {
    let pictures = pictures(v, true);
    let m = &v["measurements"];
    let measurements = match (m["band_size"].as_i64(), text(&m["cup_size"]), m["waist"].as_i64(), m["hip"].as_i64()) {
        (Some(b), c, Some(w), Some(h)) => Some(format!("{b}{}-{w}-{h}", c.unwrap_or_default())),
        (Some(b), Some(c), _, _) => Some(format!("{b}{c}")),
        _ => None,
    };
    let year = |k: &str| v[k].as_i64().map(|y| y.to_string());
    Some(PersonFound {
        id: text(&v["id"])?, merged: list(&v["merged_ids"]).filter_map(text).collect(), name: text(&v["name"])?, credited: None, disambiguation: text(&v["disambiguation"]), aliases: list(&v["aliases"]).filter_map(text).collect(),
        gender: text(&v["gender"]), birthdate: date(&v["birth_date"]), death_date: date(&v["death_date"]), career_start: year("career_start_year"), career_end: year("career_end_year"), country: text(&v["country"]), ethnicity: word(&v["ethnicity"]),
        eye_color: word(&v["eye_color"]), hair_color: word(&v["hair_color"]), height_cm: v["height"].as_i64().filter(|h| (50..260).contains(h)), measurements, breast_type: word(&v["breast_type"]),
        tattoos: marks(&v["tattoos"]), piercings: marks(&v["piercings"]), links: links(v), picture: pictures.first().map(|i| i.url.clone()), pictures,
    })
}
pub fn read_scene(v: &Value) -> Option<SceneFound> {
    let pictures = pictures(v, false);
    Some(SceneFound {
        id: text(&v["id"])?, title: text(&v["title"]), code: text(&v["code"]), details: text(&v["details"]), director: text(&v["director"]), date: date(&v["date"]), production_date: date(&v["production_date"]),
        duration: v["duration"].as_f64().filter(|d| *d > 0.0), links: links(v), cover: pictures.first().map(|i| i.url.clone()), pictures, studio: named(&v["studio"]), tags: list(&v["tags"]).filter_map(named).collect(),
        performers: list(&v["performers"]).filter_map(|p| Some(PersonFound { credited: text(&p["as"]), pictures: vec![], ..read_person(&p["performer"])? })).collect(),
        prints: list(&v["fingerprints"]).filter_map(|f| Some(Print { algorithm: text(&f["algorithm"])?, hash: text(&f["hash"])?, duration: f["duration"].as_f64().filter(|d| *d > 0.0) })).collect(),
    })
}

// Asking -----------------------------------------------------------------------------------------

/// What a question asks, for the log: its first field, and how many of it.
fn what(question: &str, with: &Value) -> String {
    let field = question.split('{').nth(1).unwrap_or("").split(['(', '{', ' ']).next().unwrap_or("");
    let field = field.rsplit(':').next().unwrap_or(field);
    let n = if let Some(f) = with["f"].as_array() { f.len() } else { question.matches(&format!(":{field}(")).count() };
    if n > 1 { format!("{field} for {n} scenes") } else { field.to_string() }
}
/// Only what a question about people uses: a fragment left unused is an error.
const PEOPLE: &str = "fragment U on URL{url} fragment I on Image{url width height}
fragment P on Performer{id name disambiguation aliases gender merged_ids urls{...U} images{...I} birth_date death_date ethnicity country eye_color hair_color height measurements{band_size cup_size waist hip} breast_type career_start_year career_end_year tattoos{location description} piercings{location description}}";
const PARTS: &str = "fragment U on URL{url} fragment I on Image{url width height}
fragment P on Performer{id name disambiguation aliases gender merged_ids urls{...U} images{...I} birth_date death_date ethnicity country eye_color hair_color height measurements{band_size cup_size waist hip} breast_type career_start_year career_end_year tattoos{location description} piercings{location description}}
fragment S on Scene{id title code details director duration date production_date urls{...U} images{...I} studio{id name aliases parent{id name aliases}} tags{id name aliases} performers{as performer{...P}} fingerprints{algorithm hash duration}}";

pub struct Client { pub endpoint: String, key: String, http: ureq::Agent }
impl Client {
    pub fn new(endpoint: &str, key: &str) -> Self {
        // A key is never sent along to wherever an answer points.
        let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(60))).max_redirects(0).user_agent(format!("alcova/{}", env!("CARGO_PKG_VERSION"))).build().new_agent();
        Self { endpoint: endpoint.into(), key: key.into(), http }
    }
    fn ask(&self, question: &str, with: Value) -> Result<Value> {
        let took = std::time::Instant::now();
        let v = self.ask_once(question, &with);
        tracing::info!("{}: {} {:.2} s{}", name(&self.endpoint), what(question, &with), took.elapsed().as_secs_f64(), v.as_ref().err().map(|e| format!(", {e:#}")).unwrap_or_default());
        v
    }
    fn ask_once(&self, question: &str, with: &Value) -> Result<Value> {
        let name = name(&self.endpoint);
        let mut r = self.http.post(&self.endpoint).config().http_status_as_error(false).build().header("ApiKey", &self.key).send_json(json!({"query": question, "variables": with.clone()})).map_err(|_| anyhow!("{name} can't be reached"))?;
        let status = r.status().as_u16();
        match status { 401 | 403 => bail!("{name} doesn't accept the key"), 429 => bail!("{name} wants us to slow down"), _ => {} }
        let v: Result<Value, _> = r.body_mut().with_config().limit(50_000_000).read_json();
        // A question it can't answer comes back as an error with the reason in it.
        if status >= 400 { bail!("{name} answered with error {status}{}", v.ok().and_then(|v| Some(format!(": {}", v["errors"][0]["message"].as_str()?.chars().take(200).collect::<String>()))).unwrap_or_default()); }
        let mut v = v.map_err(|_| anyhow!("{name} answered with something else than expected"))?;
        if let Some(e) = v["errors"].get(0) {
            let m = e["message"].as_str().unwrap_or("").chars().take(200).collect::<String>();
            if m.to_lowercase().contains("not authorized") { bail!("{name} doesn't accept the key"); }
            bail!("{name} says: {m}");
        }
        Ok(v["data"].take())
    }
    /// Whether the key works.
    pub fn check(&self) -> Result<()> { let v = self.ask("query{me{name}}", json!({}))?; ensure!(v["me"].is_object(), "{} doesn't accept the key", name(&self.endpoint)); Ok(()) }
    /// For each file the scenes that have one of its fingerprints, in the same order.
    pub fn by_prints(&self, files: &[Vec<(String, String)>]) -> Result<Vec<Vec<SceneFound>>> {
        let f: Vec<Vec<Value>> = files.iter().map(|p| p.iter().map(|(a, h)| json!({"algorithm": a, "hash": h})).collect()).collect();
        let v = self.ask(&format!("query($f:[[FingerprintQueryInput!]!]!){{findScenesBySceneFingerprints(fingerprints:$f){{...S}}}} {PARTS}"), json!({"f": f}))?;
        let all: Vec<Vec<SceneFound>> = list(&v["findScenesBySceneFingerprints"]).map(|l| list(l).filter_map(read_scene).collect()).collect();
        ensure!(all.len() == files.len(), "{} answered for {} scenes instead of {}", name(&self.endpoint), all.len(), files.len());
        Ok(all)
    }
    /// One page of all the tags it has: how many there are in all, how many on this page, and those with a category.
    /// A page of every tag the service knows, with its other names and category.
    pub fn tags(&self, page: i64) -> Result<(i64, Vec<ServiceTag>)> {
        const Q: &str = "query($p:Int!){queryTags(input:{page:$p,per_page:100WAY}){count tags{id name aliases description category{id name group description}}}}";
        // ThePornDB wants the order as words, where StashDB doesn't need it.
        let v = match self.ask(&Q.replace("WAY", ""), json!({"p": page})) {
            Err(e) if format!("{e:#}").contains("TagQueryInput") => self.ask(&Q.replace("WAY", ",direction:\"ASC\",sort:\"NAME\""), json!({"p": page}))?,
            v => v?,
        };
        let count = v["queryTags"]["count"].as_i64().context("no count of tags")?;
        Ok((count, list(&v["queryTags"]["tags"]).filter_map(|t| {
            let c = &t["category"];
            let category = (|| Some(Category { id: c["id"].as_str()?.into(), name: c["name"].as_str()?.into(), group: c["group"].as_str().map(Into::into), description: c["description"].as_str().map(Into::into) }))();
            Some(ServiceTag { id: t["id"].as_str()?.into(), description: t["description"].as_str().map(Into::into), name: t["name"].as_str()?.into(), aliases: list(&t["aliases"]).filter_map(|a| a.as_str().map(Into::into)).collect(), category })
        }).collect()))
    }
    /// Someone by their id there.
    pub fn person(&self, id: &str) -> Result<Option<PersonFound>> {
        let v = self.ask(&format!("query($i:ID!){{findPerformer(id:$i){{...P}}}} {PEOPLE}"), json!({"i": id}))?;
        Ok(read_person(&v["findPerformer"]))
    }
    /// People whose name or other names fit the words, best first.
    pub fn people(&self, words: &str) -> Result<Vec<PersonFound>> {
        let v = self.ask(&format!("query($t:String!){{searchPerformer(term:$t,limit:8){{...P}}}} {PEOPLE}"), json!({"t": words}))?;
        Ok(list(&v["searchPerformer"]).filter_map(read_person).collect())
    }
    pub fn by_words(&self, words: &str) -> Result<Vec<SceneFound>> {
        let v = self.ask(&format!("query($t:String!){{searchScene(term:$t){{...S}}}} {PARTS}"), json!({"t": words}))?;
        Ok(list(&v["searchScene"]).filter_map(read_scene).collect())
    }
    pub fn by_id(&self, id: &str) -> Result<Option<SceneFound>> {
        let v = self.ask(&format!("query($i:ID!){{findScene(id:$i){{...S}}}} {PARTS}"), json!({"i": id}))?;
        Ok(read_scene(&v["findScene"]))
    }
    /// Several scenes by their ids, in one question: in the same order, None where it has none of that id.
    pub fn by_ids(&self, ids: &[String]) -> Result<Vec<Option<SceneFound>>> {
        if ids.is_empty() { return Ok(vec![]); }
        let vars: Vec<String> = (0..ids.len()).map(|i| format!("$i{i}:ID!")).collect();
        let asks: Vec<String> = (0..ids.len()).map(|i| format!("s{i}:findScene(id:$i{i}){{...S}}")).collect();
        let values: serde_json::Map<String, Value> = ids.iter().enumerate().map(|(i, id)| (format!("i{i}"), json!(id))).collect();
        let v = self.ask(&format!("query({}){{{}}} {PARTS}", vars.join(","), asks.join(" ")), Value::Object(values))?;
        Ok((0..ids.len()).map(|i| read_scene(&v[format!("s{i}")])).collect())
    }
    /// A picture a service pointed to. It is usually somewhere else, so this goes without the key.
    pub fn picture(&self, at: &str) -> Result<Vec<u8>> {
        let local = allowed(&self.endpoint)?;
        ensure!(at.starts_with("https://") || local && allowed(at).is_ok_and(|l| l), "odd address for a picture");
        let http = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(30))).https_only(!local).max_redirects(3).user_agent(format!("alcova/{}", env!("CARGO_PKG_VERSION"))).build().new_agent();
        let (mut b, took) = (vec![], std::time::Instant::now());
        http.get(at).call().map_err(|_| anyhow!("the picture can't be loaded"))?.body_mut().as_reader().take(20_000_001).read_to_end(&mut b).map_err(|_| anyhow!("the picture can't be loaded"))?;
        ensure!(b.len() <= 20_000_000, "the picture is over 20 MB");
        tracing::info!("{}: a picture of {} kB {:.2} s", name(&self.endpoint), b.len() / 1000, took.elapsed().as_secs_f64());
        Ok(b)
    }
}

/// Whether an address may get a key: safely encrypted, or this computer itself. Says which.
fn allowed(endpoint: &str) -> Result<bool> {
    let u = url::Url::parse(endpoint).ok().filter(|u| u.host_str().is_some() && u.username().is_empty()).context("that isn't an address")?;
    let local = matches!(u.host(), Some(url::Host::Ipv4(i)) if i.is_loopback());
    ensure!(u.scheme() == "https" || u.scheme() == "http" && local, "the address has to start with https://, or the key could be read on its way");
    Ok(local)
}
pub const KNOWN: [(&str, &str); 3] = [("StashDB", "https://stashdb.org/graphql"), ("ThePornDB", "https://theporndb.net/graphql"), ("FansDB", "https://fansdb.cc/graphql")];
/// Where a person can see a scene at a service: next to its address, the way stash-boxes have it.
/// A performer's page at a service.
pub fn tag_page(endpoint: &str, id: &str) -> Option<String> { page(endpoint, id).map(|p| p.replacen("/scenes/", "/tags/", 1)) }
pub fn person_page(endpoint: &str, id: &str) -> Option<String> { page(endpoint, id).map(|p| p.replacen("/scenes/", "/performers/", 1)) }
pub fn page(endpoint: &str, id: &str) -> Option<String> {
    let base = endpoint.strip_suffix("graphql")?;
    (base.starts_with("https://") || base.starts_with("http://")).then_some(())?;
    (!id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| format!("{base}scenes/{id}"))
}
pub fn name(endpoint: &str) -> String {
    KNOWN.iter().find(|k| k.1 == endpoint).map(|k| k.0.to_string()).or_else(|| Some(url::Url::parse(endpoint).ok()?.host_str()?.to_string())).unwrap_or_else(|| endpoint.into())
}

// Keys -------------------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Default)]
struct Secrets { #[serde(default, skip_serializing_if = "Option::is_none")] stash: Option<String>, #[serde(default)] service: Vec<Secret> }
#[derive(Serialize, Deserialize, Clone)]
struct Secret { endpoint: String, key: String }
#[derive(Serialize, ToSchema)]
pub struct Known {
    #[schema(example = "StashDB")] pub name: String, #[schema(example = "https://stashdb.org/graphql")] pub endpoint: String, /** The key itself is never told */ pub has_key: bool,
    /// Scenes you can see that aren't linked to it yet, in libraries that look things up
    pub unlinked: i64,
    /// Scenes looked up so far, while it is being linked
    pub linking: Option<Progress>,
    /// The last time it was linked, if that can still be undone
    pub linked: Option<Linked>,
}
#[derive(Serialize, ToSchema, Clone, Copy)]
pub struct Progress { pub done: i64, pub of: i64 }
#[derive(Serialize, ToSchema)]
pub struct Linked { /** For `/runs/{id}/undo` */ pub run: i64, pub scenes: i64, pub at: i64 }

static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());
fn load(a: &App) -> Result<Secrets> {
    match std::fs::read_to_string(a.data.join("secrets.toml")) {
        // Not why it can't be read: that would show a line with a key.
        Ok(t) => toml::from_str(&t).map_err(|_| anyhow!("secrets.toml can't be read")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Secrets::default()), Err(e) => Err(e.into()),
    }
}
/// The services with a key, in the order they are asked.
pub fn clients(a: &App) -> Result<Vec<Client>> { Ok(load(a)?.service.iter().map(|s| Client::new(&s.endpoint, &s.key)).collect()) }
pub fn all(a: &App) -> Result<Vec<Known>> {
    let have = load(a)?.service;
    let known = |endpoint: &str, has_key| Known { name: name(endpoint), endpoint: endpoint.into(), has_key, unlinked: 0, linking: None, linked: None };
    Ok(have.iter().map(|s| known(&s.endpoint, true)).chain(KNOWN.iter().filter(|k| !have.iter().any(|s| s.endpoint == k.1)).map(|k| known(k.1, false))).collect())
}
/// Keeps a key that works, or forgets it.
pub fn set_key(a: &App, endpoint: &str, key: Option<&str>) -> Result<()> {
    if let Some(k) = key { try_key(endpoint, k)?; }
    keep_key(a, endpoint, key)
}
/// Whether a service takes this key.
pub fn try_key(endpoint: &str, key: &str) -> Result<()> {
    allowed(endpoint)?;
    ensure!(!key.is_empty() && key.len() < 4000 && key.bytes().all(|b| b.is_ascii_graphic()), "that isn't a key");
    Client::new(endpoint, key).check()
}
/// Keeps a key that was tried, or forgets it.
pub fn keep_key(a: &App, endpoint: &str, key: Option<&str>) -> Result<()> {
    let _one = ONE.lock().unwrap();
    let mut s = load(a)?;
    let at = s.service.iter().position(|s| s.endpoint == endpoint);
    match (at, key) {
        (Some(i), Some(k)) => s.service[i].key = k.into(),
        (Some(i), None) => { s.service.remove(i); }
        // Someone may have put the others in order already, so a new one goes last.
        (None, Some(k)) => s.service.push(Secret { endpoint: endpoint.into(), key: k.into() }),
        (None, None) => return Ok(()),
    }
    save(a, &s)
}
/// The API key of the connected Stash.
pub fn stash_key(a: &App) -> Result<Option<String>> { Ok(load(a)?.stash) }
pub fn set_stash_key(a: &App, key: Option<&str>) -> Result<()> {
    let _one = ONE.lock().unwrap();
    let mut s = load(a)?;
    if s.stash.as_deref() == key { return Ok(()); }
    s.stash = key.map(String::from);
    save(a, &s)
}
/// Puts the services with a key in this order. Those not named keep theirs, after them.
pub fn reorder(a: &App, endpoints: &[String]) -> Result<()> {
    let _one = ONE.lock().unwrap();
    let mut s = load(a)?;
    s.service.sort_by_key(|x| endpoints.iter().position(|e| *e == x.endpoint).unwrap_or(usize::MAX));
    save(a, &s)
}
fn save(a: &App, s: &Secrets) -> Result<()> {
    let (to, part) = (a.data.join("secrets.toml"), a.data.join("secrets.part"));
    let _ = std::fs::remove_file(&part);
    system::write_secret(&part, toml::to_string(s)?.as_bytes())?;
    Ok(std::fs::rename(part, to)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn what_services_say_becomes_ours() {
        let p = read_person(&json!({"id": "p", "name": " Ada Example ", "gender": "FEMALE", "birth_date": "1990-05-00", "ethnicity": "MIDDLE_EASTERN", "eye_color": "BLUE", "breast_type": "NA", "height": 170, "measurements": {"band_size": 34, "cup_size": "C", "waist": 25, "hip": 36},
            "career_start_year": 2012, "tattoos": [{"location": "Left arm", "description": "a bird"}, {"location": "Back", "description": null}], "piercings": null, "urls": [{"url": "https://a.example"}, {"url": "javascript:alert(1)"}],
            "images": [{"url": "https://x/wide", "width": 900, "height": 300}, {"url": "https://x/tall", "width": 300, "height": 900}], "aliases": ["Ada", ""], "merged_ids": ["old"]})).unwrap();
        assert_eq!((p.name.as_str(), p.birthdate.as_deref(), p.ethnicity.as_deref(), p.eye_color.as_deref(), p.breast_type.as_deref(), p.measurements.as_deref()), ("Ada Example", Some("1990-05"), Some("Middle Eastern"), Some("Blue"), None, Some("34C-25-36")));
        assert_eq!((p.tattoos.as_deref(), p.piercings, p.career_start.as_deref(), p.links.len(), p.picture.as_deref(), p.aliases.len()), (Some("Left arm, a bird; Back"), None, Some("2012"), 1, Some("https://x/tall"), 1));
        let s = read_scene(&json!({"id": "s", "title": "", "date": "soon", "images": [{"url": "https://x/small", "width": 10, "height": 5}, {"url": "https://x/large", "width": 1000, "height": 500}], "studio": {"id": "t", "name": "T", "parent": null}, "fingerprints": [{"algorithm": "PHASH", "hash": "ff", "duration": 0}]})).unwrap();
        assert_eq!((s.title, s.date, s.cover.as_deref(), s.studio.unwrap().name.as_str(), s.prints[0].duration), (None, None, Some("https://x/large"), "T", None));
        assert!(read_scene(&json!({"title": "no id"})).is_none() && read_scene(&Value::Null).is_none());
        assert_eq!(read_person(&json!({"id": "q", "name": "Q", "measurements": {"band_size": 32, "cup_size": "B", "waist": null, "hip": null}})).unwrap().measurements.as_deref(), Some("32B"));
    }
    #[test]
    fn keys_only_go_where_nobody_can_read_along() {
        assert_eq!((page("https://stashdb.org/graphql", "a-1_b"), page("https://stashdb.org/graphql", "a/../x"), page("https://x.example/api", "a"), page("ftp://x/graphql", "a")), (Some("https://stashdb.org/scenes/a-1_b".into()), None, None, None));
        for (at, ok) in [("https://stashdb.org/graphql", Some(false)), ("http://127.0.0.1:9/graphql", Some(true)), ("http://stashdb.org/graphql", None), ("http://127.0.0.1.example.com/", None), ("https://me:word@stashdb.org/", None), ("file:///etc/passwd", None), ("stashdb", None)] { assert_eq!(allowed(at).ok(), ok, "{at}"); }
        assert_eq!((name("https://fansdb.cc/graphql"), name("https://box.example/graphql"), name("?")), ("FansDB".into(), "box.example".into(), "?".into()));
        assert!(Client::new("https://stashdb.org/graphql", "k").picture("http://127.0.0.1/x").is_err(), "a service can't make us look at home");
    }
}
