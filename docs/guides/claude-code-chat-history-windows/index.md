# Claude Code chat history on Windows: where it's stored and how to clean it

> Where Claude Code keeps chat transcripts, memory and file history on Windows, how big they get, how the 30-day cleanup works, and how to delete one project's chats with claude purge or move them after renaming a project.

5 December 2026

**Claude Code saves every session as a `.jsonl` transcript in `%USERPROFILE%\.claude\projects`, one folder per project, and keeps copies of the files it edits in `%USERPROFILE%\.claude\file-history`.** It deletes sessions older than 30 days on its own. To free space sooner, run `claude purge "<project folder>" --dry-run` to see what goes, then run it again without `--dry-run`. Deleted chats can't be resumed or rewound.

## What Claude Code keeps, and where

| Path under `%USERPROFILE%\.claude` | What it is | Removed after 30 days? |
| --- | --- | --- |
| `projects\<folder>\<session id>.jsonl` | The transcript of one session. `/resume`, `claude --resume` and `claude --continue` read it | Yes |
| `projects\<folder>\<session id>\` | Subagent transcripts and long tool output of that session | Yes |
| `projects\<folder>\memory\` | Auto memory: `MEMORY.md` and notes Claude Code loads in every session of that project | No |
| `file-history\<session id>\` | Copies of files from before Claude changed them, used to rewind | Yes |
| `history.jsonl` | The prompts you typed, for the up-arrow history | No, kept until you delete it |

The project folder name is the folder you started Claude Code in, with every character that isn't a letter or digit turned into `-`. `C:\code\my-app` becomes `C--code-my-app`. Names longer than 200 characters are cut and get a hash at the end. If you set `CLAUDE_CONFIG_DIR`, all of this lives there instead.

## How big it gets

On one Windows PC used every day with Claude Code for a month, we measured:

- **3.8 GB** of chats in 59 project folders, from 576 sessions, plus 0.3 GB of file history.
- Only 26 transcripts (60 MB) were older than 30 days, so the automatic cleanup works. Almost all of the space was the last month.
- The biggest project held 1.5 GB. The biggest single transcript was 110 MB: long agent sessions record every tool result.
- 23 of the 59 folders belonged to projects whose folder no longer existed (0.3 GB): deleted experiments, temp folders, renamed projects.

To see your own total in PowerShell:

```
"{0:N2} GB" -f ((Get-ChildItem "$env:USERPROFILE\.claude\projects", "$env:USERPROFILE\.claude\file-history" -Recurse -File -Force | Measure-Object Length -Sum).Sum / 1GB)
```

## Keep fewer days: cleanupPeriodDays

Claude Code deletes transcripts, file history and other session data older than `cleanupPeriodDays`. The default is 30. It runs in the background after a session starts. To keep a week, add it to `%USERPROFILE%\.claude\settings.json`:

```
{
  "cleanupPeriodDays": 7
}
```

The smallest value is 1; `0` is rejected. To keep chats for years, use a large number such as `3650`, and expect the folder to grow until you clean it. The setting applies to every project, and the `memory` folders are never part of the sweep.

## Delete one project's chats: claude purge

`claude purge` deletes what Claude Code stores for one project. It also works when the project folder is already gone. Look first:

```
claude purge "C:\code\old-app" --dry-run
claude purge "C:\code\old-app"
```

The dry run lists the project's transcripts and `memory` folder (including those of subfolders you started Claude Code in), the file history of each session, the project's entry in `%USERPROFILE%\.claude.json` (trust, MCP servers), and the matching prompts in `history.jsonl`. `-i` asks before each item, and `--all` purges every project. Claude Code versions before 2.1.288 call it `claude project purge`.

### Find projects whose folder is gone

The chat folder name can't be turned back into a path (a `-` may have been a `\`, a dot or a space), so read the real folder from the transcripts. This lists projects whose folder no longer exists, biggest first. It only trusts a recorded folder whose name matches the chat folder's, because a transcript also records folders the agent moved into:

```
Get-ChildItem "$env:USERPROFILE\.claude\projects" -Directory | ForEach-Object {
  $name = $_.Name
  $cwd = Get-ChildItem $_.FullName -Filter *.jsonl | ForEach-Object {
    Get-Content $_.FullName -TotalCount 20 | ForEach-Object { try { ($_ | ConvertFrom-Json).cwd } catch {} }
  } | Where-Object { $_ -and ($_ -replace '[^a-zA-Z0-9]', '-') -eq $name } | Select-Object -First 1
  $mb = [math]::Round((Get-ChildItem $_.FullName -Recurse -File | Measure-Object Length -Sum).Sum / 1MB)
  if ($cwd -and -not (Test-Path -LiteralPath $cwd)) { [pscustomobject]@{ MB = $mb; Folder = $cwd } }
} | Sort-Object MB -Descending
```

A folder on a drive that isn't connected right now also shows as gone. Pass each folder you want to clean to `claude purge --dry-run` first.

## Renamed or moved a project?

Chats are filed by folder path. After you rename or move a project, Claude Code starts a new, empty chat folder for the new path: `/resume` there doesn't list the old sessions, and auto memory starts from nothing. The old chats now look exactly like a deleted project's, so don't purge them if you still want them.

- `claude --resume <session id>` run in the new folder still opens an old session when exactly one other project holds that session id.
- Inside a session, `/cd` to the new folder moves that session to the new folder's chat storage.
- Claude Code has no documented command to move a whole project's chats and memory to a new path.

## Before you delete

- **Resume, continue and rewind are gone** for every deleted session. Rewind also fails once a session's file history is deleted, even if its transcript is still there.
- **Read the memory folder first.** `memory\MEMORY.md` holds what Claude Code learned about that project. Purge deletes it with the chats.
- **Close Claude Code in that project.** A running session keeps writing its transcript.
- **Transcripts are plain text.** They hold file contents, command output and anything you pasted, including keys. That is another reason not to keep them longer than you need.
- **Leave the rest of `.claude` alone.** `settings.json`, `.credentials.json`, `agent-memory` and `plugins` aren't chat history.

## How RigSweep's Dev Disk does it

[RigSweep](https://rigsweep.com/) is a free, open-source Windows app. Its Dev Disk tab has a "Claude Code chats & file history" section with one row per project.

![RigSweep Dev Disk: Claude Code chats per project, grouped by whether the project folder is gone, unknown or still on this PC, with sizes, chat and memory counts, and Clean and Move buttons](https://rigsweep.com/screenshots/disk-chats.png)

- Each row shows the size (chats plus their file history), the number of sessions and memory notes, when it was last used, and whether the project folder is still there, gone, or on a drive that isn't connected.
- The project folder is read from the transcripts with the same name check as the script above, so folders the agent moved into don't count.
- A project where Claude Code is running, or wrote in the last 30 minutes, is locked.
- Nothing is pre-selected. Only the "folder gone" group has a Clean button for the whole group. Chats go to the Recycle Bin together with their file history, and are never part of automatic cleanup or the command line.
- For a renamed project, Move… merges its chats and memory into the chat folder of the new path. It never overwrites a file and logs what it moved in History.

The same tab cleans `node_modules`, build output and package caches; see [Delete node_modules and dev caches on Windows](https://rigsweep.com/guides/delete-node-modules-and-dev-caches-windows/). Claude Code processes that keep running after you close the terminal are a separate problem: [Claude Code and MCP servers left running on Windows](https://rigsweep.com/guides/claude-code-leftover-processes-windows/). [Download RigSweep](https://github.com/yobotn/rigsweep/releases/latest) (Windows 10 and 11, MIT).

## FAQ

### Where does Claude Code store chat history on Windows?

In `%USERPROFILE%\.claude\projects`, one folder per project folder you started Claude Code in, with one `.jsonl` transcript per session. Copies of files Claude edited, used to rewind, are in `%USERPROFILE%\.claude\file-history`. `CLAUDE_CONFIG_DIR` moves the whole `.claude` folder.

### Does Claude Code delete old chats by itself?

Yes. It deletes transcripts, file history and other session data older than `cleanupPeriodDays`, 30 days by default, in a background sweep after a session starts. The memory folder of each project is not part of that sweep.

### Is it safe to delete the .claude\projects folder?

Claude Code keeps working, but you lose resume, continue and rewind for every past session and the auto memory of every project. To clean one project, run `claude purge` with that project's folder and `--dry-run` first. Never delete `settings.json`, `.credentials.json` or the `.claude.json` file in your user folder.

### How do I keep Claude Code chats longer than 30 days?

Set `cleanupPeriodDays` in `%USERPROFILE%\.claude\settings.json` to a larger number, for example `3650`. `0` is not accepted. The folder then grows until you clean it yourself.
