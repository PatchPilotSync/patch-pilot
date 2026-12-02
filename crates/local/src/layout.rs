//! One folder in the cloud folder (decision #130): `Patch Pilot/Backup` and
//! `Patch Pilot/Transfers` instead of `Patch Pilot Backup` and `Patch Pilot
//! Transfers` side by side.
//!
//! Versions before this one only know the two old folders, and each machine
//! updates on its own, so the old folders stay in use until every linked
//! machine that backs up has said it knows the new place: each backup's
//! index carries [`ONE_FOLDER`] in `layout`, which older versions ignore.
//! A machine that isn't linked here counts too while its backups are
//! recent (a new machine restoring from a backup has nothing linked yet).
//! Then exactly one machine (the lowest machine ID of those ready) renames
//! the old folder into the new one, in one step on the same drive, so the
//! cloud app moves it instead of uploading it again, and the others follow
//! when the old folder is gone. Nothing is copied and nothing is deleted;
//! a rename that fails (a file in use) leaves everything where it was and
//! is tried again at the next backup.
//!
//! Which place a machine uses is kept with its settings ([`Layout`]), per
//! folder picked. Sync backends that keep their copy in app-data (GitHub,
//! the home network) keep the old name: nobody sees that folder.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::backup::{self, BackupSettings};
use crate::transfer::{self, TransferSettings};

/// The one folder Patch Pilot keeps inside the folder the user picked.
pub const PARENT: &str = "Patch Pilot";
pub const BACKUP: &str = "Backup";
pub const TRANSFERS: &str = "Transfers";
/// [`backup::Backup::layout`] from a version that knows the one folder.
pub const ONE_FOLDER: u32 = 2;
/// How long a machine waits for the cloud app to bring its own backups to
/// the new place after the old folder went, before starting there afresh.
const SETTLE_SECS: i64 = 15 * 60;
/// A machine that isn't linked and hasn't backed up for this long is taken
/// to be gone: its folder moves with the rest.
const RECENT_SECS: i64 = 30 * 24 * 60 * 60;
/// How long a machine waits for the one whose turn it is to move the
/// transfers before doing it itself.
const TAKEOVER_SECS: i64 = 24 * 60 * 60;
/// Files an OS leaves in a folder; they don't keep an emptied one.
const OS_FILES: [&str; 3] = [".DS_Store", "desktop.ini", "Thumbs.db"];

/// Which place this machine uses in one folder it picked. Kept in its
/// backup or transfer settings.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Layout {
    /// The folder picked that this is about; another folder starts over.
    pub folder: PathBuf,
    /// `Patch Pilot/Backup` (or `/Transfers`) is in use.
    #[serde(default)]
    pub one_folder: bool,
    /// This machine has backups in the old folder: when that goes, they are
    /// on their way to the new one.
    #[serde(default)]
    pub moving: bool,
    /// For backups: when the old folder was first seen gone with this
    /// machine's backups not at the new place yet. For transfers: when
    /// every machine was first seen ready with another one due to move.
    #[serde(default)]
    pub waiting_since: Option<i64>,
}

pub fn new_backup(folder: &Path) -> PathBuf {
    folder.join(PARENT).join(BACKUP)
}

pub fn new_transfers(folder: &Path) -> PathBuf {
    folder.join(PARENT).join(TRANSFERS)
}

/// The folder in use inside `folder`: the new one once this machine uses it
/// or when there's no old one; `None` while this machine's backups are on
/// their way from the old to the new.
pub(crate) fn dir(
    folder: &Path,
    layout: Option<&Layout>,
    old_name: &str,
    new: PathBuf,
) -> Option<PathBuf> {
    let layout = layout.filter(|l| l.folder == folder);
    let old = folder.join(old_name);
    if layout.is_some_and(|l| l.one_folder) {
        Some(new)
    } else if old.is_dir() {
        Some(old)
    } else if layout.is_some_and(|l| l.moving) {
        None
    } else {
        Some(new)
    }
}

/// What the linked machines' backups say about moving to the one folder.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Rig {
    /// Machines whose newest backup came from an older Patch Pilot (or
    /// can't be read yet), by name: linked ones, and others seen lately.
    pub waiting: Vec<String>,
    /// Nothing to wait for, and this machine is the one that moves folders.
    pub mover: bool,
}

/// Read `dir` (a backup folder, old or new) for [`Rig`]: `this` and
/// `linked` are machine IDs.
pub fn rig(dir: &Path, this: &str, linked: &BTreeSet<String>, now: i64) -> Rig {
    let mut waiting = Vec::new();
    let mut lowest = this.to_owned();
    for folder in backup::subdirs(dir) {
        let name = || {
            folder
                .file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        };
        match backup::latest_head(&folder) {
            Some(head) if head.machine_id == this => {}
            Some(head) => {
                let recent = now - head.made_at < RECENT_SECS;
                if head.layout >= ONE_FOLDER {
                    if recent && head.machine_id < lowest {
                        lowest = head.machine_id;
                    }
                } else if recent || linked.contains(&head.machine_id) {
                    waiting.push(head.machine_name);
                }
            }
            // Backups that can't be read yet (still downloading): whose
            // they are isn't known, so nothing moves.
            None if !backup::stamps(&folder).is_empty() => waiting.push(name()),
            None => {}
        }
    }
    Rig {
        mover: waiting.is_empty() && lowest == this,
        waiting,
    }
}

/// Whether the machine `this` has backups in `dir`.
fn has_folder(dir: &Path, this: &str) -> bool {
    backup::subdirs(dir)
        .iter()
        .any(|f| backup::latest_head(f).is_some_and(|h| h.machine_id == this))
}

fn internal(service: Option<&str>) -> bool {
    matches!(
        service,
        Some(crate::github::SERVICE) | Some(crate::lan::SERVICE)
    )
}

/// Whether backups in `settings` go to a folder the user sees (a cloud
/// folder or one they picked), which is where the one folder applies.
pub(crate) fn applies(settings: &BackupSettings) -> bool {
    !internal(settings.service.as_deref())
}

/// Work out which backup folder this machine (`this`) uses, moving the old
/// one into the one folder when every linked machine (`linked`, by ID) is
/// ready and it's this machine's job. Returns the linked machines being
/// waited for, by name. `before_move` runs just before a rename, to let go
/// of the folder (watchers); false puts the move off (the folder is being
/// read or written right now).
pub fn settle_backup(
    settings: &mut BackupSettings,
    this: &str,
    linked: &BTreeSet<String>,
    now: i64,
    before_move: &mut dyn FnMut() -> bool,
) -> Result<Vec<String>, String> {
    let Some(folder) = settings.folder.clone().filter(|f| f.is_dir()) else {
        return Ok(Vec::new());
    };
    if !applies(settings) {
        settings.layout = None;
        return Ok(Vec::new());
    }
    let mut layout = settings
        .layout
        .take()
        .filter(|l| l.folder == folder)
        .unwrap_or_else(|| Layout {
            folder: folder.clone(),
            ..Layout::default()
        });
    let result = settle_backup_in(&folder, &mut layout, this, linked, now, before_move);
    settings.layout = Some(layout);
    result
}

fn settle_backup_in(
    folder: &Path,
    layout: &mut Layout,
    this: &str,
    linked: &BTreeSet<String>,
    now: i64,
    before_move: &mut dyn FnMut() -> bool,
) -> Result<Vec<String>, String> {
    if layout.one_folder {
        return Ok(Vec::new());
    }
    let old = folder.join(backup::FOLDER_NAME);
    let new = new_backup(folder);
    let done = |layout: &mut Layout| {
        layout.one_folder = true;
        layout.moving = false;
        layout.waiting_since = None;
    };
    if !old.is_dir() {
        // A linked machine moved it. A cloud app that brings the new folder
        // down in pieces may not have this machine's backups there yet:
        // backing up now would start a second copy of them.
        if layout.moving && new.is_dir() && !has_folder(&new, this) {
            let since = *layout.waiting_since.get_or_insert(now);
            if now - since < SETTLE_SECS {
                return Ok(Vec::new());
            }
        }
        done(layout);
        return Ok(Vec::new());
    }
    layout.waiting_since = None;
    let here = has_folder(&old, this);
    layout.moving = here;
    if !here && new.is_dir() && has_folder(&new, this) {
        // Moved already; an older Patch Pilot made the old folder again.
        done(layout);
        return Ok(Vec::new());
    }
    let rig = rig(&old, this, linked, now);
    if !rig.mover {
        return Ok(rig.waiting);
    }
    if !before_move() {
        return Ok(Vec::new());
    }
    move_all(&old, &new)?;
    done(layout);
    Ok(Vec::new())
}

/// Work out which transfer folder this machine uses, and tidy the picked
/// folder. The old transfers folder moves into the one folder when `rig`
/// (from this machine's backups, wherever they are kept; only asked for
/// when there's something to move) says every linked machine is ready and
/// it's this machine's turn; without backups there's no telling, and an old
/// folder stays.
///
/// A `Patch Pilot Backup` left beside the transfers from before this
/// machine's backups (`backups`) went somewhere else (GitHub, the home
/// network, another folder) joins the one folder too, as `Patch
/// Pilot/Backup`, once the transfers are there and nothing has backed up
/// into it for a month.
pub fn settle_transfers(
    settings: &mut TransferSettings,
    backups: &BackupSettings,
    rig: &mut dyn FnMut() -> Option<Rig>,
    now: i64,
    before_move: &mut dyn FnMut() -> bool,
) -> Result<(), String> {
    let Some(folder) = settings.folder.clone().filter(|f| f.is_dir()) else {
        return Ok(());
    };
    let mut layout = settings
        .layout
        .take()
        .filter(|l| l.folder == folder)
        .unwrap_or_else(|| Layout {
            folder: folder.clone(),
            ..Layout::default()
        });
    let result = settle_transfers_in(&folder, &mut layout, backups, rig, now, before_move);
    settings.layout = Some(layout);
    result
}

fn settle_transfers_in(
    folder: &Path,
    layout: &mut Layout,
    backups: &BackupSettings,
    rig: &mut dyn FnMut() -> Option<Rig>,
    now: i64,
    before_move: &mut dyn FnMut() -> bool,
) -> Result<(), String> {
    let old = folder.join(transfer::FOLDER_NAME);
    let left = left_backup(folder, backups, now);
    if !old.is_dir() {
        layout.one_folder = true;
        if left.is_none() {
            layout.waiting_since = None;
            return Ok(());
        }
    }
    let Some(rig) = rig() else {
        layout.waiting_since = None;
        return Ok(());
    };
    if !my_turn(&rig, &mut layout.waiting_since, now) {
        return Ok(());
    }
    // Also an old folder made again since (a file sent while the folders
    // were moving): what's in it joins the new one.
    if old.is_dir() {
        if !before_move() {
            return Ok(());
        }
        move_all(&old, &new_transfers(folder))?;
        layout.one_folder = true;
    }
    if let Some(left) = left {
        move_all(&left, &new_backup(folder))?;
    }
    layout.waiting_since = None;
    Ok(())
}

/// Whether this machine moves folders now: when nothing is waited for and
/// it's the one that moves, or the one that moves hasn't for a day (it may
/// be off, or not use this folder). `since` keeps when the wait began.
fn my_turn(rig: &Rig, since: &mut Option<i64>, now: i64) -> bool {
    if !rig.waiting.is_empty() {
        *since = None;
        return false;
    }
    rig.mover || now - *since.get_or_insert(now) >= TAKEOVER_SECS
}

/// A `Patch Pilot Backup` in `folder` (the transfers' folder) that this
/// machine's backups don't use and nothing has backed up into for a month.
fn left_backup(folder: &Path, backups: &BackupSettings, now: i64) -> Option<PathBuf> {
    let old = folder.join(backup::FOLDER_NAME);
    // The folder backups go to (a GitHub or home-network copy in app-data
    // too, whose `Patch Pilot Backup` is live) is never a leftover.
    let in_use = backups.folder.as_deref() == Some(folder);
    if in_use || !old.is_dir() {
        return None;
    }
    // Stamps are UTC times that sort as text.
    let cutoff = backup::stamp(now - RECENT_SECS);
    let recent = backup::subdirs(&old)
        .iter()
        .any(|f| backup::stamps(f).pop().is_some_and(|s| s >= cutoff));
    (!recent).then_some(old)
}

/// Rename `old` to `new`. If `new` is already there, each thing in `old`
/// moves into it unless `new` has one of that name, which stays where it
/// is; `old` goes once it's empty. Renames only: nothing is copied,
/// overwritten or deleted (but the files an OS leaves in an empty folder).
fn move_all(old: &Path, new: &Path) -> Result<(), String> {
    let failed = |p: &Path, e: std::io::Error| format!("{}: {e}", p.display());
    if !new.exists() {
        let parent = new.parent().ok_or("no parent folder")?;
        std::fs::create_dir_all(parent).map_err(|e| failed(parent, e))?;
        return rename(old, new).map_err(|e| failed(old, e));
    }
    let entries: Vec<PathBuf> = std::fs::read_dir(old)
        .map_err(|e| failed(old, e))?
        .flatten()
        .map(|e| e.path())
        .collect();
    let mut left = false;
    for from in entries {
        let Some(name) = from.file_name() else {
            continue;
        };
        let to = new.join(name);
        if to.exists() {
            left |= !OS_FILES.iter().any(|f| name == *f);
        } else {
            rename(&from, &to).map_err(|e| failed(&from, e))?;
        }
    }
    if !left {
        for f in OS_FILES {
            let _ = std::fs::remove_file(old.join(f));
        }
        let _ = std::fs::remove_dir(old);
    }
    Ok(())
}

/// `std::fs::rename`, tried again shortly if it's refused: on Windows a
/// folder can't be renamed while something has a file in it open without
/// sharing (a sync app mid-upload, a watcher still letting go).
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    let mut tries = 0;
    loop {
        match std::fs::rename(from, to) {
            Err(e) if tries < 3 && e.kind() == std::io::ErrorKind::PermissionDenied => {
                tries += 1;
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            done => return done,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PC: &str = "aaa-pc";
    const MAC: &str = "bbb-mac";
    /// Now, in the tests: long enough after 0 for a backup then to be old.
    const NOW: i64 = 10 * RECENT_SECS;

    /// A machine folder with one backup index, as `back_up` writes it.
    fn machine(dir: &Path, folder: &str, id: &str, layout: Option<u32>) {
        machine_at(dir, folder, id, layout, NOW);
    }

    fn machine_at(dir: &Path, folder: &str, id: &str, layout: Option<u32>, made_at: i64) {
        let stamp = backup::stamp(made_at);
        let scan = patchpilot_core::Manifest::new(
            patchpilot_core::MachineInfo {
                id: id.into(),
                name: folder.into(),
                os: patchpilot_core::Os::Windows,
                os_version: None,
                arch: patchpilot_core::Arch::X86_64,
                path_map: patchpilot_core::PathMap::new(patchpilot_core::Os::Windows),
                disks: Vec::new(),
            },
            0,
        );
        let backup = backup::Backup {
            format: backup::FORMAT_VERSION,
            made_at,
            stamp: stamp.clone(),
            machine_id: id.into(),
            machine_name: folder.into(),
            os: patchpilot_core::Os::Windows,
            files: Vec::new(),
            scan,
            not_synced: Vec::new(),
            times: true,
            layout: 0,
            folder: PathBuf::new(),
        };
        let mut json = serde_json::to_value(&backup).unwrap();
        // An older Patch Pilot's index has no `layout` at all.
        match layout {
            Some(l) => json["layout"] = l.into(),
            None => drop(json.as_object_mut().unwrap().remove("layout")),
        }
        let backups = dir.join(folder).join("Backups");
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::write(backups.join(format!("{stamp}.json")), json.to_string()).unwrap();
        std::fs::create_dir_all(dir.join(folder).join("Files/Reaper")).unwrap();
        std::fs::write(dir.join(folder).join("Files/Reaper/a.txt"), folder).unwrap();
    }

    fn settings(folder: &Path) -> BackupSettings {
        BackupSettings {
            service: Some("dropbox".into()),
            folder: Some(folder.to_owned()),
            ..BackupSettings::default()
        }
    }

    fn linked() -> BTreeSet<String> {
        [PC.to_owned(), MAC.to_owned()].into()
    }

    fn settle(s: &mut BackupSettings, this: &str, after: i64) -> Vec<String> {
        settle_backup(s, this, &linked(), NOW + after, &mut || true).unwrap()
    }

    #[test]
    fn a_fresh_folder_starts_in_the_one_folder() {
        let tmp = tempfile::tempdir().unwrap();
        let mut s = settings(tmp.path());
        assert_eq!(
            backup::backup_dir(&s),
            Some(tmp.path().join("Patch Pilot").join("Backup"))
        );
        assert!(settle(&mut s, PC, 0).is_empty());
        assert!(s.layout.as_ref().unwrap().one_folder);
        assert_eq!(backup::backup_dir(&s), Some(new_backup(tmp.path())));
    }

    #[test]
    fn waits_for_a_linked_machine_on_an_older_version() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(backup::FOLDER_NAME);
        machine(&old, "Studio PC", PC, Some(ONE_FOLDER));
        machine(&old, "MacBook", MAC, None);
        let mut s = settings(tmp.path());
        assert_eq!(settle(&mut s, PC, 0), ["MacBook"]);
        assert_eq!(backup::backup_dir(&s), Some(old.clone()));
        assert!(!tmp.path().join(PARENT).exists());
        // The Mac, once updated but before its first backup since, waits
        // for nobody, but the PC (lower ID) is the one that moves.
        let mut mac = settings(tmp.path());
        assert!(settle(&mut mac, MAC, 0).is_empty());
        assert_eq!(backup::backup_dir(&mac), Some(old.clone()));
        assert!(old.is_dir());
    }

    #[test]
    fn one_machine_moves_everything_and_the_other_follows() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(backup::FOLDER_NAME);
        machine(&old, "Studio PC", PC, Some(ONE_FOLDER));
        machine(&old, "MacBook", MAC, Some(ONE_FOLDER));
        machine_at(&old, "Old laptop", "zzz-unlinked", None, 0);
        let mut mac = settings(tmp.path());
        assert!(settle(&mut mac, MAC, 0).is_empty());
        assert!(old.is_dir(), "the Mac isn't the one that moves");
        assert!(mac.layout.as_ref().unwrap().moving);

        let mut pc = settings(tmp.path());
        settle_backup(&mut pc, PC, &linked(), NOW, &mut || false).unwrap();
        assert!(old.is_dir(), "put off while the folder is busy");
        let mut let_go = 0;
        settle_backup(&mut pc, PC, &linked(), NOW, &mut || {
            let_go += 1;
            true
        })
        .unwrap();
        assert_eq!(let_go, 1);
        let new = new_backup(tmp.path());
        assert!(!old.exists());
        for folder in ["Studio PC", "MacBook", "Old laptop"] {
            assert_eq!(
                std::fs::read_to_string(new.join(folder).join("Files/Reaper/a.txt")).unwrap(),
                folder
            );
        }
        assert_eq!(backup::backup_dir(&pc), Some(new.clone()));

        // The Mac's settings still say "old"; the old folder is gone and
        // its backups are at the new place, so it follows.
        assert_eq!(backup::backup_dir(&mac), None);
        assert!(settle(&mut mac, MAC, 10).is_empty());
        assert_eq!(backup::backup_dir(&mac), Some(new));
        assert!(!old.exists());
    }

    #[test]
    fn waits_while_its_own_backups_are_still_arriving() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(backup::FOLDER_NAME);
        machine(&old, "Studio PC", PC, Some(ONE_FOLDER));
        machine(&old, "MacBook", MAC, Some(ONE_FOLDER));
        let mut mac = settings(tmp.path());
        settle(&mut mac, MAC, 0);
        // The cloud app took the old folder away and has only brought the
        // PC's backups to the new place so far.
        let new = new_backup(tmp.path());
        std::fs::create_dir_all(&new).unwrap();
        std::fs::rename(old.join("Studio PC"), new.join("Studio PC")).unwrap();
        let parked = tmp.path().join("parked");
        std::fs::rename(&old, &parked).unwrap();
        settle(&mut mac, MAC, 100);
        assert_eq!(backup::backup_dir(&mac), None, "no second copy is started");
        settle(&mut mac, MAC, 200);
        assert_eq!(backup::backup_dir(&mac), None);
        // They arrive.
        std::fs::rename(parked.join("MacBook"), new.join("MacBook")).unwrap();
        settle(&mut mac, MAC, 300);
        assert_eq!(backup::backup_dir(&mac), Some(new.clone()));

        // If they never arrive (deleted by hand), it starts there afresh.
        let mut pc = settings(tmp.path());
        pc.layout = Some(Layout {
            folder: tmp.path().to_owned(),
            moving: true,
            ..Layout::default()
        });
        std::fs::remove_dir_all(new.join("Studio PC")).unwrap();
        settle(&mut pc, PC, 1000);
        assert_eq!(backup::backup_dir(&pc), None);
        settle(&mut pc, PC, 1000 + SETTLE_SECS);
        assert_eq!(backup::backup_dir(&pc), Some(new));
    }

    #[test]
    fn an_unreadable_backup_holds_the_move() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(backup::FOLDER_NAME);
        machine(&old, "Studio PC", PC, Some(ONE_FOLDER));
        let backups = old.join("MacBook").join("Backups");
        std::fs::create_dir_all(&backups).unwrap();
        std::fs::write(backups.join("2026-12-01 10.00.00.json"), "{").unwrap();
        let mut s = settings(tmp.path());
        assert_eq!(settle(&mut s, PC, 0), ["MacBook"]);
        assert!(old.is_dir());
    }

    #[test]
    fn an_old_folder_made_again_joins_the_new_one() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(backup::FOLDER_NAME);
        let new = new_backup(tmp.path());
        machine(&new, "Studio PC", PC, Some(ONE_FOLDER));
        machine(&old, "MacBook", MAC, None);
        std::fs::write(old.join(".DS_Store"), "").unwrap();
        // The PC is at the new place and stays there.
        let mut pc = settings(tmp.path());
        assert!(settle(&mut pc, PC, 0).is_empty());
        assert_eq!(backup::backup_dir(&pc), Some(new.clone()));
        assert!(old.join("MacBook").is_dir());
        // The Mac, updated, brings its own folder over.
        let mut mac = settings(tmp.path());
        assert!(settle(&mut mac, MAC, 0).is_empty());
        assert_eq!(backup::backup_dir(&mac), Some(new.clone()));
        assert!(new.join("MacBook/Files/Reaper/a.txt").is_file());
        assert!(new.join("Studio PC/Files/Reaper/a.txt").is_file());
        assert!(!old.exists());
    }

    #[test]
    fn a_folder_of_the_same_name_is_never_overwritten() {
        let tmp = tempfile::tempdir().unwrap();
        let (old, new) = (tmp.path().join("old"), tmp.path().join("new"));
        std::fs::create_dir_all(old.join("A")).unwrap();
        std::fs::create_dir_all(old.join("B")).unwrap();
        std::fs::write(old.join("A/old.txt"), "old").unwrap();
        std::fs::create_dir_all(new.join("A")).unwrap();
        std::fs::write(new.join("A/new.txt"), "new").unwrap();
        move_all(&old, &new).unwrap();
        assert!(new.join("B").is_dir());
        assert!(new.join("A/new.txt").is_file());
        assert!(old.join("A/old.txt").is_file(), "left where it was");
    }

    #[test]
    fn another_folder_or_backend_starts_over() {
        let tmp = tempfile::tempdir().unwrap();
        let (a, b) = (tmp.path().join("a"), tmp.path().join("b"));
        std::fs::create_dir_all(&a).unwrap();
        machine(&b.join(backup::FOLDER_NAME), "MacBook", MAC, None);
        let mut s = settings(&a);
        settle(&mut s, PC, 0);
        assert_eq!(backup::backup_dir(&s), Some(new_backup(&a)));
        s.folder = Some(b.clone());
        assert_eq!(
            backup::backup_dir(&s),
            Some(b.join(backup::FOLDER_NAME)),
            "the other folder's own state decides"
        );
        // GitHub and the home network keep their copy in app-data, under
        // the old name.
        s.service = Some(crate::github::SERVICE.into());
        s.folder = Some(a.clone());
        assert_eq!(backup::backup_dir(&s), Some(a.join(backup::FOLDER_NAME)));
        settle(&mut s, PC, 0);
        assert_eq!(s.layout, None);
    }

    const READY: Rig = Rig {
        waiting: Vec::new(),
        mover: true,
    };

    fn transfers(folder: &Path) -> TransferSettings {
        TransferSettings {
            service: Some("dropbox".into()),
            folder: Some(folder.to_owned()),
            layout: None,
        }
    }

    /// Settle the transfers of a machine whose backups go to GitHub.
    fn settle_t(t: &mut TransferSettings, rig: Option<Rig>, now: i64) {
        let backups = BackupSettings {
            service: Some(crate::github::SERVICE.into()),
            folder: Some(PathBuf::from("app-data/GitHub")),
            ..BackupSettings::default()
        };
        settle_transfers(t, &backups, &mut || rig.clone(), now, &mut || true).unwrap();
    }

    #[test]
    fn transfers_follow_the_rig() {
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(transfer::FOLDER_NAME);
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("0123456789abcdef-Huge.ffp"), "big").unwrap();
        let mut t = transfers(tmp.path());
        // No backups to tell from, or a machine not ready: it stays.
        settle_t(&mut t, None, NOW);
        let waiting = Rig {
            waiting: vec!["MacBook".into()],
            mover: false,
        };
        settle_t(&mut t, Some(waiting), NOW);
        assert_eq!(transfer::transfer_dir(&t), Some(old.clone()));
        // Ready, and this machine moves.
        settle_t(&mut t, Some(READY), NOW);
        let new = new_transfers(tmp.path());
        assert_eq!(transfer::transfer_dir(&t), Some(new.clone()));
        assert_eq!(
            std::fs::read_to_string(new.join("0123456789abcdef-Huge.ffp")).unwrap(),
            "big"
        );
        assert!(!old.exists());
        // A file that landed in an old folder made again joins the rest.
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("fedcba9876543210-Late.ffp"), "late").unwrap();
        settle_t(&mut t, Some(READY), NOW);
        assert!(new.join("fedcba9876543210-Late.ffp").is_file());
        assert!(!old.exists());
        assert_eq!(transfer::transfer_dir(&t), Some(new.clone()));
        // A machine that finds the old folder gone uses the new one.
        let mut other = transfers(tmp.path());
        assert_eq!(transfer::transfer_dir(&other), Some(new.clone()));
        settle_transfers(
            &mut other,
            &BackupSettings::default(),
            &mut || panic!("no old folder"),
            NOW,
            &mut || true,
        )
        .unwrap();
        assert!(other.layout.unwrap().one_folder);
    }

    #[test]
    fn a_machine_takes_over_when_the_one_due_to_move_doesnt() {
        // The machine with the lowest ID may be off, or not use this folder.
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(transfer::FOLDER_NAME);
        std::fs::create_dir_all(&old).unwrap();
        let mut t = transfers(tmp.path());
        let not_mine = Rig::default();
        settle_t(&mut t, Some(not_mine.clone()), NOW);
        settle_t(&mut t, Some(not_mine.clone()), NOW + TAKEOVER_SECS - 1);
        assert!(old.is_dir());
        // A machine that stops being ready starts the wait over.
        let waiting = Rig {
            waiting: vec!["MacBook".into()],
            mover: false,
        };
        settle_t(&mut t, Some(waiting), NOW + TAKEOVER_SECS);
        settle_t(&mut t, Some(not_mine.clone()), NOW + TAKEOVER_SECS + 1);
        assert!(old.is_dir());
        settle_t(&mut t, Some(not_mine), NOW + 2 * TAKEOVER_SECS + 1);
        assert!(!old.exists());
        assert_eq!(transfer::transfer_dir(&t), Some(new_transfers(tmp.path())));
    }

    #[test]
    fn a_backup_folder_left_beside_the_transfers_joins_them() {
        let tmp = tempfile::tempdir().unwrap();
        let cloud = tmp.path().join("Dropbox");
        let old = cloud.join(backup::FOLDER_NAME);
        // Backups went to GitHub a while ago; Dropbox still has the old ones.
        machine_at(&old, "Studio PC", PC, None, RECENT_SECS);
        std::fs::create_dir_all(cloud.join(transfer::FOLDER_NAME)).unwrap();
        let mut t = transfers(&cloud);
        // Not while a linked machine isn't ready.
        settle_t(&mut t, None, NOW);
        settle_t(
            &mut t,
            Some(Rig {
                waiting: vec!["MacBook".into()],
                mover: false,
            }),
            NOW,
        );
        assert!(old.is_dir() && !cloud.join(PARENT).exists());
        // Not while something still backs up into it: only the transfers go.
        settle_t(&mut t, Some(READY), 2 * RECENT_SECS - 60);
        assert!(new_transfers(&cloud).is_dir());
        assert!(old.is_dir());
        // Not when this machine's backups are in that folder: they move
        // with `settle_backup`.
        settle_transfers(
            &mut t,
            &settings(&cloud),
            &mut || Some(READY),
            NOW,
            &mut || true,
        )
        .unwrap();
        assert!(old.is_dir());
        // Nor when it's the GitHub copy in app-data, with transfers there too.
        let github = BackupSettings {
            service: Some(crate::github::SERVICE.into()),
            ..settings(&cloud)
        };
        settle_transfers(&mut t, &github, &mut || Some(READY), NOW, &mut || true).unwrap();
        assert!(old.is_dir());

        settle_t(&mut t, Some(READY), NOW);
        assert!(!old.exists());
        assert!(
            new_backup(&cloud)
                .join("Studio PC/Files/Reaper/a.txt")
                .is_file()
        );
        assert!(new_transfers(&cloud).is_dir());
        // Nothing left to do: the rig isn't even read.
        settle_transfers(
            &mut t,
            &BackupSettings::default(),
            &mut || panic!("nothing left"),
            NOW,
            &mut || true,
        )
        .unwrap();
    }

    #[test]
    fn the_lowest_ready_machine_moves() {
        let tmp = tempfile::tempdir().unwrap();
        let dir = tmp.path();
        machine(dir, "Studio PC", PC, Some(ONE_FOLDER));
        machine(dir, "MacBook", MAC, Some(ONE_FOLDER));
        assert!(rig(dir, PC, &linked(), NOW).mover);
        assert!(!rig(dir, MAC, &linked(), NOW).mover);
        // A machine that isn't linked and hasn't backed up in a long time
        // doesn't count either way.
        machine_at(dir, "Gone", "000-gone", Some(ONE_FOLDER), 0);
        machine_at(dir, "Stale", "001-stale", None, 0);
        assert_eq!(
            rig(dir, PC, &linked(), NOW),
            Rig {
                waiting: Vec::new(),
                mover: true
            }
        );
    }

    #[test]
    fn a_machine_not_linked_here_counts_while_its_backups_are_recent() {
        // A new machine restoring from a backup has nothing linked yet: it
        // mustn't move folders a machine on an older version still uses.
        let tmp = tempfile::tempdir().unwrap();
        let old = tmp.path().join(backup::FOLDER_NAME);
        machine(&old, "MacBook", MAC, None);
        let mut s = settings(tmp.path());
        let waiting =
            settle_backup(&mut s, "ccc-new", &BTreeSet::new(), NOW, &mut || true).unwrap();
        assert_eq!(waiting, ["MacBook"]);
        assert_eq!(backup::backup_dir(&s), Some(old.clone()));
        // And of two ready machines that don't know each other, one moves.
        machine(&old, "MacBook", MAC, Some(ONE_FOLDER));
        assert!(!rig(&old, "ccc-new", &BTreeSet::new(), NOW).mover);
        assert!(rig(&old, "aaa-new", &BTreeSet::new(), NOW).mover);
        // A linked machine on an older version is waited for however long
        // ago it backed up.
        let long_ago = tmp.path().join("long ago");
        machine_at(&long_ago, "MacBook", MAC, None, 0);
        assert_eq!(rig(&long_ago, PC, &linked(), NOW).waiting, ["MacBook"]);
        assert!(rig(&long_ago, PC, &BTreeSet::new(), NOW).waiting.is_empty());
    }
}
