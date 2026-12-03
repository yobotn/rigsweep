# 0006: Claude Code chats can go to the Recycle Bin, per project

- **Status:** accepted
- **Date:** 2026-12-03
- **Deciders:** @yobotn

## Context

Dev Disk showed chat history (Cursor's chat database, Claude Code chats, Codex sessions) as one row with its
size and never removed it: only the app that owns it should. Claude Code keeps every chat of a project in
`~/.claude/projects/<folder name>/`, plus file copies for rewinding edits in `~/.claude/file-history/`, and
on a busy machine that is gigabytes. It removes chats older than 30 days by itself (`cleanupPeriodDays`), but
a project that was deleted, renamed or worked on in a temp folder leaves its chats there until then, and
`/resume` can't reach them from anywhere. Claude Code has no command to remove them.

## Decision

Claude Code chats are listed **per project**, with the folder they were started in (read from the `cwd`
the transcripts record; only one that encodes to the chat folder's name counts) and whether that folder still
exists. A project's chats can go to the **Recycle Bin**, never a permanent delete:

- never pre-selected, not in Select all, the unattended cleanup or the CLI / MCP cleanup;
- skipped while Claude Code uses them (a live session in `~/.claude/sessions`, a `claude` process started in
  the project, or a write in the last 30 minutes), checked again right before they go;
- the confirmation says when Claude Code memory goes with them.

A renamed project looks just like a deleted one, so a project whose folder is gone or unknown can instead be
**moved** to the folder it is in now: its chats and memory go to that folder's chat folder, nothing is
overwritten, and two memory folders with notes are refused rather than merged.

Codex sessions and Cursor's chat database stay shown-only: both apps keep their own index of them
(Codex in SQLite), which removing the files would leave out of step.

## Consequences

- Space comes back when the Recycle Bin is emptied, so it isn't counted on the drive meters before then.
- A wrong "folder gone" (a drive that isn't connected) is shown as "drive not connected" instead.
- The move changes only files under `~/.claude/projects`. History logs the folder it went to and every entry
  moved into it, which is the way back (move them to the old chat folder by hand).
- One click for a whole group only where the project folder is gone; chats of projects still on disk go one by one.
