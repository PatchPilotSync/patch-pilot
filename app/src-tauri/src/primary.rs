//! Keeping the Primary Rig up to date on its own (decision #145): after a
//! scan of the Primary machine, the scan becomes the next Primary Rig version
//! unless Settings says to wait for Update Primary Rig. Logic lives in
//! `patchpilot_local::golden::auto_update`.

use std::sync::atomic::{AtomicBool, Ordering};

use patchpilot_local::app_prefs::PrimaryUpdates;
use patchpilot_local::golden::{AutoUpdate, auto_update};
use patchpilot_store::Store;
use tauri::AppHandle;

/// Whether this run already brought the Primary Rig up to an unchanged scan.
/// A scan that changed nothing is checked once per run, so a Primary Rig left
/// behind (by an older Patch Pilot, or while updates were manual) catches up.
static CAUGHT_UP: AtomicBool = AtomicBool::new(false);

/// After this machine's scan was saved. `changed`: the scan differs from the
/// one before.
pub(crate) fn after_scan(app: &AppHandle, store: &mut Store, this: &str, changed: bool) {
    if crate::settings::app_prefs().primary_updates != PrimaryUpdates::Auto {
        return;
    }
    if CAUGHT_UP.swap(true, Ordering::SeqCst) && !changed {
        return;
    }
    update(app, store, this);
}

/// Right away, e.g. when Settings turns automatic updates back on.
pub(crate) fn now(app: &AppHandle) {
    let Some((mut store, this)) = crate::settings::daws_store() else {
        return;
    };
    update(app, &mut store, &this);
}

fn update(app: &AppHandle, store: &mut Store, this: &str) {
    match auto_update(store, this, patchpilot_local::now()) {
        Ok(AutoUpdate::Saved(_)) => crate::compare::changed_here(app, store),
        // Held: Compare still offers Update Primary Rig for it.
        Ok(_) => {}
        Err(e) => eprintln!("Patch Pilot: updating the Primary Rig: {e}"),
    }
}
