//! Dead folder links (decision #151): a folder Patch Pilot puts files in, or
//! one of the folders right inside it, that is a link to a place that no
//! longer exists. On Joshua's Mac, Reaper's Scripts, ColorThemes, FXChains,
//! TrackTemplates and ProjectTemplates were links into a Dropbox folder that
//! had gone, so scans found nothing there and every file synced to them had
//! nowhere to land. Fixing one replaces the link with an empty real folder:
//! the link points at nothing, so nothing is lost, and the files then come
//! back through Bring over and Keep files in sync.

use std::path::{Path, PathBuf};

use patchpilot_core::PathMap;
use serde::Serialize;

use crate::bring::SHARED_ROOTS;

/// A link to a folder that doesn't exist. Mirrored in `app/src/api.ts`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct DeadLink {
    /// The app whose folder it is: "Reaper".
    pub app: String,
    /// The link itself.
    pub path: String,
    /// Where it points, as the link spells it.
    pub target: String,
}

/// Whether `path` is a link whose target is missing (not a link to a file,
/// which is someone's choice, and not a working link).
fn is_dead(path: &Path) -> bool {
    std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
        && std::fs::metadata(path).is_err()
}

fn dead_link(app: &str, path: &Path) -> Option<DeadLink> {
    is_dead(path).then(|| DeadLink {
        app: app.to_owned(),
        path: path.display().to_string(),
        target: std::fs::read_link(path)
            .map(|t| t.display().to_string())
            .unwrap_or_default(),
    })
}

/// The dead links among `dirs` (an app and its folder) and the entries
/// right inside each, sorted by path.
pub fn find(dirs: &[(&str, PathBuf)]) -> Vec<DeadLink> {
    let mut out = Vec::new();
    for (app, dir) in dirs {
        if let Some(d) = dead_link(app, dir) {
            out.push(d);
            continue;
        }
        let Ok(entries) = std::fs::read_dir(dir) else {
            continue;
        };
        out.extend(entries.flatten().filter_map(|e| dead_link(app, &e.path())));
    }
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out.dedup_by(|a, b| a.path == b.path);
    out
}

/// The folders of every app Bring over writes to on this machine (not the
/// plug-in preset folders, which belong to each vendor), from its path map
/// or the app's usual place.
pub fn app_dirs(path_map: &PathMap) -> Vec<(&'static str, PathBuf)> {
    SHARED_ROOTS
        .iter()
        .filter(|r| r.root != patchpilot_parity::presets::ROOT_PREFIX)
        .filter_map(|r| {
            let dir = path_map
                .roots
                .get(r.root)
                .map(PathBuf::from)
                .or_else(|| (r.default_dir)())?;
            Some((r.app, dir))
        })
        .collect()
}

/// Replace each of `paths` that is still a dead link with an empty folder.
/// Paths that are anything else now are left alone. Returns how many were
/// replaced.
pub fn fix(paths: &[String]) -> Result<usize, String> {
    let mut fixed = 0;
    for p in paths {
        let path = Path::new(p);
        if !is_dead(path) {
            continue;
        }
        std::fs::remove_file(path)
            .or_else(|_| std::fs::remove_dir(path))
            .map_err(|e| format!("Couldn't remove the link {p}: {e}"))?;
        std::fs::create_dir(path).map_err(|e| format!("Couldn't make the folder {p}: {e}"))?;
        fixed += 1;
    }
    Ok(fixed)
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    #[test]
    fn dead_links_are_found_and_replaced_with_folders() {
        let tmp = tempfile::tempdir().unwrap();
        let reaper = tmp.path().join("REAPER");
        std::fs::create_dir(&reaper).unwrap();
        let elsewhere = tmp.path().join("Dropbox");
        std::fs::create_dir_all(elsewhere.join("FXChains")).unwrap();
        std::fs::write(elsewhere.join("notes.txt"), "x").unwrap();
        // Dead, working, a link to a file, and a real folder.
        symlink(elsewhere.join("Scripts"), reaper.join("Scripts")).unwrap();
        symlink(elsewhere.join("FXChains"), reaper.join("FXChains")).unwrap();
        symlink(elsewhere.join("notes.txt"), reaper.join("notes.txt")).unwrap();
        std::fs::create_dir(reaper.join("Effects")).unwrap();
        // A dead link for the whole folder of another app.
        let live = tmp.path().join("User Library");
        symlink(elsewhere.join("Live"), &live).unwrap();

        let dead = find(&[("Reaper", reaper.clone()), ("Ableton", live.clone())]);
        let got: Vec<_> = dead
            .iter()
            .map(|d| (d.app.as_str(), d.path.clone()))
            .collect();
        assert_eq!(
            got,
            [
                ("Reaper", reaper.join("Scripts").display().to_string()),
                ("Ableton", live.display().to_string()),
            ]
        );
        assert_eq!(
            dead[0].target,
            elsewhere.join("Scripts").display().to_string()
        );

        let paths: Vec<String> = dead.iter().map(|d| d.path.clone()).collect();
        // A path that became something else since is left alone.
        let extra = reaper.join("Effects").display().to_string();
        assert_eq!(fix(&[paths.clone(), vec![extra]].concat()).unwrap(), 2);
        assert!(reaper.join("Scripts").is_dir() && !reaper.join("Scripts").is_symlink());
        assert!(live.is_dir() && !live.is_symlink());
        assert!(reaper.join("FXChains").is_symlink(), "working link kept");
        assert!(find(&[("Reaper", reaper), ("Ableton", live)]).is_empty());
        // Nothing to do the second time.
        assert_eq!(fix(&paths).unwrap(), 0);
    }
}
