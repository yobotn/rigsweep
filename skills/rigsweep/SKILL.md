---
name: rigsweep
description: RigSweep frees disk, RAM and CPU on this Windows developer PC. Use it when disk space is low or a write fails with ENOSPC, before deleting caches, node_modules or build folders to make room, when a port is already in use (EADDRINUSE), when a phone can't open a local dev server, or when leftover node, python or agent processes slow the PC down.
---

<!-- rigsweep skill, generated from RigSweep's src-tauri/src/agent_rules.rs. -->

# RigSweep

RigSweep is a Windows app that frees RAM, CPU and disk on developer PCs. Its commands below
need no administrator rights and never open a window. Add `--json` for machine-readable
output. Exit codes: 0 ok, 1 failed, 2 bad usage.

`rigsweep` is `C:\Program Files\RigSweep\rigsweep.exe` when it is not on PATH. When neither
exists, RigSweep is not installed: tell the user (https://rigsweep.com) and stop.

## Rules

- Low disk space, a write that fails with ENOSPC, or before a large install or build:
  `rigsweep --disk-report --json` lists free space per drive and what takes space
  (package caches, old build and dependency folders, git worktrees, Docker / WSL disks).
  Read-only.
- To free space: `rigsweep --disk-clean --safe --dry-run --json` first, tell the user
  what it would free, then run it without `--dry-run`. It empties only caches that
  rebuild themselves on the next install or build.
- Projects, git worktrees, the Recycle Bin and Docker / WSL disks are never cleaned from
  the command line. Send the user to Dev Disk in the RigSweep app, where each step is
  confirmed, and delete such a folder yourself only when the user asks. With the MCP
  server, pass the folders you deleted that RigSweep asked you to check to
  `report_cleanup`.
- A server of your own (tests, a preview, a second worktree): take its port from
  `rigsweep --free-port` (prints only the number, held for you for 5 minutes), never
  try 3000, 3001... The free-port skill has the details.
- A port is already in use (EADDRINUSE): `rigsweep --port 3000 --json` says which
  process holds it. Do not end a process you did not start. When it belongs to a
  Keeprun app, restart that app with `kr restart <app>` instead.
- A phone or another PC can't open the dev server: `rigsweep --lan 3000 --json` gives
  the steps (the address to use, a server on localhost only, Windows Firewall, Next.js
  `allowedDevOrigins`). It never changes the firewall: the user does that in the app.
- Leftover dev servers, agent CLIs and headless browsers, and Windows tweaks, are handled
  in the RigSweep app, where the user confirms each step: tell the user to open it (Dev
  Cleanup). `rigsweep --restore-all` undoes every Windows tweak (it asks for
  administrator rights): only when the user asks.

## MCP server

`rigsweep --mcp` has the same as tools: `drive_space`, `disk_report`, `free_disk_space`, `port_owner`, `free_port`, `lan_check`, `report_cleanup`. In Claude Code:
`claude mcp add rigsweep -- "C:\Program Files\RigSweep\rigsweep.exe" --mcp`
