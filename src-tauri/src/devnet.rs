//! Dev network: open a dev server to the other devices on your network (a phone, a second PC) and see
//! everything that stands in the way. One check per server answers, in order:
//!
//!   1. which address to type on the other device (Wi-Fi / Ethernet, Tailscale; virtual adapters hidden),
//!   2. whether the server listens on every address or only on localhost (and the flag that fixes it),
//!   3. whether Windows Firewall lets it in: the network's category, a rule for the port, Block rules for
//!      the program (they win over any Allow rule),
//!   4. framework settings that still refuse other devices (Next.js `allowedDevOrigins`),
//!   5. `.env` URLs that point at localhost (sign-in breaks on the other device).
//!
//! Only 3 changes anything, and only after a confirmation in the app: a TCP Allow rule for one port
//! (Private and Domain networks, local subnet only) that RigSweep closes again on its own, turning a Block
//! rule off, or setting a network to Private. Each is logged to History and can be undone. Project files are
//! only read, never changed: `lan_check` over MCP gives the same report to the user's coding agent, which
//! edits the config itself.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::net::{IpAddr, Ipv4Addr};
use std::path::{Path, PathBuf};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::db::Db;
use crate::util::{self, ps_quote};

/// Every rule RigSweep creates is in this firewall group, so it can find them again (and the user can, too,
/// in "Windows Defender Firewall with Advanced Security").
pub const GROUP: &str = "RigSweep";
const RULE_PREFIX: &str = "RigSweep-LAN-TCP-";
/// db settings keys: the ports RigSweep opened (with when they close) and the other changes it can undo
const K_RULES: &str = "devnet_rules";
const K_CHANGES: &str = "devnet_changes";

// ---- 1. addresses ----------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, PartialEq)]
pub struct LanAddr {
    pub ip: String,
    /// "Wi-Fi", "Ethernet", "Tailscale"
    pub iface: String,
    /// "wifi" | "ethernet" | "tailscale" | "vpn" | "virtual" | "other"
    pub kind: &'static str,
    /// the adapter has a default gateway: the one that is on "the" network
    pub gateway: bool,
}

fn in_cgnat(ip: Ipv4Addr) -> bool {
    // 100.64.0.0/10: Tailscale hands its addresses out of this range
    let o = ip.octets();
    o[0] == 100 && (64..128).contains(&o[1])
}

/// What kind of network an adapter is on, from its type, name and description.
pub fn classify(if_type: u32, name: &str, desc: &str, ip: Ipv4Addr) -> &'static str {
    let s = format!("{name} {desc}").to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| s.contains(w));
    if s.contains("tailscale") || (in_cgnat(ip) && !has(&["vethernet", "hyper-v"])) {
        "tailscale"
    } else if has(&["vethernet", "hyper-v", "wsl", "virtualbox", "vmware", "docker", "loopback", "npcap", "default switch"]) {
        "virtual"
    } else if has(&["vpn", "wireguard", "openvpn", "tap-windows", "zerotier", "anyconnect", "fortinet", "nordlynx", "proton"]) {
        "vpn"
    } else if if_type == 71 {
        "wifi"
    } else if if_type == 6 {
        "ethernet"
    } else {
        "other"
    }
}

fn rank(a: &LanAddr) -> u8 {
    match (a.kind, a.gateway) {
        ("wifi" | "ethernet", true) => 0,
        ("wifi" | "ethernet", false) => 1,
        ("tailscale", _) => 2,
        ("other", _) => 3,
        ("vpn", _) => 4,
        _ => 5,
    }
}

/// The IPv4 addresses of every adapter that is up, best first (the Wi-Fi / Ethernet one with a gateway).
pub fn lan_addresses() -> Vec<LanAddr> {
    use windows::Win32::NetworkManagement::IpHelper::{
        GetAdaptersAddresses, GAA_FLAG_INCLUDE_GATEWAYS, GAA_FLAG_SKIP_ANYCAST, GAA_FLAG_SKIP_DNS_SERVER, GAA_FLAG_SKIP_MULTICAST,
        IP_ADAPTER_ADDRESSES_LH,
    };
    use windows::Win32::NetworkManagement::Ndis::IfOperStatusUp;
    let mut out = Vec::new();
    let flags = GAA_FLAG_INCLUDE_GATEWAYS | GAA_FLAG_SKIP_ANYCAST | GAA_FLAG_SKIP_MULTICAST | GAA_FLAG_SKIP_DNS_SERVER;
    let mut size: u32 = 32 * 1024;
    let mut buf: Vec<u64> = Vec::new();
    for _ in 0..4 {
        // u64 elements keep the buffer aligned for the structs inside it
        buf = vec![0u64; (size as usize).div_ceil(8)];
        let rc = unsafe { GetAdaptersAddresses(2 /* AF_INET */, flags, None, Some(buf.as_mut_ptr() as *mut IP_ADAPTER_ADDRESSES_LH), &mut size) };
        match rc {
            0 => break,
            111 => continue, // ERROR_BUFFER_OVERFLOW: `size` holds the new need
            _ => return out,
        }
    }
    unsafe {
        let mut cur = buf.as_ptr() as *const IP_ADAPTER_ADDRESSES_LH;
        while !cur.is_null() {
            let a = &*cur;
            cur = a.Next;
            if a.OperStatus != IfOperStatusUp || a.IfType == 24 {
                continue;
            }
            let name = a.FriendlyName.to_string().unwrap_or_default();
            let desc = a.Description.to_string().unwrap_or_default();
            let gateway = !a.FirstGatewayAddress.is_null();
            let mut u = a.FirstUnicastAddress;
            while !u.is_null() {
                let ua = &*u;
                u = ua.Next;
                let sa = ua.Address.lpSockaddr as *const u8;
                if sa.is_null() || ua.Address.iSockaddrLength < 8 {
                    continue;
                }
                // SOCKADDR_IN: family (u16), port (u16), then the 4 address bytes
                if u16::from_ne_bytes([*sa, *sa.add(1)]) != 2 {
                    continue;
                }
                let ip = Ipv4Addr::new(*sa.add(4), *sa.add(5), *sa.add(6), *sa.add(7));
                if ip.is_loopback() || ip.is_link_local() || ip.is_unspecified() {
                    continue;
                }
                out.push(LanAddr { ip: ip.to_string(), iface: name.clone(), kind: classify(a.IfType, &name, &desc, ip), gateway });
            }
        }
    }
    out.sort_by_key(rank);
    out
}

// ---- 2. who listens, and how ------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
pub struct Server {
    pub port: u16,
    pub pid: u32,
    pub name: String,
    /// "all" (0.0.0.0 / ::), "loopback" (127.0.0.1 / ::1 only) or "specific" (one address)
    pub bind: &'static str,
    /// the addresses it listens on, "0.0.0.0", "::1"
    pub addrs: Vec<String>,
    /// "vite", "next", ... ; "" when unknown
    pub framework: String,
    /// project folder, "" when it can't be read
    pub project: String,
    /// a dev runtime or a known framework (the rest, sync tools and remote desktops, is listed apart)
    pub dev: bool,
}

const DEV_RUNTIMES: &[&str] = &[
    "node.exe", "bun.exe", "deno.exe", "python.exe", "pythonw.exe", "py.exe", "uvicorn.exe", "java.exe", "javaw.exe", "dotnet.exe",
    "ruby.exe", "php.exe", "php-cgi.exe", "go.exe", "hugo.exe", "caddy.exe", "nginx.exe", "httpd.exe", "air.exe", "wrangler.exe",
];

fn is_dev(name: &str, framework: &str) -> bool {
    !framework.is_empty() || DEV_RUNTIMES.contains(&name.to_ascii_lowercase().as_str())
}

fn bind_of(addrs: &[IpAddr]) -> &'static str {
    if addrs.iter().any(|a| a.is_unspecified()) {
        "all"
    } else if addrs.iter().any(|a| !a.is_loopback()) {
        "specific"
    } else {
        "loopback"
    }
}

/// Programs that are never a dev server someone wants to share: Windows' own listeners.
fn is_system_listener(name: &str, exe: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let e = exe.to_ascii_lowercase();
    ["system", "svchost.exe", "lsass.exe", "wininit.exe", "services.exe", "spoolsv.exe", "searchindexer.exe", "rigsweep.exe"].contains(&n.as_str())
        || e.starts_with("c:\\windows\\")
}

struct ProcInfo {
    name: String,
    exe: String,
    cmd: String,
    cwd: String,
    parent: Option<u32>,
    start: u64,
}

/// Names and parents of every process, and command line, exe and folder of `roots` and their parents only:
/// reading those for every process takes seconds.
fn processes(sys: &mut System, roots: &[u32]) -> std::collections::HashMap<u32, ProcInfo> {
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    let mut want: Vec<Pid> = vec![];
    for &r in roots {
        let mut cur = Some(Pid::from_u32(r));
        while let (Some(p), true) = (cur, want.len() < roots.len() * 4 + 4) {
            if want.contains(&p) {
                break;
            }
            want.push(p);
            cur = sys.process(p).and_then(|x| x.parent());
        }
    }
    sys.refresh_processes_specifics(
        ProcessesToUpdate::Some(&want),
        false,
        ProcessRefreshKind::nothing().with_cmd(UpdateKind::Always).with_exe(UpdateKind::Always).with_cwd(UpdateKind::Always),
    );
    sys.processes()
        .iter()
        .map(|(pid, p)| {
            (pid.as_u32(), ProcInfo {
                name: p.name().to_string_lossy().into_owned(),
                exe: p.exe().map(|e| e.display().to_string()).unwrap_or_default(),
                cmd: p.cmd().iter().map(|s| s.to_string_lossy()).collect::<Vec<_>>().join(" "),
                cwd: p.cwd().map(|c| c.display().to_string()).unwrap_or_default(),
                parent: p.parent().map(|x| x.as_u32()),
                start: p.start_time(),
            })
        })
        .collect()
}

/// The command lines of a process and up to 3 of its parents (`next dev` starts the node that listens).
fn lineage<'a>(procs: &'a std::collections::HashMap<u32, ProcInfo>, pid: u32) -> Vec<&'a ProcInfo> {
    let mut out = Vec::new();
    let mut cur = Some(pid);
    while let (Some(p), true) = (cur, out.len() < 4) {
        let Some(i) = procs.get(&p) else { break };
        // a parent that started after its child is a reused PID, not the real parent
        if out.last().is_some_and(|last: &&ProcInfo| i.start > last.start) {
            break;
        }
        out.push(i);
        cur = i.parent;
    }
    out
}

/// (framework, how to make it listen on every address). The second is a command or flag, not prose.
pub fn framework_of(cmds: &[&str], port: u16) -> (&'static str, String) {
    let all = cmds.iter().map(|c| c.to_ascii_lowercase().replace('\\', "/")).collect::<Vec<_>>().join(" \n ");
    let has = |w: &str| all.contains(w);
    if has("next dev") || has("next/dist/bin/next\" dev") || (has("/next/dist/") && !has("next start")) {
        ("next", "next dev -H 0.0.0.0".into())
    } else if has("next start") {
        ("next", format!("next start -H 0.0.0.0 -p {port}"))
    } else if has("nuxt") {
        ("nuxt", "nuxt dev --public".into())
    } else if has("astro") {
        ("astro", "astro dev --host".into())
    } else if has("@angular") || has("ng serve") {
        ("angular", "ng serve --host 0.0.0.0".into())
    } else if has("vite") {
        ("vite", "vite --host".into())
    } else if has("webpack") {
        ("webpack", "webpack serve --host 0.0.0.0".into())
    } else if has("manage.py") && has("runserver") {
        ("django", format!("python manage.py runserver 0.0.0.0:{port}"))
    } else if has("flask") {
        ("flask", "flask run --host=0.0.0.0".into())
    } else if has("uvicorn") {
        ("uvicorn", "uvicorn ... --host 0.0.0.0".into())
    } else if has("http.server") {
        ("python", format!("python -m http.server {port} --bind 0.0.0.0"))
    } else if has("rails") {
        ("rails", "rails server -b 0.0.0.0".into())
    } else if has("artisan") {
        ("laravel", "php artisan serve --host=0.0.0.0".into())
    } else if has("hugo") {
        ("hugo", "hugo server --bind 0.0.0.0".into())
    } else if has("dotnet") {
        ("dotnet", format!("dotnet run --urls http://0.0.0.0:{port}"))
    } else {
        ("", String::new())
    }
}

/// The folder the server runs from: the first cwd in its lineage that looks like a project.
fn project_dir(chain: &[&ProcInfo]) -> String {
    const MARKERS: &[&str] = &["package.json", "pyproject.toml", "manage.py", "requirements.txt", "Gemfile", "composer.json", "go.mod", "Cargo.toml"];
    let cwds: Vec<&str> = chain.iter().map(|p| p.cwd.as_str()).filter(|c| !c.is_empty() && !c.to_ascii_lowercase().starts_with("c:\\windows")).collect();
    cwds.iter()
        .find(|c| MARKERS.iter().any(|m| Path::new(c).join(m).is_file()))
        .or(cwds.first())
        .map(|c| c.trim_end_matches('\\').to_string())
        .unwrap_or_default()
}

/// TCP listeners of programs that aren't part of Windows, one row per (process, port), lowest port first.
pub fn servers() -> Vec<Server> {
    let socks = crate::netmon::sockets();
    let mut by: std::collections::BTreeMap<(u16, u32), Vec<IpAddr>> = Default::default();
    for c in socks.iter().filter(|c| c.proto == "tcp" && c.state == "LISTEN" && c.pid > 4) {
        if let Ok(sa) = c.local.parse::<std::net::SocketAddr>() {
            by.entry((c.local_port, c.pid)).or_default().push(sa.ip());
        }
    }
    let Ok(mut sys) = System::new() else { return vec![] };
    let pids: Vec<u32> = by.keys().map(|k| k.1).collect();
    let procs = processes(&mut sys, &pids);
    let mut out = Vec::new();
    for ((port, pid), addrs) in by {
        let Some(p) = procs.get(&pid) else { continue };
        // ephemeral ports (49152+) are what programs get for their own plumbing, not servers people open
        if is_system_listener(&p.name, &p.exe) || port >= 49152 {
            continue;
        }
        let chain = lineage(&procs, pid);
        let cmds: Vec<&str> = chain.iter().map(|c| c.cmd.as_str()).collect();
        let mut a: Vec<String> = addrs.iter().map(|x| x.to_string()).collect();
        a.sort();
        a.dedup();
        let framework = framework_of(&cmds, port).0;
        out.push(Server {
            port,
            pid,
            name: p.name.clone(),
            bind: bind_of(&addrs),
            addrs: a,
            framework: framework.to_string(),
            project: project_dir(&chain),
            dev: is_dev(&p.name, framework),
        });
    }
    out
}

// ---- 4 + 5. project settings (read only) ------------------------------------------------------------------

fn read_small(p: &Path) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    if !m.is_file() || m.len() > 256 * 1024 {
        return None;
    }
    std::fs::read_to_string(p).ok()
}

/// Names of `.env` keys whose value points at localhost, as "KEY (.env.local)". Values never leave this
/// function: they can hold secrets.
pub fn env_localhost(dir: &Path) -> Vec<String> {
    let mut out = Vec::new();
    for f in [".env", ".env.local", ".env.development", ".env.development.local"] {
        let Some(text) = read_small(&dir.join(f)) else { continue };
        for line in text.lines() {
            let line = line.trim().trim_start_matches("export ").trim();
            if line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else { continue };
            // only a real key name: a line inside a multi-line value (a PEM key) must not leak a piece of it
            let k = k.trim();
            if k.is_empty() || k.len() > 100 || k.starts_with(|c: char| c.is_ascii_digit()) || !k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '.') {
                continue;
            }
            let v = v.to_ascii_lowercase();
            if v.contains("://localhost") || v.contains("://127.0.0.1") || v.contains("://[::1]") {
                out.push(format!("{k} ({f})"));
            }
        }
        if out.len() >= 20 {
            break;
        }
    }
    out.truncate(20);
    out
}

/// `package.json` scripts pinned to localhost (`next start -H localhost`): they can't be reached from
/// another device however the firewall is set.
pub fn scripts_localhost(dir: &Path) -> Vec<String> {
    let Some(text) = read_small(&dir.join("package.json")) else { return vec![] };
    let Ok(v) = serde_json::from_str::<Value>(&text) else { return vec![] };
    let Some(scripts) = v["scripts"].as_object() else { return vec![] };
    let pinned = |s: &str| {
        let s = s.to_ascii_lowercase();
        ["-h localhost", "-h 127.0.0.1", "--host localhost", "--host 127.0.0.1", "--host=localhost", "--host=127.0.0.1", "--hostname localhost", "--hostname 127.0.0.1", "--bind 127.0.0.1"]
            .iter()
            .any(|w| s.contains(w))
    };
    scripts.iter().filter(|(_, cmd)| cmd.as_str().is_some_and(pinned)).map(|(k, _)| k.clone()).take(10).collect()
}

/// Next.js dev (15+) refuses its dev assets and hot reload to any origin not in `allowedDevOrigins`:
/// the page shows on the phone but nothing on it responds. "missing", "set" (the key is there) or
/// "has_ip" (and names this address); "" when there is no next.config.
pub fn next_origins(dir: &Path, ip: &str) -> &'static str {
    for f in ["next.config.js", "next.config.mjs", "next.config.ts", "next.config.cjs", "next.config.mts"] {
        let Some(text) = read_small(&dir.join(f)) else { continue };
        if !text.contains("allowedDevOrigins") {
            return "missing";
        }
        return if !ip.is_empty() && text.contains(ip) { "has_ip" } else { "set" };
    }
    ""
}

// ---- 3. Windows Firewall ----------------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default)]
pub struct NetProfile {
    /// "Wi-Fi"
    pub alias: String,
    /// the network's name, "MyHomeWifi"
    pub name: String,
    /// "public" | "private" | "domain"
    pub category: String,
}

#[derive(Serialize, Clone, Debug, Default, PartialEq)]
pub struct FwRule {
    /// the rule's name as Windows shows it, "Node.js JavaScript Runtime"
    pub name: String,
    /// "domain" | "private" | "public", the networks it applies on
    pub profiles: Vec<&'static str>,
    /// the program it is for; "" = every program
    pub app: String,
    /// "*" or "3000,5000-5010"
    pub ports: String,
    /// one of RigSweep's own (group "RigSweep")
    pub ours: bool,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct FwState {
    pub profiles: Vec<NetProfile>,
    /// firewall on per profile: "domain" | "private" | "public" -> on
    pub fw_on: std::collections::BTreeMap<String, bool>,
    /// enabled inbound Allow rules that let this program in on this TCP port
    pub allow: Vec<FwRule>,
    /// enabled inbound Block rules that stop it (they win over every Allow rule)
    pub blocks: Vec<FwRule>,
    /// per profile: "off" (firewall off), "blocked", "allowed" or "closed" (no rule: Windows refuses it)
    pub verdict: std::collections::BTreeMap<String, &'static str>,
    /// set when PowerShell couldn't read the firewall
    pub error: String,
}

fn arr(v: &Value) -> Vec<Value> {
    match v {
        Value::Array(a) => a.clone(),
        Value::Null => vec![],
        o => vec![o.clone()],
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        o => o.to_string(),
    }
}

fn category(n: i64) -> &'static str {
    match n {
        1 => "private",
        2 => "domain",
        _ => "public",
    }
}

const PROFILES: [(&str, i64); 3] = [("domain", 1), ("private", 2), ("public", 4)];

/// Whether a rule's LocalPorts ("*", "3000", "5000-5010,8080", or a keyword like "RPC") covers `port`.
pub fn port_in(spec: &str, port: u16) -> bool {
    let spec = spec.trim();
    if spec.is_empty() || spec == "*" {
        return true;
    }
    spec.split(',').any(|p| match p.trim().split_once('-') {
        Some((a, b)) => matches!((a.trim().parse::<u16>(), b.trim().parse::<u16>()), (Ok(a), Ok(b)) if (a..=b).contains(&port)),
        None => p.trim().parse::<u16>() == Ok(port),
    })
}

/// A raw inbound rule as the firewall's COM interface lists it.
#[derive(Debug, Clone, Default)]
pub struct RawRule {
    pub name: String,
    /// 0 block, 1 allow
    pub action: i64,
    /// bitmask: 1 domain, 2 private, 4 public
    pub profiles: i64,
    /// 6 TCP, 17 UDP, 256 any
    pub proto: i64,
    pub ports: String,
    pub app: String,
    pub group: String,
    /// only for one Windows service: never a dev server's way in
    pub scoped: bool,
}

/// The rules that decide whether `exe` gets TCP connections on `port`, and the verdict per network type.
pub fn judge(rules: &[RawRule], fw_on: &std::collections::BTreeMap<String, bool>, port: u16, exe: &str) -> (Vec<FwRule>, Vec<FwRule>, std::collections::BTreeMap<String, &'static str>) {
    let exe = exe.to_ascii_lowercase();
    let applies = |r: &RawRule| {
        let any_port = r.ports.trim().is_empty() || r.ports.trim() == "*";
        // A rule for every program counts only when it names ports. "Every program, every port" rules are
        // Store-app (package) and single-adapter rules (Tailscale-In) whose real condition COM doesn't show.
        !r.scoped
            && (r.proto == 6 || r.proto == 256)
            && port_in(&r.ports, port)
            && if r.app.is_empty() { !any_port } else { !exe.is_empty() && util::expand_env(&r.app).to_ascii_lowercase() == exe }
    };
    let view = |r: &RawRule| FwRule {
        name: r.name.clone(),
        profiles: PROFILES.iter().filter(|(_, b)| r.profiles & b != 0).map(|(n, _)| *n).collect(),
        app: r.app.clone(),
        ports: r.ports.clone(),
        ours: r.group == GROUP,
    };
    let hits: Vec<&RawRule> = rules.iter().filter(|r| applies(r)).collect();
    let mut allow: Vec<FwRule> = hits.iter().filter(|r| r.action == 1).map(|r| view(r)).collect();
    let mut blocks: Vec<FwRule> = hits.iter().filter(|r| r.action == 0).map(|r| view(r)).collect();
    // the "allow access?" prompt makes one rule per protocol: TCP and "any" duplicates read as one
    for v in [&mut allow, &mut blocks] {
        v.dedup_by(|a, b| a.name == b.name && a.app == b.app && a.profiles == b.profiles);
    }
    let verdict = PROFILES
        .iter()
        .map(|(p, _)| {
            let v = if !fw_on.get(*p).copied().unwrap_or(true) {
                "off"
            } else if blocks.iter().any(|r| r.profiles.contains(p)) {
                "blocked"
            } else if allow.iter().any(|r| r.profiles.contains(p)) {
                "allowed"
            } else {
                "closed"
            };
            (p.to_string(), v)
        })
        .collect();
    (allow, blocks, verdict)
}

/// One PowerShell call reads it all through the firewall's COM interface (about 2 seconds; the NetSecurity
/// cmdlets take 10). Read-only, works without admin rights.
const FW_READ: &str = r#"$fw = New-Object -ComObject HNetCfg.FwPolicy2; $r = @{}
$r.on = @{ domain = [bool]$fw.FirewallEnabled(1); private = [bool]$fw.FirewallEnabled(2); public = [bool]$fw.FirewallEnabled(4) }
try { $r.profiles = @(Get-NetConnectionProfile | ForEach-Object { @{ alias = [string]$_.InterfaceAlias; name = [string]$_.Name; cat = [int]$_.NetworkCategory } }) } catch { $r.profiles = @() }
$r.rules = @($fw.Rules | Where-Object { $_.Direction -eq 1 -and $_.Enabled } | ForEach-Object { @{ n = [string]$_.Name; a = [int]$_.Action; p = [int]$_.Profiles; pr = [int]$_.Protocol; lp = [string]$_.LocalPorts; app = [string]$_.ApplicationName; g = [string]$_.Grouping; sc = [bool]$_.serviceName } })
$r | ConvertTo-Json -Depth 4 -Compress"#;

struct FwRead {
    profiles: Vec<NetProfile>,
    on: std::collections::BTreeMap<String, bool>,
    rules: Vec<RawRule>,
}

fn read_firewall() -> Result<FwRead, String> {
    let out = util::powershell(FW_READ).map_err(|e| e.to_string())?;
    parse_fw(&out)
}

fn parse_fw(out: &str) -> Result<FwRead, String> {
    let v = serde_json::from_str::<Value>(out.trim()).map_err(|_| format!("unexpected answer from PowerShell: {}", out.chars().take(200).collect::<String>()))?;
    Ok(FwRead {
        profiles: arr(&v["profiles"])
            .iter()
            .map(|p| NetProfile { alias: s(&p["alias"]), name: s(&p["name"]), category: category(p["cat"].as_i64().unwrap_or(0)).into() })
            .collect(),
        on: PROFILES.iter().map(|(p, _)| (p.to_string(), v["on"][p].as_bool().unwrap_or(true))).collect(),
        rules: arr(&v["rules"])
            .iter()
            .map(|r| RawRule {
                name: s(&r["n"]),
                action: r["a"].as_i64().unwrap_or(1),
                profiles: r["p"].as_i64().unwrap_or(0),
                proto: r["pr"].as_i64().unwrap_or(256),
                ports: s(&r["lp"]),
                app: s(&r["app"]),
                group: s(&r["g"]),
                scoped: r["sc"].as_bool().unwrap_or(false),
            })
            .collect(),
    })
}

/// The firewall part of the check for whatever listens on `port` now.
pub fn firewall_state(port: u16) -> FwState {
    let exe = listener(port).map(|(_, exe)| exe).unwrap_or_default();
    match read_firewall() {
        Ok(f) => {
            let (allow, blocks, verdict) = judge(&f.rules, &f.on, port, &exe);
            FwState { profiles: f.profiles, fw_on: f.on, allow, blocks, verdict, error: String::new() }
        }
        Err(error) => FwState { error, ..Default::default() },
    }
}

/// (pid, exe) of the process listening on TCP `port`.
fn listener(port: u16) -> Option<(u32, String)> {
    let pid = crate::netmon::sockets().into_iter().find(|c| c.proto == "tcp" && c.state == "LISTEN" && c.local_port == port && c.pid > 0)?.pid;
    let mut sys = System::new().ok()?;
    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(pid)]), true, ProcessRefreshKind::nothing().with_exe(UpdateKind::Always));
    Some((pid, sys.process(Pid::from_u32(pid))?.exe().map(|e| e.display().to_string()).unwrap_or_default()))
}

// ---- the whole check --------------------------------------------------------------------------------------

#[derive(Serialize, Clone, Debug, Default)]
pub struct LanCheck {
    pub port: u16,
    /// None when nothing listens on the port
    pub server: Option<Server>,
    pub exe: String,
    /// how to make it listen on every address; "" when unknown
    pub bind_fix: String,
    pub addrs: Vec<LanAddr>,
    /// filled only when asked for (it takes a couple of seconds)
    pub firewall: Option<FwState>,
    /// "missing" | "set" | "has_ip" | "" (not Next.js, or not its dev server)
    pub next_origins: String,
    pub env_localhost: Vec<String>,
    pub scripts_localhost: Vec<String>,
}
/// Everything about sharing `port`. `with_firewall: false` skips the PowerShell part (the MCP server, asked
/// often, can leave it out).
pub fn check(port: u16, with_firewall: bool) -> LanCheck {
    let mut r = LanCheck { port, addrs: lan_addresses(), ..Default::default() };
    let socks = crate::netmon::sockets();
    let mut addrs: Vec<IpAddr> = vec![];
    let mut pid = 0;
    for c in socks.iter().filter(|c| c.proto == "tcp" && c.state == "LISTEN" && c.local_port == port && c.pid > 0) {
        if let Ok(sa) = c.local.parse::<std::net::SocketAddr>() {
            addrs.push(sa.ip());
            pid = if pid == 0 { c.pid } else { pid };
        }
    }
    if pid != 0 {
        if let Ok(mut sys) = System::new() {
            let procs = processes(&mut sys, &[pid]);
            let chain = lineage(&procs, pid);
            let cmds: Vec<&str> = chain.iter().map(|c| c.cmd.as_str()).collect();
            let (fw, fix) = framework_of(&cmds, port);
            let project = project_dir(&chain);
            let mut a: Vec<String> = addrs.iter().map(|x| x.to_string()).collect();
            a.sort();
            a.dedup();
            r.exe = chain.first().map(|p| p.exe.clone()).unwrap_or_default();
            r.bind_fix = fix;
            if !project.is_empty() {
                let dir = PathBuf::from(&project);
                r.env_localhost = env_localhost(&dir);
                r.scripts_localhost = scripts_localhost(&dir);
                let dev = !cmds.iter().any(|c| c.to_ascii_lowercase().contains("next start"));
                if fw == "next" && dev {
                    r.next_origins = next_origins(&dir, r.addrs.first().map(|a| a.ip.as_str()).unwrap_or("")).into();
                }
            }
            let name = chain.first().map(|p| p.name.clone()).unwrap_or_default();
            r.server = Some(Server { port, pid, dev: is_dev(&name, fw), name, bind: bind_of(&addrs), addrs: a, framework: fw.into(), project });
        }
    }
    if with_firewall {
        r.firewall = Some(match read_firewall() {
            Ok(f) => {
                let (allow, blocks, verdict) = judge(&f.rules, &f.on, port, &r.exe);
                FwState { profiles: f.profiles, fw_on: f.on, allow, blocks, verdict, error: String::new() }
            }
            Err(error) => FwState { error, ..Default::default() },
        });
    }
    r
}

/// The network category ("public", "private", "domain") of the adapter behind the best address, if known.
pub fn best_category(c: &LanCheck) -> Option<(String, String)> {
    let best = c.addrs.first()?;
    let fw = c.firewall.as_ref()?;
    let p = fw.profiles.iter().find(|p| p.alias == best.iface)?;
    Some((p.category.clone(), p.name.clone()))
}

/// The check as plain steps for a coding agent (the MCP tool): what it can fix in the project itself, and
/// what only the user can do in the app (RigSweep changes no firewall setting over MCP).
pub fn agent_steps(c: &LanCheck) -> Vec<String> {
    let mut out = vec![];
    let ip = c.addrs.first().map(|a| a.ip.clone());
    let Some(s) = &c.server else {
        out.push(format!("Nothing listens on TCP port {} yet. Start the dev server first, listening on 0.0.0.0.", c.port));
        return out;
    };
    let url = ip.as_ref().map(|ip| format!("http://{ip}:{}", c.port));
    match s.bind {
        "loopback" => out.push(format!(
            "The server listens on localhost only, so no other device can reach it. Restart it listening on every address{}.",
            if c.bind_fix.is_empty() { " (0.0.0.0)".to_string() } else { format!(": `{}`", c.bind_fix) }
        )),
        "specific" => out.push(format!("The server listens only on {}. Other devices must use that address.", s.addrs.join(", "))),
        _ => {}
    }
    if !c.scripts_localhost.is_empty() {
        out.push(format!("package.json scripts pinned to localhost (unreachable from other devices): {}.", c.scripts_localhost.join(", ")));
    }
    match (c.next_origins.as_str(), &ip) {
        ("missing" | "set", Some(ip)) => out.push(format!(
            "Next.js dev blocks its assets and hot reload for other origins: add `allowedDevOrigins: ['{ip}']` to next.config (or the page loads but nothing responds)."
        )),
        _ => {}
    }
    if !c.env_localhost.is_empty() {
        out.push(format!(
            "These env keys point at localhost; auth callbacks and absolute links break on other devices until they use {}: {}.",
            url.clone().unwrap_or_else(|| "this PC's address".into()),
            c.env_localhost.join(", ")
        ));
    }
    if let Some(fw) = &c.firewall {
        if !fw.error.is_empty() {
            out.push("Windows Firewall couldn't be read.".into());
        } else if let Some((cat, name)) = best_category(c) {
            // the network name is whatever a nearby router broadcasts: keep it short and on one line
            let name: String = name.chars().filter(|c| !c.is_control()).take(40).collect();
            match fw.verdict.get(&cat).copied().unwrap_or("closed") {
                "blocked" => out.push(format!("Windows Firewall has a Block rule for this program on the current {cat} network ({name}). Ask the user to fix it in RigSweep > This PC > Dev network.")),
                "closed" => out.push(format!("Windows Firewall doesn't let other devices in on the current {cat} network ({name}). Ask the user to open the port in RigSweep > This PC > Dev network.")),
                _ => {}
            }
        }
    }
    if let Some(url) = url {
        out.push(format!("Then open {url} on the other device (same network)."));
    }
    out
}

/// A prompt for the user's coding agent ("Copy for your AI"): the steps, and that firewall changes stay with
/// the user. Pasted by the user, so it may name the project folder; it never holds `.env` values.
pub fn agent_prompt(c: &LanCheck) -> String {
    let project = c.server.as_ref().map(|s| s.project.as_str()).filter(|p| !p.is_empty());
    format!(
        "My dev server on port {}{} should open on another device on the same network. RigSweep checked it and found the steps below. \
Please fix what belongs in the project (start command, config, .env) and tell me what you changed. \
Don't change Windows Firewall or network settings; I do that in RigSweep.\n\n{}",
        c.port,
        project.map(|p| format!(" (project: {p})")).unwrap_or_default(),
        agent_steps(c).iter().map(|s| format!("- {s}")).collect::<Vec<_>>().join("\n")
    )
}

// ---- the ports RigSweep opened ----------------------------------------------------------------------------

#[derive(Serialize, Deserialize, Clone, Debug, Default, PartialEq)]
pub struct OpenRule {
    /// the firewall rule's Name
    pub name: String,
    pub port: u16,
    /// unix seconds
    pub opened: u64,
    /// unix seconds it closes at; 0 = not by time
    pub expires: u64,
    /// closes when this process ends (0 = not tied to a process); start time guards against a reused PID
    pub pid: u32,
    pub pid_start: u64,
    /// what was listening when it was opened, "node.exe · my-app"
    pub label: String,
    /// "1h" | "8h" | "exit" | "keep"
    pub until: String,
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Change {
    /// a Block rule RigSweep turned off
    Block {
        name: String,
        app: String,
        /// the rule's LocalPorts, so only the rules that were turned off are turned on again
        #[serde(default)]
        ports: String,
        at: u64,
    },
    /// a network RigSweep set to Private (it was Public)
    Profile { alias: String, network: String, at: u64 },
}

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0)
}

fn load<T: for<'de> Deserialize<'de>>(db: &Db, key: &str) -> Vec<T> {
    db.get_setting(key).and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default()
}

fn store<T: Serialize>(db: &Db, key: &str, v: &[T]) -> anyhow::Result<()> {
    db.set_setting(key, &serde_json::to_string(v)?)
}

pub fn rules(db: &Db) -> Vec<OpenRule> {
    load(db, K_RULES)
}

pub fn changes(db: &Db) -> Vec<Change> {
    load(db, K_CHANGES)
}

pub fn rule_name(port: u16) -> String {
    format!("{RULE_PREFIX}{port}")
}

/// Seconds until it closes, from the choice in the dialog.
fn expiry(until: &str, at: u64) -> u64 {
    match until {
        "1h" => at + 3600,
        "8h" => at + 8 * 3600,
        _ => 0,
    }
}

/// Creates (or replaces) the Allow rule for `port`. Private and Domain networks only, from the local subnet
/// (plus Tailscale's range when this PC is on Tailscale), TCP only.
pub fn open_port(db: &std::sync::Mutex<Db>, port: u16, until: &str, tailscale: bool) -> Result<OpenRule, String> {
    if port < 1024 {
        return Err("RigSweep only opens ports from 1024 up: lower ones belong to system services".into());
    }
    if !["1h", "8h", "exit", "keep"].contains(&until) {
        return Err(format!("unknown duration {until}"));
    }
    let at = now();
    // what listens now: the rule is tied to it for "until it stops"
    let srv = servers().into_iter().find(|s| s.port == port);
    if until == "exit" && srv.is_none() {
        return Err(format!("nothing listens on port {port} any more"));
    }
    let (pid, pid_start, label) = match &srv {
        Some(s) => {
            let start = System::new()
                .ok()
                .and_then(|mut sys| {
                    sys.refresh_processes_specifics(ProcessesToUpdate::Some(&[Pid::from_u32(s.pid)]), true, ProcessRefreshKind::nothing());
                    sys.process(Pid::from_u32(s.pid)).map(|p| p.start_time())
                })
                .unwrap_or(0);
            let proj = Path::new(&s.project).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
            (s.pid, start, if proj.is_empty() { s.name.clone() } else { format!("{} · {proj}", s.name) })
        }
        None => (0, 0, String::new()),
    };
    let name = rule_name(port);
    let remote = if tailscale { "'LocalSubnet','100.64.0.0/10'" } else { "'LocalSubnet'" };
    let desc = "Opened by RigSweep so other devices on your network can reach a dev server on this port. RigSweep closes it again; you can also delete it here.";
    let script = format!(
        "Remove-NetFirewallRule -Name {n} -ErrorAction SilentlyContinue
New-NetFirewallRule -Name {n} -DisplayName {d} -Group {g} -Description {desc} -Direction Inbound -Protocol TCP -LocalPort {port} -Action Allow -Profile Private,Domain -RemoteAddress {remote} | Out-Null",
        n = ps_quote(&name),
        d = ps_quote(&format!("RigSweep: dev server on port {port}")),
        g = ps_quote(GROUP),
        desc = ps_quote(desc),
    );
    let res = util::powershell(&script).map(|_| ()).map_err(|e| e.to_string());
    let rule = OpenRule {
        name: name.clone(),
        port,
        opened: at,
        expires: expiry(until, at),
        pid: if until == "exit" { pid } else { 0 },
        pid_start: if until == "exit" { pid_start } else { 0 },
        label,
        until: until.into(),
    };
    let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
    db.log("gui", None, "devnet_open", res.is_ok(), &format!("port {port} ({until}){}", res.as_ref().err().map(|e| format!(": {e}")).unwrap_or_default()));
    res?;
    let mut all = rules(&db);
    all.retain(|r| r.port != port);
    all.push(rule.clone());
    store(&db, K_RULES, &all).map_err(|e| e.to_string())?;
    Ok(rule)
}

/// Removes one of RigSweep's rules (only those: the name must be ours).
pub fn close_rule(db: &std::sync::Mutex<Db>, name: &str, source: &str, why: &str) -> Result<(), String> {
    let port = name.strip_prefix(RULE_PREFIX).unwrap_or("");
    if port.is_empty() || !port.bytes().all(|b| b.is_ascii_digit()) || !port.parse::<u16>().is_ok_and(|p| p >= 1024) {
        return Err("not a rule RigSweep made".into());
    }
    let res = util::powershell(&format!("Remove-NetFirewallRule -Name {} -ErrorAction SilentlyContinue", ps_quote(name)))
        .map(|_| ())
        .map_err(|e| e.to_string());
    let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
    db.log(source, None, "devnet_close", res.is_ok(), &format!("port {port}{why}{}", res.as_ref().err().map(|e| format!(": {e}")).unwrap_or_default()));
    res?;
    let mut all = rules(&db);
    all.retain(|r| r.name != name);
    store(&db, K_RULES, &all).map_err(|e| e.to_string())
}

/// Rules RigSweep opened that are still in the firewall. A rule the user deleted by hand is forgotten; one
/// in our group that the list doesn't know (a reinstall, a lost database) is adopted as "keep".
pub fn reconcile(db: &std::sync::Mutex<Db>) -> Result<Vec<OpenRule>, String> {
    // the COM interface has no rule Name (that is the cmdlets' InstanceID); ours carry the port in LocalPorts
    let out = util::powershell(&format!(
        "@((New-Object -ComObject HNetCfg.FwPolicy2).Rules | Where-Object {{ $_.Grouping -eq {} }} | ForEach-Object {{ [string]$_.LocalPorts }}) | ConvertTo-Json -Compress",
        ps_quote(GROUP)
    ))
    .map_err(|e| e.to_string())?;
    let names: Vec<String> = serde_json::from_str::<Value>(out.trim())
        .map(|v| arr(&v).iter().filter_map(|p| s(p).parse::<u16>().ok()).map(rule_name).collect())
        .unwrap_or_default();
    let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
    let mut all = rules(&db);
    let before = all.clone();
    all.retain(|r| names.contains(&r.name));
    for n in names.iter().filter(|n| n.starts_with(RULE_PREFIX)) {
        if !all.iter().any(|r| &r.name == n) {
            if let Ok(port) = n.trim_start_matches(RULE_PREFIX).parse::<u16>() {
                all.push(OpenRule { name: n.clone(), port, until: "keep".into(), ..Default::default() });
            }
        }
    }
    if all != before {
        store(&db, K_RULES, &all).map_err(|e| e.to_string())?;
    }
    all.sort_by_key(|r| r.port);
    Ok(all)
}

/// Which open rules are due to close now: their time is up, or (for "until it stops") nothing listens on the
/// port any more. The port, not the process: dev servers with a reloader (Django, Flask, nodemon) restart
/// the process that listens on every save.
pub fn due(rules: &[OpenRule], at: u64, listening: impl Fn(u16) -> bool) -> Vec<(String, &'static str)> {
    rules
        .iter()
        .filter_map(|r| {
            if r.expires > 0 && at >= r.expires {
                Some((r.name.clone(), " (time is up)"))
            } else if r.until == "exit" && !listening(r.port) {
                Some((r.name.clone(), " (the server stopped)"))
            } else {
                None
            }
        })
        .collect()
}

/// Something listens on TCP `port`. Asked twice, 5 seconds apart, so a reloader's restart isn't a stop.
fn listening(port: u16) -> bool {
    let now = || crate::netmon::sockets().into_iter().any(|c| c.proto == "tcp" && c.state == "LISTEN" && c.local_port == port);
    now() || {
        std::thread::sleep(std::time::Duration::from_secs(5));
        now()
    }
}

/// Every minute: close the ports whose time is up or whose server stopped. Costs nothing while RigSweep
/// opened none (one settings read). While RigSweep isn't running nothing closes; the first check after it
/// starts again catches up.
pub fn spawn(app: tauri::AppHandle) {
    use tauri::{Emitter, Manager};
    std::thread::spawn(move || loop {
        std::thread::sleep(std::time::Duration::from_secs(60));
        let state = app.state::<crate::commands::AppState>();
        let open = match state.db.lock() {
            Ok(db) => rules(&db),
            Err(_) => continue,
        };
        if open.is_empty() {
            continue;
        }
        let mut closed = vec![];
        for (name, why) in due(&open, now(), listening) {
            // the user may have closed and opened this port again meanwhile: only close the rule that was due
            let opened = open.iter().find(|r| r.name == name).map(|r| r.opened);
            let same = state.db.lock().map(|db| rules(&db).iter().any(|r| r.name == name && Some(r.opened) == opened)).unwrap_or(false);
            if same && close_rule(&state.db, &name, "auto", why).is_ok() {
                closed.push(name);
            }
        }
        if !closed.is_empty() {
            let _ = app.emit("devnet-closed", &closed);
        }
    });
}

// ---- the other changes: Block rules, network category ----------------------------------------------------

fn safe_rule_name(n: &str) -> bool {
    !n.is_empty() && n.len() <= 512 && !n.chars().any(|c| c.is_control())
}

/// The PowerShell that turns inbound TCP Block rules with this name, program and ports off (or on again, for
/// undo). Through COM: the cmdlets' rule Name isn't in the check's data, and the match is exact.
fn toggle_block_script(name: &str, app: &str, ports: &str, enable: bool) -> String {
    format!(
        "$n = 0; foreach ($x in (New-Object -ComObject HNetCfg.FwPolicy2).Rules) {{ if ($x.Direction -eq 1 -and $x.Action -eq 0 -and ($x.Protocol -eq 6 -or $x.Protocol -eq 256) -and [bool]$x.Enabled -eq ${was} -and [string]$x.Name -eq {name} -and [string]$x.ApplicationName -eq {app} -and [string]$x.LocalPorts -eq {ports}) {{ $x.Enabled = ${now}; $n++ }} }}; $n",
        was = if enable { "false" } else { "true" },
        now = if enable { "true" } else { "false" },
        name = ps_quote(name),
        app = ps_quote(app),
        ports = ps_quote(ports),
    )
}

/// Turns off inbound Block rules (name, program) that stop the dev server on `port`; they win over every
/// Allow rule. Only rules the check finds for that port right now, whatever the UI sends. Each one can be
/// turned on again from the list of changes.
pub fn disable_blocks(db: &std::sync::Mutex<Db>, port: u16, wanted: &[(String, String)]) -> Result<(), String> {
    let fw = firewall_state(port);
    if !fw.error.is_empty() {
        return Err(fw.error);
    }
    let mut errs = vec![];
    for r in fw.blocks.iter().filter(|r| wanted.iter().any(|(n, a)| n == &r.name && a == &r.app)) {
        let (name, app, ports) = (&r.name, &r.app, &r.ports);
        if !safe_rule_name(name) || app.chars().any(|c| c.is_control()) || ports.chars().any(|c| c.is_control()) {
            continue;
        }
        let res = util::powershell(&toggle_block_script(name, app, ports, false)).map_err(|e| e.to_string()).and_then(|out| {
            if out.trim().parse::<u32>().unwrap_or(0) > 0 { Ok(()) } else { Err(format!("no Block rule named {name} is on")) }
        });
        let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
        db.log("gui", None, "devnet_unblock", res.is_ok(), &format!("{name} ({app}){}", res.as_ref().err().map(|e| format!(": {e}")).unwrap_or_default()));
        match res {
            Ok(_) => {
                let mut all = changes(&db);
                all.retain(|c| !matches!(c, Change::Block { name: n, app: a, ports: p, .. } if n == name && a == app && p == ports));
                all.push(Change::Block { name: name.clone(), app: app.clone(), ports: ports.clone(), at: now() });
                store(&db, K_CHANGES, &all).map_err(|e| e.to_string())?;
            }
            Err(e) => errs.push(e),
        }
    }
    if errs.is_empty() { Ok(()) } else { Err(errs.join("\n")) }
}
/// Changes the category of network `network` on adapter `alias`, only while this PC is on that network and
/// it is `from`: Windows keeps the category per network, and the adapter may be on another one by now.
/// Matched with -eq, never by the cmdlet's wildcard parameters.
fn profile_script(alias: &str, network: &str, from: &str, to: &str) -> String {
    format!(
        "$p = @(Get-NetConnectionProfile | Where-Object {{ [string]$_.InterfaceAlias -eq {a} -and [string]$_.Name -eq {n} -and [string]$_.NetworkCategory -eq '{from}' }}); if (-not $p) {{ throw ('This PC is not on the network ' + {n} + ' as a {from} network right now.') }}; $p | Set-NetConnectionProfile -NetworkCategory {to}",
        a = ps_quote(alias),
        n = ps_quote(network),
    )
}

/// Sets a Public network to Private, so Private-only rules (ours, and most dev tools') apply on it.
pub fn set_private(db: &std::sync::Mutex<Db>, alias: &str, network: &str) -> Result<(), String> {
    if !safe_rule_name(alias) {
        return Err("bad network name".into());
    }
    let res = util::powershell(&profile_script(alias, network, "Public", "Private")).map_err(|e| e.to_string());
    let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
    db.log("gui", None, "devnet_private", res.is_ok(), &format!("{alias} ({network}){}", res.as_ref().err().map(|e| format!(": {e}")).unwrap_or_default()));
    res?;
    let mut all = changes(&db);
    all.retain(|c| !matches!(c, Change::Profile { alias: a, .. } if a == alias));
    all.push(Change::Profile { alias: alias.into(), network: network.into(), at: now() });
    store(&db, K_CHANGES, &all).map_err(|e| e.to_string())
}

/// Undoes change `i` of the list: the Block rule is turned on again, the network set back to Public.
pub fn undo_change(db: &std::sync::Mutex<Db>, i: usize) -> Result<(), String> {
    let c = {
        let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
        changes(&db).get(i).cloned().ok_or("that change is no longer in the list")?
    };
    let (script, detail) = match &c {
        Change::Block { name, app, ports, .. } => (toggle_block_script(name, app, ports, true), format!("{name} ({app})")),
        Change::Profile { alias, network, .. } => (profile_script(alias, network, "Private", "Public"), format!("{alias} ({network})")),
    };
    let res = util::powershell(&script).map_err(|e| e.to_string());
    let db = db.lock().map_err(|_| "database lock poisoned".to_string())?;
    db.log("gui", None, "devnet_undo", res.is_ok(), &format!("{detail}{}", res.as_ref().err().map(|e| format!(": {e}")).unwrap_or_default()));
    // a rule deleted meanwhile has nothing left to undo; a network this PC isn't on now stays in the list
    let gone = matches!(c, Change::Block { .. }) && res.as_ref().err().is_some_and(|e| e.contains("No MSFT_") || e.contains("ObjectNotFound"));
    if res.is_ok() || gone {
        let mut all = changes(&db);
        all.retain(|x| x != &c);
        store(&db, K_CHANGES, &all).map_err(|e| e.to_string())?;
    }
    res.map(|_| ())
}

// ---- Tauri commands ---------------------------------------------------------------------------------------

#[derive(Serialize)]
pub struct DevnetState {
    pub servers: Vec<Server>,
    pub addrs: Vec<LanAddr>,
    pub rules: Vec<OpenRule>,
    pub changes: Vec<Change>,
    /// set when the firewall couldn't be read for the rule list
    pub error: String,
}

type R<T> = Result<T, String>;
use crate::commands::AppState;
use tauri::{AppHandle, Manager};

/// Runs `f` with the app's database off the async runtime: the firewall calls take seconds.
async fn blocking<T: Send + 'static>(app: AppHandle, f: impl FnOnce(&std::sync::Mutex<Db>) -> R<T> + Send + 'static) -> R<T> {
    tauri::async_runtime::spawn_blocking(move || f(&app.state::<AppState>().db)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub async fn devnet_state(app: AppHandle) -> R<DevnetState> {
    blocking(app, |db| {
        let (rules, error) = match reconcile(db) {
            Ok(r) => (r, String::new()),
            Err(e) => (db.lock().map(|d| rules(&d)).unwrap_or_default(), e),
        };
        let changes = db.lock().map(|d| changes(&d)).unwrap_or_default();
        Ok(DevnetState { servers: servers(), addrs: lan_addresses(), rules, changes, error })
    })
    .await
}

#[tauri::command]
pub async fn devnet_check(port: u16) -> R<LanCheck> {
    tauri::async_runtime::spawn_blocking(move || check(port, false)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn devnet_ai_prompt(port: u16) -> R<String> {
    tauri::async_runtime::spawn_blocking(move || agent_prompt(&check(port, true))).await.map_err(|e| e.to_string())
}

/// The firewall half of the check, asked for separately: it takes a couple of seconds.
#[tauri::command]
pub async fn devnet_firewall(port: u16) -> R<FwState> {
    tauri::async_runtime::spawn_blocking(move || firewall_state(port)).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub async fn devnet_open(app: AppHandle, port: u16, until: String) -> R<OpenRule> {
    blocking(app, move |db| {
        let tailscale = lan_addresses().iter().any(|a| a.kind == "tailscale");
        open_port(db, port, &until, tailscale)
    })
    .await
}

#[tauri::command]
pub async fn devnet_close(app: AppHandle, name: String) -> R<()> {
    blocking(app, move |db| close_rule(db, &name, "gui", "")).await
}

#[tauri::command]
pub async fn devnet_unblock(app: AppHandle, port: u16, rules: Vec<(String, String)>) -> R<()> {
    blocking(app, move |db| disable_blocks(db, port, &rules)).await
}

#[tauri::command]
pub async fn devnet_set_private(app: AppHandle, alias: String, network: String) -> R<()> {
    blocking(app, move |db| set_private(db, &alias, &network)).await
}

#[tauri::command]
pub async fn devnet_undo(app: AppHandle, index: usize) -> R<()> {
    blocking(app, move |db| undo_change(db, index)).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classifies_adapters() {
        let ip = Ipv4Addr::new(10, 0, 0, 5);
        assert_eq!(classify(71, "Wi-Fi", "Intel(R) Wi-Fi 6E AX211", ip), "wifi");
        assert_eq!(classify(6, "Ethernet", "Realtek PCIe GbE", ip), "ethernet");
        assert_eq!(classify(6, "vEthernet (WSL (Hyper-V firewall))", "Hyper-V Virtual Ethernet Adapter", Ipv4Addr::new(172, 21, 64, 1)), "virtual");
        assert_eq!(classify(53, "Tailscale", "Tailscale Tunnel", Ipv4Addr::new(100, 115, 165, 22)), "tailscale");
        assert_eq!(classify(53, "Ethernet 3", "Some Tunnel", Ipv4Addr::new(100, 100, 1, 1)), "tailscale");
        assert_eq!(classify(53, "NordLynx", "NordLynx Tunnel", ip), "vpn");
        assert_eq!(classify(6, "VirtualBox Host-Only Network", "VirtualBox Host-Only Ethernet Adapter", ip), "virtual");
    }

    #[test]
    fn best_address_first() {
        let a = |kind, gateway| LanAddr { ip: String::new(), iface: String::new(), kind, gateway };
        let mut v = vec![a("virtual", false), a("tailscale", false), a("wifi", true), a("ethernet", false)];
        v.sort_by_key(rank);
        assert_eq!(v.iter().map(|x| x.kind).collect::<Vec<_>>(), ["wifi", "ethernet", "tailscale", "virtual"]);
    }

    #[test]
    fn bind_kinds() {
        let p = |s: &str| s.parse::<IpAddr>().unwrap();
        assert_eq!(bind_of(&[p("0.0.0.0")]), "all");
        assert_eq!(bind_of(&[p("::")]), "all");
        assert_eq!(bind_of(&[p("127.0.0.1"), p("::1")]), "loopback");
        assert_eq!(bind_of(&[p("192.168.1.4")]), "specific");
    }

    #[test]
    fn frameworks() {
        assert_eq!(framework_of(&["node C:\\app\\node_modules\\next\\dist\\server\\lib\\start-server.js", "node next dev -p 3100"], 3100).0, "next");
        let (f, fix) = framework_of(&["node node_modules/next/dist/bin/next start -p 3100"], 3100);
        assert_eq!((f, fix.as_str()), ("next", "next start -H 0.0.0.0 -p 3100"));
        assert_eq!(framework_of(&["node C:/w/node_modules/vite/bin/vite.js"], 5173).0, "vite");
        assert_eq!(framework_of(&["python manage.py runserver"], 8000).1, "python manage.py runserver 0.0.0.0:8000");
        assert_eq!(framework_of(&["node server.js"], 8080).0, "");
    }

    fn tmp(name: &str) -> PathBuf {
        let d = Path::new(env!("CARGO_MANIFEST_DIR")).join("target").join(format!("devnet-{name}"));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn project_settings_are_read_without_values() {
        let d = tmp("proj");
        std::fs::write(d.join(".env"), "# c\nBETTER_AUTH_URL=http://localhost:3100\nSECRET=hunter2\nexport NEXT_PUBLIC_SITE_URL=\"http://127.0.0.1:3100\"\nAPI=https://api.example.com\nKEY=\"-----BEGIN\nab+c=d http://localhost/x\n\"\n").unwrap();
        std::fs::write(d.join(".env.local"), "NEXTAUTH_URL=http://localhost:3000\n").unwrap();
        let env = env_localhost(&d);
        assert_eq!(env, ["BETTER_AUTH_URL (.env)", "NEXT_PUBLIC_SITE_URL (.env)", "NEXTAUTH_URL (.env.local)"]);
        assert!(env.iter().all(|e| !e.contains("hunter2") && !e.contains("3100")));

        std::fs::write(d.join("package.json"), r#"{"scripts":{"dev":"next dev -p 3100","start":"next start -H localhost -p 3100","lint":"eslint ."}}"#).unwrap();
        assert_eq!(scripts_localhost(&d), ["start"]);

        assert_eq!(next_origins(&d, "10.0.0.5"), "");
        std::fs::write(d.join("next.config.ts"), "export default { reactStrictMode: true }").unwrap();
        assert_eq!(next_origins(&d, "10.0.0.5"), "missing");
        std::fs::write(d.join("next.config.ts"), "export default { allowedDevOrigins: ['10.0.0.5'] }").unwrap();
        assert_eq!(next_origins(&d, "10.0.0.5"), "has_ip");
        assert_eq!(next_origins(&d, "10.0.0.9"), "set");
    }

    #[test]
    fn steps_for_an_agent() {
        let mut c = LanCheck { port: 3100, ..Default::default() };
        assert!(agent_steps(&c)[0].starts_with("Nothing listens"));
        c.addrs = vec![LanAddr { ip: "10.0.0.5".into(), iface: "Wi-Fi".into(), kind: "wifi", gateway: true }];
        c.server = Some(Server { port: 3100, bind: "loopback", framework: "next".into(), ..Default::default() });
        c.bind_fix = "next dev -H 0.0.0.0".into();
        c.next_origins = "missing".into();
        c.env_localhost = vec!["BETTER_AUTH_URL (.env)".into()];
        c.firewall = Some(FwState {
            profiles: vec![NetProfile { alias: "Wi-Fi".into(), name: "Cafe".into(), category: "public".into() }],
            verdict: [("public".to_string(), "closed")].into_iter().collect(),
            ..Default::default()
        });
        let s = agent_steps(&c).join("\n");
        assert!(s.contains("`next dev -H 0.0.0.0`") && s.contains("allowedDevOrigins: ['10.0.0.5']"));
        assert!(s.contains("http://10.0.0.5:3100: BETTER_AUTH_URL (.env)") && s.contains("current public network (Cafe)"));
        assert!(s.ends_with("Then open http://10.0.0.5:3100 on the other device (same network)."));
    }

    #[test]
    fn ports_match() {
        assert!(port_in("*", 3000) && port_in("", 3000));
        assert!(port_in("3000", 3000) && !port_in("30000", 3000));
        assert!(port_in("80,5000-5010, 3000", 3000) && port_in("5000-5010", 5005) && !port_in("5000-5010", 5011));
        assert!(!port_in("RPC", 3000) && !port_in("IPHTTPSIn", 3000));
    }

    #[test]
    fn firewall_verdict() {
        let node = "C:\\Program Files\\nodejs\\node.exe";
        let raw = |name: &str, action, profiles, proto, ports: &str, app: &str| RawRule {
            name: name.into(), action, profiles, proto, ports: ports.into(), app: app.into(), group: String::new(), scoped: false,
        };
        let rules = vec![
            // what clicking Cancel on Windows' "allow access?" prompt leaves: Block on Public, TCP and UDP
            raw("node.exe", 0, 4, 6, "*", "c:\\program files\\nodejs\\node.exe"),
            raw("node.exe", 0, 4, 17, "*", "c:\\program files\\nodejs\\node.exe"),
            // a port rule for every program, Private only
            raw("dev 3100", 1, 2, 6, "3100", ""),
            // other programs and ports don't count
            raw("Cursor node", 1, 7, 6, "*", "C:\\cursor\\node.exe"),
            raw("other port", 1, 7, 6, "8080", ""),
            raw("udp only", 1, 7, 17, "3100", ""),
            // services' rules, and every-program-every-port rules (Store apps, Tailscale-In) don't let node in
            RawRule { scoped: true, ..raw("svc 3100", 1, 7, 6, "3100", "") },
            raw("Tailscale-In", 1, 7, 256, "", ""),
            raw("Microsoft Store", 1, 7, 256, "*", ""),
        ];
        let on: std::collections::BTreeMap<String, bool> = [("domain", true), ("private", true), ("public", true)].iter().map(|(k, v)| (k.to_string(), *v)).collect();
        let (allow, blocks, v) = judge(&rules, &on, 3100, node);
        assert_eq!(allow.iter().map(|r| r.name.as_str()).collect::<Vec<_>>(), ["dev 3100"]);
        assert_eq!(blocks.len(), 1);
        assert_eq!(blocks[0].profiles, ["public"]);
        assert_eq!((v["private"], v["public"], v["domain"]), ("allowed", "blocked", "closed"));

        // env vars in the rule's program path match the real path
        std::env::set_var("DEVNET_TEST_PF", "C:\\Program Files");
        let (allow, _, _) = judge(&[raw("env", 1, 2, 256, "*", "%DEVNET_TEST_PF%\\nodejs\\node.exe")], &on, 3100, node);
        assert_eq!(allow.len(), 1);

        // a firewall that is off lets everything in
        let mut off = on.clone();
        off.insert("public".into(), false);
        assert_eq!(judge(&rules, &off, 3100, node).2["public"], "off");
        // unknown program: only rules for every program apply
        assert!(judge(&rules, &on, 3100, "").1.is_empty());
    }

    #[test]
    fn firewall_answer_parses() {
        let one = r#"{"on":{"domain":true,"private":true,"public":false},"profiles":{"alias":"Wi-Fi","name":"Home","cat":0},"rules":{"n":"RigSweep: dev server on port 3000","a":1,"p":3,"pr":6,"lp":"3000","app":"","g":"RigSweep"}}"#;
        let f = parse_fw(one).unwrap();
        assert_eq!(f.profiles.len(), 1);
        assert_eq!(f.profiles[0].category, "public");
        assert_eq!(f.on.get("public"), Some(&false));
        assert_eq!(f.rules.len(), 1);
        let (allow, _, v) = judge(&f.rules, &f.on, 3000, "");
        assert!(allow[0].ours);
        assert_eq!(allow[0].profiles, ["domain", "private"]);
        assert_eq!((v["private"], v["public"]), ("allowed", "off"));
        assert!(parse_fw("garbage").is_err());
    }

    #[test]
    fn block_toggle_is_quoted() {
        let s = toggle_block_script("it's", "C:\\a b\\node.exe", "*", false);
        assert!(s.contains("-eq 'it''s'") && s.contains("$x.Enabled = $false") && s.contains("-eq $true") && s.contains("LocalPorts -eq '*'"));
        assert!(toggle_block_script("n", "a", "", true).contains("$x.Enabled = $true"));
        // typographic quotes end a PowerShell literal too: doubled, they stay inside it
        assert!(toggle_block_script("x\u{2019}; calc; \u{2019}", "a", "", false).contains("'x\u{2019}\u{2019}; calc; \u{2019}\u{2019}'"));
        let p = profile_script("Wi-Fi*", "Cafe's", "Public", "Private");
        assert!(p.contains("-eq 'Wi-Fi*'") && p.contains("-eq 'Cafe''s'") && p.contains("-NetworkCategory Private") && !p.contains("-InterfaceAlias"));
    }
    #[test]
    fn rules_close_when_due() {
        let r = |name: &str, expires, until: &str, pid| OpenRule { name: name.into(), expires, until: until.into(), pid, ..Default::default() };
        let rules = vec![r("a", 100, "1h", 0), r("b", 0, "keep", 0), r("c", 0, "exit", 42), r("d", 500, "8h", 0)];
        let rules: Vec<OpenRule> = rules.into_iter().enumerate().map(|(i, r)| OpenRule { port: 3000 + i as u16, ..r }).collect();
        let d = due(&rules, 200, |port| port != 3002);
        assert_eq!(d.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["a", "c"]);
        assert!(due(&rules, 200, |_| true).iter().all(|x| x.0 != "c"));
        assert_eq!(expiry("1h", 10), 3610);
        assert_eq!(expiry("keep", 10), 0);
    }

    #[test]
    fn only_our_rules_can_be_closed() {
        let db = std::sync::Mutex::new(Db::open_in_memory().unwrap());
        assert!(close_rule(&db, "CoreNet-DHCP-In", "gui", "").is_err());
        assert!(close_rule(&db, "RigSweep-LAN-TCP-3000; rm", "gui", "").is_err());
        assert!(close_rule(&db, "RigSweep-LAN-TCP-*", "gui", "").is_err());
        assert!(close_rule(&db, "RigSweep-LAN-TCP-80", "gui", "").is_err());
        assert!(open_port(&db, 80, "1h", false).is_err());
        assert!(open_port(&db, 3000, "forever", false).is_err());
    }

    #[test]
    fn changes_roundtrip() {
        let db = Db::open_in_memory().unwrap();
        let v = vec![Change::Block { name: "n".into(), app: "node.exe".into(), ports: "*".into(), at: 1 }, Change::Profile { alias: "Wi-Fi".into(), network: "Cafe".into(), at: 2 }];
        store(&db, K_CHANGES, &v).unwrap();
        assert_eq!(changes(&db), v);
        let js = serde_json::to_value(&v[1]).unwrap();
        assert_eq!(js["kind"], "profile");
    }

    /// On a real PC (reads the firewall, changes nothing): cargo test devnet::tests::real_check -- --ignored --nocapture
    #[test]
    #[ignore]
    fn real_check() {
        let l = std::net::TcpListener::bind("0.0.0.0:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let t = std::time::Instant::now();
        let c = check(port, true);
        let t1 = t.elapsed();
        let s = servers();
        println!("{:#?}\nservers: {:#?}\ncheck took {t1:?}, servers {:?}", c, s, t.elapsed() - t1);
        let fw = c.firewall.unwrap();
        assert!(fw.error.is_empty(), "{}", fw.error);
        assert!(fw.fw_on.len() == 3 && !fw.profiles.is_empty());
    }

    #[test]
    fn sees_a_listener() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        let c = check(port, false);
        let s = c.server.expect("our listener");
        assert_eq!((s.pid, s.bind), (std::process::id(), "loopback"));
        // whatever the PC has, the list never holds loopback or link-local addresses
        assert!(c.addrs.iter().all(|a| !a.ip.starts_with("127.") && !a.ip.starts_with("169.254.")));
    }
}
