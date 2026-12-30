//! Wakes a worker machine that sleeps when a job waits for it, with a command of the administrator's own, and knows
//! where a machine has the library's folders itself.
//!
//! Both are in `workers.toml` in the data folder and only there: no request reads or changes that file, as
//! whoever could would run programs on this server.
use crate::db::now;
use crate::{App, work};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const NAME: &str = "workers.toml";
/// A machine that said nothing for this long sleeps, is off or has no network. Awake, it is heard every few seconds.
pub const QUIET: i64 = 120;
/// How long a command may take. One that tries several ways needs its time.
const MOST: Duration = Duration::from_secs(300);
/// The longest pause between tries, in seconds.
const PAUSE: i64 = 3600;

#[derive(Deserialize, Clone, Debug, PartialEq)]
#[serde(deny_unknown_fields)]
struct Commands {
    wake: Option<String>,
    /// Folders of this server that the machine has too: the path here, and the path there
    #[serde(default)] folders: BTreeMap<String, String>,
}

/// What came of waking a machine, kept until it is heard again.
#[derive(Clone, Debug)]
pub struct Tried { command: String, running: bool, tries: u32, ended: i64, next: i64, error: Option<String> }
pub type Tries = Mutex<HashMap<i64, Tried>>;

/// The commands by the machines' names. Read each time, so a change is used at once.
fn commands(data: &Path) -> Result<BTreeMap<String, Commands>> {
    match std::fs::read_to_string(data.join(NAME)) {
        Ok(t) => toml::from_str(&t).map_err(|e| anyhow::anyhow!("{NAME} has a mistake: {}", e.message())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeMap::new()),
        Err(e) => Err(e).context(format!("reading {NAME}")),
    }
}

/// The folders a machine has too, by its name. A mistake in the file is said with the machine, and nothing is mapped.
pub fn folders(data: &Path, name: &str) -> BTreeMap<String, String> { commands(data).ok().and_then(|mut c| c.remove(name)).map(|c| c.folders).unwrap_or_default() }
/// Where a machine has a file of this server, if one of its folders holds it. The closest folder counts. The path is
/// put together the way of that machine's system, which may not be this one's.
pub fn there(folders: &BTreeMap<String, String>, file: &Path) -> Option<String> {
    let (rest, there) = folders.iter().filter_map(|(here, there)| file.strip_prefix(here).ok().map(|r| (r, there))).min_by_key(|(r, _)| r.components().count())?;
    let windows = there.contains('\\') || there.as_bytes().get(1) == Some(&b':');
    let sep = if windows { "\\" } else { "/" };
    let mut path = there.trim_end_matches(['/', '\\']).to_string();
    for c in rest.components() {
        let std::path::Component::Normal(c) = c else { return None };
        path.push_str(sep); path.push_str(c.to_str()?);
    }
    Some(path)
}

pub fn asleep(seen_at: Option<i64>) -> bool { seen_at.is_some_and(|s| now() - s > QUIET) }

/// Whether each machine that sleeps has a command, and how waking it goes, in a few words. For the list of machines.
pub struct Told { commands: Result<BTreeMap<String, Commands>>, tries: HashMap<i64, Tried> }
impl Told {
    pub fn of(a: &App) -> Told { Told { commands: commands(&a.data), tries: a.waking.lock().unwrap().clone() } }
    pub fn folders(&self, name: &str) -> BTreeMap<String, String> { self.commands.as_ref().ok().and_then(|c| c.get(name)).map(|c| c.folders.clone()).unwrap_or_default() }
    pub fn wakes(&self, name: &str) -> bool { self.commands.as_ref().is_ok_and(|c| c.get(name).is_some_and(|c| c.wake.is_some())) }
    pub fn say(&self, id: i64) -> Option<String> {
        if let Err(e) = &self.commands { return Some(format!("Can't wake it: {e:#}")) }
        let t = self.tries.get(&id)?;
        Some(match &t.error {
            _ if t.running => "Waking it".into(),
            Some(e) => format!("Couldn't wake it: {e}"),
            None if now() - t.ended <= QUIET => "Waking it".into(),
            None => "Couldn't wake it: its command worked, but the machine didn't answer".into(),
        })
    }
}

/// Wakes the machines that a waiting job needs. A job that may run here too doesn't wait, so it wakes none, and
/// neither does one that another machine, awake, can take.
pub fn look(a: &App) -> Result<()> {
    let still: Vec<i64> = a.db.read(|c| Ok(c.prepare_cached("SELECT id FROM workers WHERE seen_at<unixepoch()-?1")?.query_map([QUIET], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?))?;
    a.waking.lock().unwrap().retain(|id, _| still.contains(id));
    if still.is_empty() || a.work.settings().paused { return Ok(()) }
    // What couldn't start there before won't by being woken.
    let known = a.plugins.holds.known();
    let needed: Vec<(i64, String)> = a.db.read(|c| Ok(c.prepare_cached("SELECT w.id,w.name FROM workers w WHERE w.hash IS NOT NULL AND w.seen_at<unixepoch()-?1 AND EXISTS(
        SELECT 1 FROM plugin_workers pw JOIN plugins p ON p.id=pw.plugin AND p.state='on' AND p.place='away'
        WHERE pw.worker=w.id AND EXISTS(SELECT 1 FROM jobs j WHERE j.kind='plugin' AND j.state='waiting' AND j.run_after<=unixepoch() AND json_extract(j.options,'$.plugin')=p.id) AND w.id||':'||p.id NOT IN (SELECT value FROM json_each(?2))
          AND NOT EXISTS(SELECT 1 FROM plugin_workers o JOIN workers ow ON ow.id=o.worker WHERE o.plugin=p.id AND ow.seen_at>=unixepoch()-?1)) ORDER BY w.id")?
        .query_map(rusqlite::params![QUIET, known], |r| Ok((r.get(0)?, r.get(1)?)))?.collect::<rusqlite::Result<_>>()?))?;
    if needed.is_empty() { return Ok(()) }
    let commands = commands(&a.data)?;
    for (id, name) in needed {
        let Some(command) = commands.get(&name).and_then(|c| c.wake.clone()) else { continue };
        let tries = {
            let mut t = a.waking.lock().unwrap();
            // A command that was changed is tried at once.
            let before = t.get(&id).filter(|t| t.command == command);
            if before.is_some_and(|t| now() < t.next) { continue }
            let tries = before.map_or(0, |t| t.tries) + 1;
            t.insert(id, Tried { command: command.clone(), running: true, tries, ended: 0, next: 0, error: None });
            tries
        };
        let _ = a.work.events.send(work::Event::Work);
        tracing::info!("waking worker machine {name}: a job waits for it");
        let error = run(&command, &a.data, MOST).err().map(|e| format!("{e:#}").chars().take(160).collect::<String>());
        if let Some(e) = &error { tracing::warn!("worker machine {name} couldn't be woken: {e}"); }
        let ended = now();
        a.waking.lock().unwrap().insert(id, Tried { command, running: false, tries, ended, next: ended + pause(tries), error });
        let _ = a.work.events.send(work::Event::Work);
    }
    Ok(())
}
/// Two minutes after the first try, then twice as long each time, up to an hour.
fn pause(tries: u32) -> i64 { (60 << tries.min(6)).min(PAUSE) }

fn shell(command: &str) -> Command {
    #[cfg(windows)] { use std::os::windows::process::CommandExt; let mut c = Command::new("cmd"); c.arg("/C").raw_arg(command); c }
    #[cfg(not(windows))] { let mut c = Command::new("sh"); c.arg("-c").arg(command); c }
}
/// Runs a command to its end. What it says goes to a file rather than a pipe: something it leaves running would hold
/// the pipe open.
fn run(command: &str, data: &Path, most: Duration) -> Result<()> {
    let said = data.join("wake.log");
    let log = std::fs::File::create(&said)?;
    let mut c = shell(command);
    c.stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    #[cfg(unix)] std::os::unix::process::CommandExt::process_group(&mut c, 0);
    let mut child = c.spawn().context("starting its command")?;
    let began = Instant::now();
    let status = loop {
        if let Some(s) = child.try_wait()? { break s }
        if began.elapsed() > most {
            // Its whole group, as a shell's own children outlive it.
            #[cfg(unix)] unsafe { libc::killpg(child.id() as i32, libc::SIGKILL); }
            let _ = child.kill();
            let _ = child.wait();
            bail!("its command took longer than {} seconds", most.as_secs())
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    if status.success() { return Ok(()) }
    let said = std::fs::read(&said).unwrap_or_default();
    if said.trim_ascii().is_empty() { bail!("its command ended with {status}") }
    bail!("{}", crate::machine::last_line(&said))
}

/// Looks every half minute, on a thread of its own: a command may take minutes.
pub fn watch(a: Arc<App>) {
    std::thread::spawn(move || loop {
        std::thread::sleep(Duration::from_secs(30));
        if let Err(e) = look(&a) { tracing::error!("waking worker machines: {e:#}"); }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_command_ends_well_says_why_not_or_is_stopped() {
        let t = tempfile::tempdir().unwrap();
        let said = |c: &str, most| run(c, t.path(), Duration::from_millis(most)).unwrap_err().to_string();
        run("exit 0", t.path(), MOST).unwrap();
        assert_eq!(said("echo trying&& echo no answer&& exit 1", 9000).trim(), "no answer");
        assert!(said("exit 3", 9000).starts_with("its command ended with"));
        #[cfg(unix)] {
            let began = Instant::now();
            assert!(said("sleep 30 & sleep 30", 300).contains("took longer"));
            // What it leaves running doesn't hold it up.
            run("sleep 5 & exit 0", t.path(), MOST).unwrap();
            assert!(began.elapsed() < Duration::from_secs(5));
        }
        assert_eq!([1, 2, 5, 6, 40].map(pause), [120, 240, 1920, 3600, 3600]);
    }
}
