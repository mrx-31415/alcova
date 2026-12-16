//! SQLite access: one writer connection (so writes queue in-process instead of fighting over the
//! file lock) and a small pool of read-only connections that never block behind it (WAL).
use anyhow::{Context, Result};
use rusqlite::{Connection, OpenFlags, Transaction, TransactionBehavior};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

pub const SCHEMA: &str = include_str!("schema.sql");

pub struct Db {
    path: PathBuf,
    writer: Mutex<Connection>,
    readers: Mutex<Vec<Connection>>,
    /// Bumped whenever scenes change, which invalidates cached query results.
    version: AtomicU64,
}

impl Db {
    pub fn open(path: &Path) -> Result<Self> {
        let writer = Connection::open(path).with_context(|| format!("opening {}", path.display()))?;
        writer.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=NORMAL; PRAGMA foreign_keys=ON;
             PRAGMA busy_timeout=5000; PRAGMA cache_size=-32000;",
        )?;
        writer.execute_batch(SCHEMA)?;
        Ok(Self {
            path: path.into(),
            writer: Mutex::new(writer),
            readers: Mutex::new(Vec::new()),
            version: AtomicU64::new(1),
        })
    }

    pub fn read<T>(&self, f: impl FnOnce(&Connection) -> Result<T>) -> Result<T> {
        let pooled = self.readers.lock().unwrap().pop();
        let conn = match pooled {
            Some(c) => c,
            None => {
                let c = Connection::open_with_flags(
                    &self.path,
                    OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
                )?;
                c.execute_batch(
                    "PRAGMA busy_timeout=5000; PRAGMA cache_size=-32000; PRAGMA mmap_size=268435456;",
                )?;
                c.set_prepared_statement_cache_capacity(64);
                c
            }
        };
        let out = f(&conn);
        let mut pool = self.readers.lock().unwrap();
        if pool.len() < 8 {
            pool.push(conn);
        }
        out
    }

    /// Runs `f` in one transaction: it commits on Ok and rolls back on Err.
    pub fn write<T>(&self, f: impl FnOnce(&Transaction) -> Result<T>) -> Result<T> {
        // A panic inside an earlier write rolled its transaction back, so the connection is fine.
        let mut conn = self.writer.lock().unwrap_or_else(|e| e.into_inner());
        let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let out = f(&tx)?;
        tx.commit()?;
        Ok(out)
    }

    pub fn version(&self) -> u64 {
        self.version.load(Ordering::Acquire)
    }
    pub fn library_changed(&self) {
        self.version.fetch_add(1, Ordering::AcqRel);
    }
}

pub fn now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_secs() as i64
}

/// Recomputes the columns on `scenes` that are copied from its primary file and markers.
pub fn refresh_scene(conn: &Connection, scene: i64) -> Result<()> {
    conn.prepare_cached(
        "UPDATE scenes SET (duration,height,size,path) = (SELECT f.duration,f.height,f.size,
            CASE WHEN d.path='' THEN f.name ELSE d.path||'/'||f.name END
            FROM files f JOIN folders d ON d.id=f.folder_id WHERE f.id=scenes.file_id),
         marker_count=(SELECT count(*) FROM markers WHERE scene_id=scenes.id)
         WHERE id=?1",
    )?
    .execute([scene])?;
    conn.prepare_cached("DELETE FROM scenes_fts WHERE rowid=?1")?.execute([scene])?;
    conn.prepare_cached(&format!("{FTS_FILL} WHERE s.id=?1"))?.execute([scene])?;
    Ok(())
}

pub const FTS_FILL: &str = "INSERT INTO scenes_fts(rowid,title,performers,studio,path,details)
    SELECT s.id, coalesce(s.title,''),
      coalesce((SELECT group_concat(p.name,' ') FROM scene_performers sp JOIN performers p ON p.id=sp.performer_id WHERE sp.scene_id=s.id),''),
      coalesce((SELECT name FROM studios WHERE id=s.studio_id),''),
      coalesce(s.path,''),
      coalesce((SELECT details FROM scene_details WHERE scene_id=s.id),'')
    FROM scenes s";
