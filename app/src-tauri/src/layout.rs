//! One `Patch Pilot` folder in the cloud folder (decision #130): works out
//! which backup and transfer folders this machine uses before each backup,
//! look and hand-off, and moves the old side-by-side folders into the one
//! folder once every linked machine knows it. The logic lives in
//! `patchpilot_local::layout`.

use std::collections::BTreeSet;
use std::sync::Mutex;

use patchpilot_local::{backup, layout, transfer};
use tauri::{AppHandle, Emitter, Manager};

use crate::backup::BACKUP_CHANGED;
use crate::rig::{db_path, open};
use crate::sync::{app_dir, this_machine};

/// The machines the move to the one folder is waiting for, by name.
#[derive(Default)]
pub struct Waiting {
    names: Mutex<Vec<String>>,
    /// One settle at a time: two would race to rename the same folder.
    running: Mutex<()>,
}

pub fn setup(app: &AppHandle) {
    app.manage(Waiting::default());
}

/// Who the move is waiting for, for the Sync & backup line.
pub fn waiting(app: &AppHandle) -> Vec<String> {
    app.state::<Waiting>()
        .names
        .lock()
        .map(|w| w.clone())
        .unwrap_or_default()
}

/// Who is asking [`settle`]: what it's in the middle of can't be going on
/// elsewhere while a folder is renamed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum From {
    /// A backup about to start (marked running).
    Backup,
    /// A keep-in-sync look about to read the folder (holding its lock).
    Look,
    /// A look at the transfer folder about to start (holding its lock).
    Transfers,
    /// Anything else.
    Other,
}

/// Settle which folders are in use. Quiet on errors (a file in use, a
/// folder not there): everything stays where it was and the next backup or
/// look tries again. Folders only move while no backup, no look (or Sync
/// with) and no hand-off is using them.
pub fn settle(app: &AppHandle, from: From) {
    let state = app.state::<Waiting>();
    let Ok(_one) = state.running.lock() else {
        return;
    };
    let (Ok(dir), Ok(this)) = (app_dir(), this_machine()) else {
        return;
    };
    let linked: BTreeSet<String> = db_path()
        .ok()
        .filter(|db| db.exists())
        .and_then(|db| open(&db).ok())
        .and_then(|store| store.machines().ok())
        .map(|m| m.into_iter().map(|m| m.id).collect())
        .unwrap_or_default();
    let now = patchpilot_local::now();
    let mut let_go = false;
    let mut before_move = || {
        let backing_up = from != From::Backup && crate::backup::running(app);
        let looking = from != From::Look && crate::autosync::busy(app);
        let transferring = from != From::Transfers && crate::transfer::busy();
        if backing_up || looking || transferring {
            return false;
        }
        let_go = true;
        crate::autosync::unwatch(app);
        crate::transfer::unwatch(app);
        true
    };

    let was = backup::load_settings(&dir);
    let mut backups = was.clone();
    let mut names = layout::settle_backup(&mut backups, &this, &linked, now, &mut before_move)
        .unwrap_or_default();
    let mut changed = backups != was;
    if changed && backup::save_settings(&dir, &backups).is_err() {
        return;
    }

    let was = transfer::load_settings(&dir);
    let mut transfers = was.clone();
    // Who the transfers wait for, when backups are kept somewhere else.
    let mut transfers_wait = Vec::new();
    let mut rig = || {
        let rig = backup::backup_dir(&backups)
            .filter(|d| d.is_dir())
            .map(|d| layout::rig(&d, &this, &linked, now));
        transfers_wait = rig.as_ref().map(|r| r.waiting.clone()).unwrap_or_default();
        rig
    };
    let _ = layout::settle_transfers(&mut transfers, &backups, &mut rig, now, &mut before_move);
    if transfers != was && transfer::save_settings(&dir, &transfers).is_ok() {
        changed = true;
    }
    if names.is_empty() {
        names = transfers_wait;
    }

    let names_changed = state.names.lock().is_ok_and(|mut w| {
        let differs = *w != names;
        *w = names;
        differs
    });
    if changed || let_go {
        crate::transfer::rewatch(app);
    }
    if changed || let_go || names_changed {
        // Keep files in sync watches the folder now in use.
        let _ = app.emit(BACKUP_CHANGED, ());
    }
}
