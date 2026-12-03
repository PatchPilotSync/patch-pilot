//! "Propose to Primary Rig" and drift alerts on this machine (M9): add a
//! suggestion from any machine to the Primary Rig, ignore one, and work out
//! which alerts are new. The file of what the user was last told lives in
//! app-data, never in user folders.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use patchpilot_core::GoldenVersionInfo;
use patchpilot_parity::{Alert, Observed, Seen, compare, propose_to_golden, suggestion_key};
use patchpilot_store::Store;

const SEEN_FILE: &str = "alerts-seen.json";
const OFF_FILE: &str = "drift-alerts-off";

/// Add `products` (IDs) from `machine_id`'s latest scan to a new Primary Rig
/// version, noting where they came from. The Primary machine stays the one
/// the Primary Rig was made from: adding a plug-in from another machine
/// doesn't make that machine the Primary one (decision #126).
pub fn add_to_golden(
    store: &mut Store,
    machine_id: &str,
    products: &[String],
    now: i64,
) -> Result<GoldenVersionInfo, String> {
    let golden = store
        .golden(None)
        .map_err(err)?
        .ok_or("there's no Primary Rig yet")?;
    let scan = store
        .latest_manifest(machine_id)
        .map_err(err)?
        .ok_or("no saved scan of that machine")?;
    let next = propose_to_golden(&golden.manifest, &scan, products).map_err(|e| e.to_string())?;
    let what = match products {
        [one] => scan
            .products
            .iter()
            .find(|p| p.canonical_id.0 == *one)
            .map_or_else(|| one.clone(), |p| p.name.clone()),
        many => format!("{} products", many.len()),
    };
    let note = format!("Added {what} from {}", scan.machine.name);
    let primary = golden
        .info
        .source_machine_id
        .as_deref()
        .unwrap_or(machine_id);
    store
        .save_golden(&next, Some(primary), Some(&note), now)
        .map_err(err)
}

/// "Update Primary Rig from this machine": the whole of `machine_id`'s latest
/// scan becomes the next Primary Rig version. For the machine the Primary Rig was
/// made from, whose later scans otherwise read as "not in Primary Rig".
pub fn update_from(
    store: &mut Store,
    machine_id: &str,
    now: i64,
) -> Result<GoldenVersionInfo, String> {
    let scan = store
        .latest_manifest(machine_id)
        .map_err(err)?
        .ok_or("no saved scan of that machine")?;
    let note = format!("Updated from {}", scan.machine.name);
    store
        .save_golden(&scan, Some(machine_id), Some(&note), now)
        .map_err(err)
}

/// What [`auto_update`] did after a scan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AutoUpdate {
    /// No Primary Rig yet, or this machine isn't the Primary machine.
    NotPrimary,
    /// The Primary Rig already matches this machine's latest scan.
    Unchanged,
    /// The scan is now this Primary Rig version.
    Saved(GoldenVersionInfo),
    /// The scan lacks so much of the Primary Rig that it looks like a drive
    /// that wasn't plugged in or a scan that went wrong, not a choice: left
    /// for Update Primary Rig. `removed` products of `of`.
    Held { removed: usize, of: usize },
}

/// A scan that lacks at least this many of the Primary Rig's products...
const HOLD_MIN_REMOVED: usize = 20;
/// ...and at least this share of them (in percent) isn't saved on its own.
const HOLD_SHARE_PERCENT: usize = 20;

/// Keep the Primary Rig up to date on its own (decision #146): on the Primary
/// machine, its latest scan becomes the next Primary Rig version. Only the
/// Primary machine's own scans go in; nothing another machine sends does.
/// Each version stays in History, so a change can be undone there.
pub fn auto_update(store: &mut Store, this: &str, now: i64) -> Result<AutoUpdate, String> {
    let Some(golden) = store.golden(None).map_err(err)? else {
        return Ok(AutoUpdate::NotPrimary);
    };
    if golden.info.source_machine_id.as_deref() != Some(this) {
        return Ok(AutoUpdate::NotPrimary);
    }
    let Some(scan) = store.latest_manifest(this).map_err(err)? else {
        return Ok(AutoUpdate::NotPrimary);
    };
    let had = used_products(&golden.manifest);
    let has = used_products(&scan);
    let removed = had.difference(&has).count();
    if removed >= HOLD_MIN_REMOVED && removed * 100 >= had.len() * HOLD_SHARE_PERCENT {
        return Ok(AutoUpdate::Held {
            removed,
            of: had.len(),
        });
    }
    let note = format!(
        "{}{}",
        patchpilot_store::AUTO_GOLDEN_NOTE,
        scan.machine.name
    );
    match store.save_golden(&scan, Some(this), Some(&note), now) {
        Ok(info) => Ok(AutoUpdate::Saved(info)),
        Err(patchpilot_store::StoreError::GoldenUnchanged(_)) => Ok(AutoUpdate::Unchanged),
        Err(e) => Err(err(e)),
    }
}

/// Products some item of `m` belongs to.
fn used_products(m: &patchpilot_core::Manifest) -> BTreeSet<&str> {
    m.items
        .iter()
        .filter_map(|i| i.product_id.as_ref().map(|p| p.0.as_str()))
        .collect()
}

/// History's "Use this version": an earlier Primary Rig version becomes the
/// next one again. The Primary machine stays the one it is now.
pub fn restore_version(
    store: &mut Store,
    version: u32,
    now: i64,
) -> Result<GoldenVersionInfo, String> {
    let latest = store
        .golden(None)
        .map_err(err)?
        .ok_or("there's no Primary Rig yet")?;
    let old = store
        .golden(Some(version))
        .map_err(err)?
        .filter(|g| g.info.version == version)
        .ok_or_else(|| format!("Primary Rig v{version} is no longer kept"))?;
    let note = format!("Went back to v{version}");
    match store.save_golden(
        &old.manifest,
        latest.info.source_machine_id.as_deref(),
        Some(&note),
        now,
    ) {
        Err(patchpilot_store::StoreError::GoldenUnchanged(v)) => {
            Err(format!("Primary Rig v{v} already matches v{version}"))
        }
        r => r.map_err(err),
    }
}

/// [`suggestion_key`]s the user ignored, on this or any linked machine.
pub fn ignored_keys(store: &Store) -> Result<BTreeSet<String>, String> {
    Ok(store
        .ignored_suggestions()
        .map_err(err)?
        .iter()
        .map(|i| suggestion_key(&i.product_id, i.version.as_deref()))
        .collect())
}

/// Every machine against the latest Primary Rig through its profile. Empty
/// without a Primary Rig.
pub fn observe(store: &Store, this: Option<&str>) -> Result<Vec<Observed>, String> {
    let Some(golden) = store.golden(None).map_err(err)? else {
        return Ok(Vec::new());
    };
    let ignored = ignored_keys(store)?;
    let primary = golden.info.source_machine_id.as_deref();
    let mut out = Vec::new();
    for info in store.machines().map_err(err)? {
        let Some(scan) = store.latest_manifest(&info.id).map_err(err)? else {
            continue;
        };
        let profile = store.target_for(&info.id).map_err(err)?;
        let c = compare(&golden.manifest, &profile, &scan);
        let seen = Observed::new(
            &info.id,
            &info.name,
            Some(info.id.as_str()) == this,
            &c,
            &ignored,
        );
        out.push(if Some(info.id.as_str()) == primary {
            seen.without_suggestions()
        } else {
            seen
        });
    }
    Ok(out)
}

/// Alerts the user hasn't had yet, and remember them as told. While alerts
/// are off this still records the current state, so turning them on later
/// doesn't replay old news.
pub fn check_alerts(
    store: &Store,
    app_dir: &Path,
    this: Option<&str>,
) -> Result<Vec<Alert>, String> {
    let (alerts, seen) = patchpilot_parity::alerts(&load_seen(app_dir), &observe(store, this)?);
    save_seen(app_dir, &seen)?;
    Ok(if alerts_enabled(app_dir) {
        alerts
    } else {
        Vec::new()
    })
}

/// Record the current state without alerting, after a change the user made
/// here (a new Primary Rig version, an ignored suggestion).
pub fn rebaseline(store: &Store, app_dir: &Path, this: Option<&str>) -> Result<(), String> {
    let (_, seen) = patchpilot_parity::alerts(&load_seen(app_dir), &observe(store, this)?);
    save_seen(app_dir, &seen)
}

/// Drift alerts are on unless the user turned them off.
pub fn alerts_enabled(app_dir: &Path) -> bool {
    !app_dir.join(OFF_FILE).exists()
}

pub fn set_alerts_enabled(app_dir: &Path, on: bool) -> Result<(), String> {
    let path = app_dir.join(OFF_FILE);
    let r = if on {
        match std::fs::remove_file(&path) {
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            r => r,
        }
    } else {
        std::fs::create_dir_all(app_dir).and_then(|()| std::fs::write(&path, b""))
    };
    r.map_err(|e| format!("{}: {e}", path.display()))
}

/// A missing or unreadable file means nothing was told yet: every machine
/// becomes a baseline, so the worst case is one missed alert, never a flood.
fn load_seen(app_dir: &Path) -> Seen {
    std::fs::read_to_string(seen_path(app_dir))
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn save_seen(app_dir: &Path, seen: &Seen) -> Result<(), String> {
    let path = seen_path(app_dir);
    let tmp = app_dir.join(format!("{SEEN_FILE}.tmp"));
    let json = serde_json::to_vec(seen).expect("seen serializes");
    std::fs::create_dir_all(app_dir)
        .and_then(|()| std::fs::write(&tmp, json))
        .and_then(|()| std::fs::rename(&tmp, &path))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn seen_path(app_dir: &Path) -> PathBuf {
    app_dir.join(SEEN_FILE)
}

fn err(e: patchpilot_store::StoreError) -> String {
    e.to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use patchpilot_core::{Manifest, ProductId};

    fn load(rel: &str) -> Manifest {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../fixtures")
            .join(rel);
        Manifest::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
    }

    /// The laptop with a plug-in the studio's Primary Rig doesn't have.
    fn laptop_with_delay() -> Manifest {
        let mut m = load("parity/score/laptop.json");
        let mut item = m.items[0].clone();
        item.product_id = Some(ProductId("acme-delay".into()));
        item.version = Some("1.0.0".into());
        m.items.push(item);
        let mut p = m.products[0].clone();
        p.canonical_id = ProductId("acme-delay".into());
        p.name = "Acme Delay".into();
        m.products.push(p);
        m
    }

    fn studio_store() -> (Store, Manifest) {
        let studio = load("parity/score/golden.json");
        let mut store = Store::open_in_memory().unwrap();
        crate::save_scan(&mut store, &studio).unwrap();
        store
            .save_golden(&studio, Some(&studio.machine.id), None, 1)
            .unwrap();
        (store, studio)
    }

    #[test]
    fn a_suggestion_from_the_laptop_becomes_golden_and_the_studio_hears_of_it() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path();
        let (mut store, studio) = studio_store();
        let laptop = laptop_with_delay();
        crate::save_scan(&mut store, &laptop).unwrap();
        let this = Some(studio.machine.id.as_str());

        // First look: a baseline, no alerts.
        assert!(check_alerts(&store, app, this).unwrap().is_empty());

        let v = add_to_golden(&mut store, &laptop.machine.id, &["acme-delay".into()], 2).unwrap();
        assert_eq!(v.version, 2);
        assert_eq!(
            v.note.as_deref(),
            Some("Added Acme Delay from Travel Laptop")
        );
        let g = store.golden(None).unwrap().unwrap();
        assert!(
            g.manifest
                .product(&ProductId("acme-delay".into()))
                .is_some()
        );
        // Adding from the laptop leaves the studio the Primary machine.
        assert_eq!(
            g.info.source_machine_id.as_deref(),
            Some(studio.machine.id.as_str())
        );

        // The studio now lacks Acme Delay: one drift alert, about itself.
        let alerts = check_alerts(&store, app, this).unwrap();
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        assert_eq!(alerts[0].title(), "Studio PC drifted from the Primary Rig");
        assert!(check_alerts(&store, app, this).unwrap().is_empty());
    }

    #[test]
    fn the_primary_machine_updates_the_primary_rig_on_its_own() {
        let (mut store, studio) = studio_store();
        let id = studio.machine.id.clone();
        assert_eq!(
            auto_update(&mut store, &id, 2).unwrap(),
            AutoUpdate::Unchanged
        );

        // A plug-in updated on the studio: the next version, from the studio.
        let mut later = studio.clone();
        later.items[0].version = Some("9.9.9".into());
        later.generated_at += 10;
        crate::save_scan(&mut store, &later).unwrap();
        let AutoUpdate::Saved(v) = auto_update(&mut store, &id, 3).unwrap() else {
            panic!("expected a new version");
        };
        assert_eq!(v.version, 2);
        assert_eq!(v.source_machine_id.as_deref(), Some(id.as_str()));
        assert_eq!(
            v.note.as_deref(),
            Some("Updated automatically from Studio PC")
        );
        assert_eq!(
            auto_update(&mut store, &id, 4).unwrap(),
            AutoUpdate::Unchanged
        );

        // Another machine's scan never goes in.
        let laptop = laptop_with_delay();
        crate::save_scan(&mut store, &laptop).unwrap();
        assert_eq!(
            auto_update(&mut store, &laptop.machine.id, 5).unwrap(),
            AutoUpdate::NotPrimary
        );
        assert_eq!(store.golden(None).unwrap().unwrap().info.version, 2);

        // And going back puts v1's contents in v3, the studio still Primary.
        let v3 = restore_version(&mut store, 1, 6).unwrap();
        assert_eq!(v3.version, 3);
        assert_eq!(v3.note.as_deref(), Some("Went back to v1"));
        assert_eq!(v3.source_machine_id.as_deref(), Some(id.as_str()));
        let g = store.golden(None).unwrap().unwrap();
        assert_eq!(g.manifest.items[0].version, studio.items[0].version);
        assert!(restore_version(&mut store, 1, 7).is_err());
    }

    #[test]
    fn a_scan_missing_much_of_the_rig_is_held() {
        let mut big = load("parity/score/golden.json");
        let template = big.items[0].clone();
        let product = big.products[0].clone();
        for n in 0..40 {
            let mut item = template.clone();
            item.product_id = Some(ProductId(format!("extra-{n}")));
            big.items.push(item);
            let mut p = product.clone();
            p.canonical_id = ProductId(format!("extra-{n}"));
            big.products.push(p);
        }
        let mut store = Store::open_in_memory().unwrap();
        crate::save_scan(&mut store, &big).unwrap();
        let id = big.machine.id.clone();
        store.save_golden(&big, Some(&id), None, 1).unwrap();

        // A drive with 30 of them wasn't plugged in.
        let mut missing = big.clone();
        let gone: BTreeSet<String> = (0..30).map(|n| format!("extra-{n}")).collect();
        missing
            .items
            .retain(|i| !i.product_id.as_ref().is_some_and(|p| gone.contains(&p.0)));
        missing.generated_at += 10;
        crate::save_scan(&mut store, &missing).unwrap();
        let AutoUpdate::Held { removed, of } = auto_update(&mut store, &id, 2).unwrap() else {
            panic!("expected it held");
        };
        assert!(removed >= HOLD_MIN_REMOVED, "{removed} of {of}");
        assert_eq!(store.golden(None).unwrap().unwrap().info.version, 1);
        // Update Primary Rig still saves it when asked.
        assert_eq!(update_from(&mut store, &id, 3).unwrap().version, 2);
    }

    #[test]
    fn rebaseline_and_switching_off_keep_it_quiet() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path();
        let (mut store, studio) = studio_store();
        let laptop = laptop_with_delay();
        crate::save_scan(&mut store, &laptop).unwrap();
        let this = Some(studio.machine.id.as_str());
        rebaseline(&store, app, this).unwrap();

        // Made here, so it's not news here.
        add_to_golden(&mut store, &laptop.machine.id, &["acme-delay".into()], 2).unwrap();
        rebaseline(&store, app, this).unwrap();
        assert!(check_alerts(&store, app, this).unwrap().is_empty());

        assert!(alerts_enabled(app));
        set_alerts_enabled(app, false).unwrap();
        assert!(!alerts_enabled(app));
        let mut fewer = laptop.clone();
        fewer
            .items
            .retain(|i| i.product_id.as_ref().is_none_or(|p| p.0 != "acme-verb"));
        crate::save_scan(&mut store, &fewer).unwrap();
        assert!(check_alerts(&store, app, this).unwrap().is_empty());
        // Back on: what happened while off isn't replayed.
        set_alerts_enabled(app, true).unwrap();
        set_alerts_enabled(app, true).unwrap();
        assert!(check_alerts(&store, app, this).unwrap().is_empty());
        assert!(!app.join("alerts-seen.json.tmp").exists());
    }

    #[test]
    fn updating_from_the_studio_takes_its_whole_latest_scan() {
        let (mut store, studio) = studio_store();
        let mut later = studio.clone();
        let mut item = later.items[0].clone();
        item.product_id = Some(ProductId("acme-delay".into()));
        later.items.push(item);
        let mut p = later.products[0].clone();
        p.canonical_id = ProductId("acme-delay".into());
        p.name = "Acme Delay".into();
        later.products.push(p);
        crate::save_scan(&mut store, &later).unwrap();

        let v = update_from(&mut store, &studio.machine.id, 2).unwrap();
        assert_eq!(v.version, 2);
        assert_eq!(v.note.as_deref(), Some("Updated from Studio PC"));
        let g = store.golden(None).unwrap().unwrap();
        assert_eq!(
            g.info.source_machine_id.as_deref(),
            Some(studio.machine.id.as_str())
        );
        assert!(
            compare(&g.manifest, &Default::default(), &later)
                .rows
                .iter()
                .all(|r| r.state != patchpilot_parity::ParityState::Extra)
        );
        // Nothing new since: says so instead of making an empty version.
        let e = update_from(&mut store, &studio.machine.id, 3).unwrap_err();
        assert!(e.contains("already matches v2"), "{e}");
    }

    #[test]
    fn the_primary_machine_never_hears_of_its_own_new_things() {
        let dir = tempfile::tempdir().unwrap();
        let app = dir.path();
        let (mut store, studio) = studio_store();
        crate::save_scan(&mut store, &load("parity/score/laptop.json")).unwrap();
        let this = Some(studio.machine.id.as_str());
        assert!(check_alerts(&store, app, this).unwrap().is_empty());
        let laptop_dir = tempfile::tempdir().unwrap();
        let on_laptop = Some("travel-laptop");
        assert!(
            check_alerts(&store, laptop_dir.path(), on_laptop)
                .unwrap()
                .is_empty()
        );

        // Something sync placed on the Primary machine after its version was saved.
        let mut later = studio.clone();
        let mut item = later.items[0].clone();
        item.product_id = Some(ProductId("acme-delay".into()));
        later.items.push(item);
        let mut p = later.products[0].clone();
        p.canonical_id = ProductId("acme-delay".into());
        p.name = "Acme Delay".into();
        later.products.push(p);
        crate::save_scan(&mut store, &later).unwrap();
        let a = check_alerts(&store, app, this).unwrap();
        assert!(a.is_empty(), "{a:?}");

        // The same thing on another machine is still news.
        let laptop = laptop_with_delay();
        crate::save_scan(&mut store, &laptop).unwrap();
        assert_eq!(laptop.machine.id, "travel-laptop");
        let alerts = check_alerts(&store, laptop_dir.path(), on_laptop).unwrap();
        assert_eq!(alerts.len(), 1, "{alerts:?}");
        assert_eq!(alerts[0].title(), "New on Travel Laptop: Acme Delay");
    }

    #[test]
    fn ignored_suggestions_are_left_out() {
        let (mut store, studio) = studio_store();
        let laptop = laptop_with_delay();
        crate::save_scan(&mut store, &laptop).unwrap();
        let this = Some(studio.machine.id.as_str());
        let before = observe(&store, this).unwrap();
        store
            .ignore_suggestion("acme-delay", Some("1.0.0"), 3)
            .unwrap();
        assert_eq!(
            ignored_keys(&store).unwrap(),
            BTreeSet::from(["acme-delay@1.0.0".to_owned()])
        );
        assert_ne!(observe(&store, this).unwrap(), before);
    }
}
