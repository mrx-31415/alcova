//! The database file: opening it, and bringing it up to date. Changes to the tables are numbered steps that run at
//! start-up, after a copy of the old file was made.
use anyhow::{Context, Result, ensure};
use rusqlite::{Connection, OpenFlags, OptionalExtension, Transaction, TransactionBehavior};
use serde::{Serialize, de::DeserializeOwned};
use std::path::{Path, PathBuf};
use std::panic::Location;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant};

const STEPS: &[&str] = &[include_str!("../migrations/001.sql"), include_str!("../migrations/002.sql"), include_str!("../migrations/003.sql"), include_str!("../migrations/004.sql"), include_str!("../migrations/005.sql"), include_str!("../migrations/006.sql"), include_str!("../migrations/007.sql"), include_str!("../migrations/008.sql"), include_str!("../migrations/009.sql"), include_str!("../migrations/010.sql"), include_str!("../migrations/011.sql"), include_str!("../migrations/012.sql"), include_str!("../migrations/013.sql"), include_str!("../migrations/014.sql"), include_str!("../migrations/015.sql"), include_str!("../migrations/016.sql"), include_str!("../migrations/017.sql"), include_str!("../migrations/018.sql"), include_str!("../migrations/019.sql"), include_str!("../migrations/020.sql"), include_str!("../migrations/021.sql"), include_str!("../migrations/022.sql"), include_str!("../migrations/023.sql"), include_str!("../migrations/024.sql"), include_str!("../migrations/025.sql"), include_str!("../migrations/026.sql"), include_str!("../migrations/027.sql"), include_str!("../migrations/028.sql"), include_str!("../migrations/029.sql"), include_str!("../migrations/030.sql"), include_str!("../migrations/031.sql"), include_str!("../migrations/032.sql"), include_str!("../migrations/033.sql"), include_str!("../migrations/034.sql"), include_str!("../migrations/035.sql"), include_str!("../migrations/036.sql"), include_str!("../migrations/037.sql"), include_str!("../migrations/038.sql"), include_str!("../migrations/039.sql"), include_str!("../migrations/040.sql"), include_str!("../migrations/041.sql"), include_str!("../migrations/042.sql"), include_str!("../migrations/043.sql"), include_str!("../migrations/044.sql")];

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Who waits to write. Someone who pressed something goes before work in the background, which mostly has much to write.
#[derive(Default)]
struct Line { now: Mutex<Waits>, moved: Condvar }
#[derive(Default)]
struct Waits { /** Where the code is that writes now */ writes: Option<&'static Location<'static>>, /** How many people wait */ people: usize }
/// So long the background lets people go first. After that it is anyone's turn, so it always gets on.
const PATIENCE: Duration = Duration::from_secs(5);
/// Waiting and writing for so long are told in the log.
const WAITED: Duration = Duration::from_millis(250);
const WROTE: Duration = Duration::from_secs(1);
struct Turn<'a> { line: &'a Line, at: &'static Location<'static>, from: Instant }
impl Line {
    fn lock(&self) -> MutexGuard<'_, Waits> { self.now.lock().unwrap_or_else(|e| e.into_inner()) }
    fn turn(&self, at: &'static Location<'static>) -> Turn<'_> {
        let (from, person) = (Instant::now(), crate::timing::for_a_person());
        let mut n = self.lock();
        let ahead = n.writes;
        if person { n.people += 1; }
        while n.writes.is_some() || !person && n.people > 0 && from.elapsed() < PATIENCE {
            n = self.moved.wait_timeout(n, Duration::from_secs(1)).unwrap_or_else(|e| e.into_inner()).0;
        }
        if person { n.people -= 1; }
        n.writes = Some(at);
        drop(n);
        let waited = from.elapsed();
        crate::timing::waited(waited);
        if person && waited >= WAITED && let Some(l) = ahead { tracing::info!("Someone's change waited {:.1} s for what {}:{} wrote", waited.as_secs_f64(), l.file(), l.line()); }
        Turn { line: self, at, from: Instant::now() }
    }
}
impl Drop for Turn<'_> {
    fn drop(&mut self) {
        self.line.lock().writes = None;
        self.line.moved.notify_all();
        let took = self.from.elapsed();
        if took >= WROTE { tracing::info!("{}:{} wrote for {:.1} s, and nothing else could meanwhile", self.at.file(), self.at.line(), took.as_secs_f64()); }
    }
}

/// One connection that writes, so writes queue here instead of fighting over the file, and a few that only read and
/// never wait for it.
pub struct Db { path: PathBuf, line: Line, writer: Mutex<Timed>, readers: Mutex<Vec<Timed>>, timed: AtomicBool }

/// A connection, and whether it tells `timing` how long every question takes. It finds out at its next use that this was
/// switched, as it can be busy for long.
struct Timed { c: Connection, tells: bool }
impl Timed {
    fn follow(&mut self, timed: bool) -> Result<&mut Connection> {
        if self.tells != timed { crate::timing::listen(&mut self.c, timed)?; self.tells = timed; }
        Ok(&mut self.c)
    }
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let mut c = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        c.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=5000; PRAGMA cache_size=-32000;")?;
        upgrade(&mut c, Some(path))?;
        // Going through many things field by field takes more than the usual 16 at once, and then none would ever be ready.
        c.set_prepared_statement_cache_capacity(128);
        Ok(Self { path: path.into(), line: Line::default(), writer: Mutex::new(Timed { c, tells: false }), readers: Mutex::default(), timed: AtomicBool::new(false) })
    }
    #[cfg(test)]
    pub fn people_in_line(&self) -> usize { self.line.lock().people }
    /// Whether `timing` is told how long every question takes, from the next one on.
    pub fn time(&self, on: bool) { self.timed.store(on, Relaxed); }
    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let ready = self.readers.lock().unwrap().pop();
        let mut c = match ready {
            Some(c) => c,
            None => {
                let c = read_only(&self.path)?;
                c.execute_batch("PRAGMA busy_timeout=5000; PRAGMA cache_size=-32000; PRAGMA mmap_size=268435456;")?;
                c.set_prepared_statement_cache_capacity(64);
                Timed { c, tells: false }
            }
        };
        let out = f(c.follow(self.timed.load(Relaxed))?);
        let mut pool = self.readers.lock().unwrap();
        if pool.len() < 8 { pool.push(c); }
        out
    }
    /// Like `write`, with another database beside ours as `n`, only to read. SQLite attaches outside a transaction.
    #[track_caller]
    pub fn write_beside<T>(&self, other: &Path, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        let _turn = self.line.turn(Location::caller());
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let c = w.follow(self.timed.load(Relaxed))?;
        let at = crate::system::in_address(other.to_str().context("a folder name that isn't readable text")?);
        c.execute("ATTACH ?1 AS n", [format!("file:{at}?mode=ro")])?;
        // It may write a whole library, which otherwise goes to disk and back again and again.
        let _ = c.execute_batch("PRAGMA main.cache_size=-128000");
        let out = (|| { let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?; let out = f(&tx)?; tx.commit()?; Ok(out) })();
        c.flush_prepared_statement_cache();
        let _ = c.execute_batch("DETACH n; PRAGMA main.cache_size=-32000; PRAGMA shrink_memory;");
        out
    }
    /// Everything in `f` happens, or nothing does.
    #[track_caller]
    pub fn write<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        // After a panic in an earlier write its transaction was rolled back, so the connection is fine.
        let _turn = self.line.turn(Location::caller());
        let mut w = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let c = w.follow(self.timed.load(Relaxed))?;
        let tx = c.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }
    pub fn setting<T: DeserializeOwned>(&self, name: &str) -> Result<Option<T>> {
        let v: Option<String> = self.read(|c| Ok(c.query_row("SELECT value FROM server_settings WHERE name=?1", [name], |r| r.get(0)).optional()?))?;
        v.map(|v| Ok(serde_json::from_str(&v)?)).transpose()
    }
}
/// A setting, read inside a transaction.
pub fn setting_in<T: DeserializeOwned>(c: &Connection, name: &str) -> Result<Option<T>> {
    let v: Option<String> = c.query_row("SELECT value FROM server_settings WHERE name=?1", [name], |r| r.get(0)).optional()?;
    v.map(|v| Ok(serde_json::from_str(&v)?)).transpose()
}
pub fn set_setting(c: &Connection, name: &str, value: &impl Serialize) -> Result<()> {
    c.execute("INSERT INTO server_settings VALUES(?1,?2) ON CONFLICT DO UPDATE SET value=excluded.value", (name, serde_json::to_string(value)?))?;
    Ok(())
}

/// Runs the steps this database hasn't had, each completely or not at all.
pub fn upgrade(c: &mut Connection, path: Option<&Path>) -> Result<()> {
    let have: usize = c.query_row("PRAGMA user_version", [], |r| r.get::<_, i64>(0))?.try_into()?;
    ensure!(have <= STEPS.len(), "this database was made by a newer Alcova (step {have}, this one knows {})", STEPS.len());
    if have == STEPS.len() {
        return Ok(());
    }
    if let (Some(path), true) = (path, have > 0) {
        copy(c, &path.with_extension(format!("before-step-{}.db", have + 1)))?;
    }
    for (i, step) in STEPS.iter().enumerate().skip(have) {
        let tx = c.transaction()?;
        tx.execute_batch(step).with_context(|| format!("database step {}", i + 1))?;
        tx.pragma_update(None, "user_version", i as i64 + 1)?;
        tx.commit()?;
    }
    Ok(())
}

/// A complete copy of an open database, also while others use it. It only gets its name once it's finished.
pub fn copy(c: &Connection, to: &Path) -> Result<()> {
    let part = PathBuf::from(format!("{}.part", to.display()));
    let _ = std::fs::remove_file(&part);
    let mut out = Connection::open(&part)?;
    rusqlite::backup::Backup::new(c, &mut out)?.run_to_completion(2000, std::time::Duration::ZERO, None)?;
    // A copy of a database in WAL mode would otherwise need two more files beside it.
    out.execute_batch("PRAGMA journal_mode=DELETE")?;
    out.close().map_err(|(_, e)| e)?;
    std::fs::rename(&part, to)?;
    Ok(())
}

/// Opens somebody else's database without any way to change it.
pub fn read_only(path: &Path) -> Result<Connection> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let c = Connection::open_with_flags(path, flags).with_context(|| format!("opening {}", path.display()))?;
    // Stash's kind of database wants to put files beside it even to be read, which a folder shared read-only refuses.
    let Err(rusqlite::Error::SqliteFailure(e, _)) = c.query_row("SELECT count(*) FROM sqlite_schema", [], |_| Ok(())) else { return Ok(c) };
    if !matches!(e.code, rusqlite::ErrorCode::ReadOnly | rusqlite::ErrorCode::CannotOpen) { return Ok(c) }
    let mut log = path.as_os_str().to_owned();
    log.push("-wal");
    anyhow::ensure!(std::fs::metadata(&log).map_or(0, |m| m.len()) == 0, "its latest changes are still in a file beside it, which can't be read from a folder that is read-only. Stop Stash, so it puts them in, or let Alcova write in that folder");
    // All of it is in this one file, and it is read as it is now.
    let name = path.to_string_lossy().replace('%', "%25").replace('?', "%3f").replace('#', "%23");
    Connection::open_with_flags(format!("file:{name}?immutable=1"), flags | OpenFlags::SQLITE_OPEN_URI).with_context(|| format!("opening {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Someone who comes last still goes first, and what waits in the background gets its turn after that.
    #[test]
    fn people_write_before_what_waits_in_the_background() {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("x.db")).unwrap();
        let order = Mutex::new(vec![]);
        std::thread::scope(|s| {
            let (go, wait) = std::sync::mpsc::channel::<()>();
            let (began, begins) = std::sync::mpsc::channel();
            let (db, order) = (&db, &order);
            s.spawn(move || db.write(|_| { began.send(()).unwrap(); wait.recv()?; order.lock().unwrap().push("first"); Ok(()) }).unwrap());
            begins.recv().unwrap();
            for _ in 0..3 { s.spawn(move || db.write(|_| { order.lock().unwrap().push("background"); Ok(()) }).unwrap()); }
            std::thread::sleep(Duration::from_millis(100));
            s.spawn(move || crate::timing::as_a_person(|| db.write(|_| { order.lock().unwrap().push("person"); Ok(()) }).unwrap()));
            while db.people_in_line() == 0 { std::thread::sleep(Duration::from_millis(5)); }
            go.send(()).unwrap();
        });
        assert_eq!(*order.lock().unwrap(), ["first", "person", "background", "background", "background"]);
    }
    /// Something that goes wrong while it writes doesn't keep the others waiting for ever.
    #[test]
    fn a_write_that_panics_gives_its_turn_back() {
        let t = tempfile::tempdir().unwrap();
        let db = Db::open(&t.path().join("x.db")).unwrap();
        assert!(std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| db.write::<()>(|_| panic!("made up")))).is_err());
        assert!(db.write::<()>(|_| anyhow::bail!("made up")).is_err());
        assert_eq!(db.write(|_| Ok(7)).unwrap(), 7);
    }

    #[cfg(unix)]
    #[test]
    fn a_database_in_a_folder_that_is_read_only_can_be_read() {
        use std::os::unix::fs::PermissionsExt;
        let t = tempfile::tempdir().unwrap();
        let dir = t.path().join("50% of #1?");
        std::fs::create_dir(&dir).unwrap();
        let (p, may) = (dir.join("a.sqlite"), |m| std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(m)).unwrap());
        let c = Connection::open(&p).unwrap();
        c.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE t(x); INSERT INTO t VALUES(7)").unwrap();
        let read = || read_only(&p).and_then(|c| Ok(c.query_row("SELECT x FROM t", [], |r| r.get::<_, i64>(0))?));
        assert_eq!(read().unwrap(), 7);
        // Left behind by a program that was killed: what is in the file alone would be old.
        let log = std::fs::read(dir.join("a.sqlite-wal")).unwrap();
        drop(c);
        std::fs::write(dir.join("a.sqlite-wal"), log).unwrap();
        may(0o555);
        let killed = read();
        may(0o755);
        std::fs::remove_file(dir.join("a.sqlite-wal")).unwrap();
        may(0o555);
        let stopped = read();
        may(0o755);
        // Whoever runs as root may write there all the same.
        if std::fs::File::open("/etc/shadow").is_err() { assert!(killed.unwrap_err().to_string().contains("Stop Stash")); }
        assert_eq!(stopped.unwrap(), 7);
    }

    #[test]
    fn steps_run_once_and_newer_files_are_refused() {
        let t = tempfile::tempdir().unwrap();
        let p = t.path().join("a.db");
        let mut c = Connection::open(&p).unwrap();
        upgrade(&mut c, Some(&p)).unwrap();
        c.execute("INSERT INTO tags(id,name,created_at,updated_at) VALUES(1,'x',0,0)", []).unwrap();
        upgrade(&mut c, Some(&p)).unwrap();
        assert_eq!(c.query_row("SELECT count(*) FROM tags", [], |r| r.get::<_, i64>(0)).unwrap(), 1);
        copy(&c, &t.path().join("b.db")).unwrap();
        assert_eq!(read_only(&t.path().join("b.db")).unwrap().query_row("SELECT name FROM tags", [], |r| r.get::<_, String>(0)).unwrap(), "x");
        c.pragma_update(None, "user_version", 99).unwrap();
        assert!(upgrade(&mut c, Some(&p)).is_err());
    }

    #[test]
    fn upgrading_preserves_queued_jobs_and_never_reuses_their_ids() {
        let mut c = Connection::open_in_memory().unwrap();
        for step in &STEPS[..9] { c.execute_batch(step).unwrap(); }
        c.pragma_update(None, "user_version", 9).unwrap();
        c.execute("INSERT INTO jobs(id,kind,item,state,attempts,created_at,error) VALUES(41,'pictures',3,'failed',3,0,'broken')", []).unwrap();
        upgrade(&mut c, None).unwrap();
        let job = c.query_row("SELECT item,state,attempts,error FROM jobs WHERE id=41", [], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, String>(3)?))).unwrap();
        assert_eq!(job, (3, "failed".into(), 3, "broken".into()));
        c.execute_batch("DELETE FROM jobs; INSERT INTO jobs(kind,item,created_at) VALUES('pictures',7,0)").unwrap();
        assert!(c.last_insert_rowid() > 41);
    }

    /// Rows by kind have no foreign key, so every table with a `kind` has to be cleared by the triggers.
    #[test]
    fn removing_something_leaves_nothing_behind() {
        let mut c = Connection::open_in_memory().unwrap();
        upgrade(&mut c, None).unwrap();
        c.execute_batch("PRAGMA foreign_keys=ON; UPDATE sqlite_sequence SET seq=10 WHERE name='profiles'; INSERT INTO people(id,name,role,created_at) VALUES(1,'a','admin',0)").unwrap();
        let tables: Vec<String> = c.prepare("SELECT m.name FROM sqlite_master m JOIN pragma_table_info(m.name) i WHERE m.type='table' AND i.name='item' AND m.name<>'changes'").unwrap().query_map([], |r| r.get(0)).unwrap().map(|r| r.unwrap()).collect();
        assert!(tables.len() >= 8, "{tables:?}");
        for (kind, table) in [("scene", "scenes"), ("performer", "performers"), ("studio", "studios"), ("tag", "tags")] {
            let name = if kind == "scene" { "title" } else { "name" };
            c.execute_batch(&format!(
                "INSERT INTO {table}(id,{name},created_at,updated_at) VALUES(7,'n',0,0);
                 INSERT INTO aliases VALUES('{kind}',7,'x'); INSERT INTO links VALUES('{kind}',7,0,'u'); INSERT INTO external_ids VALUES('{kind}',7,'s','i',0);
                 INSERT INTO custom_fields VALUES('{kind}',7,'f',1); INSERT INTO sources VALUES('{kind}',7,'f','s',0); INSERT INTO ratings VALUES(11,'{kind}',7,50);
                 INSERT INTO favorites VALUES(11,'{kind}',7); INSERT INTO matches(kind,item,service,external_id,score,data,at) VALUES('{kind}',7,'s','i',1,'{{}}',0);
                 DELETE FROM {table} WHERE id=7;")).unwrap();
            for t in &tables {
                assert_eq!(c.query_row(&format!("SELECT count(*) FROM {t}"), [], |r| r.get::<_, i64>(0)).unwrap(), 0, "{t} keeps rows of a {kind}");
            }
        }
    }
}
