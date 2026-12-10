//! Dev Cleanup: find stale dev processes (Node, Python, Java/Gradle, .NET, Ruby, PHP, Rust, Go,
//! AI-agent CLIs, MCP servers, automation browsers, the WSL 2 / Docker VM) left behind by closed terminals and old sessions, and end
//! them (whole process tree) on request. Nothing is ever killed automatically; the UI pre-selects
//! only what is clearly stale.

use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::time::Instant;
use sysinfo::{Pid, Process, System};

use crate::util;

/// Native AI coding-agent CLIs.
const AGENT_EXES: &[&str] = &["claude.exe", "codex.exe", "opencode.exe", "gemini.exe", "aider.exe", "goose.exe"];
/// Markers in a runtime's command line that mean "this is an agent CLI".
const AGENT_MARKERS: &[&str] = &[
    "@anthropic-ai/claude-code", "@openai/codex", "@google/gemini-cli", "opencode-ai", "aider", "goose",
];

/// Executables RigSweep looks at (everything else is ignored). Used to limit the
/// expensive command-line / working-dir refresh to candidates only.
pub const SCAN_NAMES: &[&str] = &[
    // node
    "node.exe", "bun.exe", "deno.exe", "esbuild.exe",
    // python
    "python.exe", "pythonw.exe", "uvicorn.exe", "gunicorn.exe", "jupyter-lab.exe", "jupyter-notebook.exe",
    "streamlit.exe", "celery.exe", "flask.exe",
    // jvm
    "java.exe", "javaw.exe",
    // .NET
    "dotnet.exe", "vbcscompiler.exe", "msbuild.exe",
    // others
    "ruby.exe", "rubyw.exe", "php.exe", "php-cgi.exe", "cargo.exe", "go.exe",
    // WSL 2 / Docker Desktop VM, and wsl.exe sessions (only listed once orphaned)
    "vmmemwsl", "wsl.exe",
    // agents
    "claude.exe", "codex.exe", "opencode.exe", "gemini.exe", "aider.exe", "goose.exe",
    // browsers: only automation instances (Playwright / Puppeteer / --headless) are kept
    "chrome.exe", "msedge.exe", "chrome-headless-shell.exe", "headless_shell.exe",
];

/// Non-interactive shells that only exist to launch something (`cmd /c npx ...`). A process whose
/// only living ancestors are such wrappers is orphaned once the wrapper's own parent is gone:
/// that is how MCP servers started by an agent CLI on Windows outlive the agent.
/// Git Bash's `bash -c ...` / `bash /c/.../npx vite` count too: agent CLIs run every command that way.
pub const WRAPPER_NAMES: &[&str] = &["cmd.exe", "powershell.exe", "pwsh.exe", "bash.exe", "sh.exe", "dash.exe", "zsh.exe"];

/// Git Bash / MSYS2 / Cygwin tools that are meant to run in the background on their own
/// (agents, servers) or are the user's terminal window: never collected as leftovers.
const POSIX_KEEP: &[&str] = &[
    "mintty.exe", "ssh-agent.exe", "gpg-agent.exe", "dirmngr.exe", "keyboxd.exe", "scdaemon.exe", "tmux.exe",
    "screen.exe", "sshd.exe", "cygserver.exe", "pageant.exe", "winpty-agent.exe", "conhost.exe",
];

/// Command-line hints that a browser was started by an automation tool, with its own throwaway
/// profile, not by the user.
const AUTOMATION_BROWSER_MARKERS: &[&str] = &[
    "--headless", "/ms-playwright/", "playwright_chromiumdev_profile", "/puppeteer/", "puppeteer_dev_chrome_profile",
    "--remote-debugging-pipe", "chrome-headless-shell",
];

/// Python also runs ordinary desktop tools, so it only counts with a dev signature.
const PY_MARKERS: &[&str] = &[
    "uvicorn", "gunicorn", "hypercorn", "flask", "django", "manage.py", "fastapi", "jupyter", "ipykernel",
    "streamlit", "gradio", "celery", "pytest", "http.server", "mkdocs", "mcp", "langgraph", "/.venv/",
    "/venv/", "/envs/", "poetry", "pipenv", "/uv/", "watchfiles", "webpack", "vite",
];
/// Java likewise: only build daemons and dev servers.
const JAVA_MARKERS: &[&str] = &[
    "gradledaemon", "gradleworkermain", "kotlincompiledaemon", "plexus-classworlds", "maven",
    "springframework", "spring-boot", "quarkus", "micronaut", "sbt-launch", "jetty", "tomcat", "gradle",
];
/// Build servers designed to linger in the background; ending them is harmless (they restart).
const DAEMON_MARKERS: &[&str] = &[
    "gradledaemon", "kotlincompiledaemon", "vbcscompiler", "nodereuse:true", "/nodereuse", "sbt-launch",
];

/// GUI apps whose children (language servers, MCP servers, extension hosts) must not be touched.
const OWNER_APPS: &[&str] = &[
    "code.exe", "code - insiders.exe", "cursor.exe", "windsurf.exe", "zed.exe", "devenv.exe",
    "idea64.exe", "webstorm64.exe", "rider64.exe", "pycharm64.exe", "goland64.exe", "phpstorm64.exe",
    "clion64.exe", "rustrover64.exe", "studio64.exe", "sublime_text.exe", "fleet.exe", "datagrip64.exe",
    "rubymine64.exe", "spyder.exe", "positron.exe",
];

/// Before RigSweep has watched a tree long enough, "old and quiet right now" also counts as idle,
/// but never sooner than this (a single quiet CPU sample means little).
const IDLE_AGE_FLOOR_SECS: u64 = 2 * 3600;

/// Process managers run their daemon with no parent on purpose (pm2's "God Daemon", forever's
/// monitor). Their daemon and the apps they run are intentional background services: listed,
/// never pre-selected, never auto-ended. Matched on the lowercased command line.
const MANAGERS: &[(&str, &str)] = &[
    (r"pm2\lib\daemon.js", "pm2"),
    ("pm2/lib/daemon.js", "pm2"),
    (r"pm2\lib\processcontainer", "pm2"),
    ("pm2/lib/processcontainer", "pm2"),
    ("god daemon", "pm2"),
    ("pm2-windows-service", "pm2"),
    ("pm2-installer", "pm2"),
    (r"forever\bin\monitor", "forever"),
    ("forever/bin/monitor", "forever"),
    (r"forever\lib\forever\worker", "forever"),
];

fn manager_of(cmd_lower: &str) -> Option<&'static str> {
    MANAGERS.iter().find(|(m, _)| cmd_lower.contains(m)).map(|(_, n)| *n)
}

/// Keeprun's service runs dev apps on purpose and restarts them when they end. Matched on the
/// process name: an unelevated scan can't read the service's command line.
const KEEPRUN_AGENT: &str = "keeprun-agent.exe";

/// The process manager a process is, by its lowercased name and command line.
fn manager_of_proc(name_lower: &str, cmd_lower: &str) -> Option<&'static str> {
    if name_lower == KEEPRUN_AGENT {
        return Some("Keeprun");
    }
    manager_of(cmd_lower)
}

/// Command lines the user marked "Keep this" (a deliberately detached job), lowercased.
static KEEP: std::sync::RwLock<Vec<String>> = std::sync::RwLock::new(Vec::new());

pub fn set_keep(v: &[String]) {
    if let Ok(mut k) = KEEP.write() {
        *k = v.iter().map(|s| keep_key(s)).filter(|s| !s.is_empty()).collect();
    }
}

/// How a kept command line is remembered: trimmed and lowercased.
pub fn keep_key(cmd: &str) -> String {
    cmd.trim().chars().take(400).collect::<String>().to_lowercase()
}

fn is_kept(cmd: &str) -> bool {
    let k = keep_key(cmd);
    !k.is_empty() && KEEP.read().is_ok_and(|v| v.contains(&k))
}

/// An orphaned Git Bash / MSYS tool younger than this may be a command still finishing.
const POSIX_LEFTOVER_MIN_SECS: u64 = 10 * 60;

#[derive(Serialize, Clone, Debug)]
pub struct DevProc {
    pub pid: u32,
    /// process start time (unix secs); sent back on kill so a reused PID is never hit
    pub start_time: u64,
    pub name: String,
    /// "agent" | "runtime" | "vm"
    pub kind: &'static str,
    /// node | python | java | dotnet | ruby | php | rust | go | browser | wsl | agent
    pub eco: &'static str,
    /// friendly label, e.g. "astro", "vite", "claude"
    pub label: String,
    /// project folder name guessed from cwd / command line (for display)
    pub project: String,
    /// the same folder as a full path: two projects can share a folder name
    pub project_path: String,
    pub cmd: String,
    pub parent_pid: u32,
    pub parent_name: String,
    pub age_secs: u64,
    /// how long RigSweep has watched this tree use no CPU
    pub quiet_secs: u64,
    pub cpu: f32,
    /// CPU time the whole tree has used since it started (seconds)
    pub cpu_secs: u64,
    /// own memory + all descendants
    pub tree_mem: u64,
    pub tree_count: usize,
    pub ports: Vec<u16>,
    /// reason codes for the UI: mcp | duplicate | orphan | idle | serving | owned | daemon | managed | kept
    pub reasons: Vec<&'static str>,
    /// run by a process manager (pm2, forever): an intentional background service
    pub manager: &'static str,
    /// the user marked this command line "Keep this"
    pub kept: bool,
    pub stale: bool,
    /// owned by an editor / desktop app (language server, MCP server…): never killable here
    pub protected: bool,
    pub owner: String,
    /// for a "duplicate" MCP server: PID of the newer copy of the same server that is also running
    pub dup_of: u32,
    /// (pid, start_time) of the root and every descendant counted in this tree, root first
    #[serde(skip)]
    pub members: Vec<(u32, u64)>,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct DevReport {
    pub items: Vec<DevProc>,
    pub total_mem: u64,
    pub stale_mem: u64,
    pub stale_count: usize,
}

#[derive(Deserialize, Clone, Debug)]
pub struct KillTarget {
    pub pid: u32,
    pub start_time: u64,
    /// what the user saw when they ticked the row; re-verified against a fresh scan
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub project: String,
    #[serde(default)]
    pub project_path: String,
    #[serde(default)]
    pub ports: Vec<u16>,
}

/// Does the freshly scanned row still describe the same thing the user confirmed?
/// Kills are by PID tree (never by port), so this guards against changes between scan and click.
pub fn verify_target(item: &DevProc, t: &KillTarget) -> Result<(), String> {
    if item.pid != t.pid || item.start_time != t.start_time {
        return Err("no longer running (or PID was reused)".into());
    }
    let path_changed = !t.project_path.is_empty() && !item.project_path.eq_ignore_ascii_case(&t.project_path);
    if (!t.label.is_empty() && item.label != t.label) || (!t.project.is_empty() && item.project != t.project) || path_changed {
        return Err(format!("now looks like {} in {}; rescan before ending it", item.label, item.project));
    }
    if !t.ports.is_empty() && !item.ports.is_empty() && !t.ports.iter().any(|p| item.ports.contains(p)) {
        return Err(format!("ports changed since scan ({:?} -> {:?}); rescan before ending it", t.ports, item.ports));
    }
    Ok(())
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct KillResult {
    pub ended: Vec<String>,
    pub failed: Vec<String>,
    /// sum of the ended trees' memory as last measured (an estimate; the live meter shows the real drop)
    pub freed_mem: u64,
    /// RAM in use right before the first kill, from the live meter (0 if it has no sample yet)
    pub mem_before: u64,
    /// what was ended, by category only (for the Impact counters)
    pub impact: Vec<crate::impact::Freed>,
    /// CPU the ended trees were using (% of the whole CPU, as last measured)
    #[serde(default)]
    pub freed_cpu: f32,
    /// CPU time the ended trees had used while they ran (seconds)
    pub cpu_secs: u64,
    /// how long the ended trees had been running, added up (seconds)
    pub run_secs: u64,
}

/// Remembers when each process tree last used CPU, so "idle" is measured, not guessed.
#[derive(Default)]
pub struct IdleTracker {
    seen: HashMap<u32, (u64, u64, Instant)>, // pid -> (start_time, tree cpu ms, last change)
}

impl IdleTracker {
    fn idle_secs(&mut self, pid: u32, start: u64, cpu_ms: u64) -> Option<u64> {
        let now = Instant::now();
        let e = self.seen.entry(pid).or_insert((start, cpu_ms, now));
        if e.0 != start {
            *e = (start, cpu_ms, now);
            return None;
        }
        // tolerate tiny housekeeping ticks (timers, GC)
        if cpu_ms > e.1 + 250 {
            e.1 = cpu_ms;
            e.2 = now;
        }
        Some(e.2.elapsed().as_secs())
    }

    fn retain(&mut self, alive: &HashSet<u32>) {
        self.seen.retain(|pid, _| alive.contains(pid));
    }
}

fn lower_name(p: &Process) -> String {
    p.name().to_string_lossy().to_ascii_lowercase()
}

fn cmdline(p: &Process) -> String {
    p.cmd().iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" ")
}

fn is_desktop_app(p: &Process) -> bool {
    p.exe().map(|e| e.to_string_lossy().to_ascii_lowercase().contains("\\windowsapps\\")).unwrap_or(false)
}

/// How a process is shown: kind = "agent" | "runtime" | "vm", eco = ecosystem key for the UI.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Class {
    pub kind: &'static str,
    pub eco: &'static str,
    pub daemon: bool,
}

fn has_any(hay: &str, needles: &[&str]) -> bool {
    needles.iter().any(|m| hay.contains(m))
}

/// A Chromium instance driven by Playwright / Puppeteer / an agent's browser tool. These run with
/// a throwaway profile, so they never hold the user's real browser profile open.
/// `hay` is the exe path and command line, lowercase with forward slashes.
pub fn is_automation_browser(name: &str, hay: &str) -> bool {
    let n = name.to_ascii_lowercase();
    n == "chrome-headless-shell.exe" || n == "headless_shell.exe" || has_any(hay, AUTOMATION_BROWSER_MARKERS)
}

/// Is this a Model Context Protocol server? Looks for `mcp` as its own word in the package /
/// script names (`@modelcontextprotocol/server-x`, `mcp-server-git`, `playwright-mcp`, `fastmcp`).
pub fn is_mcp(cmd: &str) -> bool {
    let c = cmd.to_ascii_lowercase();
    if c.contains("modelcontextprotocol") || c.contains("fastmcp") {
        return true;
    }
    c.split(['/', '\\', ' ', '"', '@', '=', '.', ':'])
        .any(|tok| tok.split(['-', '_']).any(|w| w == "mcp"))
}

/// An MCP server is meant to run once per agent session. If a newer copy of the same server is
/// running outside this row's own tree, this one is most likely a leftover: returns that newer PID.
/// `copies` = every running MCP server process (pid, start time, label), nested ones included.
pub fn newer_copy(label: &str, start: u64, own_tree: &HashSet<u32>, copies: &[(u32, u64, String)]) -> Option<u32> {
    copies
        .iter()
        .filter(|(pid, st, l)| l == label && *st > start && !own_tree.contains(pid))
        .max_by_key(|(_, st, _)| *st)
        .map(|(pid, _, _)| *pid)
}

/// `cmd /c ...`, `powershell -Command ...`: a shell that exits when its command does.
pub fn is_wrapper_cmd(name: &str, args: &[String]) -> bool {
    let n = name.to_ascii_lowercase();
    let has = |flags: &[&str]| args.iter().skip(1).any(|a| flags.iter().any(|f| a.eq_ignore_ascii_case(f)));
    match n.as_str() {
        "cmd.exe" => has(&["/c"]) && !has(&["/k"]),
        "powershell.exe" | "pwsh.exe" => {
            has(&["-c", "-command", "-file", "-encodedcommand", "-ec"]) && !has(&["-noexit"])
        }
        // `bash -c "..."` or `bash script args`; a bare / `-i` / `--login` bash is someone's terminal
        "bash.exe" | "sh.exe" | "dash.exe" | "zsh.exe" => {
            let runs_something = has(&["-c"]) || args.iter().skip(1).any(|a| !a.starts_with('-') && !a.is_empty());
            runs_something && !has(&["-i", "-s"])
        }
        _ => false,
    }
}

/// Which POSIX userland on Windows an exe belongs to (Git for Windows, MSYS2, Cygwin), if any.
/// `git*.exe` itself is left out: a git command may be in the middle of writing a repository.
pub fn posix_flavor(exe: &str) -> Option<&'static str> {
    let e = exe.to_ascii_lowercase().replace('\\', "/");
    let name = e.rsplit('/').next().unwrap_or("");
    if name.is_empty() || name.starts_with("git") || POSIX_KEEP.contains(&name) {
        return None;
    }
    // usr/bin, mingw64/bin, bin
    if !e.contains("/bin/") {
        None
    } else if e.contains("/msys64/") || e.contains("/msys2/") {
        Some("MSYS2")
    } else if e.contains("/cygwin64/") || e.contains("/cygwin/") {
        Some("Cygwin")
    } else if e.contains("/git/") || e.contains("/portablegit/") || e.contains("/git-sdk") {
        Some("Git Bash")
    } else {
        None
    }
}

/// `wsl.exe [-d distro] [-u user] [--cd dir] [-e|--exec|--] command...` -> (distro, command).
/// The command is empty for an interactive shell. None for management calls (`--shutdown`,
/// `-l`, `--install`, `--update`...): those are not sessions.
pub fn wsl_session(cmd: &str) -> Option<(String, String)> {
    let args: Vec<&str> = cmd.split_whitespace().map(|s| s.trim_matches('"')).collect();
    let mut distro = String::new();
    let mut i = 1;
    while i < args.len() {
        match args[i].to_ascii_lowercase().as_str() {
            "-d" | "--distribution" | "--distribution-id" => {
                distro = args.get(i + 1).unwrap_or(&"").to_string();
                i += 2;
            }
            "-u" | "--user" | "--cd" | "--shell-type" => i += 2,
            "--system" | "~" => i += 1,
            "-e" | "--exec" | "--" => {
                i += 1;
                break;
            }
            s if s.starts_with('-') => return None,
            _ => break,
        }
    }
    let command = args.get(i..).unwrap_or(&[]).join(" ");
    Some((if distro.is_empty() { "default".into() } else { distro }, command))
}

/// Distros running in the WSL 2 VM right now (`wsl --list --running --quiet`). Doesn't start WSL.
fn wsl_running() -> Vec<String> {
    match util::run("wsl.exe", &["--list", "--running", "--quiet"]) {
        Ok(o) if o.ok => o.stdout.lines().map(|l| l.trim().trim_matches('\0').to_string()).filter(|l| !l.is_empty()).collect(),
        _ => vec![],
    }
}

/// Pure classification from name / exe path / command line (lowercase handled here).
pub fn classify_parts(name: &str, exe: &str, cmd: &str) -> Option<Class> {
    let n = name.to_ascii_lowercase();
    let exe = exe.to_ascii_lowercase().replace('\\', "/");
    let c = cmd.to_ascii_lowercase().replace('\\', "/");
    let daemon = has_any(&c, DAEMON_MARKERS) || n == "vbcscompiler.exe";
    let mk = |kind, eco| Some(Class { kind, eco, daemon });
    if AGENT_EXES.contains(&n.as_str()) {
        // the Claude / ChatGPT desktop apps also ship e.g. a claude.exe; only CLIs count
        return if exe.contains("/windowsapps/") { None } else { mk("agent", "agent") };
    }
    match n.as_str() {
        "vmmemwsl" => mk("vm", "wsl"),
        "wsl.exe" => {
            if wsl_session(cmd).is_some() { mk("runtime", "wsl") } else { None }
        }
        "node.exe" | "bun.exe" | "deno.exe" | "esbuild.exe" => {
            if has_any(&c, AGENT_MARKERS) { mk("agent", "node") } else { mk("runtime", "node") }
        }
        "python.exe" | "pythonw.exe" => {
            if c.contains("aider") || c.contains("goose") {
                mk("agent", "python")
            } else if has_any(&c, PY_MARKERS) || has_any(&exe, &["/.venv/", "/venv/", "/envs/", "/pypoetry/", "/uv/"]) {
                mk("runtime", "python")
            } else {
                None
            }
        }
        "uvicorn.exe" | "gunicorn.exe" | "jupyter-lab.exe" | "jupyter-notebook.exe" | "streamlit.exe" | "celery.exe" | "flask.exe" => {
            mk("runtime", "python")
        }
        "java.exe" | "javaw.exe" => {
            if has_any(&c, JAVA_MARKERS) { mk("runtime", "java") } else { None }
        }
        "dotnet.exe" | "vbcscompiler.exe" | "msbuild.exe" => mk("runtime", "dotnet"),
        "ruby.exe" | "rubyw.exe" => mk("runtime", "ruby"),
        "php.exe" | "php-cgi.exe" => mk("runtime", "php"),
        "cargo.exe" => mk("runtime", "rust"),
        "go.exe" => mk("runtime", "go"),
        "chrome.exe" | "msedge.exe" | "chrome-headless-shell.exe" | "headless_shell.exe" => {
            if is_automation_browser(&n, &format!("{exe} {c}")) { mk("runtime", "browser") } else { None }
        }
        _ => None,
    }
}

fn classify(p: &Process) -> Option<Class> {
    let n = lower_name(p);
    if !SCAN_NAMES.contains(&n.as_str()) {
        return None;
    }
    let exe = p.exe().map(|e| e.to_string_lossy().into_owned()).unwrap_or_default();
    classify_parts(&n, &exe, &cmdline(p))
}

/// Friendly label + project folder from the command line / working dir.
/// "C:\x\proj\node_modules\.bin\..\astro\bin\astro.mjs dev" -> ("astro", "proj")
pub fn describe(name: &str, cmd: &str, cwd: &str) -> (String, String) {
    let (label, path) = describe_ex(name, cmd, cwd);
    (label, folder_name(&path))
}

fn folder_name(path: &str) -> String {
    path.rsplit('\\').next().unwrap_or("").to_string()
}

/// The project as people know it: a monorepo package shows from the repo root
/// (`shop/apps/web`, not just `web`, which every monorepo has). The root is the nearest
/// folder holding `.git` (a dir, or a file for worktrees and submodules); without one,
/// just the folder name.
fn project_label(path: &str, is_root: &mut impl FnMut(&std::path::Path) -> bool) -> String {
    let leaf = folder_name(path);
    if path.is_empty() {
        return leaf;
    }
    let p = std::path::Path::new(path);
    // a dozen levels is deeper than any real package layout; never treat a drive root as a repo
    for dir in p.ancestors().take(12) {
        if dir.parent().is_none() {
            break;
        }
        if is_root(dir) {
            let Ok(rel) = p.strip_prefix(dir) else { break };
            let mut parts = vec![dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()];
            parts.extend(rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()));
            return parts.join("/");
        }
    }
    leaf
}

/// Like `describe`, but the project is the full folder path (Windows separators).
pub fn describe_ex(name: &str, cmd: &str, cwd: &str) -> (String, String) {
    let c = cmd.replace('\\', "/");
    let lc = c.to_ascii_lowercase();
    let n = name.to_ascii_lowercase();
    let base = |s: &str| s.trim_matches('"').trim_end_matches('/').rsplit('/').next().unwrap_or("").to_string();
    let args: Vec<&str> = c.split_whitespace().map(|s| s.trim_matches('"')).collect();
    let mut label = name.trim_end_matches(".exe").trim_end_matches(".EXE").to_string();
    let mut project = String::new();

    let script_with = |exts: &[&str]| -> Option<String> {
        args.iter().skip(1).find(|a| {
            let a = a.to_ascii_lowercase();
            exts.iter().any(|e| a.ends_with(e))
        }).map(|a| base(a))
    };
    let after_flag = |flag: &str| -> Option<String> {
        args.iter().position(|a| *a == flag).and_then(|i| args.get(i + 1)).map(|s| s.to_string())
    };

    let is_browser = matches!(n.as_str(), "chrome.exe" | "msedge.exe" | "chrome-headless-shell.exe" | "headless_shell.exe");
    if n == "wsl.exe" {
        // "WSL · Ubuntu", project column = what it runs inside Linux (its Windows cwd means nothing)
        let (distro, command) = wsl_session(cmd).unwrap_or_default();
        let command = if command.is_empty() { "bash (interactive)".to_string() } else { command.chars().take(120).collect() };
        return (format!("WSL · {distro}"), command);
    }
    if n == "vmmemwsl" {
        label = "WSL 2 / Docker".into();
    } else if is_browser {
        let tool = if lc.contains("playwright") { "Playwright " } else if lc.contains("puppeteer") { "Puppeteer " } else { "" };
        let what = if n == "msedge.exe" { "Edge" } else if lc.contains("chromium") || lc.contains("ms-playwright") { "Chromium" } else { "Chrome" };
        let headless = if lc.contains("--headless") || n.contains("headless") { " (headless)" } else { "" };
        label = format!("{tool}{what}{headless}");
    } else if let Some(pkg) = npx_package(&args) {
        label = pkg;
    } else if n == "vbcscompiler.exe" {
        label = "Roslyn compiler server".into();
    } else if n == "msbuild.exe" {
        label = "MSBuild node".into();
    } else if n.starts_with("java") {
        label = if lc.contains("gradledaemon") { "Gradle daemon".into() }
            else if lc.contains("gradleworkermain") { "Gradle worker".into() }
            else if lc.contains("kotlincompiledaemon") { "Kotlin daemon".into() }
            else if lc.contains("plexus-classworlds") || lc.contains("maven") { "Maven".into() }
            else if lc.contains("springframework") || lc.contains("spring-boot") { "Spring Boot".into() }
            else if lc.contains("quarkus") { "Quarkus".into() }
            else if let Some(j) = after_flag("-jar") { base(&j) }
            else { "java".into() };
    } else if n.starts_with("python") {
        if let Some(m) = after_flag("-m") {
            label = m;
        } else if let Some(s) = script_with(&[".py"]) {
            label = s;
        }
    } else if n == "dotnet.exe" {
        label = match args.get(1).map(|a| a.to_ascii_lowercase()) {
            Some(a) if a == "watch" || a == "run" || a == "test" => format!("dotnet {a}"),
            _ => script_with(&[".dll"]).unwrap_or_else(|| "dotnet".into()),
        };
    } else if n == "cargo.exe" || n == "go.exe" {
        if let Some(sub) = args.get(1) {
            label = format!("{} {}", label, sub);
        }
    } else if let Some(i) = lc.rfind("node_modules/") {
        let after = &c[i + "node_modules/".len()..];
        let pkg: Vec<&str> = after.split('/').filter(|s| !s.is_empty() && *s != ".bin" && *s != "..").collect();
        if let Some(first) = pkg.first() {
            label = if first.starts_with('@') && pkg.len() > 1 { format!("{}/{}", first, pkg[1]) } else { first.to_string() };
            label = label.trim_matches('"').to_string();
        }
        if let Some(j) = lc.find("node_modules/") {
            project = c[..j].trim_start_matches('"').to_string();
        }
    } else if let Some(s) = script_with(&[".js", ".mjs", ".cjs", ".ts", ".rb", ".php"]) {
        label = s;
    }
    // a browser's working dir is its install folder, not a project
    if !cwd.is_empty() && n != "vmmemwsl" && !is_browser {
        project = cwd.to_string();
    }
    let project = project.replace('/', "\\").trim_end_matches('\\').to_string();
    (label, project)
}

/// `node .../npx-cli.js -y @scope/pkg@1.2 arg` -> "@scope/pkg"
fn npx_package(args: &[&str]) -> Option<String> {
    let i = args.iter().position(|a| {
        let a = a.to_ascii_lowercase().replace('\\', "/");
        a.ends_with("/npx-cli.js") || a.ends_with("/npx") || a.ends_with("/npx.cmd") || a == "npx"
    })?;
    let mut rest = args[i + 1..].iter();
    while let Some(a) = rest.next() {
        if *a == "-p" || *a == "--package" {
            rest.next();
            continue;
        }
        if a.starts_with('-') || a.is_empty() {
            continue;
        }
        // strip a version / tag suffix, keeping the scope's leading '@'
        let s = match a.char_indices().skip(1).find(|&(_, c)| c == '@') {
            Some((at, _)) => &a[..at],
            None => a,
        };
        return Some(s.to_string());
    }
    None
}

/// Listening TCP ports per PID (IPv4 + IPv6), via GetExtendedTcpTable (locale independent).
pub fn listening_ports() -> HashMap<u32, Vec<u16>> {
    use windows::Win32::NetworkManagement::IpHelper::{GetExtendedTcpTable, TCP_TABLE_OWNER_PID_LISTENER};
    let mut out: HashMap<u32, Vec<u16>> = HashMap::new();
    // (address family, row size, offset of local port, offset of owning pid)
    for (af, row, port_off, pid_off) in [(2u32, 24usize, 8usize, 20usize), (23u32, 56usize, 20usize, 52usize)] {
        let mut size = 0u32;
        unsafe { GetExtendedTcpTable(None, &mut size, false, af, TCP_TABLE_OWNER_PID_LISTENER, 0) };
        if size == 0 {
            continue;
        }
        let mut buf = vec![0u8; size as usize + 1024];
        size = buf.len() as u32;
        let rc = unsafe {
            GetExtendedTcpTable(Some(buf.as_mut_ptr() as *mut _), &mut size, false, af, TCP_TABLE_OWNER_PID_LISTENER, 0)
        };
        if rc != 0 {
            continue;
        }
        let rd = |o: usize| u32::from_ne_bytes([buf[o], buf[o + 1], buf[o + 2], buf[o + 3]]);
        let n = rd(0) as usize;
        for i in 0..n {
            let base = 4 + i * row;
            if base + row > buf.len() {
                break;
            }
            let raw = rd(base + port_off);
            let port = u16::from_be((raw & 0xFFFF) as u16);
            let pid = rd(base + pid_off);
            let v = out.entry(pid).or_default();
            if !v.contains(&port) {
                v.push(port);
            }
        }
    }
    for v in out.values_mut() {
        v.sort_unstable();
    }
    out
}

pub fn scan(sys: &System, tracker: &mut IdleTracker, idle_minutes: u32) -> DevReport {
    let idle_after = idle_minutes.max(1) as u64 * 60;
    let procs = sys.processes();
    let ncpu = sys.cpus().len().max(1) as f32;
    let ports = listening_ports();
    let me = std::process::id();
    // many processes share a folder: look each repo root up once per scan
    let mut roots: HashMap<std::path::PathBuf, bool> = HashMap::new();
    let mut is_root = |d: &std::path::Path| *roots.entry(d.to_path_buf()).or_insert_with(|| d.join(".git").exists());

    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, p) in procs {
        if let Some(pp) = p.parent() {
            children.entry(pp.as_u32()).or_default().push(pid.as_u32());
        }
    }
    let get = |pid: u32| procs.get(&Pid::from_u32(pid));
    // a parent only counts if it started before the child (otherwise the PID was reused)
    let live_parent = |p: &Process| -> Option<u32> {
        let pp = p.parent()?.as_u32();
        let parent = get(pp)?;
        (parent.start_time() <= p.start_time()).then_some(pp)
    };

    // nearest ancestor that isn't a launch-only shell; None = everything above us is gone
    let real_parent = |p: &Process| -> Option<u32> {
        let mut cur = live_parent(p)?;
        for _ in 0..8 {
            let q = get(cur)?;
            let args: Vec<String> = q.cmd().iter().map(|s| s.to_string_lossy().into_owned()).collect();
            if !is_wrapper_cmd(&q.name().to_string_lossy(), &args) {
                return Some(cur);
            }
            cur = live_parent(q)?;
        }
        Some(cur)
    };

    let dev: HashMap<u32, Class> =
        procs.iter().filter_map(|(pid, p)| classify(p).map(|k| (pid.as_u32(), k))).collect();

    // every running MCP server, including ones nested under a live agent, to spot leftover copies
    let mcp_copies: Vec<(u32, u64, String)> = dev
        .iter()
        .filter(|(_, c)| c.kind == "runtime")
        .filter_map(|(&pid, _)| {
            let q = get(pid)?;
            let cmd = cmdline(q);
            is_mcp(&cmd).then(|| (pid, q.start_time(), describe(&q.name().to_string_lossy(), &cmd, "").0))
        })
        .collect();

    let mut items = vec![];
    let mut alive = HashSet::new();
    for (&pid, &class) in &dev {
        let kind = class.kind;
        let Some(p) = get(pid) else { continue };
        // only list tree roots: a node spawned (even via cmd.exe) by another dev process is
        // shown inside that ancestor's tree, never twice
        let parent = live_parent(p);
        let mut up = parent;
        let mut nested = false;
        for _ in 0..16 {
            let Some(a) = up else { break };
            if dev.contains_key(&a) {
                nested = true;
                break;
            }
            up = get(a).and_then(|ap| live_parent(ap));
        }
        if nested {
            continue;
        }
        alive.insert(pid);

        // walk the whole tree (any process type) for memory / cpu / ports
        let mut stack = vec![pid];
        let mut seen = HashSet::new();
        let (mut mem, mut cpu, mut cpu_ms, mut tree_ports) = (0u64, 0f32, 0u64, vec![]);
        let mut members = vec![];
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            if let Some(q) = get(x) {
                if x != pid && q.start_time() < p.start_time() {
                    continue; // reused PID, not really our child
                }
                members.push((x, q.start_time()));
                mem += q.memory();
                cpu += q.cpu_usage() / ncpu;
                cpu_ms += q.accumulated_cpu_time();
                if let Some(pp) = ports.get(&x) {
                    tree_ports.extend(pp.iter().copied());
                }
            }
            if let Some(c) = children.get(&x) {
                stack.extend(c.iter().copied());
            }
        }
        tree_ports.sort_unstable();
        tree_ports.dedup();

        // who owns it? walk ancestors looking for an editor / desktop app
        let mut owner = String::new();
        let mut cur = parent;
        let mut hops = 0;
        while let (Some(a), true) = (cur, hops < 12) {
            let Some(ap) = get(a) else { break };
            let an = lower_name(ap);
            if OWNER_APPS.contains(&an.as_str()) || (is_desktop_app(ap) && an != "windowsterminal.exe") {
                owner = ap.name().to_string_lossy().into_owned();
                break;
            }
            cur = live_parent(ap);
            hops += 1;
        }

        let name = p.name().to_string_lossy().into_owned();
        let cmd = cmdline(p);
        let cwd = p.cwd().map(|c| c.display().to_string()).unwrap_or_default();
        let (label, mut project_path) = describe_ex(&name, &cmd, &cwd);
        let mut project = project_label(&project_path, &mut is_root);
        let wsl = class.eco == "wsl" && kind == "runtime";
        if wsl {
            // the Linux command line, not a folder
            project = std::mem::take(&mut project_path);
        } else if kind == "vm" {
            // which distros keep the VM (and its memory) alive
            project = wsl_running().join(", ");
            if mem == 0 {
                mem = crate::kill::working_set(pid).unwrap_or(0);
            }
        }
        // protected system processes (e.g. vmmemWSL) may not expose a start time: age unknown = 0
        let age = if p.start_time() == 0 { 0 } else { p.run_time() };
        let quiet = tracker.idle_secs(pid, p.start_time(), cpu_ms).unwrap_or(0);
        // the WSL VM is started by the system, so "no parent" / "idle" mean nothing for it
        let orphan = kind != "vm" && real_parent(p).is_none();
        // A wsl.exe whose launcher is gone (a killed agent command, a closed tool) keeps its
        // distro, and so the whole WSL VM and its memory, from ever idling out. Live sessions
        // (terminals, Docker, VS Code) are just WSL working, so only orphans are listed.
        if wsl && !orphan {
            continue;
        }
        // Docker Desktop runs its engine through wsl.exe -d docker-desktop: quit Docker instead
        if wsl && owner.is_empty() && label.to_ascii_lowercase().contains("docker-desktop") {
            owner = "Docker Desktop".into();
        }
        let wsl_shell = wsl && project == "bash (interactive)";
        let mcp = kind == "runtime" && is_mcp(&cmd);
        let dup_of = if mcp { newer_copy(&label, p.start_time(), &seen, &mcp_copies).unwrap_or(0) } else { 0 };
        // wsl.exe only relays: the Linux side may be busy while it shows no CPU, so idle means nothing
        let idle = kind != "vm"
            && !wsl
            && (quiet >= idle_after || (age >= idle_after.max(IDLE_AGE_FLOOR_SECS) && cpu < 0.2));
        let protected = !owner.is_empty() || pid == me;
        // the process itself or one of its living ancestors is a pm2 / forever daemon
        let manager = {
            let (mut m, mut cur, mut hops) = (manager_of_proc(&name.to_ascii_lowercase(), &cmd.to_lowercase()), parent, 0);
            while let (None, Some(a), true) = (m, cur, hops < 12) {
                let Some(ap) = get(a) else { break };
                m = manager_of_proc(&lower_name(ap), &cmdline(ap).to_lowercase());
                cur = live_parent(ap);
                hops += 1;
            }
            m.unwrap_or("")
        };
        let kept = is_kept(&cmd);

        let mut reasons = vec![];
        if mcp {
            reasons.push("mcp");
        }
        if dup_of != 0 {
            reasons.push("duplicate");
        }
        if !manager.is_empty() {
            reasons.push("managed");
        } else if orphan {
            reasons.push("orphan");
        }
        if kept {
            reasons.push("kept");
        }
        if idle {
            reasons.push("idle");
        }
        if !tree_ports.is_empty() {
            reasons.push("serving");
        }
        if class.daemon {
            reasons.push("daemon");
        }
        if protected {
            reasons.push("owned");
        }
        // An orphan is stale even while holding a port: that's the classic zombie dev server.
        // An idle agent CLI in an open terminal is just waiting for you, so it's never pre-selected.
        // The WSL / Docker VM is never pre-selected: shutting it down stops every distro and container.
        // An orphaned interactive WSL shell may still have its own console window open: listed, not pre-selected.
        // A pm2 / forever service or a job the user chose to keep is meant to run on its own.
        let stale = !protected
            && manager.is_empty()
            && !kept
            && kind != "vm"
            && !wsl_shell
            && (orphan || (kind == "runtime" && idle && tree_ports.is_empty()));

        items.push(DevProc {
            pid,
            start_time: p.start_time(),
            name,
            kind,
            eco: class.eco,
            label,
            project,
            project_path,
            cmd: cmd.chars().take(400).collect(),
            parent_pid: parent.unwrap_or(0),
            parent_name: parent.and_then(get).map(|q| q.name().to_string_lossy().into_owned()).unwrap_or_default(),
            age_secs: age,
            quiet_secs: quiet,
            cpu,
            cpu_secs: cpu_ms / 1000,
            tree_mem: mem,
            tree_count: members.len(),
            ports: tree_ports,
            reasons,
            manager,
            kept,
            stale,
            protected,
            owner,
            dup_of,
            members,
        });
    }
    items.extend(posix_leftovers(sys, &dev, tracker, &mut alive));
    tracker.retain(&alive);
    items.sort_by(|a, b| b.stale.cmp(&a.stale).then(b.tree_mem.cmp(&a.tree_mem)));
    DevReport {
        total_mem: items.iter().map(|i| i.tree_mem).sum(),
        stale_mem: items.iter().filter(|i| i.stale).map(|i| i.tree_mem).sum(),
        stale_count: items.iter().filter(|i| i.stale).count(),
        items,
    }
}

/// Git Bash / MSYS2 / Cygwin tools (`sleep`, `find`, `grep`, `head`, `tail`, `bash -c`...) whose
/// shell was killed under them: an agent's timed-out command, a closed terminal. With their
/// parent gone they sit blocked on a dead pipe forever. Each is tiny, so every userland is
/// shown as one row holding all of its orphaned chains. Interactive shells are never included
/// (that may be a terminal window), nor chains with a dev process inside (it has its own row).
fn posix_leftovers(sys: &System, dev: &HashMap<u32, Class>, tracker: &mut IdleTracker, alive: &mut HashSet<u32>) -> Vec<DevProc> {
    let procs = sys.processes();
    let ncpu = sys.cpus().len().max(1) as f32;
    let get = |pid: u32| procs.get(&Pid::from_u32(pid));
    let live_parent = |p: &Process| -> Option<u32> {
        let pp = p.parent()?.as_u32();
        let parent = get(pp)?;
        (parent.start_time() <= p.start_time()).then_some(pp)
    };
    let args_of = |p: &Process| -> Vec<String> { p.cmd().iter().map(|s| s.to_string_lossy().into_owned()).collect() };
    let flavor_of = |p: &Process| p.exe().and_then(|e| posix_flavor(&e.to_string_lossy()));
    // orphaned = nothing but launch-only shells above it, and the top of those is gone
    let orphaned = |p: &Process| -> bool {
        let mut cur = p;
        for _ in 0..8 {
            let Some(pp) = live_parent(cur).and_then(get) else { return true };
            if !is_wrapper_cmd(&pp.name().to_string_lossy(), &args_of(pp)) {
                return false;
            }
            cur = pp;
        }
        false
    };
    let mut children: HashMap<u32, Vec<u32>> = HashMap::new();
    for (pid, p) in procs {
        if let Some(pp) = p.parent() {
            children.entry(pp.as_u32()).or_default().push(pid.as_u32());
        }
    }

    // flavour -> chain roots (plus the dead parent they share: one pipeline, e.g. `node x | grep | tail`)
    let mut roots: Vec<(&'static str, Vec<(u32, u32)>)> = vec![];
    for (pid, p) in procs {
        let Some(flavor) = flavor_of(p) else { continue };
        // only the top of a chain: a POSIX parent that is still alive is part of the same chain
        if live_parent(p).and_then(get).and_then(flavor_of).is_some() || !orphaned(p) {
            continue;
        }
        let n = lower_name(p);
        let shell = matches!(n.as_str(), "bash.exe" | "sh.exe" | "dash.exe" | "zsh.exe" | "fish.exe");
        if shell && !is_wrapper_cmd(&n, &args_of(p)) {
            continue; // interactive, or an unreadable command line: could be someone's terminal
        }
        let key = (pid.as_u32(), p.parent().map(|x| x.as_u32()).unwrap_or(0));
        match roots.iter_mut().find(|r| r.0 == flavor) {
            Some(r) => r.1.push(key),
            None => roots.push((flavor, vec![key])),
        }
    }

    // walk a chain; None if a dev process is inside it (that one has its own row)
    let chain_of = |r: u32| -> Option<Vec<u32>> {
        let rp = get(r)?;
        let (mut chain, mut stack, mut seen) = (vec![], vec![r], HashSet::new());
        while let Some(x) = stack.pop() {
            if !seen.insert(x) {
                continue;
            }
            let Some(q) = get(x) else { continue };
            if x != r && q.start_time() < rp.start_time() {
                continue; // reused PID
            }
            if dev.contains_key(&x) {
                return None;
            }
            chain.push(x);
            if let Some(c) = children.get(&x) {
                stack.extend(c.iter().copied());
            }
        }
        Some(chain)
    };
    // Pipelines that still feed a dev process: `timeout 300 node t.mjs | grep -v x | tail` has
    // three orphaned roots under one dead bash; ending grep / tail would break the node job.
    let mut busy_parents = HashSet::new();
    for (_, rs) in &roots {
        for &(r, dead_parent) in rs {
            if chain_of(r).is_none() {
                busy_parents.insert(dead_parent);
            }
        }
    }

    let mut out = vec![];
    for (flavor, mut rs) in roots {
        rs.retain(|&(r, dead_parent)| {
            // a command still in flight (`sleep 5`, a pipeline a few seconds old) is not a leftover yet
            let settled = get(r).is_some_and(|p| p.start_time() != 0 && p.run_time() >= POSIX_LEFTOVER_MIN_SECS);
            settled && (dead_parent == 0 || !busy_parents.contains(&dead_parent))
        });
        // oldest chain first: it identifies the row (PID + start time) across rescans
        rs.sort_by_key(|&(r, _)| get(r).map(|p| p.start_time()).unwrap_or(u64::MAX));
        let (mut members, mut mem, mut cpu, mut cpu_ms, mut age) = (vec![], 0u64, 0f32, 0u64, 0u64);
        let mut cmds: Vec<String> = vec![];
        for (r, _) in rs {
            let Some(rp) = get(r) else { continue };
            let Some(chain) = chain_of(r) else { continue };
            for x in chain {
                let Some(q) = get(x) else { continue };
                members.push((x, q.start_time()));
                mem += q.memory();
                cpu += q.cpu_usage() / ncpu;
                cpu_ms += q.accumulated_cpu_time();
            }
            age = age.max(if rp.start_time() == 0 { 0 } else { rp.run_time() });
            // "sleep 5", "find /c/Users/me -name x": exe name + the start of its arguments
            let a = args_of(rp);
            let tool = rp.name().to_string_lossy().trim_end_matches(".exe").to_string();
            let line: String = std::iter::once(tool).chain(a.into_iter().skip(1)).collect::<Vec<_>>().join(" ").chars().take(60).collect();
            if !cmds.contains(&line) {
                cmds.push(line);
            }
        }
        let Some(&(pid, start)) = members.first() else { continue };
        let Some(p) = get(pid) else { continue };
        alive.insert(pid);
        let quiet = tracker.idle_secs(pid, start, cpu_ms).unwrap_or(0);
        let kept = is_kept(&cmds.join(" · "));
        out.push(DevProc {
            pid,
            start_time: start,
            name: p.name().to_string_lossy().into_owned(),
            kind: "runtime",
            eco: "shell",
            label: flavor.to_string(),
            project: String::new(),
            project_path: String::new(),
            cmd: cmds.join(" · ").chars().take(400).collect(),
            parent_pid: 0,
            parent_name: String::new(),
            age_secs: age,
            quiet_secs: quiet,
            cpu,
            cpu_secs: cpu_ms / 1000,
            tree_mem: mem,
            tree_count: members.len(),
            ports: vec![],
            reasons: if kept { vec!["orphan", "kept"] } else { vec!["orphan"] },
            manager: "",
            kept,
            stale: !kept,
            protected: false,
            owner: String::new(),
            dup_of: 0,
            members,
        });
    }
    out
}

/// What the background auto-cleanup may end on its own: stale trees RigSweep has itself watched
/// sit with no CPU for the whole idle period. Stricter than the UI's pre-selection, which also
/// trusts the "old and quiet right now" guess and active orphans; those still need a click.
pub fn auto_targets(r: &DevReport, idle_minutes: u32) -> Vec<KillTarget> {
    let idle_after = idle_minutes.max(1) as u64 * 60;
    r.items
        .iter()
        // an orphaned wsl.exe may front a Linux job that is still working, and a quiet orphaned
        // shell tool may be someone's `nohup` job: both stay a manual choice
        .filter(|i| i.stale && !i.protected && i.manager.is_empty() && !i.kept && i.kind == "runtime" && i.eco != "wsl" && i.eco != "shell" && i.quiet_secs >= idle_after)
        .map(|i| KillTarget { pid: i.pid, start_time: i.start_time, label: i.label.clone(), project: i.project.clone(), project_path: i.project_path.clone(), ports: i.ports.clone() })
        .collect()
}

/// End each target's whole process tree (only that PID and its own descendants).
/// `fresh` must be a scan taken right before this call; every target is re-verified against it.
pub fn kill(fresh: &DevReport, targets: &[KillTarget]) -> KillResult {
    let mut r = KillResult {
        mem_before: crate::live::history().last().map(|s| s.mem_used).unwrap_or(0),
        ..Default::default()
    };
    for t in targets {
        let Some(item) = fresh.items.iter().find(|i| i.pid == t.pid && i.start_time == t.start_time) else {
            r.failed.push(format!("PID {}: no longer running (or PID was reused)", t.pid));
            continue;
        };
        if let Err(e) = verify_target(item, t) {
            r.failed.push(format!("{} (PID {}): {e}", t.label, t.pid));
            continue;
        }
        if item.protected {
            r.failed.push(format!("{} (PID {}): owned by {}, skipped", item.label, item.pid, item.owner));
            continue;
        }
        // the WSL 2 VM can't be killed like a process; shut it down cleanly instead
        let res = if item.kind == "vm" {
            match util::run("wsl.exe", &["--shutdown"]) {
                Ok(o) if o.ok => Ok(item.tree_count),
                Ok(o) => Err(o.stderr.trim().to_string()),
                Err(e) => Err(e.to_string()),
            }
        } else {
            // by handle, against the exact processes (and start times) this scan counted
            crate::kill::terminate_tree(&item.members)
        };
        match res {
            Ok(n) => {
                r.freed_mem += item.tree_mem;
                r.freed_cpu += item.cpu;
                r.cpu_secs += item.cpu_secs;
                r.run_secs += item.age_secs;
                let kind = crate::impact::mem_kind(item.kind, item.eco, &item.reasons);
                r.impact.push(
                    crate::impact::Freed::new("memory", kind, item.tree_mem, n as u64).with_cpu(item.cpu).with_time(item.cpu_secs, item.age_secs),
                );
                r.ended.push(format!("{} (PID {}, {} process(es))", item.label, item.pid, n));
            }
            Err(e) => r.failed.push(format!("{} (PID {}): {e}", item.label, item.pid)),
        }
    }
    r
}

#[cfg(test)]
mod tests {
    #[test]
    fn project_label_from_repo_root() {
        use super::project_label;
        let mut root_at = |d: &std::path::Path| d == std::path::Path::new(r"C:\dev\shop");
        assert_eq!(project_label(r"C:\dev\shop\apps\web", &mut root_at), "shop/apps/web");
        assert_eq!(project_label(r"C:\dev\shop", &mut root_at), "shop");
        assert_eq!(project_label(r"C:\dev\blog\web", &mut root_at), "web"); // no repo: folder name
        assert_eq!(project_label("", &mut root_at), "");
    }

    use super::{auto_targets, describe, is_kept, manager_of, manager_of_proc, set_keep, verify_target, DevProc, DevReport, KillTarget};

    #[test]
    fn auto_cleanup_only_takes_long_watched_quiet_stale_runtimes() {
        let mut quiet = row(1, "a", vec![]);
        quiet.stale = true;
        quiet.quiet_secs = 600;
        let mut busy_orphan = row(2, "b", vec![3000]);
        busy_orphan.stale = true; // orphan, but used CPU recently
        let mut agent = row(3, "c", vec![]);
        agent.stale = true;
        agent.kind = "agent";
        agent.quiet_secs = 600;
        let mut owned = row(4, "d", vec![]);
        owned.stale = true;
        owned.protected = true;
        owned.quiet_secs = 600;
        let r = DevReport { items: vec![quiet, busy_orphan, agent, owned], ..Default::default() };
        let picked: Vec<u32> = auto_targets(&r, 5).iter().map(|t| t.pid).collect();
        assert_eq!(picked, vec![1]);
        assert!(auto_targets(&r, 11).is_empty()); // not quiet long enough yet
    }

    #[test]
    fn same_folder_name_in_two_places_is_never_confused() {
        let (_, a) = super::describe_ex("node.exe", "node vite.js", "C:/dev/shop/web/");
        assert_eq!(a, r"C:\dev\shop\web");
        assert_eq!(describe("node.exe", "node vite.js", "C:/dev/shop/web/").1, "web");
        let mut item = row(10, "web", vec![5173]);
        item.start_time = 100;
        item.project_path = r"C:\dev\blog\web".into();
        let t = KillTarget { pid: 10, start_time: 100, label: item.label.clone(), project: "web".into(), project_path: r"C:\dev\shop\web".into(), ports: vec![5173] };
        assert!(verify_target(&item, &t).is_err());
        item.project_path = r"c:\DEV\shop\web".into(); // Windows paths: case doesn't matter
        assert!(verify_target(&item, &t).is_ok());
    }

    fn row(pid: u32, project: &str, ports: Vec<u16>) -> DevProc {
        DevProc {
            pid, start_time: 100, name: "node.exe".into(), kind: "runtime", eco: "node", label: "astro".into(),
            project: project.into(), cmd: String::new(), parent_pid: 0, parent_name: String::new(), age_secs: 0,
            quiet_secs: 0, cpu: 0.0, cpu_secs: 0, tree_mem: 0, tree_count: 1, ports, reasons: vec![], manager: "", kept: false, stale: false, protected: false, owner: String::new(), dup_of: 0, members: vec![(pid, 0)],
            project_path: String::new(),
        }
    }

    #[test]
    fn two_astro_projects_are_never_confused() {
        let site_a = row(10, "site-a", vec![4321]);
        let site_b = row(20, "site-b", vec![4322]);
        let pick_a = KillTarget { pid: 10, start_time: 100, label: "astro".into(), project: "site-a".into(), project_path: String::new(), ports: vec![4321] };
        assert!(verify_target(&site_a, &pick_a).is_ok());
        // same label, other project / PID: refused
        assert!(verify_target(&site_b, &pick_a).is_err());
        // PID reused by a process in another project: refused
        let reused = row(10, "site-b", vec![4322]);
        assert!(verify_target(&reused, &pick_a).is_err());
        // same tree but it now serves completely different ports: refused
        let moved = row(10, "site-a", vec![9999]);
        assert!(verify_target(&moved, &pick_a).is_err());
        // extra port opened (HMR websocket): still the same server, allowed
        let extra = row(10, "site-a", vec![4321, 24678]);
        assert!(verify_target(&extra, &pick_a).is_ok());
    }

    #[test]
    fn classifies_other_dev_stacks() {
        use super::classify_parts as c;
        let k = |n: &str, e: &str, cmd: &str| c(n, e, cmd).map(|x| (x.kind, x.eco, x.daemon));
        assert_eq!(k("python.exe", r"C:\Python312\python.exe", "python -m uvicorn app:app --reload"), Some(("runtime", "python", false)));
        assert_eq!(k("python.exe", r"C:\w\api\.venv\Scripts\python.exe", "python worker.py"), Some(("runtime", "python", false)));
        // a random Python desktop tool is not a dev process
        assert_eq!(k("python.exe", r"C:\Program Files\Tool\python.exe", "python tool_main.py --tray"), None);
        assert_eq!(k("java.exe", "", "java -cp gradle.jar org.gradle.launcher.daemon.bootstrap.GradleDaemon 8.10"), Some(("runtime", "java", true)));
        assert_eq!(k("java.exe", "", "java -jar minecraft.jar"), None);
        assert_eq!(k("VBCSCompiler.exe", "", "VBCSCompiler.exe -pipename:abc"), Some(("runtime", "dotnet", true)));
        assert_eq!(k("vmmemWSL", "", ""), Some(("vm", "wsl", false)));
        assert_eq!(k("claude.exe", r"C:\Program Files\WindowsApps\Claude\claude.exe", ""), None);
        assert_eq!(k("claude.exe", r"C:\Users\me\.local\bin\claude.exe", ""), Some(("agent", "agent", false)));
        assert_eq!(k("notepad.exe", "", ""), None);
        let (l, _) = super::describe("java.exe", "java org.gradle.launcher.daemon.bootstrap.GradleDaemon", "");
        assert_eq!(l, "Gradle daemon");
        let (l, p) = super::describe("python.exe", "python -m streamlit run app.py", r"C:\w\dash");
        assert_eq!((l.as_str(), p.as_str()), ("streamlit", "dash"));
        let (l, _) = super::describe("dotnet.exe", "dotnet watch run", "");
        assert_eq!(l, "dotnet watch");
    }

    #[test]
    fn finds_mcp_servers() {
        use super::is_mcp;
        assert!(is_mcp(r"node C:\Users\me\AppData\Local\npm-cache\_npx\ab12\node_modules\@modelcontextprotocol\server-filesystem\dist\index.js C:\w"));
        assert!(is_mcp("node npx-cli.js -y @playwright/mcp@latest"));
        assert!(is_mcp("python -m mcp_server_git --repository ."));
        assert!(is_mcp("node C:/x/node_modules/context7-mcp/dist/index.js"));
        assert!(is_mcp("uvx fastmcp run server.py"));
        // "mcp" only as a whole word
        assert!(!is_mcp("node C:/w/mcpherson-site/node_modules/vite/bin/vite.js"));
        assert!(!is_mcp("node server.js --port 3000"));
    }

    #[test]
    fn spots_older_copies_of_an_mcp_server() {
        use super::newer_copy;
        use std::collections::HashSet;
        let copies = vec![
            (10, 100, "@playwright/mcp".to_string()), // old leftover (this row)
            (11, 101, "@playwright/mcp".to_string()), // its own npx child: same tree, ignored
            (20, 500, "@playwright/mcp".to_string()), // newer copy under a live agent
            (30, 900, "mcp-server-git".to_string()),
        ];
        let tree: HashSet<u32> = [10, 11].into();
        assert_eq!(newer_copy("@playwright/mcp", 100, &tree, &copies), Some(20));
        // the newest copy is never the duplicate
        assert_eq!(newer_copy("@playwright/mcp", 500, &[20].into(), &copies), None);
        assert_eq!(newer_copy("mcp-server-git", 900, &[30].into(), &copies), None);
    }

    #[test]
    fn names_npx_packages() {
        let (l, _) = describe("node.exe", r#""C:\Program Files\nodejs\node.exe" "C:\Program Files\nodejs\node_modules\npm\bin\npx-cli.js" -y @playwright/mcp@latest --headless"#, "");
        assert_eq!(l, "@playwright/mcp");
        let (l, _) = describe("node.exe", r"node C:\nodejs\node_modules\npm\bin\npx-cli.js --yes -p tsx mcp-server-fetch@1.2.0", "");
        assert_eq!(l, "mcp-server-fetch");
    }

    #[test]
    fn only_automation_browsers_count() {
        use super::classify_parts as c;
        let k = |n: &str, e: &str, cmd: &str| c(n, e, cmd).map(|x| (x.kind, x.eco));
        let pw = r"C:\Users\me\AppData\Local\ms-playwright\chromium-1140\chrome-win\chrome.exe";
        assert_eq!(k("chrome.exe", pw, "chrome.exe --remote-debugging-pipe --no-first-run"), Some(("runtime", "browser")));
        assert_eq!(k("chrome-headless-shell.exe", "", ""), Some(("runtime", "browser")));
        let real = r"C:\Program Files\Google\Chrome\Application\chrome.exe";
        assert_eq!(k("chrome.exe", real, "chrome.exe --headless=new --user-data-dir=C:\\Temp\\x"), Some(("runtime", "browser")));
        // the user's own browser is never listed
        assert_eq!(k("chrome.exe", real, r#""chrome.exe" --profile-directory="Default""#), None);
        assert_eq!(k("msedge.exe", r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", "msedge.exe"), None);
        let (l, p) = describe("chrome.exe", &format!("{pw} --headless --remote-debugging-pipe"), r"C:\Users\me\AppData\Local\ms-playwright\chromium-1140\chrome-win");
        assert_eq!((l.as_str(), p.as_str()), ("Playwright Chromium (headless)", ""));
    }

    #[test]
    fn process_managers_and_keep() {
        let pm2 = r#""C:\Program Files\nodejs\node.exe" C:\Users\me\AppData\Roaming\npm\node_modules\pm2\lib\Daemon.js"#;
        assert_eq!(manager_of(&pm2.to_lowercase()), Some("pm2"));
        let child = r#"node C:\Users\me\AppData\Roaming\npm\node_modules\pm2\lib\ProcessContainerFork.js"#;
        assert_eq!(manager_of(&child.to_lowercase()), Some("pm2"));
        let fv = "node C:/Users/me/AppData/Roaming/npm/node_modules/forever/bin/monitor app.js";
        assert_eq!(manager_of(&fv.to_lowercase()), Some("forever"));
        assert_eq!(manager_of("node server.js"), None);
        assert_eq!(manager_of_proc("keeprun-agent.exe", ""), Some("Keeprun"));
        assert_eq!(manager_of_proc("node.exe", "node server.js"), None);
        set_keep(&["  Node Worker.JS --loop ".into()]);
        assert!(is_kept("node worker.js --loop"));
        assert!(!is_kept("node worker.js"));
        set_keep(&[]);
    }

    #[test]
    fn launch_shells_are_wrappers_but_terminals_are_not() {
        use super::is_wrapper_cmd as w;
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(w("cmd.exe", &a(&["cmd.exe", "/d", "/s", "/c", "npx -y @x/mcp"])));
        assert!(w("pwsh.exe", &a(&["pwsh.exe", "-NoProfile", "-Command", "npm run dev"])));
        assert!(!w("cmd.exe", &a(&["cmd.exe"]))); // interactive prompt
        assert!(!w("cmd.exe", &a(&["cmd.exe", "/k", "dev.bat"])));
        assert!(!w("pwsh.exe", &a(&["pwsh.exe", "-NoExit", "-Command", "cd C:\\w"])));
        assert!(!w("cmd.exe", &[])); // unreadable command line: not a wrapper (fail safe)
        assert!(!w("node.exe", &a(&["node.exe", "/c"])));
        // Git Bash: agent commands and npm shims are wrappers, a terminal's bash is not
        assert!(w("bash.exe", &a(&["bash.exe", "-c", "source snap.sh && eval 'npm test'"])));
        assert!(w("bash.exe", &a(&["bash.exe", "/c/Program Files/nodejs/npx", "vite", "--port", "1430"])));
        assert!(w("sh.exe", &a(&["sh.exe", "/c/Program Files/nodejs/pnpm", "worker"])));
        assert!(!w("bash.exe", &a(&["bash.exe"])));
        assert!(!w("bash.exe", &a(&["bash.exe", "--login", "-i"])));
        assert!(!w("bash.exe", &[]));
    }

    #[test]
    fn spots_git_bash_msys_and_cygwin_tools() {
        use super::posix_flavor as f;
        assert_eq!(f(r"C:\Program Files\Git\usr\bin\sleep.exe"), Some("Git Bash"));
        assert_eq!(f(r"C:\Program Files\Git\bin\bash.exe"), Some("Git Bash"));
        assert_eq!(f(r"C:\Users\me\scoop\apps\git\current\usr\bin\find.exe"), Some("Git Bash"));
        assert_eq!(f(r"C:\msys64\usr\bin\grep.exe"), Some("MSYS2"));
        assert_eq!(f(r"C:\cygwin64\bin\tail.exe"), Some("Cygwin"));
        // git itself, the terminal window and background agents are never leftovers
        assert_eq!(f(r"C:\Program Files\Git\mingw64\bin\git.exe"), None);
        assert_eq!(f(r"C:\Program Files\Git\mingw64\libexec\git-core\git-remote-https.exe"), None);
        assert_eq!(f(r"C:\Program Files\Git\usr\bin\mintty.exe"), None);
        assert_eq!(f(r"C:\Program Files\Git\usr\bin\ssh-agent.exe"), None);
        // Windows' own find.exe and unrelated folders
        assert_eq!(f(r"C:\Windows\System32\find.exe"), None);
        assert_eq!(f(r"C:\tools\digital\bin\sleep.exe"), None);
    }

    #[test]
    fn reads_wsl_sessions_and_skips_management_calls() {
        use super::{classify_parts, describe, wsl_session as s};
        let ss = |a: &str, b: &str| Some((a.to_string(), b.to_string()));
        assert_eq!(s(r"C:\Windows\System32\wsl.exe  -d Ubuntu-24.04 -e sleep 900"), ss("Ubuntu-24.04", "sleep 900"));
        assert_eq!(s("wsl.exe -d docker-desktop -u root -e wsl-bootstrap run"), ss("docker-desktop", "wsl-bootstrap run"));
        assert_eq!(s("wsl.exe --cd ~ -- ls -la"), ss("default", "ls -la"));
        assert_eq!(s("wsl.exe ~"), ss("default", ""));
        assert_eq!(s("wsl.exe bash -c \"find / -name x\""), ss("default", "bash -c find / -name x"));
        assert_eq!(s("wsl.exe --shutdown"), None);
        assert_eq!(s("wsl.exe -l --running -q"), None);
        assert_eq!(s("wsl.exe --install -d Ubuntu"), None);
        assert!(classify_parts("wsl.exe", "", "wsl.exe -e sleep 9").is_some_and(|c| c.eco == "wsl" && c.kind == "runtime"));
        assert!(classify_parts("wsl.exe", "", "wsl.exe --update").is_none());
        assert_eq!(describe("wsl.exe", "wsl.exe -d Ubuntu -e sleep 900", r"C:\w").0, "WSL · Ubuntu");
    }

    #[test]
    fn describes_node_commands() {
        let (l, p) = describe(
            "node.exe",
            r#""node" "C:\Users\me\site\node_modules\.bin\\..\astro\bin\astro.mjs" dev"#,
            "",
        );
        assert_eq!((l.as_str(), p.as_str()), ("astro", "site"));
        let (l, _) = describe("node.exe", r"node C:\x\node_modules\@anthropic-ai\claude-code\cli.js", "");
        assert_eq!(l, "@anthropic-ai/claude-code");
        let (l, p) = describe("node.exe", r"node server.js", r"C:\work\api");
        assert_eq!((l.as_str(), p.as_str()), ("server.js", "api"));
        let (l, _) = describe("claude.exe", r"C:\Users\me\.local\bin\claude.exe", "");
        assert_eq!(l, "claude");
    }
}

#[cfg(test)]
mod live_tests {
    /// Read-only: print what Dev Cleanup sees on this machine. Never kills anything.
    /// Run with: cargo test live_dev_scan -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_dev_scan() {
        let mut a = crate::analyzer::Analyzer::new().unwrap();
        let r = a.dev_scan(2);
        for i in &r.items {
            println!(
                "{:<6} {:<8} {:<7} {:<28} {:<18} age {:>5.1}h  {:>6} MB x{:<3} ports {:?} {:?} stale={} owner={}",
                i.pid, i.kind, i.eco, i.label, i.project, i.age_secs as f64 / 3600.0, i.tree_mem / 1_048_576, i.tree_count, i.ports, i.reasons, i.stale, i.owner
            );
        }
        println!("total {} MB, stale {} MB ({} trees)", r.total_mem / 1_048_576, r.stale_mem / 1_048_576, r.stale_count);
    }
}
