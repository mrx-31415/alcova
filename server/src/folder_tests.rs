//! Moving the files Alcova makes: nothing is lost on the way, and a disk that is off isn't an empty folder.
use crate::folders::{self, Kind};
use crate::tests::{Client, library};
use crate::{App, serve, work};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::Arc;

fn put(p: PathBuf, text: &str) { std::fs::create_dir_all(p.parent().unwrap()).unwrap(); std::fs::write(p, text).unwrap(); }
fn text(p: impl AsRef<Path>) -> Option<String> { std::fs::read_to_string(p).ok() }
/// A data folder with one file of everything, and an empty folder on "another disk".
fn start(t: &Path) -> (Arc<App>, PathBuf, PathBuf) {
    let (data, disk) = (t.join("data"), t.join("disk"));
    std::fs::create_dir_all(&data).unwrap();
    std::fs::create_dir_all(&disk).unwrap();
    let a = library(&data, 5);
    for d in FILES { put(data.join(d.0), d.0); }
    (a, data, disk)
}
const FILES: [(&str, &str); 7] = [("cache/previews/ab/abc.mp4", "previews/ab/abc.mp4"), ("cache/sprites/ab/abc.jpg", "sprites/ab/abc.jpg"), ("cache/moments/ab/abc-1.mp4", "moments/ab/abc-1.mp4"), ("cache/pictures/ab/abc-480.webp", "small/pictures/ab/abc-480.webp"), ("cache/sized/ab/abc-480.webp", "small/sized/ab/abc-480.webp"), ("pictures/ab/abcd", "pictures/ab/abcd"), ("archive/stash-1.sqlite", "archive/stash-1.sqlite")];
async fn set(a: &Arc<App>, b: Value) -> Value { let r = Client::signed_in(a, "One").await.ask("PUT", "/folders", Some(b)).await; assert_eq!(r.status, 200, "{}", r.json()); r.json() }
async fn now(a: &Arc<App>) -> Value { Client::signed_in(a, "One").await.ask("GET", "/folders", None).await.json() }
fn moved(a: &Arc<App>) { work::finish_kind(a, "folders"); }

#[tokio::test(flavor = "multi_thread")]
async fn everything_moves_to_one_folder_then_one_kind_elsewhere_and_all_of_it_back() {
    let t = tempfile::tempdir().unwrap();
    let (a, data, disk) = start(t.path());
    let old = std::fs::metadata(data.join("cache/moments/ab/abc-1.mp4")).unwrap().modified().unwrap();
    let r = set(&a, json!({"all": disk})).await;
    assert_eq!(r["moving"]["state"], "waiting");
    assert!(data.join("pictures/ab/abcd").exists() && a.folders.path("pictures") == data.join("pictures"), "used from the old place until it is moved");
    moved(&a);
    for (home, there) in FILES { assert_eq!((text(disk.join(there)).as_deref(), data.join(home).exists()), (Some(home), false), "{home}"); }
    assert_eq!(std::fs::metadata(disk.join("moments/ab/abc-1.mp4")).unwrap().modified().unwrap(), old, "small pictures are named after the time of what they are of");
    assert_eq!(a.folders.at_home(&disk.join("moments/ab/abc-1.jpg")), data.join("cache/moments/ab/abc-1.jpg"));
    assert!(text(data.join("config.toml")).unwrap().contains(&format!("all = \"{}\"", disk.display())) && data.join("alcova.db").exists());
    let r = now(&a).await;
    assert!(r["moving"].is_null() && r["folders"].as_array().unwrap().iter().all(|f| f["chosen"] == true && f["problem"].is_null() && f["room"].as_u64() > Some(0)), "{r}");
    // One kind on a disk of its own, which is remembered over a restart.
    let own = t.path().join("own");
    set(&a, json!({"all": disk, "previews": own})).await;
    moved(&a);
    assert!(own.join("previews/ab/abc.mp4").exists() && !disk.join("previews").exists() && disk.join("pictures/ab/abcd").exists());
    drop(a);
    let a = App::open(&data, serve::Config::default(), false).unwrap();
    assert_eq!((a.folders.path("cache/previews"), a.folders.path("pictures")), (own.join("previews"), disk.join("pictures")));
    let sizes = Client::signed_in(&a, "One").await.ask("GET", "/folders/sizes", None).await.json();
    assert_eq!((&sizes[0]["kind"], &sizes[0]["files"]), (&json!("previews"), &json!(3)));
    set(&a, json!({})).await;
    moved(&a);
    for (home, _) in FILES { assert_eq!(text(data.join(home)).as_deref(), Some(home)); }
    assert!(disk.is_dir() && std::fs::read_dir(&disk).unwrap().next().is_none(), "the chosen folder stays, with nothing of ours in it");
    assert!(!text(data.join("config.toml")).unwrap().contains("all ="));
}

#[tokio::test(flavor = "multi_thread")]
async fn a_disk_that_is_off_is_not_an_empty_folder() {
    let t = tempfile::tempdir().unwrap();
    let (a, data, disk) = start(t.path());
    set(&a, json!({"all": disk})).await;
    moved(&a);
    drop(a);
    // As when a network disk isn't there: its folder is, and is empty.
    let off = t.path().join("off");
    std::fs::rename(&disk, &off).unwrap();
    std::fs::create_dir(&disk).unwrap();
    let a = App::open(&data, serve::Config::default(), false).unwrap();
    assert!(now(&a).await["folders"].as_array().unwrap().iter().all(|f| f["problem"].is_string()));
    assert!(a.folders.hold(Kind::Pictures).is_err() && !a.folders.can_make() && crate::visual::tidy(&a).is_err());
    a.db.write(|c| work::add(c, &work::pictures(1, 50)).map(drop)).unwrap();
    assert!(!work::one(&a, "pictures"), "it waits, and doesn't fail");
    assert_eq!(work::make_missing(&a).unwrap(), 0);
    assert!(std::fs::read_dir(&disk).unwrap().next().is_none(), "nothing is written where the disk would be");
    let me = Client::signed_in(&a, "One").await;
    let r = me.ask("PUT", "/folders", Some(json!({}))).await;
    assert!(r.status == 400 && r.json()["error"]["message"].as_str().unwrap().contains("can’t be reached"), "{}", r.json());
    // It is back.
    std::fs::remove_dir(&disk).unwrap();
    std::fs::rename(&off, &disk).unwrap();
    let b = App::open(&data, serve::Config::default(), false).unwrap();
    assert!(b.folders.can_make() && b.folders.path("pictures").join("ab/abcd").exists());
    // Or it broke: Alcova goes on without it, and leaves it alone.
    std::fs::rename(&disk, &off).unwrap();
    let r = Client::signed_in(&b, "One").await.ask("POST", "/folders/without", None).await.json();
    assert!(r["folders"].as_array().unwrap().iter().all(|f| f["chosen"] == false && f["problem"].is_null()), "{r}");
    assert!(b.folders.can_make() && r["set"]["all"].is_null() && off.join("pictures/ab/abcd").exists());
    // Found again later: what was on it is still there after moving to it, also what the data folder doesn't have.
    std::fs::rename(&off, &disk).unwrap();
    put(data.join("pictures/cd/cdef"), "new");
    set(&b, json!({"all": disk})).await;
    moved(&b);
    assert!(disk.join("pictures/ab/abcd").exists() && text(disk.join("pictures/cd/cdef")).as_deref() == Some("new"));
}

#[tokio::test(flavor = "multi_thread")]
async fn folders_that_wont_do_are_refused_and_nothing_changes() {
    let t = tempfile::tempdir().unwrap();
    let (a, data, disk) = start(t.path());
    let videos = t.path().join("videos");
    put(videos.join("made/v.mp4"), "");
    a.db.write(|c| Ok(c.execute("UPDATE roots SET path=?1 WHERE id=(SELECT min(id) FROM roots)", [videos.to_str()])?)).unwrap();
    put(t.path().join("full/pictures/mine.jpg"), "mine");
    put(t.path().join("theirs/.alcova"), "another");
    let me = Client::signed_in(&a, "One").await;
    for (p, why) in [("relative".into(), "whole path"), (data.join("cache").display().to_string(), "data folder"), (videos.join("made").display().to_string(), "library"), (t.path().join("full").display().to_string(), "already"), (t.path().join("theirs").display().to_string(), "Another Alcova"), (t.path().join("no/such").display().to_string(), "can’t be made"), (videos.join("made/v.mp4").display().to_string(), "isn’t a folder")] {
        let r = me.ask("PUT", "/folders", Some(json!({"pictures": p}))).await;
        assert!(r.status == 400 && r.json()["error"]["message"].as_str().unwrap().contains(why) && r.json()["error"]["field"] == "pictures", "{p}: {}", r.json());
    }
    assert!(!text(data.join("config.toml")).unwrap().contains("[folders]") && data.join("pictures/ab/abcd").exists() && text(t.path().join("full/pictures/mine.jpg")).is_some());
    // The same folder by another way would be copied onto itself, and then deleted.
    #[cfg(unix)]
    {
        std::os::unix::fs::symlink(data.join("pictures"), disk.join("pictures")).unwrap();
        std::fs::write(disk.join(".alcova"), a.db.setting::<String>("folders_id").unwrap().unwrap()).unwrap();
        set(&a, json!({"pictures": disk})).await;
        moved(&a);
        let r = now(&a).await;
        assert!(r["moving"]["state"] == "failed" && r["moving"]["error"].as_str().unwrap().contains("the same folder"), "{r}");
        assert!(data.join("pictures/ab/abcd").exists());
        assert_eq!(a.folders.path("pictures"), data.join("pictures"));
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_folder_written_in_the_file_is_followed_and_moving_can_be_stopped() {
    let t = tempfile::tempdir().unwrap();
    let (a, data, disk) = start(t.path());
    let file = data.join("config.toml");
    std::fs::write(&file, format!("{}\n[folders]\npictures = '{}'\n", text(&file).unwrap(), disk.display())).unwrap();
    folders::follow(&a).unwrap();
    let me = Client::signed_in(&a, "One").await;
    assert_eq!(me.ask("PUT", "/folders", Some(json!({}))).await.status, 400, "one at a time");
    let r = me.ask("DELETE", "/folders", None).await.json();
    assert!(r["moving"].is_null() && r["set"]["pictures"].is_null() && data.join("pictures/ab/abcd").exists(), "{r}");
    folders::follow(&a).unwrap();
    assert!(!work::one(&a, "folders"), "it was stopped, so it doesn't begin again");
    set(&a, json!({"pictures": disk})).await;
    // Someone who looks at a picture holds nothing up, and nobody writes while it changes.
    moved(&a);
    assert!(disk.join("pictures/ab/abcd").exists() && !data.join("pictures").exists() && data.join("cache/previews/ab/abc.mp4").exists());
    assert_eq!(me.ask("GET", "/config", None).await.json()["restart"], false);
}
