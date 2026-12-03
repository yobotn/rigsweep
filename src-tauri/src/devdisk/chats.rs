//! Claude Code chat history, one row per project.
//!
//! Claude Code keeps every chat of a project in `~/.claude/projects/<encoded folder>/` (one .jsonl
//! per session, plus a folder per session for subagents and tool output, and `memory/`), and the
//! file copies it uses to rewind edits in `~/.claude/file-history/<session id>/`. The encoded name
//! is the folder the chat was started in with every character that isn't a letter or digit turned
//! into '-', so it can't be turned back into a path: the real folder is read from the `cwd` the
//! transcripts record, and only a `cwd` that encodes to the same name counts (a transcript also
//! records folders the agent moved into, and a renamed project's old transcripts keep the old one).
//!
//! A project whose folder is gone (deleted, renamed, a temp folder) is the usual leftover. Its chats
//! go to the Recycle Bin, never a permanent delete, and only when picked by hand: a renamed project
//! looks gone too, so those can be moved to the project's new folder instead.

use super::{is_reparse, lower, now, par_map, plain_segment, secs};
use serde::Serialize;
use std::fs;
use std::path::{Path, PathBuf};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

#[derive(Serialize, Clone, Debug)]
pub struct Chat {
    /// the folder name under `projects`
    pub id: String,
    pub path: String,
    /// the folder the chats were started in ("" when no transcript says)
    pub project: String,
    /// "here" | "gone" | "offline" (its drive isn't connected) | "unknown" | "empty"
    pub state: &'static str,
    /// the chat folder plus its sessions' file history
    pub bytes: u64,
    pub sessions: u32,
    /// files in its memory folder (notes Claude Code loads in every session there)
    pub memory: u32,
    pub last_active: u64,
    pub idle_days: u32,
    /// Claude Code is running there, or wrote to it in the last half hour
    pub busy: bool,
}

/// Where Claude Code keeps its data: `CLAUDE_CONFIG_DIR`, else `~/.claude`.
pub fn claude_home() -> Option<PathBuf> {
    super::env_dir("CLAUDE_CONFIG_DIR").or_else(|| super::env_dir("USERPROFILE").map(|h| h.join(".claude")))
}

/// Claude Code's folder name for a path: every UTF-16 unit that isn't an ASCII letter or digit
/// becomes '-' (it is a JavaScript replace).
pub fn encode(p: &str) -> String {
    p.chars().flat_map(|c| if c.is_ascii_alphanumeric() { vec![c] } else { vec!['-'; c.len_utf16()] }).collect()
}

/// Long names are cut at 200 characters and get a hash after them.
fn name_matches(enc: &str, name: &str) -> bool {
    const MAX: usize = 200;
    if enc.eq_ignore_ascii_case(name) {
        return true;
    }
    enc.len() > MAX && name.len() > MAX && name.is_char_boundary(MAX) && enc[..MAX].eq_ignore_ascii_case(&name[..MAX])
}

/// The `cwd` values in the start of a transcript (the first 256 KB is plenty: every line has one).
fn cwds_of(file: &Path) -> Vec<String> {
    use std::io::Read;
    let mut buf = Vec::new();
    if fs::File::open(file).and_then(|f| f.take(256 * 1024).read_to_end(&mut buf)).is_err() {
        return vec![];
    }
    let mut out: Vec<String> = vec![];
    for line in String::from_utf8_lossy(&buf).lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        if let Some(c) = v.get("cwd").and_then(|c| c.as_str()) {
            if !out.iter().any(|o| o == c) {
                out.push(c.to_string());
            }
        }
    }
    out
}

/// Session ids that may own a file-history folder: a session's .jsonl and its folder.
fn is_session_id(s: &str) -> bool {
    s.len() >= 8 && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Size and newest file change of a folder, links not followed.
fn walk(dir: &Path) -> (u64, u64) {
    let (mut bytes, mut newest) = (0u64, 0u64);
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        let Ok(rd) = fs::read_dir(&d) else { continue };
        for e in rd.flatten() {
            let Ok(m) = e.metadata() else { continue };
            if is_reparse(&m) {
                continue;
            }
            if m.is_dir() {
                stack.push(e.path());
            } else {
                bytes += m.len();
                // files only: a folder's time changes when anything in it is listed or renamed
                newest = newest.max(m.modified().map(secs).unwrap_or(0));
            }
        }
    }
    (bytes, newest)
}

/// Is the drive (or share) of a path there? A missing one says nothing about the folder.
fn root_present(p: &Path) -> bool {
    use std::path::Component;
    match p.components().next() {
        Some(Component::Prefix(px)) => match px.kind() {
            std::path::Prefix::Disk(_) | std::path::Prefix::VerbatimDisk(_) => Path::new(&format!("{}\\", px.as_os_str().to_string_lossy())).is_dir(),
            _ => false,
        },
        _ => false,
    }
}

/// Running Claude Code sessions, from the files it keeps per process in `sessions/`:
/// (session id, folder) of those whose process is still alive.
pub(super) fn live_sessions(home: &Path) -> Vec<(String, String)> {
    let Ok(rd) = fs::read_dir(home.join("sessions")) else { return vec![] };
    let found: Vec<(u32, String, String)> = rd
        .flatten()
        .filter(|e| e.path().extension().is_some_and(|x| x == "json"))
        .filter_map(|e| {
            let v: serde_json::Value = serde_json::from_slice(&fs::read(e.path()).ok()?).ok()?;
            Some((v.get("pid")?.as_u64()? as u32, v.get("sessionId")?.as_str()?.to_string(), v.get("cwd")?.as_str().unwrap_or("").to_string()))
        })
        .collect();
    if found.is_empty() {
        return vec![];
    }
    // can't tell which are alive: count them all as running (the safe side)
    let Ok(mut sys) = System::new() else { return found.into_iter().map(|f| (f.1, f.2)).collect() };
    let pids: Vec<Pid> = found.iter().map(|f| Pid::from_u32(f.0)).collect();
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&pids), true, ProcessRefreshKind::nothing());
    found.into_iter().filter(|f| sys.process(Pid::from_u32(f.0)).is_some()).map(|f| (f.1, f.2)).collect()
}

/// What may be using a chat folder: a live session (by id or folder), a claude process started in
/// the project, or a write in the last half hour (a session this missed).
struct Use<'a> {
    hay: &'a [String],
    live: &'a [(String, String)],
    now: u64,
}

fn scan_one(home: &Path, dir: &Path, u: &Use) -> Option<Chat> {
    let id = dir.file_name()?.to_string_lossy().into_owned();
    let mut files: Vec<(u64, PathBuf)> = vec![];
    let mut sids: Vec<String> = vec![];
    let mut memory = 0u32;
    for e in fs::read_dir(dir).ok()?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Ok(m) = e.metadata() else { continue };
        if m.is_dir() {
            if name.eq_ignore_ascii_case("memory") {
                memory = fs::read_dir(e.path()).map(|r| r.flatten().filter(|x| x.path().is_file()).count() as u32).unwrap_or(0);
            } else if is_session_id(&name) && !sids.contains(&name) {
                sids.push(name);
            }
        } else if let Some(stem) = name.strip_suffix(".jsonl") {
            files.push((m.modified().map(secs).unwrap_or(0), e.path()));
            if is_session_id(stem) && !sids.iter().any(|s| s == stem) {
                sids.push(stem.to_string());
            }
        }
    }
    files.sort_by(|a, b| b.0.cmp(&a.0));
    let project = files.iter().take(6).flat_map(|f| cwds_of(&f.1)).find(|c| name_matches(&encode(c.trim_end_matches('\\')), &id)).unwrap_or_default();
    let (mut bytes, mut last) = walk(dir);
    for s in &sids {
        let h = home.join("file-history").join(s);
        if fs::symlink_metadata(&h).is_ok_and(|m| m.is_dir() && !is_reparse(&m)) {
            let (b, t) = walk(&h);
            bytes += b;
            last = last.max(t);
        }
    }
    if last == 0 {
        last = fs::metadata(dir).and_then(|m| m.modified()).map(secs).unwrap_or(0);
    }
    let state = if files.is_empty() && sids.is_empty() && memory == 0 {
        "empty"
    } else if project.is_empty() {
        "unknown"
    } else if Path::new(&project).is_dir() {
        "here"
    } else if root_present(Path::new(&project)) {
        "gone"
    } else {
        "offline"
    };
    let lp = lower(Path::new(project.trim_end_matches('\\')));
    let busy = u.live.iter().any(|(sid, cwd)| sids.contains(sid) || name_matches(&encode(cwd.trim_end_matches('\\')), &id))
        || (!lp.is_empty() && u.hay.iter().any(|h| h.starts_with(&format!("{lp}\\|")) && h.contains("claude")))
        || u.now.saturating_sub(last) < 30 * 60;
    Some(Chat {
        id,
        path: dir.to_string_lossy().into_owned(),
        project,
        state,
        bytes,
        sessions: files.len() as u32,
        memory,
        last_active: last,
        idle_days: (u.now.saturating_sub(last) / 86400) as u32,
        busy,
    })
}

fn scan_in(home: &Path, hay: &[String]) -> Vec<Chat> {
    let Ok(rd) = fs::read_dir(home.join("projects")) else { return vec![] };
    let dirs: Vec<PathBuf> = rd.flatten().filter(|e| e.metadata().is_ok_and(|m| m.is_dir() && !is_reparse(&m))).map(|e| e.path()).collect();
    let live = live_sessions(home);
    let u = Use { hay, live: &live, now: now() };
    let mut v: Vec<Chat> = par_map(&dirs, |d| scan_one(home, d, &u)).into_iter().flatten().collect();
    v.sort_by(|a, b| b.bytes.cmp(&a.bytes));
    v
}

pub(super) fn scan(hay: &[String]) -> Vec<Chat> {
    claude_home().map(|h| scan_in(&h, hay)).unwrap_or_default()
}

/// A chat folder's name as Claude Code makes it (letters, digits and '-'), or one renamed by hand
/// with '.' or '_'; never one Windows would read as another (a trailing dot or space, "..").
fn chat_name_ok(id: &str) -> bool {
    plain_segment(id)
        && id.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && id.chars().any(|c| c.is_ascii_alphanumeric())
        && !id.ends_with('.')
}

/// The folders above a chat folder, held open while it is removed or moved: each must be a real
/// folder (not a link or junction), checked through the handle, and since the handles share no
/// delete access, none of them can be renamed or swapped for a junction until they are dropped.
/// That keeps the elevated app inside `~/.claude`.
#[derive(Debug)]
pub(super) struct Pins(#[allow(dead_code)] Vec<fs::File>);

fn pin_all(dirs: &[&Path]) -> Result<Pins, String> {
    let mut v = vec![];
    for d in dirs {
        v.push(super::pin_dir(d, false).ok_or_else(|| format!("{} is a link or not a folder", d.display()))?);
    }
    Ok(Pins(v))
}

/// Re-check a chat folder from scratch before it goes: a plain name directly in `projects`, a real
/// folder, nothing using it, no links from `~/.claude` down. Returns the folder, its sessions'
/// file-history folders, and the pins to hold until they are gone.
fn verify_in(home: &Path, hay: &[String], id: &str) -> Result<(PathBuf, Vec<PathBuf>, Pins), String> {
    if !chat_name_ok(id) {
        return Err("bad folder name".into());
    }
    let projects = home.join("projects");
    let history = home.join("file-history");
    let dir = projects.join(id);
    let mut above = vec![home, projects.as_path()];
    if history.exists() {
        above.push(history.as_path());
    }
    let pins = pin_all(&above)?;
    let m = fs::symlink_metadata(&dir).map_err(|_| "no longer exists")?;
    if is_reparse(&m) || !m.is_dir() {
        return Err("is a link or not a folder".into());
    }
    let live = live_sessions(home);
    let c = scan_one(home, &dir, &Use { hay, live: &live, now: now() }).ok_or("can't be read")?;
    if c.busy {
        return Err("Claude Code is using it".into());
    }
    let mut hist = vec![];
    for e in fs::read_dir(&dir).map_err(|e| e.to_string())?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let sid = name.strip_suffix(".jsonl").unwrap_or(&name);
        if !is_session_id(sid) {
            continue;
        }
        let h = history.join(sid);
        if fs::symlink_metadata(&h).is_ok_and(|m| m.is_dir() && !is_reparse(&m)) && !hist.contains(&h) {
            hist.push(h);
        }
    }
    Ok((dir, hist, pins))
}

pub(super) fn verify(hay: &[String], id: &str) -> Result<(PathBuf, Vec<PathBuf>, Pins), String> {
    verify_in(&claude_home().ok_or("no Claude Code folder")?, hay, id)
}

pub(super) fn size(p: &Path) -> u64 {
    walk(p).0
}

/// Claude Code cuts longer folder names and adds a hash this can't reproduce.
const MAX_NAME: usize = 200;

/// Move a project's chats to the folder the project lives in now (it was renamed or moved), so
/// Claude Code's /resume lists them there. Into an existing chat folder only when nothing clashes:
/// two memory folders with notes in both are refused, never merged. Returns the chat folder they
/// are in now and what was moved (empty: the whole folder was renamed), for History: that is the way back.
fn move_in(home: &Path, hay: &[String], id: &str, to: &str) -> Result<(String, Vec<String>), String> {
    let to = to.trim().trim_matches('"').trim_end_matches(['\\', '/']);
    let target = Path::new(to);
    if !target.is_absolute() || !target.is_dir() {
        return Err(format!("not a folder: {to}"));
    }
    let name = encode(to);
    if name.len() > MAX_NAME {
        return Err("that folder's path is too long to move chats to".into());
    }
    if name.eq_ignore_ascii_case(id) {
        return Err("these chats already belong to that folder".into());
    }
    // `projects` and everything above stay pinned until the move is done
    let (src, _, _pins) = verify_in(home, hay, id)?;
    let dest = home.join("projects").join(&name);
    // Claude Code may be open in the new folder (the usual case after a rename): adding files next to
    // its own transcript is fine, and nothing that exists there is replaced
    if !dest.exists() {
        fs::rename(&src, &dest).map_err(|e| e.to_string())?;
        return Ok((dest.to_string_lossy().into_owned(), vec![]));
    }
    // the target is held too, so it can't be swapped for a junction while entries move into it
    let _dest_pin = pin_all(&[&dest]).map_err(|_| "the target is a link or not a folder".to_string())?;
    let has_files = |d: &Path| fs::read_dir(d).map(|r| r.flatten().next().is_some()).unwrap_or(true);
    let entries: Vec<fs::DirEntry> = fs::read_dir(&src).map_err(|e| e.to_string())?.flatten().collect();
    for e in &entries {
        let n = e.file_name();
        let d = dest.join(&n);
        if fs::symlink_metadata(&d).is_err() {
            continue;
        }
        let memory = n.to_string_lossy().eq_ignore_ascii_case("memory");
        if !(memory && (!has_files(&e.path()) || !has_files(&d))) {
            return Err(if memory { "both folders have Claude Code memory: merge them by hand".into() } else { format!("{} is in both", n.to_string_lossy()) });
        }
    }
    let mut moved: Vec<String> = vec![];
    // a failure halfway says what already moved, so it can be put back
    let fail = |e: String, moved: &[String]| if moved.is_empty() { e } else { format!("{e} (already moved to {}: {})", dest.display(), moved.join(", ")) };
    for e in &entries {
        let n = e.file_name();
        let d = dest.join(&n);
        if fs::symlink_metadata(&d).is_ok() {
            // an empty memory folder on one side: keep the one with notes
            if has_files(&d) {
                let _ = fs::remove_dir(e.path());
                continue;
            }
            fs::remove_dir(&d).map_err(|x| fail(x.to_string(), &moved))?;
        }
        fs::rename(e.path(), &d).map_err(|x| fail(x.to_string(), &moved))?;
        moved.push(n.to_string_lossy().into_owned());
    }
    let _ = fs::remove_dir(&src);
    Ok((dest.to_string_lossy().into_owned(), moved))
}

pub fn move_chats(id: &str, to: &str) -> Result<(String, Vec<String>), String> {
    move_in(&claude_home().ok_or("no Claude Code folder")?, &super::process_hay(), id, to)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, SystemTime};

    fn home(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rigsweep-chats-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("projects")).unwrap();
        d
    }
    fn line(cwd: &str) -> String {
        format!("{}\n", serde_json::json!({ "type": "user", "cwd": cwd }))
    }
    /// a chat folder for `cwd` with one session, its file history, written `age` ago
    fn backdate(p: &Path, by: Duration) {
        fs::File::options().write(true).open(p).unwrap().set_modified(SystemTime::now() - by).unwrap();
    }
    fn chat(home: &Path, folder: &str, sid: &str, cwds: &[&str], age: Duration) -> PathBuf {
        let d = home.join("projects").join(folder);
        fs::create_dir_all(&d).unwrap();
        let f = d.join(format!("{sid}.jsonl"));
        fs::write(&f, cwds.iter().map(|c| line(c)).collect::<String>()).unwrap();
        let h = home.join("file-history").join(sid);
        fs::create_dir_all(&h).unwrap();
        fs::write(h.join("a.txt@v1"), "0123456789").unwrap();
        backdate(&f, age);
        backdate(&h.join("a.txt@v1"), age);
        d
    }
    const OLD: Duration = Duration::from_secs(40 * 86400);
    fn find<'a>(v: &'a [Chat], id: &str) -> &'a Chat {
        v.iter().find(|c| c.id == id).unwrap_or_else(|| panic!("{id} missing: {v:?}"))
    }

    #[test]
    fn encoding_and_long_names() {
        assert_eq!(encode(r"C:\Users\dev\Desktop\my.app"), "C--Users-dev-Desktop-my-app");
        assert_eq!(encode("C:\\a\u{1F600}b"), "C--a--b");
        assert!(name_matches("c--Users-dev", "C--Users-dev"));
        let long = "a".repeat(250);
        assert!(name_matches(&long, &format!("{}-1x2y3z", &long[..200])));
        assert!(!name_matches(&"a".repeat(150), &"a".repeat(149)));
    }

    #[test]
    fn states_from_transcripts() {
        let h = home("states");
        let here = h.join("work").join("app");
        fs::create_dir_all(&here).unwrap();
        let here_s = here.to_string_lossy().into_owned();
        let gone_s = h.join("work").join("oldname").to_string_lossy().into_owned();
        chat(&h, &encode(&here_s), "11111111-aaaa", &[&here_s, &format!("{here_s}\\sub")], OLD);
        chat(&h, &encode(&gone_s), "22222222-bbbb", &[&gone_s], OLD);
        // a drive that isn't there: not "gone"
        chat(&h, "Q--nowhere-x", "33333333-cccc", &[r"Q:\nowhere\x"], OLD);
        // the only cwd is a folder the agent moved into: whose project this is isn't known
        chat(&h, "C--some-other", "44444444-dddd", &[&here_s], OLD);
        fs::create_dir_all(h.join("projects").join("C--empty")).unwrap();
        let v = scan_in(&h, &[]);
        let c = find(&v, &encode(&here_s));
        assert_eq!((c.state, c.project.as_str(), c.sessions, c.busy), ("here", here_s.as_str(), 1, false));
        assert!(c.bytes > 10, "file history counts: {}", c.bytes);
        assert!(c.idle_days >= 39);
        assert_eq!(find(&v, &encode(&gone_s)).state, "gone");
        assert_eq!(find(&v, "Q--nowhere-x").state, "offline");
        assert_eq!(find(&v, "C--some-other").state, "unknown");
        assert_eq!(find(&v, "C--empty").state, "empty");
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn a_renamed_project_that_was_merged_reads_as_its_new_folder() {
        let h = home("merged");
        let now_dir = h.join("newname");
        fs::create_dir_all(&now_dir).unwrap();
        let (new_s, old_s) = (now_dir.to_string_lossy().into_owned(), h.join("oldname").to_string_lossy().into_owned());
        let id = encode(&new_s);
        // old transcripts (older, the old folder) and one new one, in the same chat folder
        chat(&h, &id, "55555555-old1", &[&old_s], OLD + Duration::from_secs(86400));
        chat(&h, &id, "66666666-new1", &[&new_s], OLD);
        let v = scan_in(&h, &[]);
        let c = find(&v, &id);
        assert_eq!((c.state, c.sessions), ("here", 2));
        assert_eq!(c.project, new_s);
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn busy_when_written_lately_or_claude_runs_there() {
        let h = home("busy");
        let p = h.join("proj");
        fs::create_dir_all(&p).unwrap();
        let ps = p.to_string_lossy().into_owned();
        let id = encode(&ps);
        chat(&h, &id, "77777777-busy", &[&ps], Duration::from_secs(60));
        assert!(find(&scan_in(&h, &[]), &id).busy, "written a minute ago");
        assert!(verify_in(&h, &[], &id).is_err());
        let _ = fs::remove_dir_all(h.join("projects").join(&id));
        chat(&h, &id, "77777777-busy", &[&ps], OLD);
        let hay = vec![format!("{}\\|c:\\tools\\claude.exe|claude", ps.to_lowercase())];
        assert!(find(&scan_in(&h, &hay), &id).busy, "a claude process in the project");
        let other = vec![format!("{}\\|c:\\tools\\code.exe|code .", ps.to_lowercase())];
        assert!(!find(&scan_in(&h, &other), &id).busy, "an editor there doesn't count");
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn verify_finds_the_file_history_and_refuses_odd_names() {
        let h = home("verify");
        let gone_s = h.join("gone").to_string_lossy().into_owned();
        let id = encode(&gone_s);
        chat(&h, &id, "88888888-hist", &[&gone_s], OLD);
        let (dir, hist, _pins) = verify_in(&h, &[], &id).unwrap();
        assert_eq!(dir, h.join("projects").join(&id));
        assert_eq!(hist, vec![h.join("file-history").join("88888888-hist")]);
        for bad in ["..", "a\\b", "", "C:x"] {
            assert!(verify_in(&h, &[], bad).is_err(), "{bad}");
        }
        assert!(verify_in(&h, &[], "C--not-there").is_err());
        let _ = fs::remove_dir_all(&h);
    }

    fn junction(link: &Path, to: &Path) {
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(link).arg(to).output().is_ok_and(|o| o.status.success());
        assert!(ok, "mklink /J {}", link.display());
    }

    #[test]
    fn links_above_a_chat_folder_are_refused() {
        let h = home("links");
        let gone_s = h.join("gone").to_string_lossy().into_owned();
        let id = encode(&gone_s);
        chat(&h, &id, "cccccccc-link", &[&gone_s], OLD);
        // file-history swapped for a junction to a folder outside ~/.claude
        let outside = h.join("outside");
        fs::create_dir_all(outside.join("cccccccc-link")).unwrap();
        fs::remove_dir_all(h.join("file-history")).unwrap();
        junction(&h.join("file-history"), &outside);
        assert!(verify_in(&h, &[], &id).unwrap_err().contains("link"));
        fs::remove_dir(h.join("file-history")).unwrap();
        // projects itself a junction
        let real = h.join("real-projects");
        fs::rename(h.join("projects"), &real).unwrap();
        junction(&h.join("projects"), &real);
        assert!(verify_in(&h, &[], &id).unwrap_err().contains("link"));
        assert!(move_in(&h, &[], &id, &h.to_string_lossy()).is_err());
        let _ = fs::remove_dir(h.join("projects"));
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn pinned_parents_still_let_the_chat_folder_go() {
        let h = home("pinned");
        let gone_s = h.join("gone").to_string_lossy().into_owned();
        let id = encode(&gone_s);
        chat(&h, &id, "dddddddd-pin1", &[&gone_s], OLD);
        let (dir, hist, pins) = verify_in(&h, &[], &id).unwrap();
        // what a move to the Recycle Bin does: the folder leaves its parent, which stays held
        let away = std::env::temp_dir().join(format!("rigsweep-chats-away-{}", std::process::id()));
        let _ = fs::remove_dir_all(&away);
        fs::rename(&dir, &away).unwrap();
        fs::rename(&hist[0], away.join("hist")).unwrap();
        assert!(fs::rename(h.join("projects"), h.join("swapped")).is_err(), "a pinned parent can't be renamed");
        drop(pins);
        let _ = fs::remove_dir_all(&away);
        let _ = fs::remove_dir_all(&h);
    }

    /// Puts a tiny test folder in the Recycle Bin: run by hand (cargo test -- --ignored recycle_while_pinned)
    #[test]
    #[ignore]
    fn recycle_while_pinned() {
        let h = home("recycle");
        let gone_s = h.join("gone").to_string_lossy().into_owned();
        let id = encode(&gone_s);
        chat(&h, &id, "eeeeeeee-bin1", &[&gone_s], OLD);
        let (dir, hist, _pins) = verify_in(&h, &[], &id).unwrap();
        crate::util::recycle(&dir).unwrap();
        crate::util::recycle(&hist[0]).unwrap();
        assert!(!dir.exists() && !hist[0].exists());
        drop(_pins);
        let _ = fs::remove_dir_all(&h);
    }

    #[test]
    fn chat_folder_names() {
        for ok in ["C--Users-dev-app", "C--Users-dev-app.bak", "D--x_y"] {
            assert!(chat_name_ok(ok), "{ok}");
        }
        for bad in ["", ".", "..", "...", "C--a.", "C--a ", "a\\b", "a/b", "C:x", "-.-."] {
            assert!(!chat_name_ok(bad), "{bad:?}");
        }
    }

    #[test]
    fn move_to_the_new_folder() {
        let h = home("move");
        let new_dir = h.join("renamed");
        fs::create_dir_all(&new_dir).unwrap();
        let (new_s, old_s) = (new_dir.to_string_lossy().into_owned(), h.join("before").to_string_lossy().into_owned());
        let old_id = encode(&old_s);
        let src = chat(&h, &old_id, "99999999-mov1", &[&old_s], OLD);
        fs::create_dir_all(src.join("memory")).unwrap();
        fs::write(src.join("memory").join("MEMORY.md"), "notes").unwrap();
        backdate(&src.join("memory").join("MEMORY.md"), OLD);
        // no chat folder there yet: the folder is renamed
        let (dest, moved) = move_in(&h, &[], &old_id, &format!("\"{new_s}\\\"")).unwrap();
        let dest = PathBuf::from(dest);
        assert!(moved.is_empty(), "renamed as a whole");
        assert_eq!(dest, h.join("projects").join(encode(&new_s)));
        assert!(dest.join("memory").join("MEMORY.md").is_file() && !src.exists());
        // into an existing one: merged; a second memory with notes is refused, nothing moved
        let src2 = chat(&h, &old_id, "aaaaaaaa-mov2", &[&old_s], OLD);
        fs::create_dir_all(src2.join("memory")).unwrap();
        fs::write(src2.join("memory").join("x.md"), "other").unwrap();
        backdate(&src2.join("memory").join("x.md"), OLD);
        assert!(move_in(&h, &[], &old_id, &new_s).unwrap_err().contains("memory"));
        assert!(src2.join("aaaaaaaa-mov2.jsonl").is_file());
        fs::remove_dir_all(src2.join("memory")).unwrap();
        let (_, moved) = move_in(&h, &[], &old_id, &new_s).unwrap();
        assert!(moved.contains(&"aaaaaaaa-mov2.jsonl".to_string()), "{moved:?}");
        assert!(dest.join("aaaaaaaa-mov2.jsonl").is_file() && dest.join("99999999-mov1.jsonl").is_file() && !src2.exists());
        // Claude Code running in the new folder doesn't block it
        let src3 = chat(&h, &old_id, "bbbbbbbb-mov3", &[&old_s], OLD);
        let hay = vec![format!("{}\\|c:\\tools\\claude.exe|claude", new_s.to_lowercase())];
        move_in(&h, &hay, &old_id, &new_s).unwrap();
        assert!(dest.join("bbbbbbbb-mov3.jsonl").is_file() && !src3.exists());
        assert!(move_in(&h, &[], &encode(&new_s), &new_s).is_err(), "onto itself");
        assert!(move_in(&h, &[], &encode(&new_s), &h.join("missing").to_string_lossy()).is_err());
        let _ = fs::remove_dir_all(&h);
    }
}
