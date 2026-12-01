//! Keep files in sync (decision #70): new and changed scripts, templates and
//! presets from linked machines are placed here on their own, through the
//! backup folder. This machine backs up after every change (backup.rs); here
//! it watches that folder (not polling), and looks again at launch and when a
//! linked machine's scan arrives, then places what's new through restore
//! points and says so in one quiet notification. The logic lives in
//! `patchpilot_local::autosync`.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use patchpilot_local::FolderWatch;
use patchpilot_local::autosync::{self, BothChanged, Conflict, Placed, Settled, SyncReport};
use patchpilot_local::backup::{self, Backup, backup_dir};
use patchpilot_local::sync_prefs::{self, KINDS};
use serde::Serialize;
use tauri::{AppHandle, Emitter, Listener, Manager};
use tauri_plugin_notification::NotificationExt;

use crate::backup::BACKUP_CHANGED;
use crate::rig::{db_path, open};
use crate::sync::{app_dir, this_machine};

/// Cloud apps write a backup in pieces; wait for them to settle.
const QUIET: Duration = Duration::from_secs(10);
/// How long to wait before trying again while a DAW is open.
const RETRY: Duration = Duration::from_secs(120);
/// A linked machine's scan arrives over the link well before its backup
/// finishes syncing through the cloud app, and some cloud folders (Dropbox
/// and OneDrive as macOS File Providers) don't always report files they
/// download: look once more this long after a scan arrives.
const FOLLOW_UP: Duration = Duration::from_secs(180);
/// The first look after launch waits for the catch-up scan and backup.
const STARTUP_DELAY: Duration = Duration::from_secs(90);
/// How often to look again while a scan runs.
const SCAN_WAIT: Duration = Duration::from_secs(2);
/// How many settled files the UI lists.
const SETTLED_SHOWN: usize = 100;
/// Emitted after files were placed or a conflict found, for the UI.
pub const SYNC_CHANGED: &str = "sync-changed";

#[derive(Default)]
struct SyncState {
    /// The backup folder watched, and its watch.
    watch: Mutex<Option<(PathBuf, FolderWatch)>>,
    /// One look at a time.
    running: Mutex<()>,
    last: Mutex<Option<SyncReport>>,
    /// The last look that brought anything over: later looks that find
    /// nothing new don't hide it.
    recent: Mutex<Option<Recent>>,
    error: Mutex<Option<String>>,
    retry_pending: AtomicBool,
    follow_up_pending: AtomicBool,
}

/// What the last look that brought anything over did. Mirrored in `src/api.ts`.
#[derive(Debug, Clone, Serialize)]
pub struct Recent {
    /// Unix seconds.
    pub at: i64,
    /// "1 Ableton file (Collection names) from Studio PC".
    pub what: String,
}

/// Mirrored in `src/api.ts`.
#[derive(Debug, Serialize)]
pub struct SyncView {
    pub on: bool,
    /// A backup folder is picked and there.
    pub folder_ready: bool,
    /// Other machines linked to this one.
    pub linked: usize,
    pub conflicts: Vec<Conflict>,
    /// How files changed on two machines settle (decision #128).
    pub rule: BothChanged,
    /// Those that settled themselves, newest first, the last [`SETTLED_SHOWN`].
    pub settled: Vec<Settled>,
    /// How many did in all (of the last 500).
    pub settled_count: usize,
    pub last: Option<SyncReport>,
    pub recent: Option<Recent>,
    pub error: Option<String>,
}

pub fn setup(app: &AppHandle) {
    app.manage(SyncState::default());
    rewatch(app);
    // The backup folder may have been picked or changed.
    let handle = app.clone();
    app.listen_any(BACKUP_CHANGED, move |_| rewatch(&handle));
    // A linked machine's scan often arrives before its files do; its backup
    // may be there already.
    let handle = app.clone();
    app.listen_any("data-changed", move |_| {
        let handle = handle.clone();
        std::thread::spawn(move || {
            look(&handle);
            let state = handle.state::<SyncState>();
            if !state.follow_up_pending.swap(true, Ordering::SeqCst) {
                std::thread::sleep(FOLLOW_UP);
                state.follow_up_pending.store(false, Ordering::SeqCst);
                look(&handle);
            }
        });
    });
    let handle = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(STARTUP_DELAY);
        look(&handle);
    });
}

pub fn enabled() -> bool {
    app_dir().is_ok_and(|d| backup::load_settings(&d).keep_in_sync)
}

/// The backup folder, when keeping in sync is on and it's there.
fn sync_dir() -> Option<PathBuf> {
    let settings = backup::load_settings(&app_dir().ok()?);
    if !settings.keep_in_sync {
        return None;
    }
    backup_dir(&settings).filter(|d| d.is_dir())
}

/// A look, Sync with or conflict choice is reading the backup folder now.
pub(crate) fn busy(app: &AppHandle) -> bool {
    app.state::<SyncState>().running.try_lock().is_err()
}

/// Let go of the backup folder, so it can be renamed (decision #130); the
/// next [`BACKUP_CHANGED`] watches the folder then in use.
pub(crate) fn unwatch(app: &AppHandle) {
    if let Ok(mut slot) = app.state::<SyncState>().watch.lock() {
        *slot = None;
    }
}

fn rewatch(app: &AppHandle) {
    let dir = sync_dir();
    let state = app.state::<SyncState>();
    let Ok(mut slot) = state.watch.lock() else {
        return;
    };
    if slot.as_ref().map(|(d, _)| d) == dir.as_ref() {
        return;
    }
    *slot = None;
    let Some(dir) = dir else {
        return;
    };
    let handle = app.clone();
    if let Ok(w) = patchpilot_local::watch_folders(vec![dir.clone()], QUIET, move || look(&handle))
    {
        *slot = Some((dir, w));
    }
}

/// Place what's new from linked machines, then tell the user. Quiet on
/// errors: the next change tries again, and the UI shows the last one.
pub fn look(app: &AppHandle) {
    // Not on top of a scan (the first launch after an update starts both):
    // each walks tens of thousands of files and writes the store.
    let scanning = app.state::<crate::rig::Scanning>();
    while scanning.running() {
        std::thread::sleep(SCAN_WAIT);
    }
    let _quiet = patchpilot_local::quiet::background();
    let state = app.state::<SyncState>();
    let Ok(_one) = state.running.lock() else {
        return;
    };
    let result = sync_now(app);
    if let Ok(mut e) = state.error.lock() {
        *e = result.as_ref().err().cloned();
    }
    let Ok(Some(report)) = result else {
        return;
    };
    if let Ok(mut last) = state.last.lock() {
        *last = Some(report.clone());
    }
    let _ = app.emit(SYNC_CHANGED, ());
    let unfinished = !report.waiting.is_empty() || report.downloading > 0;
    if unfinished && !state.retry_pending.swap(true, Ordering::SeqCst) {
        let handle = app.clone();
        std::thread::spawn(move || {
            std::thread::sleep(RETRY);
            handle
                .state::<SyncState>()
                .retry_pending
                .store(false, Ordering::SeqCst);
            look(&handle);
        });
    }
    if !report.placed.is_empty()
        && let Ok(mut recent) = state.recent.lock()
    {
        *recent = Some(Recent {
            at: report.looked_at,
            what: placed_what(&report),
        });
    }
    if report.placed.is_empty() && report.new_conflicts == 0 {
        return;
    }
    notify(app, &report);
    // Rescan now, so this machine's scan (and the backup that sends the
    // files on) shows them, settings files included.
    crate::background::rescan_soon(app);
    let _ = app.emit("data-changed", ());
}

fn sync_now(app: &AppHandle) -> Result<Option<SyncReport>, String> {
    crate::layout::settle(app, crate::layout::From::Look);
    let Some(dir) = sync_dir() else {
        return Ok(None);
    };
    // With GitHub, bring the copy up to date first (decision #73).
    crate::github::sync_now(app)?;
    // Over the home network, from machines nearby (decision #94).
    crate::lan::sync_now(app)?;
    let db = db_path()?;
    if !db.exists() {
        return Ok(None);
    }
    let this = this_machine()?;
    let app_dir = app_dir()?;
    let mut store = open(&db)?;
    // This Mac's shortcuts first, so what comes in lands in the form it keeps.
    let keys_wait = crate::mac_keys::settle(&mut store).unwrap_or(false);
    let mut state = autosync::load_state(&app_dir);
    let mut report = autosync::sync_in_with(
        &mut store,
        &app_dir.join("blobs"),
        &this,
        &dir,
        &mut state,
        &sync_prefs::load(&app_dir),
        crate::settings::app_prefs().both_changed,
        crate::sync::load_rig().ok().flatten().as_ref(),
        patchpilot_local::now(),
    )?;
    autosync::save_state(&app_dir, &state)?;
    let open = "Reaper is open".to_owned();
    if keys_wait && !report.waiting.contains(&open) {
        report.waiting.push(open);
    }
    Ok(Some(report))
}

fn notify(app: &AppHandle, report: &SyncReport) {
    // Settings (decision #97): off, or in quiet hours. The app still shows it all.
    if !crate::settings::app_prefs().sync_notices || !crate::settings::may_notify() {
        return;
    }
    let state = autosync::load_state(&app_dir().unwrap_or_default());
    let mut lines = Vec::new();
    if !report.placed.is_empty() {
        lines.push(placed_summary(report));
    }
    if report.new_conflicts > 0 {
        lines.push(match state.conflicts.as_slice() {
            [c] => format!(
                "{} changed here and on {}: open Patch Pilot to choose.",
                file_name(&c.rel),
                c.machine_name
            ),
            all => format!(
                "{} files changed here and on another machine: open Patch Pilot to choose.",
                all.len()
            ),
        });
    }
    // Best effort: a missing notification permission shouldn't break anything.
    let _ = app
        .notification()
        .builder()
        .title("Files kept in sync")
        .body(lines.join(" "))
        .show();
}

/// "3 Reaper files, 2 presets from MacBook. Undo in History."
fn placed_summary(report: &SyncReport) -> String {
    format!("{}. Undo in History.", placed_what(report))
}

/// "3 Reaper files, 1 Ableton file (Collection names) from MacBook".
fn placed_what(report: &SyncReport) -> String {
    let mut from: Vec<&str> = report
        .placed
        .iter()
        .map(|p| p.machine_name.as_str())
        .collect();
    from.dedup();
    let mut parts: Vec<String> = Vec::new();
    let what = |p: &Placed, n: usize| {
        let what = if p.app == "Presets" {
            "preset".to_owned()
        } else {
            format!("{} file", p.app)
        };
        format!("{n} {what}{}", if n == 1 { "" } else { "s" })
    };
    for p in &report.placed {
        // Name what a file or two is: "(Collection names)", "(Key map)".
        let kinds = if p.files > 0 && p.files <= 2 && !p.kinds.is_empty() && p.kinds.len() <= 2 {
            format!(" ({})", p.kinds.join(", "))
        } else {
            String::new()
        };
        parts.push(match (p.files, p.renamed) {
            (0, r) => format!("{} renamed", what(p, r)),
            (n, 0) => format!("{}{kinds}", what(p, n)),
            (n, r) => format!("{}{kinds} ({r} renamed)", what(p, n)),
        });
    }
    format!("{} from {}", parts.join(", "), from.join(", "))
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

#[tauri::command]
pub async fn sync_view(app: AppHandle) -> Result<SyncView, String> {
    let dir = app_dir()?;
    let settings = backup::load_settings(&dir);
    let state = app.state::<SyncState>();
    let this = this_machine().ok();
    let linked = match db_path() {
        Ok(db) if db.exists() => open(&db)?
            .machines()
            .map_err(|e| e.to_string())?
            .into_iter()
            .filter(|m| Some(&m.id) != this.as_ref())
            .count(),
        _ => 0,
    };
    let sync = autosync::load_state(&dir);
    Ok(SyncView {
        on: settings.keep_in_sync,
        folder_ready: backup_dir(&settings).is_some(),
        linked,
        conflicts: sync.conflicts,
        rule: crate::settings::app_prefs().both_changed,
        settled_count: sync.settled.len(),
        settled: sync.settled.into_iter().rev().take(SETTLED_SHOWN).collect(),
        last: state.last.lock().ok().and_then(|l| l.clone()),
        recent: state.recent.lock().ok().and_then(|r| r.clone()),
        error: state.error.lock().ok().and_then(|e| e.clone()),
    })
}

/// Turn keeping files in sync on or off. On also backs up after every change,
/// backs up now and looks for new files at once.
#[tauri::command]
pub async fn set_keep_in_sync(app: AppHandle, on: bool) -> Result<SyncView, String> {
    set_enabled(&app, on)?;
    sync_view(app).await
}

pub fn set_enabled(app: &AppHandle, on: bool) -> Result<(), String> {
    let dir = app_dir()?;
    let mut settings = backup::load_settings(&dir);
    if on && backup_dir(&settings).is_none() {
        return Err("Pick your cloud folder first.".into());
    }
    settings.keep_in_sync = on;
    backup::save_settings(&dir, &settings)?;
    let _ = app.emit(BACKUP_CHANGED, ());
    crate::tray::refresh_sync_check(app);
    if on {
        let handle = app.clone();
        std::thread::spawn(move || {
            crate::backup::auto_back_up(&handle);
            look(&handle);
        });
    }
    Ok(())
}

/// Look in the cloud folder now, from the Sync & backup line.
#[tauri::command]
pub async fn sync_look_now(app: AppHandle) -> Result<SyncView, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || look(&handle))
        .await
        .map_err(|e| e.to_string())?;
    sync_view(app).await
}

/// One kind of file or setting and whether it syncs here. Mirrored in `src/api.ts`.
#[derive(Debug, Serialize)]
pub struct SyncKindView {
    pub id: &'static str,
    pub app: &'static str,
    pub label: &'static str,
    pub on: bool,
}

/// What keeping files in sync carries for this machine (decision #80).
#[tauri::command]
pub fn sync_prefs_view() -> Result<Vec<SyncKindView>, String> {
    let prefs = sync_prefs::load(&app_dir()?);
    Ok(KINDS
        .iter()
        .map(|k| SyncKindView {
            id: k.id,
            app: k.app,
            label: k.label,
            on: prefs.syncs(k.id),
        })
        .collect())
}

/// Turn one kind on or off for this machine, then back up (so linked
/// machines learn it) and look again.
#[tauri::command]
pub async fn set_sync_kind(
    app: AppHandle,
    id: String,
    on: bool,
) -> Result<Vec<SyncKindView>, String> {
    let dir = app_dir()?;
    let mut prefs = sync_prefs::load(&dir);
    prefs.set(&id, on);
    sync_prefs::save(&dir, &prefs)?;
    let handle = app.clone();
    std::thread::spawn(move || {
        crate::backup::auto_back_up(&handle);
        look(&handle);
    });
    sync_prefs_view()
}

/// Settle a file changed here and on `machine_id`: use that machine's copy
/// (`theirs`) or keep this one.
#[tauri::command]
pub async fn settle_conflict(
    app: AppHandle,
    root: String,
    rel: String,
    machine_id: String,
    theirs: bool,
) -> Result<SyncView, String> {
    let handle = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let state = handle.state::<SyncState>();
        let _one = state.running.lock().map_err(|e| e.to_string())?;
        let dir = backup_dir(&backup::load_settings(&app_dir()?))
            .ok_or("The cloud folder isn't there now (signed out, or not connected).")?;
        let app_dir = app_dir()?;
        let mut store = open(&db_path()?)?;
        let mut sync = autosync::load_state(&app_dir);
        autosync::settle(
            &mut store,
            &app_dir.join("blobs"),
            &this_machine()?,
            &dir,
            &mut sync,
            &root,
            &rel,
            &machine_id,
            theirs,
            patchpilot_local::now(),
        )?;
        autosync::save_state(&app_dir, &sync)
    })
    .await
    .map_err(|e| e.to_string())??;
    let _ = app.emit("data-changed", ());
    sync_view(app).await
}

/// Run Sync with's `restore` of another machine's `backup` with no look
/// running, then note what now matches it as in sync, so a later change on
/// that machine replaces it here instead of being asked about as an edit.
pub fn restoring<T>(
    app: &AppHandle,
    backup: &Backup,
    restore: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    let state = app.state::<SyncState>();
    let _one = state.running.lock().map_err(|e| e.to_string())?;
    let out = restore()?;
    if enabled() {
        let app_dir = app_dir()?;
        let store = open(&db_path()?)?;
        let mut sync = autosync::load_state(&app_dir);
        autosync::note_in_sync(&store, &this_machine()?, backup, &mut sync)?;
        autosync::save_state(&app_dir, &sync)?;
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn summarises_what_was_placed() {
        let placed = |app: &str, files, renamed| Placed {
            machine_name: "MacBook".into(),
            app: app.into(),
            files,
            new: files,
            renamed,
            kinds: Vec::new(),
            settled: 0,
            restore_point: None,
        };
        let r = SyncReport {
            placed: vec![placed("Reaper", 3, 0), placed("Presets", 1, 0)],
            ..SyncReport::default()
        };
        assert_eq!(
            placed_summary(&r),
            "3 Reaper files, 1 preset from MacBook. Undo in History."
        );
        let r = SyncReport {
            placed: vec![placed("Reaper", 2, 1), placed("Ableton", 0, 1)],
            ..SyncReport::default()
        };
        assert_eq!(
            placed_summary(&r),
            "2 Reaper files (1 renamed), 1 Ableton file renamed from MacBook. Undo in History."
        );
        let mut names = placed("Ableton", 1, 0);
        names.kinds = vec!["Collection names".into()];
        let r = SyncReport {
            placed: vec![names],
            ..SyncReport::default()
        };
        assert_eq!(
            placed_what(&r),
            "1 Ableton file (Collection names) from MacBook"
        );
    }
}
