//! Bring over (decision #45): the Primary Rig's templates, scripts and themes
//! that this machine lacks, fetched from the relay and written as a restore
//! point History can undo. A file comes with every file it needs, or not at
//! all (decision #62), and can also come from another linked machine.
//! What to bring and how it's written live in `patchpilot_local::bring`.

use std::collections::{BTreeMap, BTreeSet};

use patchpilot_core::{Manifest, Os, TargetProfile};
use patchpilot_local::bring::{self, FileToBring};
use patchpilot_local::ignore::IgnoreView;
use patchpilot_store::Store;
use serde::Serialize;
use tauri::{AppHandle, Emitter, State};

use crate::rig::{Scanning, db_path, err, open};
use crate::sync::{app_dir, fetch_file, load_rig, this_machine};

/// Mirrored in `src/api.ts`.
#[derive(Debug, Serialize)]
pub struct BringView {
    /// Files only travel between linked machines.
    pub linked: bool,
    /// There is something to bring from: a Primary Rig, or the machine asked for.
    pub has_source: bool,
    /// Sorted by app, then path.
    pub files: Vec<FileToBring>,
    /// The cloud folder big files come through ("Dropbox"), when one is
    /// picked here (decision #64): files too large for the link can then be
    /// brought over too, and aren't marked incomplete for their size.
    pub cloud: Option<String>,
    /// What the user ignored on this machine, left out of `files`.
    pub ignored: Vec<FileToBring>,
    /// The ignores that hide `ignored`, to take back.
    pub ignores: Vec<IgnoreView>,
    /// This machine is the Primary Rig's (its latest version was made from
    /// it), and nothing was asked `from` another machine.
    pub primary_here: bool,
    /// On the Primary machine: files changed here after the Primary Rig
    /// saved them. Not brought over (that would undo the change); "Update
    /// Primary Rig" adds them to it instead (decision #126).
    pub changed_here: Vec<FileToBring>,
    /// The latest Primary Rig version, to name it.
    pub golden_version: Option<u32>,
}

/// Mirrored in `src/api.ts`.
#[derive(Debug, Default, Serialize)]
pub struct BringResult {
    pub written: usize,
    /// Replaced files, saved first: History can undo the bring-over.
    pub backed_up: usize,
    /// Already the same here, so nothing to write.
    pub same: usize,
    /// Files brought because a chosen file needs them.
    pub companions: usize,
    /// Paths no linked machine has uploaded yet (open Patch Pilot on the
    /// machine they come from), or too large to travel with no cloud folder
    /// picked for big files.
    pub unavailable: Vec<String>,
    /// Paths too large for the link, asked for through the cloud folder
    /// instead (decision #64): the machine that has them sends them, and
    /// this one places them as they arrive.
    pub requested: Vec<String>,
    /// Paths left behind because a file they need is unavailable: they
    /// wouldn't work without it.
    pub held_back: Vec<String>,
    /// Files asked for that aren't among the files to bring, each with why:
    /// here already, not on the machine they'd come from, or ignored here.
    pub skipped: Vec<bring::Skipped>,
}

/// What this machine could bring over from the Primary Rig, or from the
/// linked machine `from`.
#[tauri::command]
pub async fn files_to_bring(from: Option<String>) -> Result<BringView, String> {
    let linked = load_rig()?.is_some();
    let db = db_path()?;
    if !db.exists() {
        return Ok(BringView {
            linked,
            has_source: false,
            files: Vec::new(),
            cloud: None,
            ignored: Vec::new(),
            ignores: Vec::new(),
            primary_here: false,
            changed_here: Vec::new(),
            golden_version: None,
        });
    }
    let this = this_machine()?;
    let Listed {
        source,
        files,
        changed_here,
        primary_here,
        golden_version,
    } = list(&this, from.as_deref())?;
    let (ignored, ignores) = match &source {
        Some(source) => {
            let store = open(&db)?;
            let scan = store.latest_manifest(&this).map_err(err)?;
            let (base, target) = profiles(&store, &this, from.as_deref())?;
            let (ignored, ignores) = patchpilot_local::ignore::bring_ignored(
                &store,
                &this,
                source,
                &base,
                &target,
                scan.as_ref(),
            )?;
            let ignored = bring::drop_same_here(source, scan.as_ref(), ignored);
            let ignored = if primary_here {
                bring::split_changed_here(ignored).0
            } else {
                ignored
            };
            (ignored, ignores)
        }
        None => Default::default(),
    };
    Ok(BringView {
        linked,
        has_source: source.is_some(),
        files,
        cloud: crate::transfer::cloud_name(),
        ignored,
        ignores,
        primary_here,
        changed_here,
        golden_version,
    })
}

/// "Update Primary Rig" on the Primary machine: a new Primary Rig version
/// with this machine's copies of the changed files (`root/rel` keys, as
/// listed in `changed_here`). Returns the new version.
#[tauri::command]
pub async fn keep_changes_in_golden(app: AppHandle, keys: Vec<String>) -> Result<u32, String> {
    let this = this_machine()?;
    let listed = list(&this, None)?;
    let mut products: Vec<String> = listed
        .changed_here
        .iter()
        .filter(|f| keys.contains(&f.key()))
        .filter_map(|f| f.product_id.as_ref().map(|p| p.0.clone()))
        .collect();
    products.sort();
    products.dedup();
    if products.is_empty() {
        return Err("Those files already match the Primary Rig.".to_owned());
    }
    let mut store = open(&db_path()?)?;
    let v = patchpilot_local::golden::add_to_golden(
        &mut store,
        &this,
        &products,
        patchpilot_local::now(),
    )?;
    crate::compare::changed_here(&app, &store);
    Ok(v.version)
}

/// Bring over the chosen files (`root/rel` keys as listed) and every file
/// they need, from the Primary Rig or the linked machine `from`, then rescan.
#[tauri::command]
pub async fn bring_files(
    app: AppHandle,
    scanning: State<'_, Scanning>,
    keys: Vec<String>,
    from: Option<String>,
) -> Result<BringResult, String> {
    let rig = load_rig()?.ok_or("Link this machine first, so it can fetch the files.")?;
    let this = this_machine()?;
    let machine = open(&db_path()?)?.latest_manifest(&this).map_err(err)?;
    let Listed {
        source,
        files: list,
        ..
    } = list(&this, from.as_deref())?;
    let source = source.ok_or("Nothing to bring over from: make a Primary Rig first.")?;
    // Never quietly do nothing: a file asked for that isn't in the list is
    // either gone since this machine's last scan (bring it) or named with
    // the reason it can't come.
    let (_, profile) = profiles(&open(&db_path()?)?, &this, from.as_deref())?;
    let bring::Asked {
        files: list,
        keys,
        skipped,
        stale_scan,
    } = bring::asked_for(&source, &profile, machine.as_ref(), list, &keys);
    let chosen = bring::with_needs(&list, &keys);

    let mut result = BringResult {
        companions: chosen.iter().filter(|f| !keys.contains(&f.key())).count(),
        skipped,
        ..BringResult::default()
    };
    let mut fetched: BTreeMap<String, Vec<u8>> = BTreeMap::new();
    let mut bad = BTreeSet::new();
    let mut big = Vec::new();
    for f in &chosen {
        let bytes = if f.too_large {
            None
        } else {
            fetch_file(&rig, &f.hash).await?
        };
        match bytes {
            Some(bytes) => {
                fetched.insert(f.key(), bytes);
            }
            None if f.too_large => big.push((*f).clone()),
            None => {
                bad.insert(f.key());
                result.unavailable.push(f.rel.clone());
            }
        }
    }
    // Too big for the link: ask for them through the cloud folder, so the
    // files that need them can come now and work once they arrive.
    let asked = crate::transfer::request_big(&this, &big)?;
    for f in big {
        if asked {
            result.requested.push(f.rel);
        } else {
            bad.insert(f.key());
            result.unavailable.push(f.rel);
        }
    }
    // A script whose library didn't come would only fail when it runs.
    let held = bring::blocked(&list, &bad);

    // (root, app) to (rel, bytes) of each file to write there.
    let mut by_root: BTreeMap<(String, String), Vec<Fetched>> = BTreeMap::new();
    for f in chosen {
        if held.contains(&f.key()) {
            result.held_back.push(f.rel.clone());
            continue;
        }
        if let Some(bytes) = fetched.remove(&f.key()) {
            by_root
                .entry((f.root.clone(), f.app.clone()))
                .or_default()
                .push((f.rel.clone(), bytes));
        }
    }
    let from_name = if from.is_some() {
        source.machine.name.clone()
    } else {
        "the Primary Rig".to_owned()
    };
    // All or nothing: check every folder's drive has room before writing any.
    let bytes: u64 = by_root
        .values()
        .flatten()
        .map(|(_, b)| b.len() as u64)
        .sum();
    for (root, _) in by_root.keys() {
        if let Some(dir) = bring::root_dir(machine.as_ref(), root) {
            patchpilot_local::disks::room_for(&dir, bytes)?;
        }
    }
    let app_dir = app_dir()?;
    let blobs = app_dir.join("blobs");
    let mut store = open(&db_path()?)?;
    for ((root, app_name), files) in by_root {
        let dir = bring::root_dir(machine.as_ref(), &root).ok_or_else(|| {
            format!("Can't find {app_name}'s folder on this machine. Open {app_name} once, then try again.")
        })?;
        let files: Vec<Fetched> = match Os::current() {
            Some(os) => files
                .into_iter()
                .map(|(rel, bytes)| {
                    let bytes = bring::adapt_for_here(&source, &root, &rel, &dir, os, bytes);
                    (rel, bytes)
                })
                .collect(),
            None => files,
        };
        let label = format!(
            "Brought over {} {app_name} file{} from {from_name}",
            files.len(),
            if files.len() == 1 { "" } else { "s" }
        );
        let report = bring::write_files(
            &mut store,
            &blobs,
            &this,
            &label,
            &root,
            &dir,
            &files,
            patchpilot_local::now(),
        )?;
        result.written += report.written;
        result.backed_up += report.backed_up;
        result.same += report.same;
    }
    drop(store);

    // Rescan so Compare and this list show the new files at once, also when
    // nothing was written because the files were already here (the last scan
    // was older than them). If a scan is already running, the folder watcher
    // picks them up.
    if (result.written > 0 || result.same > 0 || stale_scan) && scanning.start() {
        let rescanned = tauri::async_runtime::spawn_blocking({
            let app = app.clone();
            move || crate::rig::rescan_quietly(&app)
        })
        .await;
        scanning.finish();
        rescanned.map_err(|e| e.to_string())??;
        let _ = app.emit("data-changed", ());
    }
    Ok(result)
}

/// What [`list`] found.
#[derive(Default)]
struct Listed {
    /// The manifest files come from.
    source: Option<Manifest>,
    /// What it has that this machine lacks or holds an older copy of.
    files: Vec<FileToBring>,
    /// On the Primary machine, what changed here after the Primary Rig.
    changed_here: Vec<FileToBring>,
    primary_here: bool,
    golden_version: Option<u32>,
}

/// The manifest files come from (the Primary Rig through this machine's
/// profile, or `from`'s latest scan) and what it has that this machine lacks.
/// On the Primary Rig's own machine, files changed here since are set apart:
/// they are newer than the Primary Rig's copies, not behind them.
fn list(this: &str, from: Option<&str>) -> Result<Listed, String> {
    let store = open(&db_path()?)?;
    let machine = store.latest_manifest(this).map_err(err)?;
    let golden = store.golden(None).map_err(err)?;
    let golden_version = golden.as_ref().map(|g| g.info.version);
    let primary_here = from.is_none()
        && golden
            .as_ref()
            .is_some_and(|g| g.info.source_machine_id.as_deref() == Some(this));
    let source = match from {
        Some(id) if id == this => return Err("That's this machine.".to_owned()),
        Some(id) => store.latest_manifest(id).map_err(err)?,
        None => golden.map(|g| g.manifest),
    };
    let Some(source) = source else {
        return Ok(Listed {
            golden_version,
            ..Listed::default()
        });
    };
    let (_, profile) = profiles(&store, this, from)?;
    let files = bring::files_to_bring(&source, &profile, machine.as_ref());
    let files = bring::drop_same_here(&source, machine.as_ref(), files);
    let (mut files, changed_here) = if primary_here {
        bring::split_changed_here(files)
    } else {
        (files, Vec::new())
    };
    if crate::transfer::cloud_name().is_some() {
        // Big files come through the cloud folder; only those too big even
        // for that can't arrive.
        let bad: BTreeSet<String> = files
            .iter()
            .filter(|f| f.too_large && !patchpilot_local::transfer::can_hand_off(f))
            .map(FileToBring::key)
            .collect();
        let blocked = bring::blocked(&files, &bad);
        for f in &mut files {
            f.incomplete = bad.contains(&f.key()) || blocked.contains(&f.key());
        }
    }
    Ok(Listed {
        source: Some(source),
        files,
        changed_here,
        primary_here,
        golden_version,
    })
}

/// What files come through, without and with what the user ignored here:
/// from the Primary Rig this machine's profile, from another machine all of it.
fn profiles(
    store: &Store,
    this: &str,
    from: Option<&str>,
) -> Result<(TargetProfile, TargetProfile), String> {
    let base = match from {
        Some(_) => TargetProfile::default(),
        None => store
            .machine_profile(this)
            .map_err(err)?
            .unwrap_or_default(),
    };
    let mut target = base.clone();
    target.rules.extend(store.ignore_rules(this).map_err(err)?);
    Ok((base, target))
}

type Fetched = (String, Vec<u8>);

/// Folders Patch Pilot puts files in that are links to places that no longer
/// exist (decision #146): files synced or brought over there have nowhere
/// to land. Empty before this machine's first scan.
#[tauri::command]
pub async fn dead_links() -> Result<Vec<patchpilot_local::dead_links::DeadLink>, String> {
    let db = db_path()?;
    if !db.exists() {
        return Ok(Vec::new());
    }
    let Ok(this) = this_machine() else {
        return Ok(Vec::new());
    };
    let path_map = match open(&db)?.machine(&this) {
        Ok(m) => m.path_map,
        Err(_) => return Ok(Vec::new()),
    };
    let dirs = patchpilot_local::dead_links::app_dirs(&path_map);
    Ok(patchpilot_local::dead_links::find(&dirs))
}

/// Replace these dead links with empty folders, then rescan so the files
/// meant for them are offered again and sync places them.
#[tauri::command]
pub async fn fix_dead_links(
    app: AppHandle,
    scanning: State<'_, Scanning>,
    paths: Vec<String>,
) -> Result<usize, String> {
    let fixed = patchpilot_local::dead_links::fix(&paths)?;
    if fixed > 0 && scanning.start() {
        let rescanned = tauri::async_runtime::spawn_blocking({
            let app = app.clone();
            move || crate::rig::rescan_quietly(&app)
        })
        .await;
        scanning.finish();
        rescanned.map_err(|e| e.to_string())??;
        let _ = app.emit("data-changed", ());
        crate::sync::nudge(&app);
    }
    Ok(fixed)
}
