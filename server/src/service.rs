//! How a worker machine works by itself: a user's service on Linux, a login item on a Mac, and on Windows a program without a
//! window that starts when its user logs in. None needs an administrator.
use anyhow::{Result, anyhow};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// What the program is called in the worker's folder.
pub const PROGRAM: &str = if cfg!(windows) { "alcova.exe" } else { "alcova" };
/// What the worker ends with when it put a new program in place of its own, and wants to be started again.
pub const AGAIN: i32 = 75;

type Run<'a> = &'a dyn Fn(&[&str]) -> bool;
type Var<'a> = &'a dyn Fn(&str) -> Option<std::ffi::OsString>;

/// The folder a worker keeps everything in: the one it was told, the one this program is in if a worker joined there,
/// or the user's own.
pub fn home() -> Result<PathBuf> {
    let var = |k: &str| std::env::var_os(k);
    let beside = std::env::current_exe().ok().and_then(|p| Some(p.parent()?.to_path_buf())).filter(|d| d.join("worker.json").is_file());
    match beside { Some(d) if var("ALCOVA_WORKER_HOME").is_none() => Ok(d), _ => home_in(&var, cfg!(windows)) }
}
/// The folder by the environment's variables, as `var` reads them.
pub(crate) fn home_in(var: Var, windows: bool) -> Result<PathBuf> {
    if let Some(d) = var("ALCOVA_WORKER_HOME") { return Ok(d.into()) }
    if windows { return Ok(PathBuf::from(var("LOCALAPPDATA").ok_or_else(|| anyhow!("no folder for programs' data"))?).join("alcova-worker")) }
    Ok(in_home(var, "XDG_DATA_HOME", ".local/share")?.join("alcova-worker"))
}
/// The folder an XDG variable names, or its default in the home folder.
fn in_home(var: Var, xdg: &str, default: &str) -> Result<PathBuf> {
    var(xdg).map(PathBuf::from).or_else(|| var("HOME").map(|h| Path::new(&h).join(default))).ok_or_else(|| anyhow!("no home folder"))
}

fn run(args: &[&str]) -> bool {
    Command::new(args[0]).args(&args[1..]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success())
}

/// Installs what starts the worker from now on, and starts it. False where that can't be done: then the caller works.
pub fn install(home: &Path) -> Result<bool> {
    install_on(std::env::consts::OS, home, &|k| std::env::var_os(k), &run)
}
pub(crate) fn install_on(os: &str, home: &Path, var: Var, run: Run) -> Result<bool> {
    if var("ALCOVA_WORKER_NO_SERVICE").is_some() { return Ok(false) }
    match os {
        "linux" => systemd(home, &in_home(var, "XDG_CONFIG_HOME", ".config")?.join("systemd/user"), &var("USER").unwrap_or_default().to_string_lossy(), run),
        "macos" => launchd(home, &agents(var)?, me(), run),
        "windows" => Ok(run(&["reg", "add", LOGIN, "/v", &login_name(home, var), "/t", "REG_SZ", "/d", &format!("\"{}\" worker start", home.join(PROGRAM).display()), "/f"]) && start(home).is_ok()),
        _ => Ok(false),
    }
}
/// Takes away what starts it, after it was removed in Alcova. A service on Linux only stays off until the next start.
pub fn forget(home: &Path) { forget_on(std::env::consts::OS, home, &|k| std::env::var_os(k), &run) }
pub(crate) fn forget_on(os: &str, home: &Path, var: Var, run: Run) {
    match os {
        "macos" => if let Ok(d) = agents(var) { let _ = std::fs::remove_file(named(home, &d, "app.alcova.worker", "plist")); },
        "windows" => { run(&["reg", "delete", LOGIN, "/v", &login_name(home, var), "/f"]); }
        _ => {}
    }
}

/// A second worker of one user has a folder of its own, and gets a name of its own instead of taking the first one's place.
fn short(home: &Path) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(home.to_string_lossy().as_bytes()).iter().take(4).map(|b| format!("{b:02x}")).collect()
}
/// The file in `dir` that starts the worker of this folder. The plain name goes to whoever has it, or came first.
fn named(home: &Path, dir: &Path, name: &str, end: &str) -> PathBuf {
    let plain = dir.join(format!("{name}.{end}"));
    let ours = match std::fs::read_to_string(&plain) { Ok(t) => [home.display().to_string(), in_xml(home)].iter().any(|h| t.contains(&format!("{h}/{PROGRAM}"))), Err(e) => e.kind() == std::io::ErrorKind::NotFound };
    if ours { plain } else { dir.join(format!("{name}-{}.{end}", short(home))) }
}

// Linux ----------------------------------------------------------------------------------------

/// The service's unit in `units`, started with systemd's commands through `run`, which says whether one succeeded.
pub(crate) fn systemd(home: &Path, units: &Path, user: &str, run: Run) -> Result<bool> {
    if !run(&["systemctl", "--user", "show-environment"]) { return Ok(false) }
    std::fs::create_dir_all(units)?;
    let unit = named(home, units, "alcova-worker", "service");
    std::fs::write(&unit, format!(
        "[Unit]\nDescription=Alcova worker machine\nAfter=network-online.target\n\n[Service]\nExecStart=\"{}\" worker run\nEnvironment=ALCOVA_WORKER_HOME={}\nRestart=on-failure\nRestartSec=10\n\n[Install]\nWantedBy=default.target\n",
        home.join("alcova").display(), home.display()))?;
    let unit = unit.file_name().unwrap().to_string_lossy().into_owned();
    let ok = |args: &[&str]| run(&[&["systemctl", "--user"], args].concat());
    if !(ok(&["daemon-reload"]) && ok(&["enable", &unit]) && ok(&["restart", &unit])) { return Ok(false) }
    // Without lingering, a user's services stop when they log out. Allowed for oneself on most systems.
    if !run(&["loginctl", "enable-linger", user]) { println!("Note: it stops when you log out. `sudo loginctl enable-linger {user}` keeps it running.") }
    Ok(true)
}

// Mac ------------------------------------------------------------------------------------------

fn agents(var: Var) -> Result<PathBuf> { Ok(PathBuf::from(var("HOME").ok_or_else(|| anyhow!("no home folder"))?).join("Library/LaunchAgents")) }
#[cfg(unix)]
// SAFETY: it can't fail, nor touches memory.
fn me() -> u32 { unsafe { libc::getuid() } }
#[cfg(not(unix))]
fn me() -> u32 { 0 }

fn in_xml(p: &Path) -> String { p.to_string_lossy().replace('&', "&amp;").replace('<', "&lt;") }

/// The login item in `agents`, started with launchd's commands through `run`.
pub(crate) fn launchd(home: &Path, agents: &Path, user: u32, run: Run) -> Result<bool> {
    std::fs::create_dir_all(agents)?;
    let file = named(home, agents, "app.alcova.worker", "plist");
    let label = file.file_stem().unwrap().to_string_lossy().into_owned();
    let log = in_xml(&home.join("worker.log"));
    std::fs::write(&file, format!(r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
<key>Label</key><string>{label}</string>
<key>ProgramArguments</key><array><string>{}</string><string>worker</string><string>run</string></array>
<key>EnvironmentVariables</key><dict><key>ALCOVA_WORKER_HOME</key><string>{}</string></dict>
<key>RunAtLoad</key><true/>
<key>KeepAlive</key><dict><key>SuccessfulExit</key><false/></dict>
<key>StandardOutPath</key><string>{log}</string>
<key>StandardErrorPath</key><string>{log}</string>
</dict></plist>
"#, in_xml(&home.join("alcova")), in_xml(home)))?;
    let (domain, path) = (format!("gui/{user}"), file.to_string_lossy().into_owned());
    // One that runs is taken out first, which takes a moment to be over.
    let ran = run(&["launchctl", "bootout", &format!("{domain}/{label}")]);
    for i in 0..if ran { 20 } else { 1 } {
        if i > 0 { std::thread::sleep(std::time::Duration::from_millis(250)); }
        if run(&["launchctl", "bootstrap", &domain, &path]) { return Ok(true) }
    }
    // Such as over ssh, with nobody logged in at the Mac.
    println!("Note: it couldn't be started by itself now. It starts when you log in at this Mac.");
    Ok(false)
}

// Windows --------------------------------------------------------------------------------------

/// Where Windows keeps what starts when this user logs in.
const LOGIN: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
fn login_name(home: &Path, var: Var) -> String {
    let first = home_in(&|k| if k == "ALCOVA_WORKER_HOME" { None } else { var(k) }, true).is_ok_and(|h| h == home);
    if first { "Alcova worker".into() } else { format!("Alcova worker {}", short(home)) }
}

/// Starts the worker by itself, without a window. What it says goes to a file.
pub fn start(home: &Path) -> Result<()> {
    let log = home.join("worker.log");
    if std::fs::metadata(&log).is_ok_and(|m| m.len() > 5 << 20) { let _ = std::fs::remove_file(&log); }
    let log = std::fs::OpenOptions::new().create(true).append(true).open(log)?;
    let mut c = Command::new(home.join(PROGRAM));
    c.args(["worker", "run"]).env("ALCOVA_WORKER_HOME", home).current_dir(home).stdin(Stdio::null()).stdout(log.try_clone()?).stderr(log);
    #[cfg(windows)] {
        const NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(&mut c, NO_WINDOW);
    }
    c.spawn()?;
    Ok(())
}

/// Keeps the worker going where nothing else does, which is on Windows: starts it, and again when it stopped or has a new
/// program. A running program can't be replaced there, only moved aside, so this one stays as it was until the next login.
pub fn keep(home: &Path) -> Result<()> {
    let lock = std::fs::OpenOptions::new().create(true).truncate(false).write(true).open(home.join("keeper.lock"))?;
    // Another one is at it. It notices by itself when the machine joined again.
    if lock.try_lock().is_err() { println!("It works already."); return Ok(()) }
    loop {
        tidy(home);
        let program = Some(home.join(PROGRAM)).filter(|p| p.is_file()).map_or_else(std::env::current_exe, Ok)?;
        let mut child = Command::new(program).args(["worker", "work"]).env("ALCOVA_WORKER_HOME", home).stdin(Stdio::null()).spawn()?;
        // Whoever stops this one stops the worker too.
        #[cfg(windows)] let _together = crate::system::Together::with(&child);
        match child.wait()?.code() {
            Some(0) => return Ok(()),
            Some(AGAIN) => {}
            c => { eprintln!("It stopped ({}). Starting it again", c.map_or("killed".into(), |c| c.to_string())); std::thread::sleep(std::time::Duration::from_secs(if cfg!(test) { 0 } else { 10 })); }
        }
    }
}

/// Puts a new program in the place of the worker's own.
pub fn replace(home: &Path, part: &Path) -> Result<PathBuf> {
    let program = home.join(PROGRAM);
    // Windows lets a running program be renamed, but not written over.
    if cfg!(windows) && program.exists() {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?.as_millis();
        std::fs::rename(&program, home.join(format!("alcova.old-{at}.exe")))?;
    }
    std::fs::rename(part, &program)?;
    Ok(program)
}
/// Deletes the programs that were moved aside and don't run any more.
fn tidy(home: &Path) {
    for e in std::fs::read_dir(home).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().starts_with("alcova.old-")) { let _ = std::fs::remove_file(e.path()); }
}
