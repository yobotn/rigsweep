//! What coding agents are told about RigSweep, written once. The MCP server's tool list and
//! instructions and the rigsweep skill (`skills/rigsweep/SKILL.md`) are all built from here, so
//! they never say different things. Tests fail when the skill file, the MCP bundle manifest or
//! the free-port skill shared with Keeprun no longer match; `UPDATE=1 cargo test agent_rules`
//! rewrites the skill file.

use serde_json::{json, Value};

/// One thing agents are told.
pub struct Rule {
    /// For agents with a shell: a Markdown list item of the skill, without the leading "- ".
    /// Wrapped lines start with two spaces.
    pub shell: &'static str,
    /// The same for MCP clients, a sentence of the server's instructions. Empty when the tool
    /// descriptions say it already.
    pub mcp: &'static str,
}

pub const RULES: &[Rule] = &[
    Rule {
        shell: "Low disk space, a write that fails with ENOSPC, or before a large install or build:\n  \
                `rigsweep --disk-report --json` lists free space per drive and what takes space\n  \
                (package caches, old build and dependency folders, git worktrees, Docker / WSL disks).\n  \
                Read-only.",
        mcp: "Call disk_report first when disk space is low.",
    },
    Rule {
        shell: "To free space: `rigsweep --disk-clean --safe --dry-run --json` first, tell the user\n  \
                what it would free, then run it without `--dry-run`. It empties only caches that\n  \
                rebuild themselves on the next install or build.",
        mcp: "free_disk_space only empties caches that rebuild themselves and is a dry run unless \
              dry_run=false; tell the user what it would free before cleaning.",
    },
    Rule {
        shell: "Projects, git worktrees, the Recycle Bin and Docker / WSL disks are never cleaned from\n  \
                the command line. Send the user to Dev Disk in the RigSweep app, where each step is\n  \
                confirmed, and delete such a folder yourself only when the user asks. With the MCP\n  \
                server, pass the folders you deleted that RigSweep asked you to check to\n  \
                `report_cleanup`.",
        mcp: "Never delete projects or worktrees to make room unless the user asks; after deleting \
              folders RigSweep asked you to check, pass their paths to report_cleanup.",
    },
    Rule {
        shell: "A server of your own (tests, a preview, a second worktree): take its port from\n  \
                `rigsweep --free-port` (prints only the number, held for you for 5 minutes), never\n  \
                try 3000, 3001... The free-port skill has the details.",
        mcp: "Before starting a server of your own (tests, a preview), get its port from free_port \
              instead of trying ports.",
    },
    Rule {
        shell: "A port is already in use (EADDRINUSE): `rigsweep --port 3000 --json` says which\n  \
                process holds it. Do not end a process you did not start. When it belongs to a\n  \
                Keeprun app, restart that app with `kr restart <app>` instead.",
        mcp: "port_owner says what holds a port; do not end a process you did not start.",
    },
    Rule {
        shell: "A phone or another PC can't open the dev server: `rigsweep --lan 3000 --json` gives\n  \
                the steps (the address to use, a server on localhost only, Windows Firewall, Next.js\n  \
                `allowedDevOrigins`). It never changes the firewall: the user does that in the app.",
        mcp: "",
    },
    Rule {
        shell: "Leftover dev servers, agent CLIs and headless browsers, and Windows tweaks, are handled\n  \
                in the RigSweep app, where the user confirms each step: tell the user to open it (Dev\n  \
                Cleanup). `rigsweep --restore-all` undoes every Windows tweak (it asks for\n  \
                administrator rights): only when the user asks.",
        mcp: "Ending processes and Windows tweaks stay with the user in the RigSweep app.",
    },
];

/// The MCP server's tools.
pub fn tools() -> Value {
    json!([
        { "name": "drive_space", "description": "Size and free space of every drive on this Windows PC.",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "disk_report", "description": "What takes disk space on this developer PC: package and tool caches (npm, pip, Cargo, Go, NuGet, Gradle, Playwright, Hugging Face, AI editors...), Windows leftovers, old build and dependency folders in projects, git worktrees left by AI agents, Claude Code chat history per project (and whether its folder still exists), and Docker/WSL virtual disks. Read-only.",
          "inputSchema": { "type": "object", "properties": {} } },
        { "name": "free_disk_space", "description": "Empty only the caches that rebuild themselves on the next install or build (never projects, worktrees, the Recycle Bin or downloads that are slow to get back). Defaults to a dry run that only reports what would be freed; pass dry_run=false to clean.",
          "inputSchema": { "type": "object", "properties": { "dry_run": { "type": "boolean", "default": true } } } },
        { "name": "port_owner", "description": "Which processes hold a local TCP/UDP port (e.g. why port 3000 is already in use), with PID and command line. keeprun_app names the Keeprun app a listener belongs to: restart it with `kr restart <app>` instead of ending it.",
          "inputSchema": { "type": "object", "properties": { "port": { "type": "integer", "minimum": 1, "maximum": 65535 } }, "required": ["port"] } },
        { "name": "free_port", "description": "A free TCP port for a server you start yourself (tests, a scratch or preview server, a second worktree). Call it before starting such a server instead of trying 3000, 3001... and pass the port to it (PORT=<port>, --port <port>). The port is held for hold_secs (5 minutes) so no other agent gets it meanwhile; start the server within that time. When Keeprun runs on this PC, the port comes from Keeprun, which also keeps its apps' ports out. Returns {port, held_until (Unix seconds), hold_secs, source}.",
          "inputSchema": { "type": "object", "properties": { "prefer": { "type": "integer", "minimum": 1, "maximum": 65535, "description": "Use this port when it is free, e.g. the port the project usually takes." }, "for": { "type": "string", "description": "Who the port is for. Defaults to the current folder's name." } } } },
        { "name": "lan_check", "description": "Why another device (a phone, a second PC) can't open a dev server running on this Windows PC, and what to fix: the address to use (Wi-Fi/Ethernet, Tailscale), whether the server listens on localhost only and the flag that fixes it, Windows Firewall rules and the network's Public/Private type, Next.js allowedDevOrigins, package.json scripts pinned to localhost, and .env keys pointing at localhost (names only, never values). Read-only: firewall changes are made by the user in the RigSweep app.",
          "inputSchema": { "type": "object", "properties": { "port": { "type": "integer", "minimum": 1, "maximum": 65535 } }, "required": ["port"] } },
        { "name": "report_cleanup", "description": "After you deleted folders that RigSweep asked you to check (git worktrees, program leftovers), tell it which paths so it can count the space as freed with your help. Pass the exact paths only, never sizes: RigSweep checks each path is really gone and credits the size it measured itself. Paths it never handed to an AI, or that still exist, count for nothing. Deletes nothing.",
          "inputSchema": { "type": "object", "properties": { "paths": { "type": "array", "items": { "type": "string" }, "minItems": 1, "maxItems": 200 } }, "required": ["paths"] } },
    ])
}

fn tool_names() -> Vec<String> {
    tools().as_array().into_iter().flatten().filter_map(|t| t["name"].as_str().map(str::to_string)).collect()
}

/// The MCP server's instructions.
pub fn mcp_instructions() -> String {
    let mut s = String::from("RigSweep frees disk space on Windows developer PCs.");
    for r in RULES.iter().filter(|r| !r.mcp.is_empty()) {
        s.push(' ');
        s.push_str(r.mcp);
    }
    s
}

/// Marks the rigsweep skill in every copy.
pub const SKILL_MARK: &str = "<!-- rigsweep skill, generated from";

/// The rigsweep skill, `skills/rigsweep/SKILL.md`, with LF line endings.
pub fn skill() -> String {
    let rules: String = RULES.iter().map(|r| format!("- {}\n", r.shell)).collect();
    let tools = tool_names().iter().map(|n| format!("`{n}`")).collect::<Vec<_>>().join(", ");
    format!(
        "---\n\
         name: rigsweep\n\
         description: RigSweep frees disk, RAM and CPU on this Windows developer PC. Use it when disk \
         space is low or a write fails with ENOSPC, before deleting caches, node_modules or build \
         folders to make room, when a port is already in use (EADDRINUSE), when a phone can't open a \
         local dev server, or when leftover node, python or agent processes slow the PC down.\n\
         ---\n\
         \n\
         {SKILL_MARK} RigSweep's src-tauri/src/agent_rules.rs. -->\n\
         \n\
         # RigSweep\n\
         \n\
         RigSweep is a Windows app that frees RAM, CPU and disk on developer PCs. Its commands below\n\
         need no administrator rights and never open a window. Add `--json` for machine-readable\n\
         output. Exit codes: 0 ok, 1 failed, 2 bad usage.\n\
         \n\
         `rigsweep` is `C:\\Program Files\\RigSweep\\rigsweep.exe` when it is not on PATH. When neither\n\
         exists, RigSweep is not installed: tell the user (https://rigsweep.com) and stop.\n\
         \n\
         ## Rules\n\
         \n\
         {rules}\
         \n\
         ## MCP server\n\
         \n\
         `rigsweep --mcp` has the same as tools: {tools}. In Claude Code:\n\
         `claude mcp add rigsweep -- \"C:\\Program Files\\RigSweep\\rigsweep.exe\" --mcp`\n"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn repo_file(rel: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join(rel)
    }

    /// The skill in the repository is the one generated here.
    #[test]
    fn repository_skill_is_generated() {
        let path = repo_file("skills/rigsweep/SKILL.md");
        let want = skill();
        if std::env::var_os("UPDATE").is_some() {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            // the working tree is CRLF
            std::fs::write(&path, want.replace('\n', "\r\n")).unwrap();
        }
        let have = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
        assert!(have == want, "skills/rigsweep/SKILL.md differs from agent_rules.rs. Run in src-tauri: UPDATE=1 cargo test agent_rules");
    }

    #[test]
    fn every_text_says_the_rules() {
        let mcp = mcp_instructions();
        let skill = skill();
        for r in RULES {
            assert!(skill.contains(r.shell));
            assert!(mcp.contains(r.mcp));
        }
        for n in tool_names() {
            assert!(skill.contains(&format!("`{n}`")), "the skill does not name the tool {n}");
        }
    }

    /// Words like `free_port` in the MCP instructions are tools the server has.
    #[test]
    fn instructions_name_real_tools() {
        let names = tool_names();
        for w in mcp_instructions().split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) {
            if w.contains('_') && w != "dry_run" {
                assert!(names.iter().any(|n| n == w), "instructions name {w}, which is not a tool");
            }
        }
    }

    /// The MCP bundle lists the same tools as the server.
    #[test]
    fn manifest_lists_the_tools() {
        let text = std::fs::read_to_string(repo_file("mcp/manifest.json")).unwrap();
        let m: Value = serde_json::from_str(&text).unwrap();
        let listed: Vec<String> =
            m["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap().to_string()).collect();
        assert_eq!(listed, tool_names(), "mcp/manifest.json tools differ from agent_rules::tools()");
    }

    /// Every `--flag` in a text is one rigsweep.exe takes.
    fn flags_exist(text: &str, what: &str) {
        // read by main.rs or as options of the commands in cli::FLAGS
        const MORE: &[&str] = &["--json", "--safe", "--dry-run", "--prefer", "--restore-all", "--mcp"];
        for w in text.split(|c: char| !(c.is_ascii_alphanumeric() || c == '-')) {
            if w.starts_with("--") && w[2..].starts_with(|c: char| c.is_ascii_alphabetic()) {
                assert!(crate::cli::FLAGS.contains(&w) || MORE.contains(&w), "{what} names {w}, which rigsweep.exe does not take");
            }
        }
    }

    #[test]
    fn skill_names_real_flags() {
        flags_exist(&skill(), "the rigsweep skill");
    }

    /// The free-port skill is shared with Keeprun, whose copy is the one its installer adds.
    /// RigSweep cannot see that copy here; it checks that what the skill says about RigSweep
    /// still holds.
    #[test]
    fn free_port_skill_matches_rigsweep() {
        let text = std::fs::read_to_string(repo_file("skills/free-port/SKILL.md")).unwrap();
        assert!(text.contains("<!-- free-port skill, shared by Keeprun and RigSweep."));
        let names = tool_names();
        for tool in ["free_port", "port_owner"] {
            assert!(text.contains(&format!("`{tool}`")) && names.iter().any(|n| n == tool));
        }
        for flag in ["rigsweep --free-port", "rigsweep --port <port>"] {
            assert!(text.contains(flag), "the free-port skill no longer says {flag}");
        }
        assert!(text.contains("{port, held_until, hold_secs, source}"));
        assert!(text.contains(&format!("{} minutes", crate::freeport::HOLD_SECS / 60)));
        let rigsweep_lines: String = text.lines().filter(|l| l.contains("rigsweep ")).collect::<Vec<_>>().join("\n");
        flags_exist(&rigsweep_lines, "the free-port skill");
    }
}
