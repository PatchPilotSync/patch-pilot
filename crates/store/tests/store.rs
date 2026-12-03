use std::path::PathBuf;

use patchpilot_core::{
    BUNDLE_VERSION, Bundle, BundleMachine, Disk, IgnoreEntry, ItemKind, Manifest, ManifestError,
    Matcher, PluginFormat, PortablePath, ProfileRule, RuleAction, TargetProfile,
};
use patchpilot_store::{
    AUTO_GOLDEN_NOTE, BUNDLE_GOLDEN_VERSIONS, GoldenImport, ImportReport, KEEP_GOLDEN_VERSIONS,
    LATEST_VERSION, SnapshotReason, Store, StoreError,
};

fn fixture_manifest() -> Manifest {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/core/manifest-v1/studio-pc.json");
    Manifest::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

const TABLES: &[&str] = &[
    "machines",
    "products",
    "items",
    "snapshots",
    "snapshot_items",
    "profiles",
    "profile_rules",
    "path_maps",
    "vault_entries",
    "dependencies",
    "events",
    "decisions",
    "golden_versions",
    "restore_points",
    "restore_point_files",
    "removed_machines",
];

#[test]
fn migrates_an_empty_database() {
    let store = Store::open_in_memory().unwrap();
    assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
    for table in TABLES {
        let n: i64 = store
            .connection()
            .query_row(
                "SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = ?1",
                [table],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(n, 1, "table {table}");
    }
}

#[test]
fn reopening_is_idempotent_and_on_disk() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("nested").join("patchpilot.db");
    {
        let mut store = Store::open(&path).unwrap();
        store
            .save_manifest(&fixture_manifest(), SnapshotReason::FirstScan, 1)
            .unwrap();
    }
    let store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
    assert!(
        store
            .latest_manifest("6f1c2a9e-0d4b-4c57-9a43-1f0e8b7d2c11")
            .unwrap()
            .is_some()
    );
}

/// The app opens the store from several threads at launch; the first launch
/// after an update must migrate once, not fail in the threads that lost the
/// race ("index snapshot_items_item already exists", 0.4.7).
#[test]
fn opening_from_many_threads_at_once_migrates_once() {
    for round in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("patchpilot.db");
        if round % 2 == 1 {
            // A database one schema version behind, as an update finds it.
            Store::open(&path).unwrap();
            let conn = rusqlite::Connection::open(&path).unwrap();
            // Undo the latest migration (0011_rig_name).
            conn.execute_batch("DROP TABLE rig_name").unwrap();
            conn.pragma_update(None, "user_version", LATEST_VERSION - 1)
                .unwrap();
        }
        let start = std::sync::Arc::new(std::sync::Barrier::new(8));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (path, start) = (path.clone(), start.clone());
                std::thread::spawn(move || {
                    start.wait();
                    Store::open(&path).map(|s| s.schema_version().unwrap())
                })
            })
            .collect();
        for t in threads {
            assert_eq!(t.join().unwrap().unwrap(), LATEST_VERSION, "round {round}");
        }
    }
}

#[test]
fn refuses_a_newer_database() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("patchpilot.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.pragma_update(None, "user_version", LATEST_VERSION + 1)
            .unwrap();
    }
    assert!(matches!(Store::open(&path), Err(StoreError::TooNew { .. })));
}

#[test]
fn manifest_round_trips_through_the_db() {
    let manifest = fixture_manifest();
    let mut store = Store::open_in_memory().unwrap();
    let snap = store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 1_800_000_000)
        .unwrap();
    assert!(!snap.unchanged);
    assert!(snap.manifest_hash.starts_with("blake3:"));

    let loaded = store
        .latest_manifest(&manifest.machine.id)
        .unwrap()
        .unwrap();
    assert_eq!(loaded, manifest);
}

#[test]
fn identical_scan_reuses_the_snapshot_and_changes_share_rows() {
    let manifest = fixture_manifest();
    let mut store = Store::open_in_memory().unwrap();
    let first = store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 1)
        .unwrap();
    let again = store
        .save_manifest(&manifest, SnapshotReason::Scan, 2)
        .unwrap();
    assert!(again.unchanged);
    assert_eq!(again.id, first.id);

    let mut changed = manifest.clone();
    changed.items[0].version = Some("2.2.0".into());
    let second = store
        .save_manifest(&changed, SnapshotReason::Scan, 3)
        .unwrap();
    assert_eq!(second.parent_id, Some(first.id));

    let items: i64 = store
        .connection()
        .query_row("SELECT count(*) FROM items", [], |r| r.get(0))
        .unwrap();
    // 4 original rows + 1 for the changed item; unchanged items are shared.
    assert_eq!(items, 5);

    // Both snapshots stay readable as they were.
    assert_eq!(store.snapshot_manifest(first.id).unwrap(), manifest);
    assert_eq!(
        store
            .latest_manifest(&manifest.machine.id)
            .unwrap()
            .unwrap(),
        changed
    );
}

#[test]
fn unknown_machine() {
    let store = Store::open_in_memory().unwrap();
    assert!(store.latest_manifest("nope").unwrap().is_none());
    assert!(matches!(
        store.machine("nope"),
        Err(StoreError::UnknownMachine(_))
    ));
}

#[test]
fn rescan_with_a_new_time_is_unchanged() {
    let manifest = fixture_manifest();
    let mut store = Store::open_in_memory().unwrap();
    let first = store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 1)
        .unwrap();
    let mut rescan = manifest.clone();
    rescan.generated_at += 3600;
    let again = store
        .save_manifest(&rescan, SnapshotReason::Scan, 2)
        .unwrap();
    assert!(again.unchanged);
    assert_eq!(again.id, first.id);
    assert_eq!(again.manifest_hash, first.manifest_hash);
}

fn disk(name: &str, free: u64, at: i64) -> Disk {
    Disk {
        name: name.to_owned(),
        label: None,
        total: 1_000_000_000_000,
        free,
        holds: vec![Disk::PLUGINS.to_owned()],
        measured_at: at,
    }
}

#[test]
fn free_space_is_kept_with_the_machine_but_never_makes_a_snapshot() {
    let mut manifest = fixture_manifest();
    let id = manifest.machine.id.clone();
    manifest.machine.disks = vec![disk("C:", 400_000_000_000, 10)];
    let mut store = Store::open_in_memory().unwrap();
    let first = store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 10)
        .unwrap();
    assert_eq!(store.machine(&id).unwrap().disks, manifest.machine.disks);

    // A rescan that only finds less free space keeps the snapshot.
    let mut rescan = manifest.clone();
    rescan.machine.disks = vec![disk("C:", 300_000_000_000, 20)];
    let again = store
        .save_manifest(&rescan, SnapshotReason::Scan, 20)
        .unwrap();
    assert!(again.unchanged);
    assert_eq!(again.manifest_hash, first.manifest_hash);
    let latest = store.latest_manifest(&id).unwrap().unwrap();
    assert_eq!(latest.machine.disks, rescan.machine.disks);

    // Measured without a scan; an older reading never wins.
    assert!(
        store
            .set_disks(&id, &[disk("C:", 250_000_000_000, 30)])
            .unwrap()
    );
    assert!(
        !store
            .set_disks(&id, &[disk("C:", 250_000_000_000, 30)])
            .unwrap()
    );
    assert!(
        !store
            .set_disks(&id, &[disk("C:", 900_000_000_000, 25)])
            .unwrap()
    );
    store
        .save_manifest(&manifest, SnapshotReason::Imported, 40)
        .unwrap();
    assert_eq!(store.machine(&id).unwrap().disks[0].free, 250_000_000_000);
    // A scan with nothing measured leaves them.
    let mut bare = manifest.clone();
    bare.machine.disks.clear();
    store
        .save_manifest(&bare, SnapshotReason::Scan, 50)
        .unwrap();
    assert_eq!(store.machine(&id).unwrap().disks.len(), 1);

    // They travel to linked machines, but a Primary Rig isn't a machine.
    store.save_golden(&latest, Some(&id), None, 60).unwrap();
    assert!(
        store
            .golden(None)
            .unwrap()
            .unwrap()
            .manifest
            .machine
            .disks
            .is_empty()
    );
    let bundle = store
        .export_bundle(std::slice::from_ref(&id), None, 70)
        .unwrap();
    let mut other = Store::open_in_memory().unwrap();
    other
        .import_bundle(&bundle, Some("someone-else"), 80)
        .unwrap();
    assert_eq!(other.machine(&id).unwrap().disks[0].free, 250_000_000_000);
}

#[test]
fn history_lists_snapshots_newest_first_with_changes() {
    let manifest = fixture_manifest();
    let id = manifest.machine.id.clone();
    let mut store = Store::open_in_memory().unwrap();
    assert!(store.snapshots(&id).unwrap().is_empty());
    store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 10)
        .unwrap();
    let mut changed = manifest.clone();
    changed.items[0].version = Some("2.2.0".into());
    changed.items.pop();
    store
        .save_manifest(&changed, SnapshotReason::Scan, 20)
        .unwrap();

    let history = store.snapshots(&id).unwrap();
    assert_eq!(history.len(), 2);
    let (newest, oldest) = (&history[0], &history[1]);
    assert_eq!(newest.reason, SnapshotReason::Scan);
    assert_eq!(newest.created_at, 20);
    assert_eq!(newest.parent_id, Some(oldest.id));
    assert_eq!(newest.items, manifest.items.len() as u64 - 1);
    assert_eq!((newest.added, newest.removed), (1, 2));
    assert_eq!(oldest.reason, SnapshotReason::FirstScan);
    assert_eq!(oldest.parent_id, None);
    assert_eq!(oldest.added, manifest.items.len() as u64);
    assert_eq!(oldest.removed, 0);
    assert_eq!(
        store.latest_snapshot(&id).unwrap(),
        Some((newest.id, newest.created_at))
    );
    assert_eq!(store.latest_snapshot("someone-else").unwrap(), None);
}

#[test]
fn golden_versions_are_kept_and_chained() {
    let studio = fixture_manifest();
    let mut store = Store::open_in_memory().unwrap();
    assert!(store.golden(None).unwrap().is_none());

    let v1 = store
        .save_golden(&studio, Some(&studio.machine.id), Some("first rig"), 100)
        .unwrap();
    assert_eq!((v1.version, v1.parent), (1, None));

    let mut updated = studio.clone();
    updated.items[0].version = Some("9.9.9".into());
    let v2 = store.save_golden(&updated, None, None, 200).unwrap();
    assert_eq!((v2.version, v2.parent), (2, Some(1)));

    // v1 stays readable exactly as it was, under its own name.
    let g1 = store.golden(Some(1)).unwrap().unwrap();
    assert_eq!(g1.info, v1);
    assert_eq!(g1.manifest.machine.id, "golden@1");
    assert_eq!(g1.manifest.machine.name, "Primary Rig v1");
    assert_eq!(g1.manifest.items, studio.items);
    assert_eq!(g1.manifest.machine.path_map, studio.machine.path_map);

    let latest = store.golden(None).unwrap().unwrap();
    assert_eq!(latest.info.version, 2);
    assert_eq!(latest.manifest.items, updated.items);
    assert!(store.golden(Some(3)).unwrap().is_none());

    // Saving the same content again is refused; history doesn't grow.
    let mut same = updated.clone();
    same.generated_at += 60;
    assert!(matches!(
        store.save_golden(&same, None, None, 300),
        Err(StoreError::GoldenUnchanged(2))
    ));
    let history: Vec<_> = store
        .golden_history()
        .unwrap()
        .iter()
        .map(|v| v.version)
        .collect();
    assert_eq!(history, [2, 1]);

    // Primary Rig versions don't show up as the scanned machine's history.
    assert_eq!(store.snapshots(&studio.machine.id).unwrap().len(), 0);
}

#[test]
fn adding_from_another_machine_keeps_the_primary_machine() {
    // Before 0.4.59 an "Added ... from <machine>" version saved the adding
    // machine as its source, which made it the Primary one (decision #126).
    let studio = fixture_manifest();
    let mut store = Store::open_in_memory().unwrap();
    store.save_golden(&studio, Some("pc"), None, 100).unwrap();
    let mut added = studio.clone();
    added.items[0].version = Some("9.9.9".into());
    store
        .save_golden(&added, Some("mac"), Some("Added Acme Delay from Mac"), 200)
        .unwrap();
    let mut imported = added.clone();
    imported.items[0].version = Some("9.9.10".into());
    store
        .save_golden(
            &imported,
            Some("mac"),
            Some("Added MS-20 V from Mac (imported: v3 from Mac)"),
            300,
        )
        .unwrap();

    let latest = store.golden(None).unwrap().unwrap();
    assert_eq!(latest.info.version, 3);
    assert_eq!(latest.info.source_machine_id.as_deref(), Some("pc"));
    let sources: Vec<_> = store
        .golden_history()
        .unwrap()
        .into_iter()
        .map(|v| v.source_machine_id)
        .collect();
    assert_eq!(
        sources,
        [Some("pc".into()), Some("pc".into()), Some("pc".into())]
    );

    // Updating from the Mac's whole scan does make it the Primary machine.
    let mut whole = imported.clone();
    whole.items[0].version = Some("10.0.0".into());
    store
        .save_golden(&whole, Some("mac"), Some("Updated from Mac"), 400)
        .unwrap();
    let latest = store.golden(None).unwrap().unwrap();
    assert_eq!(latest.info.source_machine_id.as_deref(), Some("mac"));
}

#[test]
fn migrates_a_v1_database_to_latest() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("patchpilot.db");
    {
        let conn = rusqlite::Connection::open(&path).unwrap();
        conn.execute_batch(patchpilot_store::MIGRATIONS[0].1)
            .unwrap();
        conn.pragma_update(None, "user_version", 1).unwrap();
    }
    let mut store = Store::open(&path).unwrap();
    assert_eq!(store.schema_version().unwrap(), LATEST_VERSION);
    assert!(store.target_profile("travel").unwrap().is_some());
    store
        .save_golden(&fixture_manifest(), None, None, 1)
        .unwrap();
    assert_eq!(store.golden(None).unwrap().unwrap().info.version, 1);
}

#[test]
fn built_in_target_profiles() {
    let store = Store::open_in_memory().unwrap();
    let all = store.target_profiles().unwrap();
    let ids: Vec<_> = all.iter().map(|p| p.profile.id.as_str()).collect();
    assert_eq!(ids, ["studio-clone", "travel"]);
    assert!(all.iter().all(|p| p.builtin && p.machines.is_empty()));
    assert!(
        all[0].profile.rules.is_empty(),
        "studio clone excludes nothing"
    );

    // Travel matches the JSON profile alpha testers already use.
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/parity/score/travel-profile.json");
    let file: TargetProfile =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(store.target_profile("travel").unwrap().unwrap(), file);
    assert!(store.target_profile("golden").unwrap().is_none());
}

#[test]
fn import_assign_and_protect_profiles() {
    let manifest = fixture_manifest();
    let id = manifest.machine.id.clone();
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 1)
        .unwrap();
    assert_eq!(store.machine_profile(&id).unwrap(), None);

    let mut custom = TargetProfile {
        id: "laptop".into(),
        name: "Laptop".into(),
        rules: vec![ProfileRule {
            action: RuleAction::Exclude,
            matcher: Matcher::Format(PluginFormat::Aax),
        }],
    };
    store.save_target_profile(&custom).unwrap();
    custom.name = "Laptop (no AAX, no VST2)".into();
    custom.rules.push(ProfileRule {
        action: RuleAction::Exclude,
        matcher: Matcher::Format(PluginFormat::Vst2),
    });
    store.save_target_profile(&custom).unwrap();
    assert_eq!(store.target_profile("laptop").unwrap().unwrap(), custom);

    store.set_machine_profile(&id, Some("laptop")).unwrap();
    assert_eq!(store.machine_profile(&id).unwrap(), Some(custom.clone()));
    let laptop = store
        .target_profiles()
        .unwrap()
        .into_iter()
        .find(|p| p.profile.id == "laptop")
        .unwrap();
    assert_eq!((laptop.builtin, laptop.machines), (false, vec![id.clone()]));

    // A rescan keeps the assignment.
    let mut rescan = manifest.clone();
    rescan.items.pop();
    store
        .save_manifest(&rescan, SnapshotReason::Scan, 2)
        .unwrap();
    assert_eq!(store.machine_profile(&id).unwrap(), Some(custom));

    for bad in ["travel", "golden", ""] {
        let p = TargetProfile {
            id: bad.into(),
            ..TargetProfile::default()
        };
        assert!(
            matches!(
                store.save_target_profile(&p),
                Err(StoreError::BuiltinProfile(_))
            ),
            "{bad:?}"
        );
    }
    assert!(matches!(
        store.set_machine_profile(&id, Some("nope")),
        Err(StoreError::UnknownProfile(_))
    ));
    assert!(matches!(
        store.set_machine_profile("nope", Some("travel")),
        Err(StoreError::UnknownMachine(_))
    ));
    store.set_machine_profile(&id, None).unwrap();
    assert_eq!(store.machine_profile(&id).unwrap(), None);
}

#[test]
fn machines_lists_scanned_machines_only() {
    let manifest = fixture_manifest();
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 1)
        .unwrap();
    store.save_golden(&manifest, None, None, 2).unwrap();
    let ids: Vec<_> = store
        .machines()
        .unwrap()
        .into_iter()
        .map(|m| m.id)
        .collect();
    assert_eq!(ids, [manifest.machine.id]);
}

#[test]
fn requires_round_trips() {
    let mut manifest = fixture_manifest();
    manifest.items[0].requires = vec!["acme/a".into(), "acme/b".into()];
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_manifest(&manifest, SnapshotReason::FirstScan, 1)
        .unwrap();
    let loaded = store
        .latest_manifest(&manifest.machine.id)
        .unwrap()
        .unwrap();
    assert_eq!(loaded, manifest);
}

/// History and the Installer Vault read only some kinds of a scan's items;
/// they must come back exactly as in the whole manifest, with their products.
#[test]
fn manifest_of_some_kinds_is_the_whole_manifest_filtered() {
    let mut manifest = fixture_manifest();
    for item in &mut manifest.items {
        item.requires = vec!["acme/a".into()];
    }
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_manifest(&fixture_manifest(), SnapshotReason::FirstScan, 1)
        .unwrap();
    let id = store
        .save_manifest(&manifest, SnapshotReason::Scan, 2)
        .unwrap()
        .id;
    for kinds in [
        &[ItemKind::Plugin][..],
        &[ItemKind::Plugin, ItemKind::VendorApp, ItemKind::LicenseTool],
        &[ItemKind::DawAsset],
        &[],
    ] {
        let mut want = manifest.clone();
        want.items.retain(|i| kinds.contains(&i.kind));
        want.products.retain(|p| {
            want.items
                .iter()
                .any(|i| i.product_id.as_ref() == Some(&p.canonical_id))
        });
        let got = store.snapshot_manifest_of(id, kinds).unwrap();
        assert_eq!(got, want, "{kinds:?}");
    }
    let times = store.snapshot_times(&manifest.machine.id).unwrap();
    assert_eq!(
        times
            .iter()
            .map(|t| (t.id, t.created_at))
            .collect::<Vec<_>>(),
        [(id, 2), (id - 1, 1)]
    );
}

fn mac_manifest() -> Manifest {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../fixtures/parity/diff/laptop-mac.json");
    Manifest::from_json(&std::fs::read_to_string(path).unwrap()).unwrap()
}

fn laptop_profile() -> TargetProfile {
    TargetProfile {
        id: "laptop".into(),
        name: "Laptop".into(),
        rules: vec![ProfileRule {
            action: RuleAction::Exclude,
            matcher: Matcher::Format(PluginFormat::Aax),
        }],
    }
}

#[test]
fn bundle_moves_machines_golden_and_profiles_between_stores() {
    let studio = fixture_manifest();
    let mac = mac_manifest();

    // Windows studio PC: its own scan, a Primary Rig v1 and a custom profile
    // assigned to the Mac it knows about.
    let mut win = Store::open_in_memory().unwrap();
    win.save_manifest(&studio, SnapshotReason::FirstScan, 1)
        .unwrap();
    win.save_manifest(&mac, SnapshotReason::Imported, 1)
        .unwrap();
    win.save_golden(&studio, Some(&studio.machine.id), Some("first rig"), 2)
        .unwrap();
    win.save_target_profile(&laptop_profile()).unwrap();
    win.set_machine_profile(&mac.machine.id, Some("laptop"))
        .unwrap();

    let ids = [studio.machine.id.clone(), mac.machine.id.clone()];
    let bundle = win
        .export_bundle(&ids, Some(&studio.machine.name), 10)
        .unwrap();
    assert_eq!(bundle.golden.len(), 1);
    assert_eq!(
        bundle.profiles,
        [laptop_profile()],
        "built-ins not exported"
    );
    let bundle = Bundle::from_json(&bundle.to_json_pretty()).unwrap();

    // The Mac imports it: the studio PC and Primary Rig arrive, its own scan is
    // skipped, the profile and its own assignment come along.
    let mut mac_store = Store::open_in_memory().unwrap();
    mac_store
        .save_manifest(&mac, SnapshotReason::FirstScan, 5)
        .unwrap();
    let report = mac_store
        .import_bundle(&bundle, Some(&mac.machine.id), 20)
        .unwrap();
    assert_eq!(
        report,
        ImportReport {
            machines_added: vec![studio.machine.name.clone()],
            machines_unchanged: vec![],
            skipped_own_machine: true,
            golden: GoldenImport::Imported(vec![1]),
            profiles_added: vec!["laptop".into()],
            profiles_conflicting: vec![],
            ignored_added: 0,
            ignores_changed: 0,
            vendors_changed: 0,
            rig_renamed: false,
        }
    );
    assert_eq!(
        mac_store
            .latest_manifest(&studio.machine.id)
            .unwrap()
            .unwrap()
            .items,
        studio.items
    );
    let history = mac_store.snapshots(&studio.machine.id).unwrap();
    assert_eq!(history[0].reason, SnapshotReason::Imported);
    let g = mac_store.golden(None).unwrap().unwrap();
    assert_eq!(g.manifest.items, studio.items);
    assert_eq!(
        g.info.source_machine_id.as_deref(),
        Some(&*studio.machine.id)
    );
    // The Mac's own assignment is the Mac's business: not imported.
    assert_eq!(mac_store.machine_profile(&mac.machine.id).unwrap(), None);

    // Importing again changes nothing.
    let again = mac_store
        .import_bundle(&bundle, Some(&mac.machine.id), 30)
        .unwrap();
    assert_eq!(
        again.machines_unchanged,
        std::slice::from_ref(&studio.machine.name)
    );
    assert!(again.machines_added.is_empty() && again.profiles_added.is_empty());
    assert_eq!(again.golden, GoldenImport::UpToDate);
    assert_eq!(mac_store.snapshots(&studio.machine.id).unwrap().len(), 1);

    // A third machine with no scan of its own gets the Mac's assignment too.
    let mut third = Store::open_in_memory().unwrap();
    third.import_bundle(&bundle, None, 40).unwrap();
    assert_eq!(
        third.machine_profile(&mac.machine.id).unwrap(),
        Some(laptop_profile())
    );
}

#[test]
fn golden_import_only_fast_forwards() {
    let studio = fixture_manifest();
    let mut v2 = studio.clone();
    v2.items[0].version = Some("9.9.9".into());
    let mut v3 = v2.clone();
    v3.items.pop();

    let mut source = Store::open_in_memory().unwrap();
    for (m, t) in [(&studio, 1), (&v2, 2), (&v3, 3)] {
        source.save_golden(m, None, None, t).unwrap();
    }
    let mut bundle = source.export_bundle(&[], Some("Studio PC"), 10).unwrap();
    assert_eq!(bundle.golden.len(), 3);
    // As if the username was removed on export: paths don't count.
    for g in &mut bundle.golden {
        for item in &mut g.manifest.items {
            item.path = PortablePath::Absolute("~/elsewhere".into());
        }
    }

    // Behind: has v1, gets v2 and v3 as its own v2 and v3.
    let mut behind = Store::open_in_memory().unwrap();
    behind.save_golden(&studio, None, None, 1).unwrap();
    let report = behind.import_bundle(&bundle, None, 20).unwrap();
    assert_eq!(report.golden, GoldenImport::Imported(vec![2, 3]));
    let latest = behind.golden(None).unwrap().unwrap();
    assert_eq!(latest.manifest.items, bundle.golden[2].manifest.items);
    assert_eq!(
        latest.info.note.as_deref(),
        Some("Imported: v3 from Studio PC")
    );

    // Ahead: its latest is newer than anything in an older bundle.
    let old = {
        let mut b = bundle.clone();
        b.golden.truncate(2);
        b
    };
    assert_eq!(
        behind.import_bundle(&old, None, 30).unwrap().golden,
        GoldenImport::UpToDate
    );

    // Diverged: both sides changed v1 differently. Nothing is imported.
    let mut other = studio.clone();
    other.items.remove(0);
    let mut diverged = Store::open_in_memory().unwrap();
    diverged.save_golden(&studio, None, None, 1).unwrap();
    diverged.save_golden(&other, None, None, 2).unwrap();
    assert_eq!(
        diverged.import_bundle(&bundle, None, 40).unwrap().golden,
        GoldenImport::Diverged
    );
    assert_eq!(diverged.golden(None).unwrap().unwrap().info.version, 2);

    // No Primary Rig in the bundle.
    let empty = Bundle::new(1, None);
    assert_eq!(
        diverged.import_bundle(&empty, None, 50).unwrap().golden,
        GoldenImport::NotInBundle
    );
}

/// Version `n` of a rig: the fixture with its first item's version set to `n`.
fn rig_version(n: u32) -> Manifest {
    let mut m = fixture_manifest();
    m.items[0].version = Some(format!("{n}.0.0"));
    m
}

fn count(store: &Store, sql: &str) -> i64 {
    store.connection().query_row(sql, [], |r| r.get(0)).unwrap()
}

#[test]
fn only_the_latest_golden_versions_are_kept() {
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_golden(&rig_version(1), Some("pc"), None, 1)
        .unwrap();
    // v2 added a product from the Mac: the PC stays its Primary machine.
    store
        .save_golden(&rig_version(2), Some("mac"), Some("Added Acme from Mac"), 2)
        .unwrap();
    // Then a run of automatic versions from the PC.
    let auto = format!("{AUTO_GOLDEN_NOTE}Studio PC");
    let total = KEEP_GOLDEN_VERSIONS as u32 + 5;
    for n in 3..=total {
        store
            .save_golden(&rig_version(n), Some("pc"), Some(&auto), i64::from(n))
            .unwrap();
    }
    let history = store.golden_history().unwrap();
    let versions: Vec<u32> = history.iter().map(|v| v.version).collect();
    // The latest ten, and v1 and v2, which weren't automatic.
    let mut want: Vec<u32> = (total + 1 - KEEP_GOLDEN_VERSIONS as u32..=total)
        .rev()
        .collect();
    want.extend([2, 1]);
    assert_eq!(versions, want);
    assert_eq!(
        history[KEEP_GOLDEN_VERSIONS - 1].parent,
        None,
        "its parent was forgotten"
    );
    assert!(store.golden(Some(3)).unwrap().is_none());
    // Their snapshots and items went with them.
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM snapshots WHERE machine_id LIKE 'golden@%'"
        ),
        KEEP_GOLDEN_VERSIONS as i64 + 2
    );
    assert_eq!(
        count(
            &store,
            "SELECT count(*) FROM items WHERE machine_id = 'golden@3'"
        ),
        0
    );
    assert_eq!(
        store
            .golden(Some(2))
            .unwrap()
            .unwrap()
            .info
            .source_machine_id
            .as_deref(),
        Some("pc")
    );
    assert_eq!(
        store
            .golden(None)
            .unwrap()
            .unwrap()
            .info
            .source_machine_id
            .as_deref(),
        Some("pc")
    );
    assert!(store.machines().unwrap().is_empty());
}

#[test]
fn a_machine_far_behind_catches_up_from_the_latest_versions() {
    let mut source = Store::open_in_memory().unwrap();
    for n in 1..=8 {
        source
            .save_golden(&rig_version(n), Some("pc"), None, i64::from(n))
            .unwrap();
    }
    let bundle = source.export_bundle(&[], Some("Studio PC"), 10).unwrap();
    assert_eq!(bundle.golden.len(), BUNDLE_GOLDEN_VERSIONS);
    assert_eq!(bundle.golden.last().unwrap().version, 8);

    // Has v1 and v2 only: v4..v8 come over under their own numbers.
    let mut behind = Store::open_in_memory().unwrap();
    behind
        .save_golden(&rig_version(1), Some("pc"), None, 1)
        .unwrap();
    behind
        .save_golden(&rig_version(2), Some("pc"), None, 2)
        .unwrap();
    assert_eq!(
        behind.import_bundle(&bundle, None, 20).unwrap().golden,
        GoldenImport::Imported(vec![4, 5, 6, 7, 8])
    );
    let latest = behind.golden(None).unwrap().unwrap();
    assert_eq!(latest.info.version, 8);
    assert_eq!(latest.manifest.items, bundle.golden[4].manifest.items);
    assert_eq!(
        behind.import_bundle(&bundle, None, 30).unwrap().golden,
        GoldenImport::UpToDate
    );

    // Has v6: gets v7 and v8.
    let mut close = Store::open_in_memory().unwrap();
    for n in 1..=6 {
        close
            .save_golden(&rig_version(n), Some("pc"), None, i64::from(n))
            .unwrap();
    }
    assert_eq!(
        close.import_bundle(&bundle, None, 20).unwrap().golden,
        GoldenImport::Imported(vec![7, 8])
    );
}

#[test]
fn import_never_overwrites_profiles() {
    let mut store = Store::open_in_memory().unwrap();
    let mut ours = laptop_profile();
    ours.name = "Our laptop".into();
    store.save_target_profile(&ours).unwrap();

    let mut bundle = Bundle::new(1, None);
    let travel = store.target_profile("travel").unwrap().unwrap();
    let mut fake_travel = travel.clone();
    fake_travel.rules.clear();
    bundle.profiles = vec![laptop_profile(), fake_travel];
    let report = store.import_bundle(&bundle, None, 2).unwrap();
    assert_eq!(report.profiles_conflicting, ["laptop", "travel"]);
    assert!(report.profiles_added.is_empty());
    assert_eq!(store.target_profile("laptop").unwrap().unwrap(), ours);
    assert_eq!(store.target_profile("travel").unwrap().unwrap(), travel);
}

#[test]
fn newer_bundles_are_refused() {
    let mut bundle = Bundle::new(1, None);
    bundle.bundle_version = BUNDLE_VERSION + 1;
    assert!(matches!(
        Bundle::from_json(&bundle.to_json_pretty()),
        Err(ManifestError::UnsupportedBundleVersion(v)) if v == BUNDLE_VERSION + 1
    ));

    let mut bundle = Bundle::new(1, None);
    let mut m = fixture_manifest();
    m.schema_version += 1;
    bundle.machines.push(BundleMachine {
        manifest: m,
        profile_id: None,
    });
    assert!(matches!(
        Bundle::from_json(&bundle.to_json_pretty()),
        Err(ManifestError::UnsupportedVersion(_))
    ));
}

#[test]
fn ignored_suggestions_are_kept_once_and_travel_in_bundles() {
    let mut pc = Store::open_in_memory().unwrap();
    assert!(pc.ignore_suggestion("acme/delay", Some("1.0"), 5).unwrap());
    assert!(!pc.ignore_suggestion("acme/delay", Some("1.0"), 6).unwrap());
    assert!(pc.ignore_suggestion("acme/delay", None, 7).unwrap());
    let ignored = pc.ignored_suggestions().unwrap();
    assert_eq!(ignored.len(), 2);
    assert_eq!(ignored[0].version.as_deref(), Some("1.0"));
    assert_eq!(ignored[1].version, None);

    let bundle = pc.export_bundle(&[], Some("PC"), 10).unwrap();
    assert_eq!(bundle.ignored, ignored);
    let mut mac = Store::open_in_memory().unwrap();
    assert_eq!(
        mac.import_bundle(&bundle, None, 11).unwrap().ignored_added,
        2
    );
    assert_eq!(
        mac.import_bundle(&bundle, None, 12).unwrap().ignored_added,
        0
    );
    assert_eq!(mac.ignored_suggestions().unwrap(), ignored);
}

#[test]
fn suggestions_can_be_offered_again_everywhere() {
    let mut pc = Store::open_in_memory().unwrap();
    pc.ignore_suggestion("acme/delay", Some("1.0"), 5).unwrap();
    let mut mac = Store::open_in_memory().unwrap();
    mac.import_bundle(&pc.export_bundle(&[], None, 6).unwrap(), None, 6)
        .unwrap();
    assert_eq!(mac.ignored_suggestions().unwrap().len(), 1);

    assert!(
        pc.set_suggestion_ignored("acme/delay", Some("1.0"), false, 7)
            .unwrap()
    );
    assert!(pc.ignored_suggestions().unwrap().is_empty());
    let report = mac
        .import_bundle(&pc.export_bundle(&[], None, 8).unwrap(), None, 8)
        .unwrap();
    assert_eq!(report.ignored_added, 1);
    assert!(mac.ignored_suggestions().unwrap().is_empty());
    // An older decision doesn't undo a newer one.
    assert!(
        !mac.set_suggestion_ignored("acme/delay", Some("1.0"), true, 6)
            .unwrap()
    );
}

#[test]
fn ignores_apply_per_machine_and_sync_with_the_latest_winning() {
    let studio = fixture_manifest();
    let mut pc = Store::open_in_memory().unwrap();
    pc.save_manifest(&studio, SnapshotReason::Scan, 1).unwrap();
    let id = studio.machine.id.clone();
    let rules = vec![Matcher::PathGlob(
        "REAPER_RESOURCES/Scripts/ReaTeam/**".into(),
    )];
    let entry = IgnoreEntry {
        machine_id: Some(id.clone()),
        label: "ReaTeam".into(),
        rules: rules.clone(),
        at: 5,
        undone: false,
    };
    assert!(pc.set_ignore(&entry).unwrap());
    assert!(!pc.set_ignore(&entry).unwrap());
    let target = pc.target_for(&id).unwrap();
    assert_eq!(
        target.rules.last().unwrap(),
        &ProfileRule {
            action: RuleAction::Exclude,
            matcher: rules[0].clone(),
        }
    );
    // A machine this store doesn't know is skipped.
    assert!(
        !pc.set_ignore(&IgnoreEntry {
            machine_id: Some("nobody".into()),
            ..entry.clone()
        })
        .unwrap()
    );

    let mut mac = Store::open_in_memory().unwrap();
    let report = mac
        .import_bundle(
            &pc.export_bundle(std::slice::from_ref(&id), None, 6)
                .unwrap(),
            None,
            6,
        )
        .unwrap();
    assert_eq!(report.ignores_changed, 1);
    assert_eq!(mac.ignores_for(&id).unwrap().len(), 1);

    pc.set_ignore(&IgnoreEntry {
        at: 7,
        undone: true,
        ..entry.clone()
    })
    .unwrap();
    assert!(pc.ignores_for(&id).unwrap().is_empty());
    assert!(pc.target_for(&id).unwrap().rules.is_empty());
    mac.import_bundle(
        &pc.export_bundle(std::slice::from_ref(&id), None, 8)
            .unwrap(),
        None,
        8,
    )
    .unwrap();
    assert!(mac.ignores_for(&id).unwrap().is_empty());
}

#[test]
fn keeps_the_files_each_file_needs() {
    let mut m = fixture_manifest();
    let i = m
        .items
        .iter()
        .position(|i| matches!(i.path, PortablePath::Logical { .. }))
        .unwrap();
    m.items[i].needs_files = vec!["Scripts/lib.lua".into(), "Scripts/gfx.lua".into()];
    let mut store = Store::open_in_memory().unwrap();
    // A row saved before schema v5 had no needs: the next save fills them in.
    store
        .save_manifest(&m, SnapshotReason::FirstScan, 1)
        .unwrap();
    store
        .connection()
        .execute("UPDATE items SET needs_files = NULL", [])
        .unwrap();
    store.save_manifest(&m, SnapshotReason::Scan, 2).unwrap();
    let back = store.latest_manifest(&m.machine.id).unwrap().unwrap();
    let item = back
        .items
        .iter()
        .find(|x| x.path == m.items[i].path)
        .unwrap();
    assert_eq!(item.needs_files, m.items[i].needs_files);
}

#[test]
fn golden_takes_new_fingerprints_of_untouched_files() {
    let pc = fixture_manifest();
    let i = pc
        .items
        .iter()
        .position(|i| i.content_hash.is_some())
        .unwrap();
    let old = pc.items[i].content_hash.clone();
    let mut store = Store::open_in_memory().unwrap();
    store
        .save_manifest(&pc, SnapshotReason::FirstScan, 1)
        .unwrap();
    store
        .save_golden(&pc, Some(&pc.machine.id), None, 2)
        .unwrap();

    // A newer Patch Pilot hashes the same, untouched file differently.
    let mut rehashed = pc.clone();
    rehashed.generated_at += 60;
    rehashed.items[i].content_hash = Some(format!("blake3:{}", "b".repeat(64)).try_into().unwrap());
    store
        .save_manifest(&rehashed, SnapshotReason::Scan, 3)
        .unwrap();
    let g = store.golden(None).unwrap().unwrap();
    assert_eq!(
        g.manifest.items[i].content_hash,
        rehashed.items[i].content_hash
    );
    assert_eq!(
        store.golden(Some(1)).unwrap().unwrap().manifest.items[i].content_hash,
        rehashed.items[i].content_hash
    );

    // Edited since (new modified time): the Primary Rig keeps its copy's hash.
    let mut edited = rehashed.clone();
    edited.generated_at += 60;
    edited.items[i].mtime = edited.items[i].mtime.map(|t| t + 10);
    store
        .save_manifest(&edited, SnapshotReason::Scan, 4)
        .unwrap();
    assert_eq!(
        store.golden(None).unwrap().unwrap().manifest.items[i].content_hash,
        old
    );
}

#[test]
fn prunes_old_restore_points_but_keeps_ones_a_newer_undo_needs() {
    use patchpilot_store::{FileRecord, NewRestorePoint, RestoreKind};
    let mut store = Store::open_in_memory().unwrap();
    let file = |hash: &str| FileRecord {
        path: "/x".into(),
        before_hash: Some(hash.into()),
        after_hash: None,
    };
    let mut add = |at: i64, kind: RestoreKind, undoes: Option<i64>, machine: &str, hash: &str| {
        store
            .add_restore_point(&NewRestorePoint {
                machine_id: machine,
                created_at: at,
                kind,
                label: "t",
                daw: None,
                undoes,
                files: &[file(hash)],
            })
            .unwrap()
    };
    let old = add(10, RestoreKind::Change, None, "m1", "blake3:a");
    let undone = add(20, RestoreKind::Change, None, "m1", "blake3:b");
    add(200, RestoreKind::Undo, Some(undone), "m1", "blake3:c");
    add(10, RestoreKind::Change, None, "m2", "blake3:d");
    assert_eq!(store.prune_restore_points("m1", 100).unwrap(), 1);
    let left: Vec<i64> = store
        .restore_points("m1")
        .unwrap()
        .iter()
        .map(|r| r.id)
        .collect();
    assert!(!left.contains(&old) && left.contains(&undone));
    let blobs = store.restore_blobs().unwrap();
    assert!(!blobs.contains("blake3:a"));
    for h in ["blake3:b", "blake3:c", "blake3:d"] {
        assert!(blobs.contains(h), "{h}");
    }
}

#[test]
fn a_removed_machine_stays_out_until_it_scans_again() {
    let studio = fixture_manifest();
    let mut mac = studio.clone();
    mac.machine.id = "mac-0001".into();
    mac.machine.name = "Travel Mac".into();
    mac.generated_at = 50;

    let mut store = Store::open_in_memory().unwrap();
    store
        .save_manifest(&studio, SnapshotReason::FirstScan, 1)
        .unwrap();
    store
        .save_golden(&studio, Some(&studio.machine.id), None, 2)
        .unwrap();
    store
        .save_manifest(&mac, SnapshotReason::Imported, 3)
        .unwrap();
    store
        .set_ignore(&IgnoreEntry {
            machine_id: Some(mac.machine.id.clone()),
            label: "Serum".into(),
            rules: vec![],
            at: 4,
            undone: false,
        })
        .unwrap();
    let bundle = {
        let mut other = Store::open_in_memory().unwrap();
        other
            .save_manifest(&mac, SnapshotReason::FirstScan, 3)
            .unwrap();
        other
            .export_bundle(&[mac.machine.id.clone()], None, 5)
            .unwrap()
    };

    assert!(store.remove_machine(&mac.machine.id, 100).unwrap());
    assert!(!store.remove_machine(&mac.machine.id, 100).unwrap());
    assert!(!store.remove_machine("golden@1", 100).unwrap());
    let names: Vec<_> = store
        .machines()
        .unwrap()
        .into_iter()
        .map(|m| m.name)
        .collect();
    assert_eq!(names, std::slice::from_ref(&studio.machine.name));
    assert!(store.snapshots(&mac.machine.id).unwrap().is_empty());
    assert!(store.ignores().unwrap().is_empty());
    // The Primary Rig and the other machine are untouched.
    assert_eq!(
        store.golden(None).unwrap().unwrap().manifest.items,
        studio.items
    );
    assert_eq!(
        store
            .latest_manifest(&studio.machine.id)
            .unwrap()
            .unwrap()
            .items,
        studio.items
    );
    let fk: Vec<String> = store
        .connection()
        .prepare("PRAGMA foreign_key_check")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert!(fk.is_empty(), "{fk:?}");

    // Its old scan coming back (a linked machine, the relay) stays out.
    let report = store
        .import_bundle(&bundle, Some(&studio.machine.id), 110)
        .unwrap();
    assert!(report.machines_added.is_empty() && report.machines_unchanged.is_empty());
    assert_eq!(store.machines().unwrap().len(), 1);

    // A scan made after the removal brings it back.
    let mut fresh = bundle.clone();
    fresh.machines[0].manifest.generated_at = 200;
    let report = store
        .import_bundle(&fresh, Some(&studio.machine.id), 210)
        .unwrap();
    assert_eq!(
        report.machines_added,
        std::slice::from_ref(&mac.machine.name)
    );
    assert_eq!(store.machines().unwrap().len(), 2);
}

#[test]
fn finds_which_machines_hold_files() {
    let mut store = Store::open_in_memory().unwrap();
    let pc = fixture_manifest();
    store
        .save_manifest(&pc, SnapshotReason::FirstScan, 1)
        .unwrap();
    let mut mac = fixture_manifest();
    mac.machine.id = "mac".into();
    mac.machine.name = "Mac".into();
    mac.items.retain(
        |i| !matches!(&i.path, PortablePath::Logical { root, .. } if root == "REAPER_RESOURCES"),
    );
    store
        .save_manifest(&mac, SnapshotReason::FirstScan, 1)
        .unwrap();
    // A Primary Rig version holds it too, but isn't a machine.
    store
        .save_golden(&pc, Some(&pc.machine.id), None, 2)
        .unwrap();

    let wanted = vec![
        "effects/ACME/Gate.jsfx".to_owned(),
        "Scripts/none.lua".to_owned(),
    ];
    let found = store
        .machines_with_files("REAPER_RESOURCES", &wanted, Some("mac"))
        .unwrap();
    let got: Vec<_> = found
        .iter()
        .map(|(m, r)| (m.id.as_str(), r.clone()))
        .collect();
    assert_eq!(got, [(pc.machine.id.as_str(), vec![wanted[0].clone()])]);
    // Leaving the machine that has it out finds nothing.
    let found = store
        .machines_with_files("REAPER_RESOURCES", &wanted, Some(&pc.machine.id))
        .unwrap();
    assert!(found.is_empty());
}

#[test]
fn rig_name_travels_and_the_later_one_wins() {
    use patchpilot_core::RigName;
    let mut pc = Store::open_in_memory().unwrap();
    let mut mac = Store::open_in_memory().unwrap();
    let name = |name: &str, at| RigName {
        name: name.into(),
        at,
    };
    assert_eq!(pc.rig_display_name().unwrap(), None);
    assert!(
        !pc.set_rig_name(&name("  ", 5)).unwrap(),
        "nothing to put back"
    );
    assert!(pc.set_rig_name(&name(" Studio Rig ", 10)).unwrap());
    assert!(
        !pc.set_rig_name(&name("Studio Rig", 11)).unwrap(),
        "same name"
    );
    let report = mac
        .import_bundle(&pc.export_bundle(&[], None, 12).unwrap(), None, 12)
        .unwrap();
    assert!(report.rig_renamed);
    assert_eq!(
        mac.rig_display_name().unwrap().as_deref(),
        Some("Studio Rig")
    );

    // Put back on the Mac; an older change from the PC doesn't undo that.
    assert!(mac.set_rig_name(&name("", 20)).unwrap());
    assert!(!mac.set_rig_name(&name("Old", 15)).unwrap());
    assert_eq!(mac.rig_display_name().unwrap(), None);
    let report = pc
        .import_bundle(&mac.export_bundle(&[], None, 21).unwrap(), None, 21)
        .unwrap();
    assert!(report.rig_renamed);
    assert_eq!(pc.rig_display_name().unwrap(), None);
}
