# EBUSY and EPERM on Windows: find what has the file open

> Why npm, Node, cargo and rd fail with EBUSY, EPERM, "Access is denied (os error 5)" or "being used by another process" on Windows, how to find the process that holds the file or folder, and what to stop.

11 December 2026

**On Windows, a file that a process has open can't be deleted or renamed, and a folder can't be deleted while a process has its working folder inside it.** Node reports this as `EBUSY` or `EPERM`, cargo as `Access is denied. (os error 5)`, and Windows' own tools as "being used by another process". On a dev machine the holder is usually a dev server, a watcher, a terminal sitting in that folder, or the program you are rebuilding. Find it, stop it, and run the command again.

## 1. What the error looks like

The same lock gives different messages depending on the tool. These are from a Windows 11 PC with Node 24 and npm 11, with one file held open by another process, and one folder holding another process's working folder:

| Tool | Message |
| --- | --- |
| Node `fs.unlinkSync`, `fs.rmdirSync`, `fs.rm` | `EBUSY: resource busy or locked, unlink '...'` (errno -4082) |
| Node `fs.rmSync` (used by many clean scripts) | `EPERM, Permission denied: \\?\C:\Users\you\app\node_modules` |
| npm, removing or replacing a package | `npm error code EBUSY`, `npm error syscall rename`, `npm error errno -4082` |
| Node `fs.renameSync` | `EPERM: operation not permitted, rename '...' -> '...'` (errno -4048) |
| cargo, rebuilding a program that is running | `error: failed to remove file` for `target\debug\app.exe`, caused by `Access is denied. (os error 5)` |
| `rd /s /q`, `Remove-Item -Recurse` | `The process cannot access the file because it is being used by another process.` |

So an `EPERM` is not always about permissions. Look for a process holding the file first.

## 2. The usual holders on a dev machine

- **A dev server, test runner or watcher** still running from this project, often from a terminal you already closed. See [Claude Code and MCP servers left running on Windows](https://rigsweep.com/guides/claude-code-leftover-processes-windows/).
- **A terminal or shell whose current folder is inside it.** A process's working folder can't be deleted. `cd ..` out of it, or close that tab.
- **The program you are rebuilding.** Windows doesn't let cargo, `go build` or `dotnet build` replace an `.exe` that is running.
- **Your editor**, or a language server or extension it started, with files from that folder open.
- **Windows Defender, Windows Search or OneDrive** reading files that were just written. That lock lasts a moment: running the command again usually works.

## 3. Find the process that holds it

### Resource Monitor (built in)

Each row shows the program and its PID.

### PowerShell, no download

Windows has an API for exactly this question: the Restart Manager, the same one Explorer's "file in use" dialog and installers use. This script asks it which processes have a file, or the files in a folder, open. It only reads; it ends nothing. Save it as `who-has-it.ps1`:

```
param([Parameter(Mandatory)][string[]]$Path)
Add-Type -Namespace RM -Name Api -MemberDefinition @'
[StructLayout(LayoutKind.Sequential)] public struct UNIQUE_PROCESS { public int Pid; public System.Runtime.InteropServices.ComTypes.FILETIME Start; }
[StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] public struct PROCESS_INFO {
  public UNIQUE_PROCESS Process;
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string AppName;
  [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string ServiceName;
  public int AppType; public uint AppStatus; public uint TSSessionId; [MarshalAs(UnmanagedType.Bool)] public bool Restartable; }
[DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)] public static extern int RmStartSession(out uint h, int f, System.Text.StringBuilder key);
[DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)] public static extern int RmRegisterResources(uint h, uint nFiles, string[] files, uint nApps, UNIQUE_PROCESS[] apps, uint nSvc, string[] svcs);
[DllImport("rstrtmgr.dll")] public static extern int RmGetList(uint h, out uint needed, ref uint n, [In, Out] PROCESS_INFO[] info, ref uint reasons);
[DllImport("rstrtmgr.dll")] public static extern int RmEndSession(uint h);
'@
$files = foreach ($p in $Path) { $i = Get-Item -LiteralPath $p; if ($i.PSIsContainer) { (Get-ChildItem -LiteralPath $i.FullName -Recurse -File -Force | Select-Object -First 2000).FullName } else { $i.FullName } }
$h = 0; [void][RM.Api]::RmStartSession([ref]$h, 0, (New-Object Text.StringBuilder 64))
try {
  [void][RM.Api]::RmRegisterResources($h, $files.Count, [string[]]$files, 0, $null, 0, $null)
  $need = 0; $n = 0; $r = 0
  [void][RM.Api]::RmGetList($h, [ref]$need, [ref]$n, $null, [ref]$r)
  $info = New-Object RM.Api+PROCESS_INFO[] $need; $n = $need
  [void][RM.Api]::RmGetList($h, [ref]$need, [ref]$n, $info, [ref]$r)
  $info | Select-Object -First $n | ForEach-Object { [pscustomobject]@{ PID = $_.Process.Pid; Name = $_.AppName; Service = $_.ServiceName } }
} finally { [void][RM.Api]::RmEndSession($h) }
```

Then:

```
powershell -ExecutionPolicy Bypass -File .\who-has-it.ps1 C:\Users\you\app\node_modules
```

For a folder it checks the first 2000 files. No output means no program has those files open. It doesn't see a process whose working folder is inside the folder, because the Restart Manager only tracks files. For that case, look for dev servers and shells started in the project:

```
Get-CimInstance Win32_Process | Where-Object CommandLine -like '*\app\*' | Select-Object ProcessId, Name, CommandLine
```

Replace `\app\` with your project folder's name. A shell started in the folder often doesn't name it on its command line, so check your open terminals too.

### Sysinternals Handle

Microsoft's [Handle](https://learn.microsoft.com/sysinternals/downloads/handle) tool lists every open handle whose name contains a string, folders included, not only the files the Restart Manager tracks. Run it from an administrator terminal:

```
handle64 -accepteula C:\Users\you\app\node_modules
```

Process Explorer has the same search under **Find** → **Find Handle or DLL**.

## 4. Release it

- **Stop the dev server or watcher** with Ctrl+C in its terminal. If the terminal is gone, check the process first, then end it with its children: `taskkill /PID 12345 /T /F`.
- **Leave the folder** in every terminal: `cd ..`.
- **Stop the program before rebuilding it.** For cargo, that includes a `cargo run` or `cargo watch` in another terminal.
- **Close the folder in your editor**, or reload the window, if the editor is the holder.
- **For short locks from scanners, retry.** In a Node script, `await fs.promises.rm(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 })` retries while the file is busy. On Node 24 the synchronous `fs.rmSync` with the same options failed at once with `EPERM` in our test, while `fs.promises.rm` waited and finished 2 seconds later, when the lock was released.
- **As a last resort, sign out or restart.** That closes every handle.

Avoid "unlocker" tools that close another program's handles behind its back. The program keeps running as if the file were still open, and what it writes next can end up corrupt.

## 5. When no process holds it

- **Controlled folder access** (Windows Security → Virus & threat protection → Ransomware protection) blocks unknown programs from changing files in Documents, Desktop and other protected folders. The error is `EPERM`. Allow the tool there, or keep projects outside protected folders.
- **A folder created by an administrator**, for example by an install run from an elevated terminal, can be read but not changed from a normal one. Check its owner in Properties → Security → Advanced.

## How RigSweep helps

[RigSweep](https://rigsweep.com/) has the same check built in. On This PC → Network, **Who is using it?** takes a file or folder and lists the processes that have it open, through the Restart Manager. For a folder it also lists processes whose working folder is inside it, which the Restart Manager alone misses. It only reads: nothing is ended from there. The Dev Cleanup tab lists dev servers, watchers and agent CLIs left running, with their project folders, and ends them only after you confirm. Dev Disk skips a build folder while a running process works in it.

![RigSweep Network tab: Who is using it? takes a port or a file or folder path and lists the processes that hold it](https://rigsweep.com/screenshots/network.png)

See also: [Delete node_modules, build output and package caches on Windows](https://rigsweep.com/guides/delete-node-modules-and-dev-caches-windows/) and [Port 3000 is already in use on Windows](https://rigsweep.com/guides/port-already-in-use-windows/). [Download RigSweep](https://github.com/yobotn/rigsweep/releases/latest) (free, MIT).

## FAQ

### What does EBUSY: resource busy or locked mean on Windows?

A process has the file open, or has its working folder inside the folder you are deleting, so Windows refuses to delete or rename it. Find that process with Resource Monitor (CPU tab, Associated Handles), stop it, and run the command again.

### Why does Node say EPERM when the file is just in use?

On Windows a sharing violation can surface as EPERM instead of EBUSY. In Node 24, fs.rmSync reports a locked node_modules as "EPERM, Permission denied", while fs.unlinkSync and fs.rm report EBUSY for the same lock. Look for a process holding the file before you change any permissions.

### Why does cargo build fail with Access is denied (os error 5)?

The program you are rebuilding is still running, so cargo can't replace its .exe in target\debug or target\release. Stop the program (or the test or dev server running it) and build again.

### I closed everything and still can't delete node_modules. What now?

Check for a terminal or shell whose current folder is inside it, and for dev servers or watchers left running from closed terminals. If nothing holds it, the cause may be Controlled folder access in Windows Security, or a folder owned by an administrator. Signing out or restarting releases every handle.
