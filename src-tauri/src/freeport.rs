//! Free ports for coding agents, and which Keeprun app holds a port.
//!
//! An agent that starts a server of its own asks for a port instead of trying 3000, 3001...
//! Each port handed out is held for HOLD_SECS, so two agents asking at once never get the same
//! one. RigSweep has no service, so the holds live in a small per-user file that every
//! `rigsweep --mcp` / `--free-port` process shares, guarded by an exclusive lock file.
//!
//! Keeprun (a Windows service that runs dev apps) hands out ports the same way and also keeps
//! its own apps' ports out. When it is installed and answers, RigSweep asks it instead, so the
//! two never hand out the same port. The answer has the same fields either way:
//! `{port, held_until, hold_secs, source}`.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// How long a port stays held. The same as Keeprun's.
pub const HOLD_SECS: u64 = 300;
/// At most this many ports are held at once, so a loop cannot hold every port.
const MAX_HOLDS: usize = 64;
const MAX_LABEL: usize = 200;
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
pub struct FreePort {
    pub port: u16,
    /// Unix time in seconds when the hold ends.
    pub held_until: u64,
    pub hold_secs: u64,
    /// Who handed it out: "rigsweep" or "keeprun".
    pub source: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Eq)]
struct Hold {
    port: u16,
    held_until: u64,
    #[serde(default, rename = "for", skip_serializing_if = "Option::is_none")]
    label: Option<String>,
}

fn unix_now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

/// A label fit to show: one line, no control characters, at most MAX_LABEL characters.
fn clean_label(label: Option<&str>) -> Option<String> {
    let s: String = label?.chars().filter(|c| !c.is_control()).take(MAX_LABEL).collect();
    let s = s.trim();
    (!s.is_empty()).then(|| s.to_string())
}

/// The label of a port asked for from the current folder: the folder's name only, never its
/// path, because every user of Keeprun sees hold labels.
pub fn label_here() -> Option<String> {
    std::env::current_dir().ok().and_then(|d| d.file_name().map(|n| n.to_string_lossy().into_owned()))
}

/// A free port, held for HOLD_SECS: from Keeprun when it runs, else from RigSweep's own holds.
pub fn free_port(prefer: Option<u16>, label: Option<&str>) -> Result<FreePort, String> {
    if crate::elevation::is_elevated() {
        // the holds file is in a folder the user can write: an admin process writing there
        // could be sent elsewhere through a link
        return Err("Run it without admin rights".into());
    }
    match keeprun_free_port(prefer, label) {
        Ok(p) => Ok(p),
        // Keeprun runs but did not answer: holding a port of our own could clash with its holds
        Err(Fail::Timeout) => Err("Keeprun did not answer in time; try again".into()),
        // not installed, service down, or a Keeprun without `port`
        Err(Fail::Other) => own_free_port(prefer, label),
    }
}

// ---------- Keeprun ----------

/// keeprun.exe of an installed Keeprun: the folder its installer records, else the default
/// folder. Both come from HKLM, never from environment variables: the elevated GUI runs it.
fn keeprun_exe() -> Option<PathBuf> {
    use winreg::enums::{HKEY_LOCAL_MACHINE, KEY_READ};
    let hklm = winreg::RegKey::predef(HKEY_LOCAL_MACHINE);
    let value = |key: &str, name: &str| {
        hklm.open_subkey_with_flags(key, KEY_READ).and_then(|k| k.get_value::<String, _>(name)).ok().map(PathBuf::from)
    };
    let dir = value(r"Software\Keeprun", "InstallDir").or_else(|| {
        value(r"SOFTWARE\Microsoft\Windows\CurrentVersion", "ProgramFilesDir").map(|p| p.join("Keeprun"))
    })?;
    let exe = dir.join("keeprun.exe");
    exe.is_file().then_some(exe)
}

/// Run keeprun.exe with `args` and return its stdout, when it exits 0 within 5 seconds.
/// None when Keeprun is not installed, its service is down, or this user may not use it.
enum Fail {
    Timeout,
    Other,
}

fn keeprun(args: &[&str]) -> Result<String, Fail> {
    // Never as admin: the environment comes from the user, and the GUI only labels rows with it
    if crate::elevation::is_elevated() {
        return Err(Fail::Other);
    }
    let exe = keeprun_exe().ok_or(Fail::Other)?;
    // Run it from its own folder: Keeprun before 0.10 reads an unknown command such as `port`
    // as a saved task of the app whose folder holds the current folder, and would run it.
    let mut cmd = Command::new(&exe);
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().to_ascii_uppercase().starts_with("KEEPRUN_") {
            cmd.env_remove(k);
        }
    }
    let mut child = cmd
        .current_dir(exe.parent().ok_or(Fail::Other)?)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|_| Fail::Other)?;
    let deadline = Instant::now() + Duration::from_secs(8);
    loop {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => break,
            Ok(Some(_)) | Err(_) => return Err(Fail::Other),
            Ok(None) if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Fail::Timeout);
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(25)),
        }
    }
    let mut out = String::new();
    let stdout = child.stdout.as_mut().ok_or(Fail::Other)?;
    std::io::Read::read_to_string(stdout, &mut out).map_err(|_| Fail::Other)?;
    Ok(out)
}

fn keeprun_free_port(prefer: Option<u16>, label: Option<&str>) -> Result<FreePort, Fail> {
    let prefer = prefer.map(|p| format!("--prefer={p}"));
    // one argument, so a label starting with '-' is never read as an option
    let label = clean_label(label).map(|l| format!("--for={l}"));
    let mut args = vec!["port", "--json"];
    args.extend(prefer.as_deref());
    args.extend(label.as_deref());
    let out = keeprun(&args)?;
    serde_json::from_str::<FreePort>(&out).ok().filter(|p| p.port != 0).ok_or(Fail::Other)
}

#[derive(Deserialize)]
struct KeeprunHolder {
    pid: u32,
    app: Option<String>,
}

#[derive(Deserialize)]
struct KeeprunPorts {
    listening: Vec<KeeprunHolder>,
}

/// Process id -> Keeprun app id, for the processes on `port` that Keeprun runs as apps.
/// Empty when Keeprun is not installed or does not answer.
pub fn keeprun_apps_on(port: u16) -> HashMap<u32, String> {
    let Ok(out) = keeprun(&["ports", &port.to_string(), "--json"]) else { return HashMap::new() };
    let Ok(r) = serde_json::from_str::<KeeprunPorts>(&out) else { return HashMap::new() };
    r.listening.into_iter().filter_map(|h| Some((h.pid, h.app?))).collect()
}

// ---------- RigSweep's own holds ----------

fn holds_dir() -> Result<PathBuf, String> {
    let base = std::env::var_os("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")?;
    Ok(PathBuf::from(base).join("RigSweep"))
}

/// Held while the holds file is read and written: an exclusive open, so two RigSweep
/// processes never hand out the same port. Released when dropped.
struct Lock(#[allow(dead_code)] std::fs::File);

fn lock(dir: &std::path::Path) -> Result<Lock, String> {
    use std::os::windows::fs::OpenOptionsExt;
    std::fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    let path = dir.join("port-holds.lock");
    let deadline = Instant::now() + Duration::from_secs(3);
    loop {
        match std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).share_mode(0).open(&path) {
            Ok(f) => return Ok(Lock(f)),
            // ERROR_SHARING_VIOLATION: another RigSweep process holds it for a moment
            Err(e) if e.raw_os_error() == Some(32) && Instant::now() < deadline => std::thread::sleep(Duration::from_millis(20)),
            Err(e) => return Err(format!("Cannot lock {}: {e}", path.display())),
        }
    }
}

/// TCP ports something listens on now.
fn listening() -> Vec<u16> {
    crate::netmon::sockets().into_iter().filter(|c| c.state == "LISTEN").map(|c| c.local_port).collect()
}

/// Whether a server could listen on `port` now: nothing listens there, and Windows lets a
/// program bind it (not in a range Hyper-V or WSL reserves, not held exclusively).
fn bindable(port: u16, busy: &[u16]) -> bool {
    !busy.contains(&port) && std::net::TcpListener::bind(("0.0.0.0", port)).is_ok()
}

/// `prefer` when it is free, else the first free port from 3000 up. `held` are skipped.
fn pick(prefer: Option<u16>, held: &[u16], free: impl Fn(u16) -> bool) -> Option<u16> {
    let ok = |p: u16| p != 0 && !held.contains(&p) && free(p);
    prefer.filter(|p| ok(*p)).or_else(|| (3000..=65535).find(|p| ok(*p)))
}

fn own_free_port(prefer: Option<u16>, label: Option<&str>) -> Result<FreePort, String> {
    let dir = holds_dir()?;
    take(&dir, prefer, label, unix_now(), |p, busy| bindable(p, busy), listening)
}

/// Read the holds in `dir`, drop the ended ones, pick and hold a port, and write them back.
fn take(
    dir: &std::path::Path,
    prefer: Option<u16>,
    label: Option<&str>,
    now: u64,
    free: impl Fn(u16, &[u16]) -> bool,
    busy: impl Fn() -> Vec<u16>,
) -> Result<FreePort, String> {
    let _lock = lock(dir)?;
    let file = dir.join("port-holds.json");
    let mut holds: Vec<Hold> =
        std::fs::read_to_string(&file).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
    holds.retain(|h| h.held_until > now);
    if holds.len() >= MAX_HOLDS {
        return Err(format!("{MAX_HOLDS} ports are held already. Start the servers on the ports you have, or wait a few minutes for the holds to end."));
    }
    let held: Vec<u16> = holds.iter().map(|h| h.port).collect();
    let busy = busy();
    let port = pick(prefer, &held, |p| free(p, &busy)).ok_or("No free port found from 3000 up.")?;
    let held_until = now + HOLD_SECS;
    holds.push(Hold { port, held_until, label: clean_label(label) });
    let text = serde_json::to_string_pretty(&holds).map_err(|e| e.to_string())?;
    std::fs::write(&file, text).map_err(|e| format!("Cannot write {}: {e}", file.display()))?;
    Ok(FreePort { port, held_until, hold_secs: HOLD_SECS, source: "rigsweep".into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rigsweep-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn holds_keep_two_callers_apart_and_end() {
        let d = temp_dir("holds");
        let free = |_: u16, _: &[u16]| true;
        let a = take(&d, None, Some("C:\\src\\a"), 1000, free, Vec::new).unwrap();
        let b = take(&d, None, None, 1000, free, Vec::new).unwrap();
        assert_eq!((a.port, b.port), (3000, 3001));
        assert_eq!(a.held_until, 1000 + HOLD_SECS);
        assert_eq!(a.source, "rigsweep");
        // A preferred port that is held goes to the next free one.
        assert_eq!(take(&d, Some(3000), None, 1000, free, Vec::new).unwrap().port, 3002);
        // After the holds end, the ports come back.
        assert_eq!(take(&d, Some(3000), None, 1000 + HOLD_SECS, free, Vec::new).unwrap().port, 3000);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn ports_in_use_are_skipped() {
        let d = temp_dir("busy");
        let p = take(&d, Some(3000), None, 1, |p, busy| !busy.contains(&p), || vec![3000, 3001]).unwrap();
        assert_eq!(p.port, 3002);
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn holds_are_capped() {
        let d = temp_dir("cap");
        for _ in 0..MAX_HOLDS {
            take(&d, None, None, 1, |_, _| true, Vec::new).unwrap();
        }
        assert!(take(&d, None, None, 1, |_, _| true, Vec::new).is_err());
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn real_port_is_bindable() {
        let l = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        let taken = l.local_addr().unwrap().port();
        assert!(!bindable(taken, &[]));
        drop(l);
        assert!(!bindable(taken, &[taken]));
    }

    /// The answer Keeprun gives too: same keys, so agent instructions work with either.
    #[test]
    fn answer_shape() {
        let p = FreePort { port: 3000, held_until: 1, hold_secs: HOLD_SECS, source: "rigsweep".into() };
        let v = serde_json::to_value(&p).unwrap();
        let mut keys: Vec<&str> = v.as_object().unwrap().keys().map(String::as_str).collect();
        keys.sort();
        assert_eq!(keys, ["held_until", "hold_secs", "port", "source"]);
        let from_keeprun: FreePort =
            serde_json::from_str(r#"{"port":3002,"held_until":9,"hold_secs":300,"source":"keeprun"}"#).unwrap();
        assert_eq!(from_keeprun.port, 3002);
    }

    #[test]
    fn labels_are_one_clean_line() {
        assert_eq!(clean_label(Some("  a\nb ")).as_deref(), Some("ab"));
        assert_eq!(clean_label(Some(" ")), None);
    }
}
