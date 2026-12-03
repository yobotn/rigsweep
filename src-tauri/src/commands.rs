use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use tauri::{AppHandle, State};

use crate::actions::defender;
use crate::analyzer::{Analyzer, Metrics, Snapshot};
use crate::browserclean::{self, BrowserReport, CleanResult, CleanTarget};
use crate::devclean::{self, DevReport, KillResult, KillTarget};
use crate::devdisk::{self, DiskCleanResult, DiskReport, DiskTarget, JobView};
use crate::catalog::{custom_service_tweak, Category, Tweak};
use crate::db::{Db, HistoryRow, SnapshotRow};
use crate::engine::{self, OpResult, ReapplySummary, Settings, TweakStatus};
use crate::{elevation, persistence, util};

pub struct AppState {
    pub db: Mutex<Db>,
    pub analyzer: Mutex<Analyzer>,
    pub paused: AtomicBool,
}

type R<T> = Result<T, String>;

fn err<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn lock<'a>(s: &'a State<'_, AppState>) -> R<std::sync::MutexGuard<'a, Db>> {
    s.db.lock().map_err(|_| "database lock poisoned".to_string())
}

#[derive(Serialize)]
pub struct TweakView {
    #[serde(flatten)]
    pub tweak: Tweak,
    pub status: TweakStatus,
    pub in_profile: bool,
    pub drift_count: i64,
}

#[derive(Serialize)]
pub struct StateView {
    pub elevated: bool,
    pub categories: Vec<Category>,
    pub tweaks: Vec<TweakView>,
    pub settings: Settings,
    pub startup_registered: bool,
    pub backup_count: i64,
    pub data_dir: String,
    pub paused: bool,
}

#[tauri::command]
pub async fn get_state(state: State<'_, AppState>) -> R<StateView> {
    let db = lock(&state)?;
    let catalog = engine::load_catalog(&db);
    let ctx = engine::make_ctx(&db);
    let enabled = db.enabled_ids().map_err(err)?;
    let drift = db.drift_counts().map_err(err)?;
    let tweaks = catalog
        .tweaks
        .iter()
        .map(|t| TweakView {
            status: engine::tweak_status(t, &ctx),
            in_profile: enabled.contains(&t.id),
            drift_count: *drift.get(&t.id).unwrap_or(&0),
            tweak: t.clone(),
        })
        .collect();
    Ok(StateView {
        elevated: elevation::is_elevated(),
        categories: catalog.categories.clone(),
        tweaks,
        settings: Settings::load(&db),
        startup_registered: persistence::is_registered(),
        backup_count: db.backup_count().map_err(err)?,
        data_dir: crate::db::data_dir().display().to_string(),
        paused: state.paused.load(Ordering::Relaxed),
    })
}

#[derive(Serialize)]
pub struct ApplyResponse {
    pub restore_point: Option<String>,
    pub results: Vec<OpResult>,
}

#[tauri::command]
pub async fn apply_tweaks(state: State<'_, AppState>, ids: Vec<String>) -> R<ApplyResponse> {
    // Boost Report: measure the untouched machine once, before the very first change
    let need_baseline = !ids.is_empty() && !lock(&state)?.has_snapshot("baseline");
    if need_baseline {
        let m = measure(&state)?;
        lock(&state)?.add_snapshot("baseline", &serde_json::to_value(m).map_err(err)?).map_err(err)?;
    }
    let db = lock(&state)?;
    let restore_point = if ids.is_empty() { None } else { engine::ensure_restore_point(&db) };
    let catalog = engine::load_catalog(&db);
    let mut ctx = engine::make_ctx(&db);
    let results = ids
        .iter()
        .filter_map(|id| catalog.get(id))
        .map(|t| engine::apply_tweak(&db, t, &mut ctx, "gui"))
        .collect();
    Ok(ApplyResponse { restore_point, results })
}

#[tauri::command]
pub async fn restore_tweaks(state: State<'_, AppState>, ids: Vec<String>) -> R<Vec<OpResult>> {
    let db = lock(&state)?;
    let catalog = engine::load_catalog(&db);
    let ctx = engine::make_ctx(&db);
    Ok(ids
        .iter()
        .filter_map(|id| catalog.get(id))
        .map(|t| engine::restore_tweak(&db, t, &ctx, "gui"))
        .collect())
}

#[tauri::command]
pub async fn restore_all(state: State<'_, AppState>) -> R<Vec<OpResult>> {
    let db = lock(&state)?;
    Ok(engine::restore_all(&db, "gui"))
}

#[tauri::command]
pub async fn reapply_now(state: State<'_, AppState>) -> R<ReapplySummary> {
    let db = lock(&state)?;
    Ok(engine::reapply_profile(&db, "gui"))
}

#[tauri::command]
pub async fn get_processes(state: State<'_, AppState>) -> R<Snapshot> {
    let catalog = {
        let db = lock(&state)?;
        engine::load_catalog(&db)
    };
    let mut a = state.analyzer.lock().map_err(|_| "analyzer lock poisoned")?;
    Ok(a.snapshot(&catalog))
}

#[tauri::command]
pub async fn kill_process(state: State<'_, AppState>, pid: u32, start_time: u64) -> R<String> {
    let r = state.analyzer.lock().map_err(|_| "analyzer lock poisoned")?.kill(pid, start_time);
    let db = lock(&state)?;
    match &r {
        Ok(name) => db.log("gui", None, "kill", true, &format!("ended {name} (pid {pid})")),
        Err(e) => db.log("gui", None, "kill", false, &format!("pid {pid}: {e}")),
    }
    r
}

/// "Why is this busy?": one process in depth, plus the maker and description from its file.
#[tauri::command]
pub async fn process_why(state: State<'_, AppState>, pid: u32) -> R<crate::analyzer::ProcDetail> {
    let mut d = state.analyzer.lock().map_err(|_| "analyzer lock poisoned")?.detail(pid).ok_or("process no longer exists")?;
    if !d.exe.is_empty() {
        let q = util::ps_quote(&d.exe);
        let script = format!("$v = (Get-Item -LiteralPath {q}).VersionInfo; 'RS1' + $v.CompanyName; 'RS2' + $v.FileDescription");
        if let Ok(out) = tauri::async_runtime::spawn_blocking(move || util::powershell(&script)).await.map_err(err)? {
            for l in out.lines() {
                if let Some(v) = l.strip_prefix("RS1") { d.company = v.trim().to_string(); }
                if let Some(v) = l.strip_prefix("RS2") { d.description = v.trim().to_string(); }
            }
        }
    }
    Ok(d)
}

/// Create (or reuse) a custom tweak for a service seen in the analyzer. Returns its id.
#[tauri::command]
pub async fn add_custom_service(state: State<'_, AppState>, name: String, display: String) -> R<String> {
    let db = lock(&state)?;
    let catalog = engine::load_catalog(&db);
    if let Some(t) = catalog.tweaks.iter().find(|t| {
        t.actions.iter().any(|a| matches!(a, crate::catalog::Action::Service { name: n, .. } if n.eq_ignore_ascii_case(&name)))
    }) {
        return Ok(t.id.clone());
    }
    let t = custom_service_tweak(&name, &display)?;
    db.add_custom(&t).map_err(err)?;
    db.log("gui", Some(&t.id), "add_custom", true, &t.name);
    Ok(t.id)
}

/// Everything that starts with Windows, including services and scheduled tasks Task Manager hides.
#[tauri::command]
pub async fn get_startup(state: State<'_, AppState>) -> R<Vec<crate::startup::StartupItem>> {
    let catalog = {
        let db = lock(&state)?;
        engine::load_catalog(&db)
    };
    // the scan runs PowerShell for scheduled tasks; keep the database unlocked meanwhile
    tauri::async_runtime::spawn_blocking(move || crate::startup::scan(&catalog)).await.map_err(err)
}

/// App icons (PNG data URLs) for executables and shortcuts, keyed by the path asked for.
#[tauri::command]
pub async fn get_icons(paths: Vec<String>) -> R<std::collections::HashMap<String, Option<String>>> {
    tauri::async_runtime::spawn_blocking(move || crate::icons::icons(&paths)).await.map_err(err)
}

/// Create (or reuse) the custom tweak that turns one startup item off. Returns its id.
#[tauri::command]
pub async fn add_startup_tweak(state: State<'_, AppState>, kind: String, key: String, display: String) -> R<String> {
    let db = lock(&state)?;
    let catalog = engine::load_catalog(&db);
    if let Some(id) = crate::startup::existing_tweak(&catalog, &kind, &key) {
        return Ok(id);
    }
    let t = crate::startup::build_tweak(&catalog, &kind, &key, &display)?;
    db.add_custom(&t).map_err(err)?;
    db.log("gui", Some(&t.id), "add_custom", true, &t.name);
    Ok(t.id)
}

#[tauri::command]
pub async fn remove_custom(state: State<'_, AppState>, id: String) -> R<()> {
    let db = lock(&state)?;
    let catalog = engine::load_catalog(&db);
    if let Some(t) = catalog.get(&id) {
        if !t.custom {
            return Err("only custom tweaks can be removed".into());
        }
        let ctx = engine::make_ctx(&db);
        let r = engine::restore_tweak(&db, t, &ctx, "gui");
        if !r.ok {
            return Err(format!("restore failed, not removing: {}", r.messages.join("; ")));
        }
    }
    db.remove_custom(&id).map_err(err)
}

#[tauri::command]
pub async fn get_history(state: State<'_, AppState>, limit: Option<i64>) -> R<Vec<HistoryRow>> {
    lock(&state)?.history(limit.unwrap_or(300)).map_err(err)
}

#[tauri::command]
pub async fn save_settings(app: AppHandle, state: State<'_, AppState>, settings: Settings) -> R<Vec<String>> {
    let db = lock(&state)?;
    let old = Settings::load(&db);
    let mut notes = vec![];
    let mut s = settings;
    // the "Keep this" list is only changed by set_dev_keep, never by the Settings form
    s.dev_keep = old.dev_keep.clone();
    // the Dev Disk auto-select rules are set from the Dev Disk tab (set_disk_auto), not this form
    (s.disk_auto_build, s.disk_auto_deps, s.disk_auto_caches, s.disk_auto_min_mb) = (old.disk_auto_build, old.disk_auto_deps, old.disk_auto_caches, old.disk_auto_min_mb);
    s.dev_folders = s.dev_folders.into_iter().map(|f| f.trim().to_string()).filter(|f| !f.is_empty()).collect();
    s.save(&db).map_err(err)?;
    let s_saved = Settings::load(&db);
    if let Ok(a) = state.analyzer.try_lock() {
        crate::badge::update(&app, a.last_dev.stale_mem, &s_saved);
    }

    // startup task
    if s.start_with_windows {
        persistence::register(s.stay_in_tray).map_err(err)?;
        notes.push("Startup task registered (runs elevated at every logon).".into());
    } else {
        persistence::unregister().map_err(err)?;
    }

    // keep Defender folder exclusions in sync with the list
    let active = db.enabled_ids().map_err(err)?.contains(&"dev.defender_folders".to_string());
    if active && old.dev_folders != s.dev_folders {
        let pre: Vec<String> = db
            .backups_for("dev.defender_folders")
            .unwrap_or_default()
            .first()
            .and_then(|b| b.original["preexisting_paths"].as_array().cloned())
            .unwrap_or_default()
            .iter()
            .filter_map(|v| v.as_str().map(String::from))
            .collect();
        let new_exp: Vec<String> = s.dev_folders.iter().map(|f| util::expand_env(f)).collect();
        let removed: Vec<String> = old
            .dev_folders
            .iter()
            .map(|f| util::expand_env(f))
            .filter(|f| !new_exp.iter().any(|n| n.eq_ignore_ascii_case(f)) && !pre.iter().any(|p| p.eq_ignore_ascii_case(f)))
            .collect();
        if let Err(e) = defender::remove(&removed, &[]) {
            notes.push(format!("Couldn't remove old Defender exclusions: {e}"));
        }
        let catalog = engine::load_catalog(&db);
        if let Some(t) = catalog.get("dev.defender_folders") {
            let mut ctx = engine::make_ctx(&db);
            let r = engine::apply_tweak(&db, t, &mut ctx, "gui");
            notes.push(format!("Defender folder exclusions updated{}", if r.ok { "" } else { " (with errors)" }));
        }
    }
    db.log("gui", None, "settings", true, &serde_json::to_string(&s).unwrap_or_default());
    Ok(notes)
}

#[tauri::command]
pub async fn set_paused(state: State<'_, AppState>, paused: bool) -> R<()> {
    state.paused.store(paused, Ordering::Relaxed);
    Ok(())
}

#[tauri::command]
pub async fn export_profile(state: State<'_, AppState>) -> R<String> {
    let db = lock(&state)?;
    let doc = json!({
        "app": "RigSweep",
        "version": 1,
        "exported_at": chrono::Local::now().to_rfc3339(),
        "enabled": db.enabled_ids().map_err(err)?,
        "custom": db.custom_tweaks().map_err(err)?,
        "settings": Settings::load(&db),
    });
    let dir = std::env::var("USERPROFILE").map(|p| std::path::PathBuf::from(p).join("Documents")).unwrap_or_else(|_| crate::db::data_dir());
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(format!("RigSweep-profile-{}.json", chrono::Local::now().format("%Y%m%d-%H%M%S")));
    std::fs::write(&path, serde_json::to_string_pretty(&doc).map_err(err)?).map_err(err)?;
    db.log("gui", None, "export", true, &path.display().to_string());
    Ok(path.display().to_string())
}

#[derive(Deserialize)]
struct ImportDoc {
    enabled: Vec<String>,
    #[serde(default)]
    custom: Vec<Tweak>,
    settings: Option<Value>,
}

/// Imports custom tweaks + dev folders and returns the tweak ids to apply (the UI confirms first).
#[tauri::command]
pub async fn import_profile(state: State<'_, AppState>, json: String) -> R<Vec<String>> {
    let doc: ImportDoc = serde_json::from_str(&json).map_err(|e| format!("not an RigSweep profile: {e}"))?;
    let db = lock(&state)?;
    for t in &doc.custom {
        for a in &t.actions {
            crate::catalog::validate_action(a).map_err(|e| format!("custom tweak {}: {e}", t.id))?;
        }
        let mut t = t.clone();
        t.custom = true;
        t.category = "custom".into();
        db.add_custom(&t).map_err(err)?;
    }
    if let Some(s) = doc.settings {
        let mut cur = Settings::load(&db);
        if let Some(f) = s.get("dev_folders").and_then(|v| serde_json::from_value(v.clone()).ok()) {
            cur.dev_folders = f;
        }
        if let Some(m) = s.get("watchdog_minutes").and_then(|v| v.as_u64()) {
            cur.watchdog_minutes = m as u32;
        }
        for (key, slot) in [("disk_roots", &mut cur.disk_roots), ("disk_excludes", &mut cur.disk_excludes), ("disk_disabled", &mut cur.disk_disabled)] {
            if let Some(v) = s.get(key).and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok()) {
                *slot = v;
            }
        }
        if let Some(d) = s.get("disk_stale_days").and_then(|v| v.as_u64()) {
            cur.disk_stale_days = d as u32;
        }
        cur.save(&db).map_err(err)?;
    }
    let catalog = engine::load_catalog(&db);
    let ids: Vec<String> = doc.enabled.into_iter().filter(|id| catalog.get(id).is_some()).collect();
    db.log("gui", None, "import", true, &format!("{} tweaks", ids.len()));
    Ok(ids)
}

// ---------- dev cleanup ----------

fn idle_minutes(state: &State<'_, AppState>) -> R<u32> {
    Ok(Settings::load(&*lock(state)?).idle_minutes)
}

#[tauri::command]
pub async fn get_dev_processes(app: AppHandle, state: State<'_, AppState>) -> R<DevReport> {
    let s = Settings::load(&*lock(&state)?);
    let r = state.analyzer.lock().map_err(|_| "analyzer lock poisoned")?.dev_scan(s.idle_minutes);
    crate::badge::update(&app, r.stale_mem, &s);
    Ok(r)
}

#[derive(Serialize)]
pub struct CleanupResponse {
    pub result: KillResult,
    pub before: SnapshotRow,
    pub after: SnapshotRow,
}

/// End the selected process trees, with a before/after measurement for the Boost Report.
#[tauri::command]
pub async fn kill_dev_processes(app: AppHandle, state: State<'_, AppState>, targets: Vec<KillTarget>) -> R<CleanupResponse> {
    let h = idle_minutes(&state)?;
    let (before, result) = {
        let mut a = state.analyzer.lock().map_err(|_| "analyzer lock poisoned")?;
        let before = a.metrics(h); // includes a fresh dev scan, taken right now
        let report = a.last_dev.clone();
        (before, devclean::kill(&report, &targets))
    };
    std::thread::sleep(std::time::Duration::from_millis(1500)); // let Windows reclaim the pages
    let after = measure(&state)?;
    let db = lock(&state)?;
    crate::badge::update(&app, after.dev_stale_mem, &Settings::load(&db));
    for e in &result.ended {
        db.log("gui", None, "dev_cleanup", true, &format!("ended {e}"));
    }
    for f in &result.failed {
        db.log("gui", None, "dev_cleanup", false, f);
    }
    db.add_impact("gui", &result.impact);
    let before = db.add_snapshot("before cleanup", &serde_json::to_value(before).map_err(err)?).map_err(err)?;
    let after = db.add_snapshot("after cleanup", &serde_json::to_value(after).map_err(err)?).map_err(err)?;
    Ok(CleanupResponse { result, before, after })
}

// ---------- impact ----------

/// What RigSweep has freed on this PC: this week, the last 30 days and all time.
#[tauri::command]
pub fn get_impact(state: State<'_, AppState>) -> R<crate::impact::Summary> {
    let gone = crate::handoff::gone_among(&state.db);
    let db = lock(&state)?;
    // cleanups the headless commands ran without admin rights, and folders handed to the user's
    // AI that are gone now (freed with its help)
    crate::inbox::ingest(&db);
    crate::handoff::settle_known(&db, &gone);
    let ago = |d: i64| (chrono::Local::now() - chrono::Duration::days(d)).format("%Y-%m-%d %H:%M:%S").to_string();
    let sum = |since: Option<&str>| db.impact_rows(since).map(|r| crate::impact::total(&r)).map_err(err);
    Ok(crate::impact::Summary { week: sum(Some(&ago(7)))?, month: sum(Some(&ago(30)))?, all: sum(None)?, since: db.impact_since() })
}

/// The anonymous weekly report exactly as it would be sent, and this PC's sharing default.
/// Exactly what the next weekly report would hold, plus the sharing state.
#[derive(Serialize)]
pub struct ReportPreview {
    pub report: crate::report::Report,
    pub consent_default: crate::report::Consent,
}

#[tauri::command]
pub async fn get_report_preview(app: AppHandle) -> R<ReportPreview> {
    let report = tauri::async_runtime::spawn_blocking(move || crate::share::build_report(&app)).await.map_err(err)??;
    Ok(ReportPreview { report, consent_default: crate::report::local_consent_default() })
}

#[tauri::command]
pub async fn get_share_state(state: State<'_, AppState>) -> R<crate::share::ShareState> {
    Ok(crate::share::state(&*lock(&state)?))
}

#[tauri::command]
pub async fn set_share(app: AppHandle, on: bool) -> R<crate::share::ShareState> {
    crate::share::set(&app, on)
}

#[tauri::command]
pub async fn share_notice_seen(app: AppHandle) -> R<crate::share::ShareState> {
    crate::share::notice_seen(&app)
}

#[tauri::command]
pub async fn reset_install_id(app: AppHandle) -> R<crate::share::ShareState> {
    crate::share::reset_id(&app)
}

// ---------- browser cleanup ----------

#[tauri::command]
pub async fn get_browser_caches() -> R<BrowserReport> {
    tauri::async_runtime::spawn_blocking(browserclean::report).await.map_err(err)
}

/// Empty the selected caches. Paths are re-derived from (browser, profile, key) on this side.
#[tauri::command]
pub async fn clean_browser_caches(state: State<'_, AppState>, targets: Vec<CleanTarget>) -> R<CleanResult> {
    let r = tauri::async_runtime::spawn_blocking(move || browserclean::clean(&targets)).await.map_err(err)?;
    let db = lock(&state)?;
    for c in &r.cleaned {
        db.log("gui", None, "browser_clean", true, c);
    }
    for b in &r.skipped_running {
        db.log("gui", None, "browser_clean", false, &format!("{b} is open, skipped"));
    }
    if r.freed > 0 {
        db.log("gui", None, "browser_clean", true, &format!("freed {:.1} MB, {} locked file(s) left", r.freed as f64 / 1048576.0, r.locked_files));
    }
    db.add_impact("gui", &r.impact);
    Ok(r)
}

// ---------- dev disk ----------

/// The scan folders plus the one folder File Explorer's menu scanned (every target is still
/// re-checked: a build or dependency folder, no links, not excluded, not in use). A worktree that
/// was right-clicked itself is checked from the folder it sits in: a scan folder is never removed.
fn with_folder(mut cfg: devdisk::Config, folder: Option<String>) -> devdisk::Config {
    let Some(f) = folder.filter(|f| std::path::Path::new(f).is_absolute() && std::path::Path::new(f).is_dir()) else { return cfg };
    let p = std::path::Path::new(&f);
    match p.parent().filter(|_| devdisk::worktree_gitdir(p).is_some()) {
        Some(parent) => cfg.roots.push(parent.to_string_lossy().into_owned()),
        None => cfg.roots.push(f),
    }
    cfg
}

pub(crate) fn disk_config(s: &Settings) -> devdisk::Config {
    devdisk::Config {
        roots: s.disk_roots.clone(),
        excludes: s.disk_excludes.clone(),
        disabled: s.disk_disabled.clone(),
        stale_days: s.disk_stale_days,
    }
}

#[tauri::command]
/// `folder`: scan only that folder (opened from File Explorer's right-click menu).
pub async fn get_dev_disk(state: State<'_, AppState>, folder: Option<String>) -> R<DiskReport> {
    let gone = crate::handoff::gone_among(&state.db);
    let cfg = {
        let db = lock(&state)?;
        crate::inbox::ingest(&db);
        crate::handoff::settle_known(&db, &gone);
        disk_config(&Settings::load(&db))
    };
    tauri::async_runtime::spawn_blocking(move || match folder {
        Some(f) => devdisk::report_folder(&cfg, &f),
        None => Ok(devdisk::report(&cfg)),
    })
    .await
    .map_err(err)?
}

/// The folder File Explorer's right-click menu asked to scan, once (None after it was taken).
#[tauri::command]
pub fn take_scan_folder() -> Option<String> {
    crate::shellmenu::take_pending()
}

/// Is "Free up space with RigSweep" in File Explorer's folder menu?
#[tauri::command]
pub fn explorer_menu_status() -> bool {
    crate::shellmenu::is_on()
}

/// Add or remove the File Explorer menu entry. `label` is the menu text in the app's language.
#[tauri::command]
pub fn set_explorer_menu(on: bool, label: String) -> R<bool> {
    crate::shellmenu::set(on, &label)?;
    Ok(crate::shellmenu::is_on())
}

/// Sizes of the sub-folders of one folder (Find > What's taking space). Read-only.
#[tauri::command]
pub async fn get_folder_sizes(path: String, fresh: bool) -> R<devdisk::FolderSizes> {
    tauri::async_runtime::spawn_blocking(move || devdisk::folder_sizes(&path, fresh)).await.map_err(err)?
}

/// Package caches on the system drive that can be moved, and the drives they can go to.
#[tauri::command]
pub async fn get_move_info() -> R<devdisk::MoveInfo> {
    tauri::async_runtime::spawn_blocking(devdisk::move_info).await.map_err(err)
}

/// Move a package cache to another drive and point its tool there (user environment variable).
#[tauri::command]
pub async fn move_cache(state: State<'_, AppState>, id: String, drive: String) -> R<String> {
    let (i, d) = (id.clone(), drive.clone());
    let r = tauri::async_runtime::spawn_blocking(move || devdisk::move_cache(&i, &d)).await.map_err(err)?;
    let db = lock(&state)?;
    match &r {
        Ok(to) => db.log("gui", None, "cache_move", true, &format!("{id} -> {to}")),
        Err(e) => db.log("gui", None, "cache_move", false, &format!("{id} -> {drive}: {e}")),
    }
    r
}

/// Move a project's Claude Code chats to the folder the project lives in now (renamed or moved).
#[tauri::command]
pub async fn move_claude_chats(state: State<'_, AppState>, id: String, to: String) -> R<String> {
    let (i, t) = (id.clone(), to.clone());
    let r = tauri::async_runtime::spawn_blocking(move || devdisk::move_chats(&i, &t)).await.map_err(err)?;
    let db = lock(&state)?;
    // what was moved, so History says exactly what to move back
    match &r {
        Ok((dest, moved)) if moved.is_empty() => db.log("gui", None, "chats_move", true, &format!("{id} -> {dest} (folder renamed)")),
        Ok((dest, moved)) => db.log("gui", None, "chats_move", true, &format!("{id} -> {dest}: {}", moved.join(", "))),
        Err(e) => db.log("gui", None, "chats_move", false, &format!("{id} -> {to}: {e}")),
    }
    r.map(|(dest, _)| dest)
}

/// Show a folder in Explorer. A file is shown selected in its folder, never opened.
#[tauri::command]
pub async fn show_in_explorer(path: String) -> R<()> {
    let p = std::path::Path::new(&path);
    if !p.is_absolute() || !p.exists() {
        return Err(format!("not found: {path}"));
    }
    if p.is_file() {
        use std::os::windows::process::CommandExt;
        // explorer wants /select,"<path>" as one raw argument (Windows paths can't hold a quote)
        let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn();
    } else {
        let _ = util::run("explorer.exe", &[&path]);
    }
    Ok(())
}

/// Compact a Docker Desktop / WSL virtual disk (quits Docker Desktop, shuts WSL down).
/// Folders the user is about to ask their AI about (a copied prompt or Check with AI), with the
/// size RigSweep measured: if one is gone later and RigSweep didn't remove it, it counts as freed
/// with the AI's help.
#[tauri::command]
pub fn ai_handoff(state: State<'_, AppState>, items: Vec<crate::handoff::Item>) -> R<usize> {
    crate::handoff::add(&*lock(&state)?, &items)
}

/// The AI coding CLIs installed (Claude Code, Codex, Gemini CLI, Grok), for "Check with AI".
#[tauri::command]
pub async fn ai_agents() -> R<Vec<crate::aicheck::Agent>> {
    tauri::async_runtime::spawn_blocking(crate::aicheck::agents).await.map_err(err)
}

/// Runs one of them headless and read-only on these worktrees; nothing is deleted.
#[tauri::command]
pub async fn ai_check_worktrees(agent: String, paths: Vec<String>, lang: String) -> R<crate::aicheck::AiCheck> {
    tauri::async_runtime::spawn_blocking(move || crate::aicheck::check(&agent, &paths, &lang)).await.map_err(err)
}

#[tauri::command]
pub async fn compact_vdisk(state: State<'_, AppState>, path: String, prune: bool) -> R<devdisk::Compacted> {
    let p = path.clone();
    let r = tauri::async_runtime::spawn_blocking(move || devdisk::compact_vdisk(&p, prune)).await.map_err(err)?;
    let db = lock(&state)?;
    match &r {
        Ok(c) => {
            let got = c.before.saturating_sub(c.after);
            db.log("gui", None, "disk_compact", true, &format!("{path}: {:.1} GB -> {:.1} GB", c.before as f64 / 1e9, c.after as f64 / 1e9));
            if got > 0 {
                db.add_impact("gui", &[crate::impact::Freed::new("disk", "vdisk", got, 1)]);
            }
        }
        Err(e) => db.log("gui", None, "disk_compact", false, &format!("{path}: {e}")),
    }
    r
}

/// What a stopped or interrupted cleanup still has to do; survives a reload or restart.
const DISK_RESUME: &str = "disk_resume";
/// The File Explorer folder that cleanup was started on ("" for the scan folders), so Continue
/// checks its targets against the same folders after a reload or "Scan all folders".
const DISK_RESUME_FOLDER: &str = "disk_resume_folder";

fn load_resume(db: &Db) -> Vec<DiskTarget> {
    db.get_setting(DISK_RESUME).and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default()
}

fn save_resume(app: &AppHandle, pending: &[DiskTarget]) {
    use tauri::Manager;
    let st = app.state::<AppState>();
    if let Ok(db) = st.db.lock() {
        let _ = db.set_setting(DISK_RESUME, &serde_json::to_string(pending).unwrap_or_else(|_| "[]".into()));
    };
}

fn log_disk_clean(app: &AppHandle, r: &DiskCleanResult) {
    use tauri::Manager;
    let st = app.state::<AppState>();
    let Ok(db) = st.db.lock() else { return };
    for c in &r.cleaned {
        db.log("gui", None, "disk_clean", true, c);
    }
    for s in &r.skipped {
        db.log("gui", None, "disk_clean", false, s);
    }
    if r.freed > 0 {
        db.log("gui", None, "disk_clean", true, &format!("freed {:.1} MB, {} locked file(s) left", r.freed as f64 / 1048576.0, r.locked_files));
    }
    db.add_impact("gui", &r.impact);
}

fn disk_job(state: &State<'_, AppState>) -> R<JobView> {
    let mut v = devdisk::job_view();
    if !devdisk::is_running() {
        v.resume = load_resume(&*lock(state)?);
    }
    Ok(v)
}

fn start_disk_job(app: &AppHandle, cfg: devdisk::Config, targets: Vec<DiskTarget>) -> R<()> {
    let (a1, a2) = (app.clone(), app.clone());
    devdisk::start(cfg, targets, move |p| save_resume(&a1, p), move |r| log_disk_clean(&a2, r))
}

/// Start deleting the selected folders / emptying the selected caches in the background; the UI
/// polls `get_disk_job`. Every target is verified again on this side (scan roots, exclusions,
/// links, manifest, in use) before anything is removed.
#[tauri::command]
/// `folder`: the folder File Explorer's menu scanned, which may be outside the scan folders.
pub async fn start_disk_clean(app: AppHandle, state: State<'_, AppState>, targets: Vec<DiskTarget>, folder: Option<String>) -> R<JobView> {
    let cfg = {
        let db = lock(&state)?;
        // RigSweep removes these itself: not space the AI helped free
        db.drop_handoffs(&targets.iter().filter(|t| t.kind == "worktree").map(|t| t.id.clone()).collect::<Vec<_>>());
        with_folder(disk_config(&Settings::load(&db)), folder.clone())
    };
    start_disk_job(&app, cfg, targets)?;
    {
        let db = lock(&state)?;
        let _ = db.set_setting(DISK_RESUME_FOLDER, folder.as_deref().unwrap_or(""));
    }
    disk_job(&state)
}

/// Continue the cleanup that was stopped (or cut short by closing the app).
#[tauri::command]
/// `folder` is only used when the cleanup was started before its folder was remembered.
pub async fn resume_disk_clean(app: AppHandle, state: State<'_, AppState>, folder: Option<String>) -> R<JobView> {
    let (cfg, targets) = {
        let db = lock(&state)?;
        let folder = match db.get_setting(DISK_RESUME_FOLDER) {
            Some(f) => (!f.is_empty()).then_some(f),
            None => folder,
        };
        (with_folder(disk_config(&Settings::load(&db)), folder), load_resume(&db))
    };
    if targets.is_empty() {
        return Err("nothing left to continue".into());
    }
    start_disk_job(&app, cfg, targets)?;
    disk_job(&state)
}

#[tauri::command]
pub async fn get_disk_job(state: State<'_, AppState>) -> R<JobView> {
    disk_job(&state)
}

/// "pause" | "resume" | "stop"
#[tauri::command]
pub async fn disk_job_control(state: State<'_, AppState>, action: String) -> R<JobView> {
    devdisk::control(&action);
    disk_job(&state)
}

/// Close the finished-job panel and forget what a stopped cleanup had left.
#[tauri::command]
pub async fn dismiss_disk_job(state: State<'_, AppState>) -> R<JobView> {
    if !devdisk::is_running() {
        devdisk::dismiss();
        lock(&state)?.set_setting(DISK_RESUME, "[]").map_err(err)?;
    }
    disk_job(&state)
}

/// "Never clean" switch for one package cache.
#[tauri::command]
pub async fn set_disk_cache_enabled(state: State<'_, AppState>, id: String, enabled: bool) -> R<Settings> {
    let db = lock(&state)?;
    let mut s = Settings::load(&db);
    s.disk_disabled.retain(|d| d != &id);
    if !enabled {
        s.disk_disabled.push(id);
    }
    s.save(&db).map_err(err)?;
    Ok(Settings::load(&db))
}

/// Dev Cleanup "Keep this": remember (or forget) a command line so it is never pre-selected or
/// auto-ended.
#[tauri::command]
pub async fn set_dev_keep(state: State<'_, AppState>, cmd: String, keep: bool) -> R<Settings> {
    let db = lock(&state)?;
    let mut s = Settings::load(&db);
    let k = crate::devclean::keep_key(&cmd);
    s.dev_keep.retain(|c| crate::devclean::keep_key(c) != k);
    if keep && !k.is_empty() {
        s.dev_keep.push(cmd.trim().chars().take(400).collect());
    }
    s.save(&db).map_err(err)?;
    Ok(Settings::load(&db))
}

/// Monitor switches that the backend samples on its own (temperatures in the live meter, the
/// background disk health check). The UI-polled monitors (GPU, network) need no switch here:
/// when they are off, the UI simply never asks.
#[tauri::command]
pub async fn set_monitors(state: State<'_, AppState>, heat: bool, disk_alerts: bool, flashes: Option<bool>) -> R<()> {
    let db = lock(&state)?;
    db.set_setting("mon_heat", if heat { "1" } else { "0" }).map_err(err)?;
    db.set_setting("mon_disk_alerts", if disk_alerts { "1" } else { "0" }).map_err(err)?;
    if let Some(on) = flashes {
        db.set_setting("mon_flashes", if on { "1" } else { "0" }).map_err(err)?;
        crate::flashes::set_enabled(on);
    }
    crate::live::load_switches(&db);
    Ok(())
}

#[derive(Serialize)]
pub struct FlashesView {
    pub status: crate::flashes::Status,
    pub rows: Vec<serde_json::Value>,
}

/// Console windows that flashed open and closed, newest first.
#[tauri::command]
pub async fn get_flashes(state: State<'_, AppState>) -> R<FlashesView> {
    let db = lock(&state)?;
    Ok(FlashesView { status: crate::flashes::status(), rows: db.flashes(300).map_err(err)? })
}

#[tauri::command]
pub async fn clear_flashes(state: State<'_, AppState>) -> R<()> {
    let db = lock(&state)?;
    db.clear_flashes().map_err(err)?;
    db.log("gui", None, "clear_flashes", true, "");
    Ok(())
}

/// Dev Disk auto-select rules, set from the Dev Disk tab itself.
#[tauri::command]
pub async fn set_disk_auto(
    state: State<'_, AppState>,
    days: u32,
    build: bool,
    deps: bool,
    caches: bool,
    min_mb: u32,
) -> R<Settings> {
    let db = lock(&state)?;
    let mut s = Settings::load(&db);
    s.disk_stale_days = days;
    s.disk_auto_build = build;
    s.disk_auto_deps = deps;
    s.disk_auto_caches = caches;
    s.disk_auto_min_mb = min_mb;
    s.save(&db).map_err(err)?;
    Ok(Settings::load(&db))
}

/// Add a project folder to the Dev Disk exclusions.
#[tauri::command]
pub async fn add_disk_exclude(state: State<'_, AppState>, path: String) -> R<Settings> {
    let path = path.trim().to_string();
    if !std::path::Path::new(&path).is_absolute() {
        return Err("not an absolute path".into());
    }
    let db = lock(&state)?;
    let mut s = Settings::load(&db);
    if !s.disk_excludes.iter().any(|x| x.eq_ignore_ascii_case(&path)) {
        s.disk_excludes.push(path.clone());
    }
    s.save(&db).map_err(err)?;
    db.log("gui", None, "disk_exclude", true, &path);
    Ok(Settings::load(&db))
}

/// Take a folder off the Dev Disk exclusions (the next scan sees it again).
#[tauri::command]
pub async fn remove_disk_exclude(state: State<'_, AppState>, path: String) -> R<Settings> {
    let db = lock(&state)?;
    let mut s = Settings::load(&db);
    s.disk_excludes.retain(|x| !x.eq_ignore_ascii_case(path.trim()));
    s.save(&db).map_err(err)?;
    db.log("gui", None, "disk_include", true, &path);
    Ok(Settings::load(&db))
}

// ---------- boost report ----------

fn measure(state: &State<'_, AppState>) -> R<Metrics> {
    let h = idle_minutes(state)?;
    let mut a = state.analyzer.lock().map_err(|_| "analyzer lock poisoned")?;
    Ok(a.metrics(h))
}

#[tauri::command]
pub async fn take_snapshot(state: State<'_, AppState>, label: String) -> R<SnapshotRow> {
    let m = measure(&state)?;
    let label: String = if label.trim().is_empty() { "manual".into() } else { label.trim().chars().take(40).collect() };
    lock(&state)?.add_snapshot(&label, &serde_json::to_value(m).map_err(err)?).map_err(err)
}

#[tauri::command]
pub async fn get_snapshots(state: State<'_, AppState>) -> R<Vec<SnapshotRow>> {
    lock(&state)?.snapshots().map_err(err)
}

#[tauri::command]
pub async fn clear_snapshots(state: State<'_, AppState>) -> R<()> {
    lock(&state)?.clear_snapshots().map_err(err)
}

// ---------- antivirus trust ----------

#[derive(Serialize)]
pub struct DefenderSelf {
    pub folder: String,
    pub excluded: bool,
    /// false when Defender isn't the active antivirus (Get-MpPreference fails)
    pub available: bool,
}

fn app_folder() -> R<String> {
    let exe = std::env::current_exe().map_err(err)?;
    Ok(exe.parent().ok_or("no exe folder")?.display().to_string())
}

fn defender_status_now() -> R<DefenderSelf> {
    let folder = app_folder()?;
    let norm = |s: &str| s.trim_end_matches('\\').to_ascii_lowercase();
    Ok(match defender::read_prefs() {
        Ok(p) => DefenderSelf { excluded: p.paths.iter().any(|x| norm(x) == norm(&folder)), folder, available: true },
        Err(_) => DefenderSelf { folder, excluded: false, available: false },
    })
}

#[tauri::command]
pub async fn defender_self_status() -> R<DefenderSelf> {
    defender_status_now()
}

/// Why is Microsoft Defender busy? Records Defender for `seconds` with its own performance recorder
/// (New-MpPerformanceRecording, Windows 10 21H2+ and 11; needs admin, which RigSweep has), then returns
/// what it spent that time scanning: top processes, folders and file types, as Get-MpPerformanceReport
/// gives them. The recording file is deleted afterwards.
#[tauri::command]
pub async fn defender_why(seconds: u32) -> R<serde_json::Value> {
    let secs = seconds.clamp(5, 60);
    tauri::async_runtime::spawn_blocking(move || {
        let script = format!(
            "$ErrorActionPreference = 'Stop'
             $f = Join-Path $env:TEMP ('rigsweep-defender-' + [guid]::NewGuid() + '.etl')
             try {{
               # the recorder also writes progress text to the host and information streams: silence them all
               New-MpPerformanceRecording -RecordTo $f -Seconds {secs} *> $null
               $r = Get-MpPerformanceReport -Path $f -TopProcesses 8 -TopPaths 8 -TopPathsDepth 3 -TopExtensions 8 -Raw 3> $null 4> $null 6> $null
               $json = [pscustomobject]@{{ processes = @($r.TopProcesses); paths = @($r.TopPaths); extensions = @($r.TopExtensions) }} |
                 ConvertTo-Json -Depth 3 -Compress
               'RIGSWEEP-JSON-BEGIN'; $json; 'RIGSWEEP-JSON-END'
             }} finally {{ Remove-Item $f -ErrorAction SilentlyContinue }}"
        );
        let out = util::powershell(&script).map_err(err)?;
        // only what's between the markers is the report; anything else (a stray progress line) is ignored
        let json = out
            .split_once("RIGSWEEP-JSON-BEGIN")
            .and_then(|(_, rest)| rest.split_once("RIGSWEEP-JSON-END"))
            .map(|(j, _)| j.trim())
            .unwrap_or("");
        serde_json::from_str::<serde_json::Value>(json).map_err(|e| {
            let tail: String = out.trim().chars().rev().take(300).collect::<Vec<_>>().into_iter().rev().collect();
            format!("unexpected Defender report ({e}). PowerShell said: {tail}")
        })
    })
    .await
    .map_err(err)?
}

/// Opt-in only: add / remove RigSweep's own install folder from Defender exclusions.
#[tauri::command]
pub async fn defender_self_allow(state: State<'_, AppState>, allow: bool) -> R<DefenderSelf> {
    let folder = app_folder()?;
    let q = util::ps_quote(&folder);
    let cmd = if allow { format!("Add-MpPreference -ExclusionPath {q}") } else { format!("Remove-MpPreference -ExclusionPath {q}") };
    let r = util::powershell(&cmd);
    lock(&state)?.log("gui", None, if allow { "av_allow" } else { "av_disallow" }, r.is_ok(), &folder);
    r.map_err(err)?;
    defender_status_now()
}

// ---------- live meter ----------

// ---------- hardware ----------

/// CPU, RAM, board, GPU, disk health and battery (cached; `fresh` re-reads).
#[tauri::command]
pub async fn get_hardware(fresh: bool) -> R<serde_json::Value> {
    tauri::async_runtime::spawn_blocking(move || crate::hardware::inventory(fresh)).await.map_err(err)?
}

/// Size and free space of each drive letter (cheap; read fresh every call).
#[tauri::command]
pub async fn get_volumes() -> R<Vec<crate::hardware::Volume>> {
    tauri::async_runtime::spawn_blocking(crate::hardware::volumes).await.map_err(err)?
}

/// Disk speed test on one drive letter ("D:"); takes 10-30 seconds.
#[tauri::command]
pub async fn disk_speed_test(drive: String) -> R<crate::hardware::Bench> {
    tauri::async_runtime::spawn_blocking(move || crate::hardware::bench(&drive)).await.map_err(err)?
}

/// The last few minutes of CPU / RAM samples (new ones arrive as `live` events).
#[tauri::command]
pub async fn get_live() -> R<Vec<crate::live::Sample>> {
    Ok(crate::live::history())
}

// ---------- chrome helper ----------

/// Locate the bundled Chrome extension folder and open it in Explorer.
#[tauri::command]
pub async fn open_chrome_helper(app: tauri::AppHandle) -> R<String> {
    use tauri::Manager;
    let mut candidates = vec![];
    if let Ok(r) = app.path().resource_dir() {
        candidates.push(r.join("chrome-extension"));
    }
    if let Some(d) = std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())) {
        candidates.push(d.join("chrome-extension"));
    }
    // dev builds run from the repo checkout (not compiled into release builds)
    #[cfg(debug_assertions)]
    candidates.push(std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..").join("chrome-extension"));
    let dir = candidates
        .into_iter()
        .find(|p| p.join("manifest.json").exists())
        .ok_or("Chrome helper folder not found next to the app")?;
    let dir = dir.canonicalize().unwrap_or(dir);
    let shown = dir.display().to_string();
    let shown = shown.strip_prefix(r"\\?\").unwrap_or(&shown).to_string();
    let _ = util::run("explorer.exe", &[&shown]);
    Ok(shown)
}

#[cfg(test)]
mod demo_dump {
    /// Read-only: dump REAL data from this machine for README screenshots (docs/screenshot-data.json).
    /// Run with: cargo test dump_screenshot_data -- --ignored --nocapture
    #[test]
    #[ignore]
    fn dump_screenshot_data() {
        use crate::{analyzer::Analyzer, catalog::Catalog, engine};
        let mut a = Analyzer::new().unwrap();
        let dev = a.dev_scan(2);
        let snap = a.snapshot(&Catalog::builtin());
        let metrics = a.metrics(2);
        let ctx = crate::actions::Ctx::new(vec![r"%USERPROFILE%\.cargo".into()], None);
        let cat = Catalog::builtin();
        let tweaks: Vec<serde_json::Value> = cat
            .tweaks
            .iter()
            .map(|t| {
                let mut v = serde_json::to_value(t).unwrap();
                v["status"] = serde_json::to_value(engine::tweak_status(t, &ctx)).unwrap();
                v["in_profile"] = false.into();
                v["drift_count"] = 0.into();
                v
            })
            .collect();
        let out = serde_json::json!({
            "captured_at": chrono::Local::now().to_rfc3339(),
            "dev": dev, "snapshot": snap, "metrics": metrics,
            "categories": cat.categories, "tweaks": tweaks,
        });
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("docs").join("screenshot-data.json");
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, serde_json::to_string_pretty(&out).unwrap()).unwrap();
        println!("wrote {}", p.display());
    }
}

// ---------- updates ----------

/// Asks GitHub for the latest release. Only runs when the user clicks "Check now", or in the
/// background when they turned on automatic checks.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> R<Option<crate::update::UpdateInfo>> {
    crate::update::check(&app).await
}

/// Downloads, verifies and runs the new installer; RigSweep exits and restarts on the new version.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> R<()> {
    crate::update::install(&app).await
}
